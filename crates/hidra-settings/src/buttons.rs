//! The Buttons page, "Keys" for a keyboard: a profile row, the buttons as tiles, and an
//! editor for the selected one.

use std::collections::BTreeMap;

use hidra_config::{Config, MacroConfig, ProfileConfig};
use hidra_core::ModelInfo;
use eframe::egui::{self, text::{LayoutJob, TextWrapping}, Align, Color32, FontId, RichText, TextFormat, TextStyle};

use crate::actions::{self, describe, kind, Kind, KINDS};
use crate::{bind_key, platform, record, share, theme, SettingsApp};

#[derive(Default)]
pub struct State {
    /// The one being edited, also on the other pages that have profiles.
    pub profile: usize,
    /// Its name as typed; not its name yet when that is taken or empty.
    name: Option<String>,
    button: Option<u8>,
    /// A kind picked in the editor that has no action yet.
    pending: Option<Kind>,
    pub recording: bool,
    /// The open "choose a program" dialog: the profile to add to (`None` = a
    /// new one) and the programs it offers.
    adding: Option<(Option<usize>, Vec<String>)>,
}

impl State {
    pub fn select_profile(&mut self, i: usize) {
        self.profile = i;
        self.name = None;
        self.pending = None;
        self.recording = false;
    }

    fn select_button(&mut self, b: u8) {
        self.button = Some(b);
        self.pending = None;
        self.recording = false;
    }
}

/// Which way the button steps the DPI unless it is bound.
fn normal_dpi(model: &ModelInfo, b: u8) -> Option<&'static str> {
    if model.dpi_button == Some(b) {
        Some("Next")
    } else if model.dpi_back_button == Some(b) {
        Some("Previous")
    } else {
        None
    }
}

/// Take the next key press while recording, before any widget sees it.
pub fn record_key(app: &mut SettingsApp, ui: &egui::Ui) {
    let Some(button) = app.buttons.button.filter(|_| app.buttons.recording) else { return };
    if let Some(a) = record::take(ui).into_iter().next() {
        let p = &mut app.cfg.profiles[app.buttons.profile];
        let key = bind_key(p, app.mice[app.mouse], button);
        p.binds.insert(key, a);
        app.buttons.recording = false;
        app.buttons.pending = None;
    }
}

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui, model: &'static ModelInfo) {
    app.buttons.profile = app.buttons.profile.min(app.cfg.profiles.len() - 1);
    let (title, help) = match model.keyboard {
        Some(_) => ("Keys", "Click a key below, then choose what it should do. The other keys always type as usual."),
        None => ("Buttons", "Click a button below, then choose what it should do."),
    };
    crate::heading(ui, title, help);
    profiles(app, ui, title);
    ui.add_space(6.0);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(390.0);
                tiles(app, ui, model);
            });
            ui.add_space(14.0);
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                editor(app, ui, model);
            });
        });
    });
    add_program_dialog(app, ui);
}

