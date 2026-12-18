//! Profiles as files, to give to others or to take to another computer. A file may come from
//! a stranger: the user sees all it does before it is added, programs are left out unless
//! the user wants them, and what we don't understand is dropped.

use std::collections::BTreeMap;
use std::path::Path;

use hidra_config::{Config, MacroConfig, ProfileConfig};
use hidra_core::binds::{parse_action, parse_step, Action, Pick, Switch};
use hidra_core::settings::EQUALIZER;
use eframe::egui::{self, RichText};
use serde::{Deserialize, Serialize};

use crate::actions::{describe, kind, Kind};
use crate::{buttons, macros, platform, theme, SettingsApp};

pub const EXTENSION: &str = "hidra";
const VERSION: u32 = 1;
const LARGEST: u64 = 1024 * 1024;

#[derive(Serialize, Deserialize)]
struct File {
    hidra_profile: u32,
    profile: ProfileConfig,
    #[serde(default)]
    macros: BTreeMap<String, MacroConfig>,
}

/// A profile and the macros on its buttons.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Shared {
    profile: ProfileConfig,
    macros: BTreeMap<String, MacroConfig>,
    /// How much of the file we don't understand.
    dropped: usize,
}

/// The open dialog.
pub enum Sharing {
    Out { title: String, shared: Shared },
    In { shared: Shared, programs: bool },
}

fn macro_of(action: &str) -> Option<String> {
    match parse_action(action) {
        Ok(Action::Macro(m)) => Some(m.name.clone()),
        _ => None,
    }
}

impl Shared {
    /// What is needed to have this profile elsewhere.
    fn of(cfg: &Config, i: usize) -> Self {
        let mut profile = cfg.profiles[i].clone();
        if i == 0 {
            // What it has is set for all programs. It gets the name of the file.
            profile.name.clear();
            let (mut all, mut standard) = (cfg.clone(), Config::default());
            profile.dpi = Some(all.dpi.clone()).filter(|d| *d != standard.dpi);
            for ((own, all), standard) in profile.lights().into_iter().zip(all.lights()).zip(standard.lights()) {
                *own = Some(all.clone()).filter(|l| l != standard);
            }
            profile.headset = cfg.headset.iter().filter(|(id, _)| *id == EQUALIZER).map(|(id, v)| (id.clone(), *v)).collect();
        }
        let used: Vec<String> = profile.binds.values().filter_map(|a| macro_of(a)).collect();
        let macros = cfg.macros.iter().filter(|(n, _)| used.iter().any(|u| u.eq_ignore_ascii_case(n))).map(|(n, m)| (n.clone(), m.clone())).collect();
        Self { profile, macros, dropped: 0 }
    }

    fn text(&self) -> Result<String, String> {
        let file = File { hidra_profile: VERSION, profile: self.profile.clone(), macros: self.macros.clone() };
        let body = toml::to_string(&file).map_err(|e| e.to_string())?;
        Ok(format!("# A profile for Hidra, https://github.com/exori90/hidra\n{body}"))
    }

    /// `name` is for a profile that has none.
    fn parse(text: &str, name: &str) -> Result<Self, String> {
        #[derive(Deserialize)]
        struct Head {
            hidra_profile: u32,
        }
        match toml::from_str::<Head>(text) {
            Err(_) => return Err("That file isn't a profile from Hidra.".into()),
            Ok(h) if h.hidra_profile > VERSION => return Err("That profile is from a newer version of Hidra. Update Hidra to use it.".into()),
            Ok(_) => {}
        }
        let File { mut profile, macros, .. } = toml::from_str(text).map_err(|e| format!("That profile is damaged: {}", e.message()))?;
        let mut dropped = 0;
        let mut keep = |ok: bool| {
            dropped += usize::from(!ok);
            ok
        };
        let mut clean = BTreeMap::new();
        for (n, m) in macros {
            let n = plain(&n);
            if keep(!n.is_empty() && m.steps.iter().all(|s| parse_step(s).is_ok())) {
                clean.insert(n, m);
            }
        }
        let macros = clean;
        profile.name = [plain(&profile.name), plain(name), "Shared".into()].into_iter().find(|n| !n.is_empty()).unwrap_or_default();
        profile.apps = profile.apps.iter().filter_map(|a| a.rsplit(['\\', '/']).next()).map(plain).filter(|a| !a.is_empty()).collect();
        profile.headset.retain(|id, _| id == EQUALIZER);
        profile.binds.retain(|_, a| match parse_action(a) {
            Ok(Action::Macro(m)) => keep(macros.keys().any(|n| n.eq_ignore_ascii_case(&m.name))),
            a => keep(a.is_ok()),
        });
        Ok(Self { profile, macros, dropped })
    }

