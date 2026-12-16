//! The settings window. It edits a copy of the config and saves it by itself
//! shortly after each change; the tray app applies the file at once.

mod actions;
mod buttons;
mod dpi;
mod general;
mod headset;
mod lighting;
mod macros;
pub mod platform;
mod record;
pub mod theme;

use std::path::PathBuf;

use hidra_config::mice;
use hidra_config::headset::{self as headset_state, HeadsetState};
use hidra_config::{Config, ProfileConfig};
use corsair_devices::MODELS;
use hidra_core::ModelInfo;
use eframe::egui::{self, Color32, RichText};

#[cfg(windows)]
pub use hidra_config::window::TITLE;
#[cfg(not(windows))]
pub const TITLE: &str = "Hidra settings";
/// Seconds to wait after the last change before saving, so dragging a slider
/// is one save.
const SAVE_DELAY: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Buttons,
    Macros,
    Lighting,
    Dpi,
    Headset,
    General,
}

const PAGES: &[(Page, &str)] = &[(Page::Buttons, "Buttons"), (Page::Macros, "Macros"), (Page::Lighting, "Lighting"), (Page::Dpi, "DPI"), (Page::Headset, "Headset"), (Page::General, "General")];

pub struct SettingsApp {
    path: PathBuf,
    cfg: Config,
    /// What is on disk.
    saved: Config,
    /// The config when the window opened, for "Undo changes".
    opened: Config,
    backed_up: bool,
    /// When the last unsaved change was made, in egui time.
    changed_at: Option<f64>,
    /// The file couldn't be read. Nothing is saved until the user agrees to
    /// replace it.
    load_error: Option<String>,
    save_error: Option<String>,
    page: Page,
    /// The mice and keyboards the tray app has seen, and the one shown.
    mice: Vec<&'static ModelInfo>,
    mouse: usize,
    buttons: buttons::State,
    macros: macros::State,
    /// `None` when nobody asked Windows (tests).
    tray_running: Option<bool>,
    had_focus: bool,
    update: general::Update,
    /// The headset the tray app has seen, if any.
    headset: Option<HeadsetState>,
}

impl SettingsApp {
    pub fn open(path: PathBuf) -> Self {
        let (cfg, load_error) = match hidra_config::load_from(&path) {
            Ok(c) => (with_default_profile(c), None),
            Err(e) => (with_default_profile(Config::default()), Some(e)),
        };
        Self {
            path,
            saved: cfg.clone(),
            opened: cfg.clone(),
            cfg,
            backed_up: false,
            changed_at: None,
            load_error,
            save_error: None,
            page: Page::Buttons,
            mice: Vec::new(),
            mouse: 0,
            buttons: buttons::State::default(),
            macros: macros::State::default(),
            tray_running: None,
            had_focus: false,
            update: general::Update::default(),
            headset: None,
        }
    }

    /// Also look whether the tray app is running.
    pub fn with_tray_check(mut self) -> Self {
        self.tray_running = Some(platform::tray_running());
        self.look_for_devices();
        self
    }

    fn look_for_devices(&mut self) {
        self.headset = headset_state::load(&headset_state::path());
        self.set_mice(&mice::load(&mice::path()));
    }

    fn set_mice<S: AsRef<str>>(&mut self, names: &[S]) {
        let mice: Vec<_> = names.iter().filter_map(|n| MODELS.iter().find(|m| m.name == n.as_ref())).collect();
        if mice != self.mice {
            self.mice = mice;
            self.mouse = 0;
            self.buttons = buttons::State::default();
        }
    }

    /// Show the pages for these mice and keyboards.
    pub fn with_mice(mut self, names: &[&str]) -> Self {
        self.set_mice(names);
        self
    }

    fn shown(&self, page: Page) -> bool {
        match page {
            Page::Buttons | Page::Macros => self.mice.get(self.mouse).is_some_and(|m| !m.buttons.is_empty()),
            Page::Lighting => self.mice.get(self.mouse).is_some_and(|m| !m.leds.is_empty()),
            Page::Dpi => self.mice.get(self.mouse).is_some_and(|m| m.dpi_range.is_some()),
            Page::Headset => self.headset.is_some(),
            Page::General => true,
        }
    }