/// The row to choose a profile with, and what belongs to the chosen one.
pub fn profiles(app: &mut SettingsApp, ui: &mut egui::Ui, title: &str) {
    app.buttons.profile = app.buttons.profile.min(app.cfg.profiles.len() - 1);
    let titles: Vec<_> = (0..app.cfg.profiles.len()).map(|i| app.cfg.profile_title(i)).collect();
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{title} for:"));
        for (i, title) in titles.iter().enumerate() {
            if ui.add(egui::Button::new(title).selected(app.buttons.profile == i)).clicked() {
                app.buttons.select_profile(i);
            }
        }
        if ui.add(theme::quiet(ui, "+ Add a program")).on_hover_text("Give a game or program its own buttons, lights and more").clicked() {
            app.buttons.adding = Some((None, platform::open_programs()));
        }
        if ui.add(theme::quiet(ui, "+ Add a profile")).on_hover_text("One without a program, for when you switch to it yourself").clicked() {
            let i = add_profile(&mut app.cfg.profiles, "Profile 1", Vec::new());
            app.buttons.select_profile(i);
        }
        share::button(app, ui);
    });
    let st = &mut app.buttons;
    let i = st.profile;
    if i == 0 {
        return;
    }
    let mut delete = false;
    ui.horizontal_wrapped(|ui| {
        let l = ui.label(RichText::new("Name:").small().weak());
        let mut name = st.name.clone().unwrap_or_else(|| app.cfg.profile_title(i));
        let edit = ui.add(egui::TextEdit::singleline(&mut name).desired_width(130.0)).labelled_by(l.id);
        if edit.changed() {
            rename(&mut app.cfg, i, name.trim());
            st.name = Some(name);
        }
        let when = match app.cfg.profiles[i].apps.is_empty() {
            true => "Used when you switch to it.",
            false => "Used while in front:",
        };
        ui.label(RichText::new(when).small().weak());
        let apps = &mut app.cfg.profiles[i].apps;
        let mut remove = None;
        for (n, a) in apps.iter().enumerate() {
            ui.label(RichText::new(a).small());
            if apps.len() > 1 && theme::icon_button(ui, egui_phosphor::regular::X, &format!("Take {a} out of this profile"), true).clicked() {
                remove = Some(n);
            }
        }
        if let Some(n) = remove {
            apps.remove(n);
        }
        let more = if apps.is_empty() { "+ Use it for a program" } else { "+ Another program" };
        if ui.add(theme::quiet(ui, more)).clicked() {
            st.adding = Some((Some(i), platform::open_programs()));
        }
        let red = RichText::new("Delete profile").color(ui.visuals().error_fg_color);
        delete = ui.add(egui::Button::new(red).frame_when_inactive(false)).clicked();
    });
    if delete {
        let old = app.cfg.profiles.remove(i);
        rebind(&mut app.cfg, &old.name, None);
        st.select_profile(0);
    }
}

/// Whether another profile has this name, or it means something else in a bind.
fn is_taken(profiles: &[ProfileConfig], name: &str, but: Option<usize>) -> bool {
    ["next", "prev", "previous", "all programs"].iter().any(|n| name.eq_ignore_ascii_case(n))
        || profiles.iter().enumerate().any(|(i, p)| Some(i) != but && p.name.trim().eq_ignore_ascii_case(name))
}

/// This name, or with a number if there is a profile that has it.
pub fn free_name(profiles: &[ProfileConfig], name: &str) -> String {
    let base = name.trim_end_matches(" 1");
    std::iter::once(name.to_string()).chain((2..).map(|n| format!("{base} {n}"))).find(|n| !is_taken(profiles, n, None)).unwrap_or_default()
}

/// A copy of the buttons for all programs, with a name that is free.
fn add_profile(profiles: &mut Vec<ProfileConfig>, name: &str, apps: Vec<String>) -> usize {
    let name = free_name(profiles, name);
    let binds = profiles.first().map(|p| p.binds.clone()).unwrap_or_default();
    profiles.push(ProfileConfig { name, apps, binds, ..ProfileConfig::default() });
    profiles.len() - 1
}

/// Change the buttons and hotkeys that switch to the profile `old`: to another name, or
/// take them away.
pub fn rebind(cfg: &mut Config, old: &str, new: Option<&str>) {
    let is_old = |a: &str| a.trim().get(..8).is_some_and(|p| p.eq_ignore_ascii_case("profile:")) && a.trim()[8..].trim().eq_ignore_ascii_case(old.trim());
    for binds in cfg.profiles.iter_mut().map(|p| &mut p.binds).chain([&mut cfg.hotkeys]) {
        match new {
            Some(n) => binds.values_mut().filter(|a| is_old(a)).for_each(|a| *a = format!("profile:{n}")),
            None => binds.retain(|_, a| !is_old(a)),
        }
    }
}

fn rename(cfg: &mut Config, i: usize, new: &str) {
    if !new.is_empty() && !is_taken(&cfg.profiles, new, Some(i)) {
        let title = cfg.profile_title(i);
        let old = std::mem::replace(&mut cfg.profiles[i].name, new.into());
        rebind(cfg, &old, Some(new));
        let now = cfg.profile_title(i);
        cfg.widget.profiles.iter_mut().filter(|p| **p == title).for_each(|p| *p = now.clone());
    }
}