    pub fn read(path: &Path) -> Result<Self, String> {
        let error = |e: std::io::Error| format!("cannot read {}: {e}", path.display());
        if std::fs::metadata(path).map_err(error)?.len() > LARGEST {
            return Err("That file isn't a profile from Hidra.".into());
        }
        let bytes = std::fs::read(path).map_err(error)?;
        Self::parse(&String::from_utf8_lossy(&bytes), &path.file_stem().unwrap_or_default().to_string_lossy())
    }

    /// All it does, also what a text has in its second line.
    fn contents(&self) -> Vec<String> {
        let mut out = Vec::new();
        let mut p = self.profile.clone();
        if !p.apps.is_empty() {
            out.push(format!("Used for {}", p.apps.join(", ")));
        }
        let lights = ["Mouse", "Keyboard", "Mousepad", "Stand", "Headset"];
        out.extend(lights.iter().zip(p.lights()).filter(|(_, l)| l.is_some()).map(|(n, _)| format!("{n} lighting")));
        if let Some(d) = &p.dpi {
            out.push(format!("DPI steps: {}", d.stages.iter().map(u16::to_string).collect::<Vec<_>>().join(", ")));
        }
        if !p.headset.is_empty() {
            out.push("Equalizer preset".into());
        }
        let mut binds: Vec<_> = p.binds.iter().collect();
        binds.sort_by_key(|(b, _)| by_number(b));
        out.extend(binds.into_iter().map(|(b, a)| format!("{}: {}", plain(b), in_full(a))));
        for (n, m) in &self.macros {
            let steps: Vec<_> = m.steps.iter().map(|s| in_full(s)).collect();
            out.push(format!("Macro {n}: {}", steps.join(", ")));
        }
        out
    }

    fn opens_programs(&self) -> bool {
        self.profile.binds.values().chain(self.macros.values().flat_map(|m| &m.steps)).any(|a| kind(a) == Kind::Program)
    }

    /// Programs that have a profile already. They keep that one.
    fn taken(&self, cfg: &Config) -> Vec<String> {
        let has = |a: &str| cfg.profiles.iter().any(|p| p.apps.iter().any(|b| b.eq_ignore_ascii_case(a)));
        self.profile.apps.iter().filter(|a| has(a)).cloned().collect()
    }

    /// Add it to the settings. Returns its place.
    fn add_to(mut self, cfg: &mut Config, programs: bool) -> usize {
        let taken = self.taken(cfg);
        self.profile.apps.retain(|a| !taken.contains(a));
        if !programs {
            self.profile.binds.retain(|_, a| kind(a) != Kind::Program);
            self.macros.values_mut().for_each(|m| m.steps.retain(|s| kind(s) != Kind::Program));
        }
        // Switching to a profile that isn't here would do nothing.
        let own = self.profile.name.clone();
        self.profile.binds.retain(|_, a| match parse_action(a) {
            Ok(Action::Switch(Switch::Profile(Pick::Name(n)))) => n.eq_ignore_ascii_case(&own) || cfg.profiles.iter().any(|p| p.name.trim().eq_ignore_ascii_case(&n)),
            _ => true,
        });
        // On its own first, so that new names don't change what is here already.
        let mut new = Config { profiles: vec![self.profile], macros: self.macros, ..Config::default() };
        for n in new.macros.keys().cloned().collect::<Vec<_>>() {
            let here = |name: &str| cfg.macros.iter().find(|(k, _)| k.eq_ignore_ascii_case(name));
            if here(&n).is_some_and(|(_, m)| *m != new.macros[&n]) {
                let is_free = |name: &String| here(name).is_none() && !new.macros.keys().any(|k| k.eq_ignore_ascii_case(name));
                let free = (2..).map(|i| format!("{n} {i}")).find(is_free).unwrap_or_default();
                macros::rename(&mut new, &n, &free);
            }
        }
        let name = buttons::free_name(&cfg.profiles, &own);
        buttons::rebind(&mut new, &own, Some(&name));
        for (n, m) in new.macros {
            if !cfg.macros.keys().any(|k| k.eq_ignore_ascii_case(&n)) {
                cfg.macros.insert(n, m);
            }
        }
        cfg.profiles.extend(new.profiles.into_iter().map(|p| ProfileConfig { name: name.clone(), ..p }));
        cfg.profiles.len() - 1
    }
}

/// "Side 2" comes before "Side 10".
fn by_number(name: &str) -> (&str, u32) {
    let text = name.trim_end_matches(|c: char| c.is_ascii_digit());
    (text, name[text.len()..].parse().unwrap_or(0))
}

/// A name without anything that could make it look like something else.
fn plain(name: impl AsRef<str>) -> String {
    // What can't be seen is escaped as "\u{...}".
    let visible = |c: &char| c.escape_debug().count() == 1 || matches!(c, '\'' | '"');
    name.as_ref().chars().filter(visible).take(60).collect::<String>().trim().into()
}

