//! The settings window. Edits a copy of the config and writes it on Save.

mod record;

use std::path::PathBuf;

use corsair_config::{color_text, parse_color, Config, DpiConfig, Effect, ProfileConfig};
use corsair_core::binds::{button_index, parse_action};
use corsair_devices::{ModelInfo, MODELS};
use eframe::egui::{self, Align, Layout, RichText};

/// Ready-made actions offered next to every button.
const PRESETS: &[(&str, &str)] = &[
    ("Play / pause", "media:play_pause"),
    ("Next track", "media:next"),
    ("Previous track", "media:prev"),
    ("Volume up", "media:volume_up"),
    ("Volume down", "media:volume_down"),
    ("Mute", "media:mute"),
    ("Mouse back", "mouse:back"),
    ("Mouse forward", "mouse:forward"),
    ("Middle click", "mouse:middle"),
    ("Next DPI step", "dpi:next"),
    ("Previous DPI step", "dpi:prev"),
    ("Sniper DPI (hold)", "dpi:sniper"),
    ("Do nothing", "disabled"),
];

const EFFECTS: &[(&str, Effect)] = &[
    ("Leave as they are", Effect::Mouse),
    ("Off", Effect::Off),
    ("One steady colour", Effect::Static),
    ("Breathing", Effect::Breathing),
    ("Colour cycle", Effect::Cycle),
    ("Rainbow", Effect::Rainbow),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Tab {
    Buttons,
    Dpi,
    Lighting,
}

pub struct SettingsApp {
    path: PathBuf,
    cfg: Config,
    /// What is on disk, to know whether there is something to save.
    saved: Config,
    tab: Tab,
    model: usize,
    profile: usize,
    /// The apps field as typed; split into the profile when it changes.
    apps_text: String,
    /// Button waiting for a key press.
    recording: Option<&'static str>,
    /// The file on disk couldn't be read; saving would replace it.
    load_error: Option<String>,
    message: Option<(bool, String)>,
}

impl SettingsApp {
    pub fn open(path: PathBuf) -> Self {
        let (cfg, load_error) = match corsair_config::load_from(&path) {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(e)),
        };
        let mut app = Self {
            path,
            saved: cfg.clone(),
            cfg,
            tab: Tab::Buttons,
            model: 0,
            profile: 0,
            apps_text: String::new(),
            recording: None,
            load_error,
            message: None,
        };
        if app.cfg.profiles.is_empty() {
            app.cfg.profiles.push(ProfileConfig { name: "Default".into(), ..Default::default() });
            app.saved = app.cfg.clone();
        }
        app.select(0);
        app
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    fn select(&mut self, i: usize) {
        self.profile = i.min(self.cfg.profiles.len() - 1);
        self.apps_text = self.cfg.profiles[self.profile].apps.join(", ");
        self.recording = None;
    }

    /// Text for the first action that can't be understood, if any.
    fn first_error(&self) -> Option<String> {
        self.cfg.profiles.iter().find_map(|p| {
            p.binds.iter().find_map(|(b, a)| parse_action(a).err().map(|e| format!("{}, {b}: {e}", p.name)))
        })
    }

    fn save(&mut self) {
        match corsair_config::save_to(&self.path, &self.cfg) {
            Ok(()) => {
                self.saved = self.cfg.clone();
                self.load_error = None;
                self.message = Some((true, "Saved".into()));
            }
            Err(e) => self.message = Some((false, e)),
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        self.record_key(ui);
        egui::Panel::bottom("bottom").show(ui, |ui| self.footer(ui));
        egui::Panel::top("tabs").show(ui, |ui| self.tabs(ui));
        if self.tab == Tab::Buttons {
            egui::Panel::left("profiles").exact_size(190.0).resizable(false).show(ui, |ui| self.profile_list(ui));
        }
        egui::CentralPanel::default().show(ui, |ui| {
            let Some(model) = MODELS.get(self.model) else {
                ui.label("No supported mouse.");
                return;
            };
            match self.tab {
                Tab::Buttons => self.profile_editor(ui, model),
                Tab::Dpi => self.dpi(ui, model),
                Tab::Lighting => self.lighting(ui, model),
            }
        });
    }

    fn tabs(&mut self, ui: &mut egui::Ui) {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            for (tab, text) in [(Tab::Buttons, "Buttons"), (Tab::Dpi, "DPI"), (Tab::Lighting, "Lighting")] {
                if ui.selectable_label(self.tab == tab, text).clicked() {
                    self.tab = tab;
                    self.recording = None;
                }
            }
            if MODELS.len() > 1 {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    egui::ComboBox::from_id_salt("model").selected_text(MODELS[self.model].name).show_ui(ui, |ui| {
                        for (i, m) in MODELS.iter().enumerate() {
                            ui.selectable_value(&mut self.model, i, m.name);
                        }
                    });
                });
            }
        });
        ui.add_space(4.0);
    }

    fn dpi(&mut self, ui: &mut egui::Ui, model: &ModelInfo) {
        let Some((min, max)) = model.dpi_range else {
            ui.label("This mouse's DPI can't be changed here.");
            return;
        };
        let dpi = &mut self.cfg.dpi;
        ui.weak("The DPI button goes through these steps from top to bottom.");
        ui.add_space(6.0);
        let mut remove = None;
        let only = dpi.stages.len() == 1;
        egui::Grid::new("dpi").num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
            for (i, v) in dpi.stages.iter_mut().enumerate() {
                let l = ui.label(format!("Step {}", i + 1));
                ui.add(egui::Slider::new(v, min..=max).logarithmic(true).step_by(50.0)).labelled_by(l.id);
                if ui.add_enabled(!only, egui::Button::new("Remove")).clicked() {
                    remove = Some(i);
                }
                ui.end_row();
            }
            let l = ui.label("Sniper");
            ui.add(egui::Slider::new(&mut dpi.sniper, min..=max).logarithmic(true).step_by(50.0)).labelled_by(l.id);
            ui.end_row();
        });
        if let Some(i) = remove {
            dpi.stages.remove(i);
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.add_enabled(dpi.stages.len() < 8, egui::Button::new("Add step")).clicked() {
                let last = dpi.stages.last().copied().unwrap_or(800);
                dpi.stages.push(last.saturating_mul(2).clamp(min, max));
            }
            if ui.button("Standard steps").clicked() {
                *dpi = DpiConfig::default();
            }
        });
        ui.add_space(6.0);
        ui.weak("Sniper is used while you hold a button set to \"Sniper DPI (hold)\".");
    }

    fn lighting(&mut self, ui: &mut egui::Ui, model: &ModelInfo) {
        if model.leds.is_empty() {
            ui.label("This mouse's lights can't be changed here.");
            return;
        }
        let light = &mut self.cfg.lighting;
        ui.horizontal_wrapped(|ui| {
            for (text, effect) in EFFECTS {
                ui.radio_value(&mut light.effect, *effect, *text);
            }
        });
        if matches!(light.effect, Effect::Mouse | Effect::Off) {
            return;
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            let l = ui.label("Brightness");
            ui.add(egui::Slider::new(&mut light.brightness, 0..=100).suffix(" %")).labelled_by(l.id);
        });
        if !light.effect.uses_colors() {
            return;
        }
        ui.separator();
        egui::Grid::new("colors").num_columns(3).spacing([10.0, 8.0]).show(ui, |ui| {
            let mut main = parse_color(&light.color).unwrap_or([255; 3]);
            let l = ui.label("All lights");
            if color_button(ui, &mut main, l.id) {
                light.color = color_text(main);
            }
            ui.end_row();
            for &led in model.leds {
                let key = light.zones.keys().find(|k| k.trim().eq_ignore_ascii_case(led)).cloned().unwrap_or_else(|| led.into());
                let own = light.zones.get(&key).and_then(|c| parse_color(c));
                let mut c = own.unwrap_or(main);
                let l = ui.label(led);
                if color_button(ui, &mut c, l.id) {
                    light.zones.insert(key.clone(), color_text(c));
                }
                if ui.add_enabled(light.zones.contains_key(&key), egui::Button::new("Same as all")).clicked() {
                    light.zones.remove(&key);
                }
                ui.end_row();
            }
        });
    }

    /// Take the next key press for the button being recorded, before any
    /// widget sees it.
    fn record_key(&mut self, ui: &egui::Ui) {
        let Some(button) = self.recording else { return };
        let action = ui.input_mut(|i| {
            let a = record::recorded(&i.events);
            i.events.retain(|e| !matches!(e, egui::Event::Key { .. } | egui::Event::Text(_) | egui::Event::Copy | egui::Event::Cut | egui::Event::Paste(_)));
            a
        });
        if let Some(a) = action {
            self.cfg.profiles[self.profile].binds.insert(button.into(), a);
            self.recording = None;
        }
    }

    fn footer(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        if let Some(e) = &self.load_error {
            ui.colored_label(ui.visuals().error_fg_color, format!("The settings file can't be read: {e}"));
            ui.label("Saving replaces it. The old file is kept as config.toml.bak.");
        }
        ui.horizontal(|ui| {
            ui.label("Warn when the battery is at or below");
            ui.add(egui::DragValue::new(&mut self.cfg.low_battery_percent).range(0..=100).suffix(" %"));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let error = self.first_error();
                let changed = self.cfg != self.saved || self.load_error.is_some();
                if ui.add_enabled(changed && error.is_none(), egui::Button::new("Save")).clicked() {
                    self.save();
                }
                if let Some(e) = error {
                    ui.colored_label(ui.visuals().error_fg_color, e);
                } else if let Some((ok, text)) = self.message.as_ref().filter(|(ok, _)| !ok || !changed) {
                    let color = if *ok { ui.visuals().text_color() } else { ui.visuals().error_fg_color };
                    ui.colored_label(color, text);
                } else if changed {
                    ui.weak("Not saved yet");
                }
            });
        });
        ui.add_space(6.0);
    }

    fn profile_list(&mut self, ui: &mut egui::Ui) {
        ui.add_space(6.0);
        ui.strong("Profiles");
        let mut pick = None;
        for (i, p) in self.cfg.profiles.iter().enumerate() {
            let name = if p.name.is_empty() { "(no name)" } else { &p.name };
            let when = if p.apps.is_empty() { "all programs".to_string() } else { p.apps.join(", ") };
            if ui.add_sized([ui.available_width(), 24.0], egui::Button::selectable(i == self.profile, name).truncate()).clicked() {
                pick = Some(i);
            }
            ui.add(egui::Label::new(RichText::new(when).small().weak()).truncate());
        }
        if let Some(i) = pick {
            self.select(i);
        }
        ui.add_space(6.0);
        if ui.button("Add profile").clicked() {
            self.cfg.profiles.push(ProfileConfig { name: format!("Profile {}", self.cfg.profiles.len() + 1), ..Default::default() });
            self.select(self.cfg.profiles.len() - 1);
        }
        if ui.add_enabled(self.cfg.profiles.len() > 1, egui::Button::new("Delete this profile")).clicked() {
            self.cfg.profiles.remove(self.profile);
            self.select(self.profile);
        }
    }

    fn profile_editor(&mut self, ui: &mut egui::Ui, model: &'static ModelInfo) {
        let first_default = self.cfg.profiles.iter().position(|p| p.apps.is_empty());
        let shadowed = self.cfg.profiles[self.profile].apps.is_empty() && first_default != Some(self.profile);
        let p = &mut self.cfg.profiles[self.profile];
        egui::Grid::new("profile").num_columns(2).spacing([10.0, 6.0]).show(ui, |ui| {
            let l = ui.label("Name");
            ui.add(egui::TextEdit::singleline(&mut p.name).desired_width(260.0)).labelled_by(l.id);
            ui.end_row();
            let l = ui.label("Programs");
            let hint = "game.exe, other.exe (empty = all programs)";
            if ui.add(egui::TextEdit::singleline(&mut self.apps_text).hint_text(hint).desired_width(360.0)).labelled_by(l.id).changed() {
                p.apps = self.apps_text.split(',').map(str::trim).filter(|s| !s.is_empty()).map(String::from).collect();
            }
            ui.end_row();
        });
        if shadowed {
            ui.colored_label(ui.visuals().warn_fg_color, "Another profile for all programs comes first, so this one is never used. Add a program name.");
        }
        ui.separator();
        ui.weak("Leave a button empty to keep its normal function. Left click can't be changed.");
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| self.buttons(ui, model));
    }

    fn buttons(&mut self, ui: &mut egui::Ui, model: &'static ModelInfo) {
        let p = &mut self.cfg.profiles[self.profile];
        egui::Grid::new("buttons").num_columns(5).striped(true).spacing([8.0, 6.0]).show(ui, |ui| {
            for (i, &button) in model.buttons.iter().enumerate() {
                if model.protected.contains(&(i as u8)) {
                    continue;
                }
                let label = ui.label(button);
                // The file may spell the name in another case.
                let key = p.binds.keys().find(|k| button_index(&[button], k).is_some()).cloned().unwrap_or_else(|| button.into());
                let mut action = p.binds.get(&key).cloned().unwrap_or_default();
                let before = action.clone();
                let recording = self.recording == Some(button);
                let hint = if model.dpi_button == Some(i as u8) { "next DPI step" } else { "" };
                ui.add_enabled_ui(!recording, |ui| {
                    ui.add_sized([190.0, 20.0], egui::TextEdit::singleline(&mut action).hint_text(hint)).labelled_by(label.id);
                });
                if ui.add_sized([100.0, 20.0], egui::Button::new(if recording { "Press a key..." } else { "Record key" }).selected(recording)).clicked() {
                    self.recording = if recording { None } else { Some(button) };
                }
                egui::ComboBox::from_id_salt(("preset", i)).selected_text("Choose").width(90.0).show_ui(ui, |ui| {
                    for (text, value) in PRESETS {
                        if ui.selectable_label(action == *value, *text).clicked() {
                            action = (*value).into();
                        }
                    }
                }).response.labelled_by(label.id);
                if ui.add_enabled(!action.is_empty(), egui::Button::new("Clear")).clicked() {
                    action.clear();
                }
                if action != before {
                    if action.trim().is_empty() {
                        p.binds.remove(&key);
                    } else {
                        p.binds.insert(key, action);
                    }
                }
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        ui.label(RichText::new("You can also type an action: F13, ctrl+shift+s, or launch:C:\\path\\program.exe").weak());
    }
}

fn color_button(ui: &mut egui::Ui, c: &mut [u8; 3], label: egui::Id) -> bool {
    ui.color_edit_button_srgb(c).labelled_by(label).changed()
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}