pub fn add_program_dialog(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let Some((target, programs)) = app.buttons.adding.take() else { return };
    let mut picked = None;
    let mut cancel = false;
    let modal = theme::dialog(ui, "add-program", |ui| {
        ui.set_width(360.0);
        ui.heading("Choose a program");
        ui.label(RichText::new("These are open right now.").weak());
        egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
            for p in &programs {
                let b = egui::Button::selectable(false, actions::program_name(p))
                    .min_size([ui.available_width(), 32.0].into())
                    .right_text(RichText::new(p).small().weak());
                if ui.add(b).clicked() {
                    picked = Some(p.clone());
                }
            }
        });
        ui.separator();
        ui.horizontal(|ui| {
            if ui.button("Find another one...").clicked() {
                picked = platform::pick_program().and_then(|p| p.rsplit(['\\', '/']).next().map(|f| f.strip_suffix(".app").unwrap_or(f).to_string()));
            }
            cancel = ui.button("Cancel").clicked();
        });
    });
    match picked {
        Some(exe) => {
            let i = add_program(&mut app.cfg.profiles, target, exe);
            app.buttons.select_profile(i);
        }
        None if cancel || modal.should_close() => {}
        None => app.buttons.adding = Some((target, programs)),
    }
}

/// Add `exe` to a profile, or give it a new one that starts as a copy of the
/// buttons for all programs. Returns the profile that has it. A program can
/// be in only one, because the first match wins.
fn add_program(profiles: &mut Vec<ProfileConfig>, target: Option<usize>, exe: String) -> usize {
    if let Some(i) = profiles.iter().position(|p| p.apps.iter().any(|a| a.eq_ignore_ascii_case(&exe))) {
        return i;
    }
    match target {
        Some(i) => {
            profiles[i].apps.push(exe);
            i
        }
        None => {
            add_profile(profiles, &actions::program_name(&exe), vec![exe])
        }
    }
}

fn tiles(app: &mut SettingsApp, ui: &mut egui::Ui, model: &'static ModelInfo) {
    for g in model.groups {
        ui.label(RichText::new(g.name).family(theme::bold()));
        let columns = usize::from(g.columns.max(1));
        let gap = ui.spacing().item_spacing.x;
        let width = (ui.available_width() - gap * (columns - 1) as f32) / columns as f32;
        for row in g.buttons.chunks(columns) {
            ui.horizontal(|ui| {
                for &b in row {
                    let p = &app.cfg.profiles[app.buttons.profile];
                    let action = p.binds.get(&bind_key(p, model, b)).map_or("", String::as_str);
                    let text = match normal_dpi(model, b) {
                        Some(step) if action.is_empty() => format!("{step} DPI step"),
                        _ => describe(action),
                    };
                    let selected = app.buttons.button == Some(b);
                    if tile(ui, model.buttons[usize::from(b)], &text, !action.is_empty(), selected, width).clicked() {
                        app.buttons.select_button(b);
                    }
                }
            });
        }
        ui.add_space(8.0);
    }
}

/// Two lines: the button's name, and what it does.
fn tile(ui: &mut egui::Ui, name: &str, does: &str, custom: bool, selected: bool, width: f32) -> egui::Response {
    let v = ui.visuals();
    let (weak, strong) = if selected { (Color32::from_white_alpha(210), Color32::WHITE) } else { (v.weak_text_color(), v.text_color()) };
    let small = TextStyle::Small.resolve(ui.style());
    let font = if custom { FontId::new(15.0, theme::bold()) } else { TextStyle::Body.resolve(ui.style()) };
    let mut job = LayoutJob::default();
    job.append(&format!("{name}\n"), 0.0, TextFormat::simple(small, weak));
    job.append(does, 0.0, TextFormat::simple(font, if custom { strong } else { weak }));
    job.wrap = TextWrapping { max_width: width - 24.0, max_rows: 2, break_anywhere: true, ..Default::default() };
    // Painted over an empty button: long texts must be cut off, because the
    // tiles stand in the same places as on the mouse.
    let r = ui.add_sized([width, 54.0], egui::Button::new("").selected(selected));
    let full = format!("{name}: {does}");
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, selected, &full));
    let text = ui.fonts_mut(|f| f.layout_job(job));
    let pos = egui::pos2(r.rect.left() + 12.0, r.rect.center().y - text.size().y / 2.0);
    ui.painter().galley(pos, text, strong);
    r.on_hover_text(full)
}