fn in_full(action: &str) -> String {
    match parse_action(action) {
        Ok(Action::Text(t)) => format!("Type {t:?}"),
        Ok(Action::Launch(path)) => format!("Open {}", path.escape_debug().to_string().replace("\\\\", "\\")),
        _ => describe(action),
    }
}

/// The button next to the profiles.
pub fn button(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let b = theme::quiet(ui, "Share");
    egui::containers::menu::MenuButton::from_button(b).ui(ui, |ui| {
        if ui.button("Save this profile as a file").clicked() {
            let i = app.buttons.profile;
            app.sharing = Some(Sharing::Out { title: app.cfg.profile_title(i), shared: Shared::of(&app.cfg, i) });
        }
        if ui.button("Add a profile from a file").clicked() {
            if let Some(path) = platform::pick_profile() {
                app.open_profile(&path);
            }
        }
    });
}

pub fn dialog(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let Some(mut sharing) = app.sharing.take() else { return };
    let (mut done, mut cancel) = (false, false);
    let modal = theme::dialog(ui, "share", |ui| {
        ui.set_width(460.0);
        let (title, help, shared, button) = match &sharing {
            Sharing::Out { title, shared } => (format!("Share \"{title}\""), "This goes into the file. Look through it before you give it to anyone, above all texts and the places of programs.", shared, "Save the file..."),
            Sharing::In { shared, .. } => (format!("Add \"{}\"?", shared.profile.name), "This is what the profile does. Add it only if you trust who made it.", shared, "Add the profile"),
        };
        ui.heading(title);
        ui.label(RichText::new(help).weak());
        ui.add_space(6.0);
        egui::ScrollArea::vertical().max_height(280.0).auto_shrink([false, true]).show(ui, |ui| {
            let contents = shared.contents();
            if contents.is_empty() {
                ui.label("It is empty: it has no buttons, lights or anything else of its own.");
            }
            for line in contents {
                ui.label(line);
            }
        });
        ui.separator();
        if let Sharing::In { shared, programs } = &mut sharing {
            if shared.opens_programs() {
                theme::check(ui, programs, "Let its buttons open programs").on_hover_text("They are left out otherwise. The programs may be in another place on this computer.");
            }
            let taken = shared.taken(&app.cfg);
            if !taken.is_empty() {
                ui.label(RichText::new(format!("You have a profile for {} already, and keep it. You can switch to this one yourself.", taken.join(", "))).small().weak());
            }
            if shared.dropped > 0 {
                ui.label(RichText::new(format!("Left out, because this version doesn't know them: {}.", shared.dropped)).small().weak());
            }
        }
        ui.horizontal(|ui| {
            done = ui.add(theme::primary(button)).clicked();
            cancel = ui.button("Cancel").clicked();
        });
    });
    if cancel || modal.should_close() {
        return;
    }
    if !done {
        app.sharing = Some(sharing);
        return;
    }
    match sharing {
        Sharing::In { shared, programs } => {
            let i = shared.add_to(&mut app.cfg, programs);
            app.buttons.select_profile(i);
        }
        Sharing::Out { title, shared } => match platform::save_profile(&file_name(&title)) {
            Some(path) => {
                let written = shared.text().and_then(|t| std::fs::write(&path, t).map_err(|e| format!("cannot write {}: {e}", path.display())));
                app.save_error = written.err();
            }
            None => app.sharing = Some(Sharing::Out { title, shared }),
        },
    }
}

