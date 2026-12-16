//! The settings window. Edits a copy of the config and writes it on Save.

mod record;

use std::path::PathBuf;

use corsair_config::{Config, ProfileConfig};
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
    ("Do nothing", "disabled"),
];

pub struct SettingsApp {
    path: PathBuf,
    cfg: Config,
    /// What is on disk, to know whether there is something to save.
    saved: Config,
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
        egui::Panel::left("profiles").exact_size(190.0).resizable(false).show(ui, |ui| self.profile_list(ui));
        egui::CentralPanel::default().show(ui, |ui| self.profile_editor(ui));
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

    fn profile_editor(&mut self, ui: &mut egui::Ui) {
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
        if MODELS.len() > 1 {
            egui::ComboBox::from_id_salt("model").selected_text(MODELS[self.model].name).show_ui(ui, |ui| {
                for (i, m) in MODELS.iter().enumerate() {
                    ui.selectable_value(&mut self.model, i, m.name);
                }
            });
        }
        let Some(model) = MODELS.get(self.model) else {
            ui.label("No mouse with known buttons.");
            return;
        };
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
                ui.add_enabled_ui(!recording, |ui| {
                    ui.add_sized([190.0, 20.0], egui::TextEdit::singleline(&mut action)).labelled_by(label.id);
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

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }
}