fn editor(app: &mut SettingsApp, ui: &mut egui::Ui, model: &'static ModelInfo) {
    let (to_profiles, to_presets) = app.switches();
    let Some(b) = app.buttons.button else {
        ui.add_space(30.0);
        let (title, help) = match model.keyboard {
            Some(_) => ("No key selected", "Click one of the keys on the left."),
            None => ("No button selected", "Click one of the buttons on the left. Left click isn't listed, because it always has to work."),
        };
        ui.label(RichText::new(title).family(theme::bold()));
        ui.label(RichText::new(help).weak());
        return;
    };
    let p = &mut app.cfg.profiles[app.buttons.profile];
    let key = bind_key(p, model, b);
    let before = p.binds.get(&key).cloned().unwrap_or_default();
    let mut action = before.clone();
    let st = &mut app.buttons;
    let current = st.pending.unwrap_or_else(|| kind(&action));
    let mut edit = false;

    ui.label(RichText::new(model.buttons[usize::from(b)]).size(18.0).family(theme::bold()));
    ui.label(RichText::new("What should it do?").weak());
    let gap = std::mem::replace(&mut ui.spacing_mut().item_spacing.y, 2.0);
    for &(k, text) in KINDS {
        if k == Kind::Dpi && model.keyboard.is_some() {
            continue;
        }
        let text = match normal_dpi(model, b) {
            Some(step) if k == Kind::Normal => format!("{text} ({} DPI step)", step.to_lowercase()),
            _ => text.to_string(),
        };
        let button = crate::row_button(ui, k == current, &text, 32.0);
        if ui.add(button).clicked() && k != current {
            st.recording = k == Kind::Key;
            st.pending = None;
            match k {
                Kind::Normal => action.clear(),
                Kind::Nothing => action = "disabled".into(),
                // Keep the old action until a new one is chosen.
                _ => st.pending = Some(k),
            }
        }
        // The details belong to the choice, so they sit right under it.
        if k == current && !matches!(k, Kind::Normal | Kind::Nothing) {
            egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 0, top: 2, bottom: 6 }).show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = gap;
                if k == Kind::Macro {
                    edit = pick_macro(ui, &app.cfg.macros, &mut action);
                } else if k == Kind::Switch {
                    for (what, list) in [("Profile", &to_profiles), ("Equalizer of the headset", &to_presets)] {
                        if !list.is_empty() {
                            ui.label(RichText::new(what).small().weak());
                            choices(ui, &list.iter().map(|(t, a)| (t.as_str(), a.as_str())).collect::<Vec<_>>(), &mut action);
                        }
                    }
                } else {
                    details(ui, k, &mut action, &mut st.recording);
                }
            });
        }
    }
    if action != before {
        // Someone who empties the text is about to type another one.
        st.pending = (action.is_empty() && current == Kind::Text).then_some(Kind::Text);
        if action.is_empty() {
            p.binds.remove(&key);
        } else {
            p.binds.insert(key, action.clone());
        }
    }
    if edit {
        let name = action.get(6..).filter(|_| kind(&action) == Kind::Macro).map(|n| n.trim().to_string());
        crate::macros::open(app, name.as_deref());
    }
}

/// Choose one of the macros. True when the user wants to go and edit them.
fn pick_macro(ui: &mut egui::Ui, macros: &BTreeMap<String, MacroConfig>, action: &mut String) -> bool {
    if macros.is_empty() {
        ui.label(RichText::new("A macro does several things in a row. You have none yet.").small().weak());
        return ui.button("Make a macro").clicked();
    }
    let names: Vec<_> = macros.keys().map(|n| (n.as_str(), format!("macro:{n}"))).collect();
    let list: Vec<_> = names.iter().map(|(n, a)| (*n, a.as_str())).collect();
    choices(ui, &list, action);
    ui.button("Edit macros").clicked()
}