/// No characters that Windows refuses.
fn file_name(title: &str) -> String {
    let name: String = title.chars().map(|c| if c.is_control() || r#"<>:"/\|?*"#.contains(c) { '_' } else { c }).collect();
    format!("{}.{EXTENSION}", name.trim().trim_end_matches('.'))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_config::{DpiConfig, LightingConfig};

    fn binds(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter().map(|(b, a)| (b.to_string(), a.to_string())).collect()
    }

    fn steps(steps: &[&str]) -> MacroConfig {
        MacroConfig { steps: steps.iter().map(|s| s.to_string()).collect(), ..MacroConfig::default() }
    }

    fn mine() -> Config {
        let game = ProfileConfig {
            name: "Game".into(),
            apps: vec!["game.exe".into()],
            binds: binds(&[("Side 1", "macro:combo"), ("Side 2", "profile:Game"), ("Side 3", "launch:C:\\x.exe"), ("Side 4", "profile:Quiet")]),
            dpi: Some(DpiConfig { stages: vec![800], sniper: 400 }),
            headset: [("equalizer".to_string(), 2)].into(),
            ..ProfileConfig::default()
        };
        Config {
            profiles: vec![ProfileConfig { name: "Default".into(), ..ProfileConfig::default() }, game],
            macros: [("Combo".to_string(), steps(&["ctrl+a", "launch:C:\\y.exe"])), ("Other".to_string(), steps(&["F1"]))].into(),
            lighting: LightingConfig { color: "#ff0000".into(), ..LightingConfig::default() },
            headset: [("equalizer".to_string(), 1), ("sidetone".to_string(), 4)].into(),
            ..Config::default()
        }
    }

    #[test]
    fn to_another_computer() {
        let shared = Shared::of(&mine(), 1);
        assert_eq!(shared.macros.keys().collect::<Vec<_>>(), ["Combo"], "only what it needs");
        let read = Shared::parse(&shared.text().unwrap(), "file").unwrap();
        assert_eq!(read, shared);

        let mut c = Config { profiles: vec![ProfileConfig::default()], ..Config::default() };
        assert_eq!(read.add_to(&mut c, true), 1);
        let mut expected = mine().profiles.remove(1);
        expected.binds.remove("Side 4"); // there is no such profile
        assert_eq!(c.profiles[1], expected);
        assert_eq!(c.macros["Combo"], mine().macros["Combo"]);
    }

    #[test]
    fn next_to_what_is_there() {
        let mut c = mine();
        c.macros.insert("Combo".into(), steps(&["F2"]));
        let i = Shared::of(&mine(), 1).add_to(&mut c, false);
        let p = &c.profiles[i];
        assert_eq!((p.name.as_str(), p.apps.len()), ("Game 2", 0), "the program keeps its profile");
        assert_eq!(p.binds, binds(&[("Side 1", "macro:Combo 2"), ("Side 2", "profile:Game 2")]), "no programs");
        assert_eq!((&c.macros["Combo"], &c.macros["Combo 2"]), (&steps(&["F2"]), &steps(&["ctrl+a"])));
        assert_eq!(c.profiles[1], mine().profiles[1]);
        // The same macro isn't added twice.
        let mut c = mine();
        Shared::of(&mine(), 1).add_to(&mut c, true);
        assert_eq!(c.macros, mine().macros);
    }

    #[test]
    fn the_one_for_all_programs() {
        let s = Shared::of(&mine(), 0);
        assert_eq!(s.profile.lighting.as_ref().unwrap().color, "#ff0000");
        assert!(s.profile.keyboard_lighting.is_none() && s.profile.dpi.is_none());
        assert_eq!(s.profile.headset.len(), 1, "sidetone can't be in a profile");
        let read = Shared::parse(&s.text().unwrap(), "From a friend").unwrap();
        assert_eq!(read.profile.name, "From a friend");
    }

    #[test]
    fn files_from_strangers() {
        for text in ["", "a = 1", "not toml"] {
            assert!(Shared::parse(text, "x").unwrap_err().contains("isn't a profile"));
        }
        assert!(Shared::parse("hidra_profile = 2\nfuture = 1", "x").unwrap_err().contains("newer"));
        assert!(Shared::parse("hidra_profile = 1\nprofile = 3", "x").unwrap_err().contains("damaged"));
        let text = r#"
            hidra_profile = 1
            [profile]
            name = "Ni\u202Ece\n"
            apps = ["C:\\Games\\a.exe"]
            headset = { sidetone = 3 }
            [profile.binds]
            A = "bogus+key"
            B = "text:hi\nrm -rf"
            C = "macro:gone"
            D = "macro:Bad"
            [macros.Bad]
            steps = ["nonsense"]
        "#;
        let s = Shared::parse(text, "x").unwrap();
        assert_eq!((s.profile.name.as_str(), s.profile.apps.as_slice(), s.dropped), ("Nice", ["a.exe".to_string()].as_slice(), 4));
        assert!(s.macros.is_empty() && s.profile.headset.is_empty());
        assert_eq!(s.contents(), ["Used for a.exe", r#"B: Type "hi\nrm -rf""#], "nothing is hidden");
        assert_eq!(in_full("launch:C:\\a\u{202E}b.exe"), "Open C:\\a\\u{202e}b.exe");
    }

    #[test]
    fn buttons_in_order() {
        let s = Shared::parse("hidra_profile = 1\n[profile.binds]\n\"Side 10\" = \"F1\"\n\"Side 2\" = \"F2\"\nMiddle = \"F3\"\n", "x").unwrap();
        assert_eq!(s.contents(), ["Middle: F3", "Side 2: F2", "Side 10: F1"]);
    }

    #[test]
    fn names_of_files() {
        assert_eq!(file_name("Game: 2?"), "Game_ 2_.hidra");
        assert_eq!(file_name("All programs"), "All programs.hidra");
    }
}