    /// Tell the user about something that went wrong before the window opened.
    pub fn with_error(mut self, error: Option<String>) -> Self {
        self.save_error = error;
        self
    }

    /// Show the page for this headset.
    pub fn with_headset(mut self, headset: HeadsetState) -> Self {
        self.headset = Some(headset);
        self
    }

    pub fn config(&self) -> &Config {
        &self.cfg
    }

    /// Save now if there is something to save.
    pub fn save(&mut self) {
        self.changed_at = None;
        if self.cfg != self.saved && self.load_error.is_none() {
            self.write();
        }
    }

    fn write(&mut self) {
        let backup = if self.backed_up { Ok(()) } else { hidra_config::backup(&self.path) };
        match backup.and_then(|()| hidra_config::save_to(&self.path, &self.cfg)) {
            Ok(()) => {
                self.backed_up = true;
                self.saved = self.cfg.clone();
                self.save_error = None;
            }
            Err(e) => self.save_error = Some(e),
        }
    }

    /// Back in this window: the file may have been edited elsewhere, and the
    /// tray app may have been started or stopped.
    fn on_focus(&mut self) {
        if self.tray_running.is_some() {
            self.tray_running = Some(platform::tray_running());
            self.look_for_devices();
        }
        if self.cfg != self.saved || self.load_error.is_some() {
            return;
        }
        if let Ok(c) = hidra_config::load_from(&self.path).map(with_default_profile) {
            if c != self.saved {
                self.buttons = buttons::State::default();
                self.macros = macros::State::default();
                self.cfg = c.clone();
                self.saved = c;
            }
        }
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let focused = ui.input(|i| i.focused);
        if focused && !self.had_focus {
            self.on_focus();
        }
        self.had_focus = focused;

        if !self.shown(self.page) {
            self.page = PAGES.iter().map(|p| p.0).find(|p| self.shown(*p)).unwrap_or(Page::General);
            self.buttons.recording = false;
            self.macros.recording = None;
        }
        let before = self.cfg.clone();
        buttons::record_key(self, ui);
        macros::record_keys(self, ui);
        egui::Panel::left("nav").exact_size(176.0).resizable(false).show(ui, |ui| self.nav(ui));
        egui::CentralPanel::default().frame(egui::Frame::central_panel(ui.style()).inner_margin(20)).show(ui, |ui| {
            self.banners(ui);
            match (self.page, self.mice.get(self.mouse).copied()) {
                (Page::Buttons, Some(model)) => buttons::show(self, ui, model),
                (Page::Macros, Some(_)) => macros::show(self, ui),
                (Page::Lighting, Some(model)) => {
                    let light = if model.keyboard.is_some() { &mut self.cfg.keyboard_lighting } else { &mut self.cfg.lighting };
                    if model.keyboard.is_some() {
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| lighting::show(light, ui, model));
                    } else {
                        lighting::show(light, ui, model);
                    }
                }
                (Page::Dpi, Some(model)) => dpi::show(&mut self.cfg, ui, model),
                (Page::Headset, _) => {
                    if let Some(h) = &self.headset {
                        headset::show(&mut self.cfg.headset, ui, h);
                    }
                }
                _ => general::show(self, ui),
            }
        });