fn details(ui: &mut egui::Ui, k: Kind, action: &mut String, recording: &mut bool) {
    match k {
        // Those that need to know more are in the editor.
        Kind::Normal | Kind::Nothing | Kind::Macro | Kind::Switch => {}
        Kind::Text => {
            let mut text = action.get(5..).filter(|_| kind(action) == Kind::Text).unwrap_or_default().to_string();
            let edit = egui::TextEdit::multiline(&mut text).desired_rows(2).desired_width(f32::INFINITY).hint_text("The text to type");
            if ui.add(edit).changed() {
                *action = if text.is_empty() { String::new() } else { format!("text:{text}") };
            }
            ui.label(RichText::new("Not for passwords: it is stored as plain text.").small().weak());
        }
        Kind::Media => choices(ui, actions::MEDIA, action),
        Kind::Mouse => choices(ui, actions::MOUSE, action),
        Kind::Dpi => {
            choices(ui, actions::DPI, action);
            ui.label(RichText::new("Set the steps on the DPI page.").small().weak());
        }
        Kind::Key => {
            let text = if *recording {
                "Press the key or shortcut now...".into()
            } else if kind(action) == Kind::Key {
                format!("{}   (click to change)", describe(action))
            } else {
                "Click, then press a key".into()
            };
            let b = egui::Button::new(text).selected(*recording).min_size([ui.available_width(), 40.0].into());
            if ui.add(b).clicked() {
                *recording = !*recording;
            }
            ui.horizontal(|ui| {
                let l = ui.label(RichText::new("Not on your keyboard?").small().weak());
                let combo = egui::ComboBox::from_id_salt("other-keys").selected_text("More keys").width(110.0);
                let shown = combo.show_ui(ui, |ui| {
                    for key in actions::OTHER_KEYS {
                        if ui.selectable_label(action == key, actions::key_label(key)).clicked() {
                            *action = (*key).into();
                            *recording = false;
                        }
                    }
                });
                shown.response.labelled_by(l.id);
            });
        }
        Kind::Program => {
            if let Some(path) = action.get(7..).filter(|_| kind(action) == Kind::Program) {
                ui.add(egui::Label::new(RichText::new(path).small()).truncate());
            }
            if ui.button("Choose a program...").clicked() {
                if let Some(path) = platform::pick_program() {
                    *action = format!("launch:{path}");
                }
            }
        }
    }
}

fn choices(ui: &mut egui::Ui, list: &[(&str, &str)], action: &mut String) {
    ui.with_layout(egui::Layout::left_to_right(Align::Min).with_main_wrap(true), |ui| {
        for (text, value) in list {
            if ui.add(egui::Button::new(*text).selected(action.eq_ignore_ascii_case(value))).clicked() {
                *action = (*value).into();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn programs_get_a_copy_and_only_one_profile() {
        let mut ps = vec![ProfileConfig { name: "Default".into(), apps: vec![], binds: [("Side 1".to_string(), "F1".to_string())].into(), ..Default::default() }];
        assert_eq!(add_program(&mut ps, None, "Game.exe".into()), 1);
        assert_eq!(ps[1].name, "Game");
        assert_eq!(ps[1].binds, ps[0].binds);
        assert_eq!(add_program(&mut ps, Some(1), "Launcher.exe".into()), 1);
        assert_eq!(add_program(&mut ps, None, "launcher.EXE".into()), 1);
        assert_eq!(ps.len(), 2);
        // Another program with the same name.
        assert_eq!(add_program(&mut ps, None, "Game.app".into()), 2);
        assert_eq!(ps[2].name, "Game 2");
        assert_eq!([0; 2].map(|_| add_profile(&mut ps, "Profile 1", vec![])), [3, 4]);
        assert_eq!((ps[3].name.as_str(), ps[4].name.as_str()), ("Profile 1", "Profile 2"));
    }

    #[test]
    fn switches_follow_a_profile() {
        let profile = |name: &str, action: &str| ProfileConfig { name: name.into(), binds: [("A".to_string(), action.to_string())].into(), ..Default::default() };
        let mut c = Config { profiles: vec![profile("Default", "profile:game"), profile("Game", "F1")], hotkeys: [("F9".to_string(), "Profile: Game".to_string())].into(), ..Config::default() };
        rename(&mut c, 1, "default");
        rename(&mut c, 1, "Next");
        assert_eq!(c.profiles[1].name, "Game", "taken");
        rename(&mut c, 1, "Raid");
        assert_eq!((c.profiles[0].binds["A"].as_str(), c.hotkeys["F9"].as_str()), ("profile:Raid", "profile:Raid"));
        rebind(&mut c, "Raid", None);
        assert!(c.profiles[0].binds.is_empty() && c.hotkeys.is_empty() && c.profiles[1].binds.len() == 1);
    }
}