        let now = ui.input(|i| i.time);
        if self.cfg != before {
            self.changed_at = Some(now);
        }
        if let Some(t) = self.changed_at {
            let left = t + SAVE_DELAY - now;
            if left <= 0.0 {
                self.save();
                ui.request_repaint(); // the status line has changed
            } else {
                ui.request_repaint_after(std::time::Duration::from_secs_f64(left));
            }
        }
    }

    fn nav(&mut self, ui: &mut egui::Ui) {
        ui.add_space(14.0);
        if self.mice.len() > 1 {
            let before = self.mouse;
            let l = ui.label(RichText::new("Device").small().weak());
            let combo = egui::ComboBox::from_id_salt("mouse").width(ui.available_width()).selected_text(self.mice[self.mouse].name).show_ui(ui, |ui| {
                for (i, m) in self.mice.iter().enumerate() {
                    ui.selectable_value(&mut self.mouse, i, m.name);
                }
            });
            combo.response.labelled_by(l.id);
            if self.mouse != before {
                self.buttons = buttons::State::default();
            }
        } else if let Some(m) = self.mice.first() {
            // The protocol in brackets only matters to developers.
            ui.label(RichText::new(m.name.split(" (").next().unwrap_or(m.name)).family(theme::bold()));
        }
        ui.add_space(8.0);
        for (page, text) in PAGES {
            if !self.shown(*page) {
                continue;
            }
            let keys = *page == Page::Buttons && self.mice.get(self.mouse).is_some_and(|m| m.keyboard.is_some());
            let text = if keys { "Keys" } else { *text };
            let b = row_button(ui, self.page == *page, text, 38.0);
            if ui.add(b).clicked() {
                self.page = *page;
                self.buttons.recording = false;
                self.macros.recording = None;
            }
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(12.0);
            if let Some(e) = &self.save_error {
                ui.colored_label(ui.visuals().error_fg_color, format!("Something went wrong: {e}"));
            } else if self.load_error.is_none() {
                let text = if self.cfg == self.saved { "Changes save by themselves" } else { "Saving..." };
                ui.label(RichText::new(text).small().weak());
            }
            let undo = ui.add_enabled(self.cfg != self.opened, egui::Button::new("Undo changes"));
            if undo.on_hover_text("Go back to how it was when you opened this window").clicked() {
                self.cfg = self.opened.clone();
                self.buttons = buttons::State::default();
                self.macros = macros::State::default();
            }
        });
    }

    fn banners(&mut self, ui: &mut egui::Ui) {
        if let Some(e) = self.load_error.clone() {
            banner(ui, |ui| {
                ui.strong("Your settings file can't be read, so changes are not saved.");
                ui.label(RichText::new(e).small());
                if ui.button("Start over with new settings").on_hover_text("The old file is kept as config.toml.bak").clicked() {
                    self.load_error = None;
                    self.write();
                }
            });
        }
        if self.tray_running == Some(false) {
            banner(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label("Hidra isn't running, so changes don't reach your devices yet.");
                    if ui.button("Start it").clicked() {
                        match platform::start_tray() {
                            Ok(()) => self.tray_running = Some(true),
                            Err(e) => self.save_error = Some(e),
                        }
                    }
                });
            });
        }
    }
}

fn banner(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let fill = if ui.visuals().dark_mode { Color32::from_rgb(72, 54, 18) } else { Color32::from_rgb(255, 240, 205) };
    egui::Frame::new().fill(fill).corner_radius(6).inner_margin(12).show(ui, |ui| {
        ui.set_width(ui.available_width());
        content(ui);
    });
    ui.add_space(8.0);
}

/// A full-width button with its text on the left.
fn row_button<'a>(ui: &egui::Ui, selected: bool, text: &'a str, height: f32) -> egui::Button<'a> {
    egui::Button::selectable(selected, (text, egui::Atom::grow())).min_size([ui.available_width(), height].into())
}

/// Page title with one line of help.
fn heading(ui: &mut egui::Ui, title: &str, help: &str) {
    ui.heading(title);
    ui.label(RichText::new(help).weak());
    ui.add_space(10.0);
}

/// The window always shows a profile for all programs, and shows it first.
fn with_default_profile(mut c: Config) -> Config {
    match c.profiles.iter().position(|p| p.apps.is_empty()) {
        Some(0) => {}
        Some(i) => {
            let p = c.profiles.remove(i);
            c.profiles.insert(0, p);
        }
        None => c.profiles.insert(0, ProfileConfig { name: "Default".into(), ..Default::default() }),
    }
    c
}

/// The button's entry in a profile; the file may spell the name in another
/// case.
fn bind_key(p: &ProfileConfig, model: &ModelInfo, button: u8) -> String {
    let name = model.buttons[usize::from(button)];
    p.binds.keys().find(|k| k.trim().eq_ignore_ascii_case(name)).cloned().unwrap_or_else(|| name.into())
}

impl eframe::App for SettingsApp {
    fn ui(&mut self, ui: &mut egui::Ui, _: &mut eframe::Frame) {
        self.show(ui);
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.save();
    }
}
