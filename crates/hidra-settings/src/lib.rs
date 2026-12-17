//! The settings window. It edits a copy of the config and saves it by itself
//! shortly after each change; the tray app applies the file at once.

mod actions;
mod buttons;
mod dpi;
mod general;
mod kept;
mod lighting;
mod macros;
pub mod platform;
mod record;
pub mod theme;
mod welcome;

use std::path::PathBuf;

use hidra_config::{crash, mice};
use hidra_config::status::{self, Status};
use hidra_config::devices::{self, DeviceSettings};
use hidra_config::{Config, ProfileConfig};
use hidra_core::settings::Owner;
use hidra_core::ModelInfo;
use eframe::egui::{self, Color32, RichText};

pub use hidra_config::window::TITLE;
/// Seconds to wait after the last change before saving, so dragging a slider
/// is one save.
const SAVE_DELAY: f64 = 0.3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Page {
    Buttons,
    Macros,
    Lighting,
    Dpi,
    Sensor,
    Headset,
    General,
}

const PAGES: &[(Page, &str)] = &[(Page::Buttons, "Buttons"), (Page::Macros, "Macros"), (Page::Lighting, "Lighting"), (Page::Dpi, "DPI"), (Page::Sensor, "Sensor"), (Page::Headset, "Headset"), (Page::General, "General")];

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
    /// `None` when nobody asked the system (tests).
    tray_running: Option<bool>,
    had_focus: bool,
    update: general::Update,
    /// Settings the devices keep. The connected ones come first.
    devices: Vec<DeviceSettings>,
    status: Status,
    /// Show the welcome page instead of the others.
    welcome: bool,
    /// When we last looked for devices, in egui time.
    looked_at: f64,
    /// The report of a crash the user hasn't seen.
    crash: Option<PathBuf>,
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
            devices: Vec::new(),
            status: Status::default(),
            welcome: false,
            looked_at: 0.0,
            crash: None,
        }
    }

    /// Start with the welcome page if this user hasn't seen it.
    pub fn with_welcome(mut self) -> Self {
        self.welcome = !self.cfg.welcomed && self.load_error.is_none();
        self
    }

    fn finish_welcome(&mut self) {
        self.welcome = false;
        self.cfg.welcomed = true;
        self.opened.welcomed = true; // not something to undo
    }

    /// Also look whether the tray app is running.
    pub fn with_tray_check(mut self) -> Self {
        self.tray_running = Some(platform::tray_running());
        self.look_for_devices();
        self.crash = crash::unseen(&crash::dir());
        self
    }

    /// What the tray app sees.
    pub fn with_status(mut self, status: Status) -> Self {
        self.status = status;
        self
    }

    pub fn with_crash(mut self, report: PathBuf) -> Self {
        self.crash = Some(report);
        self
    }

    fn look_for_devices(&mut self) {
        self.devices = devices::load(&devices::path());
        self.set_mice(mice::load(&mice::path()));
        self.status = status::load(&status::path());
    }

    fn set_mice(&mut self, mice: Vec<&'static ModelInfo>) {
        if mice != self.mice {
            self.mice = mice;
            self.mouse = 0;
            self.buttons = buttons::State::default();
        }
    }

    /// Show the pages for these mice and keyboards.
    pub fn with_mice(mut self, mice: Vec<&'static ModelInfo>) -> Self {
        self.set_mice(mice);
        self
    }

    fn shown(&self, page: Page) -> bool {
        match page {
            Page::Buttons | Page::Macros => self.mice.get(self.mouse).is_some_and(|m| !m.buttons.is_empty()),
            Page::Lighting => self.mice.get(self.mouse).is_some_and(|m| !m.leds.is_empty()),
            Page::Dpi => self.mice.get(self.mouse).is_some_and(|m| m.dpi_range.is_some()),
            Page::Sensor => self.kept_by_mouse().is_some(),
            Page::Headset => self.kept_by_headset().is_some(),
            Page::General => true,
        }
    }

    /// Tell the user about something that went wrong before the window opened.
    pub fn with_error(mut self, error: Option<String>) -> Self {
        self.save_error = error;
        self
    }

    /// Show the pages for what these devices keep.
    pub fn with_devices(mut self, devices: Vec<DeviceSettings>) -> Self {
        self.devices = devices;
        self
    }

    fn kept_by_headset(&self) -> Option<&DeviceSettings> {
        self.devices.iter().find(|d| d.owner == Owner::Headset)
    }

    fn kept_by_mouse(&self) -> Option<&DeviceSettings> {
        let shown = self.mice.get(self.mouse)?;
        self.devices.iter().find(|d| d.owner == Owner::Mouse && d.name == shown.name)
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
        let time = ui.input(|i| i.time);
        let changes = self.welcome || matches!(self.page, Page::Sensor | Page::Headset);
        if changes && self.tray_running.is_some() && time - self.looked_at > 1.0 {
            self.looked_at = time;
            self.tray_running = Some(platform::tray_running());
            self.look_for_devices();
        }

        if !self.shown(self.page) {
            self.page = PAGES.iter().map(|p| p.0).find(|p| self.shown(*p)).unwrap_or(Page::General);
            self.buttons.recording = false;
            self.macros.recording = None;
        }
        let before = self.cfg.clone();
        buttons::record_key(self, ui);
        macros::record_keys(self, ui);
        if !self.welcome {
            egui::Panel::left("nav").exact_size(176.0).resizable(false).show(ui, |ui| self.nav(ui));
        }
        egui::CentralPanel::default().frame(egui::Frame::central_panel(ui.style()).inner_margin(20)).show(ui, |ui| {
            self.banners(ui);
            if self.welcome {
                return welcome::show(self, ui);
            }
            match (self.page, self.mice.get(self.mouse).copied()) {
                (Page::Buttons, Some(model)) => buttons::show(self, ui, model),
                (Page::Macros, Some(_)) => macros::show(self, ui),
                (Page::Lighting, Some(model)) => {
                    let light = self.cfg.lighting_for_mut(model);
                    if model.keyboard.is_some() {
                        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| lighting::show(light, ui, model));
                    } else {
                        lighting::show(light, ui, model);
                    }
                }
                (Page::Dpi, Some(model)) => dpi::show(&mut self.cfg, ui, model),
                (Page::Sensor, _) => {
                    if let Some(d) = self.kept_by_mouse().cloned() {
                        kept::show(&mut self.cfg.mouse, ui, "Sensor", &d);
                    }
                }
                (Page::Headset, _) => {
                    if let Some(d) = self.kept_by_headset().cloned() {
                        kept::show(&mut self.cfg.headset, ui, "Headset", &d);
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
        } else {
            if !self.status.denied.is_empty() {
                banner(ui, |ui| {
                    ui.label(format!("{} doesn't let Hidra use {}.", if cfg!(target_os = "macos") { "macOS" } else { "Linux" }, self.status.denied.join(", ")));
                    if ui.link("How to allow it").clicked() && self.tray_running.is_some() {
                        self.save_error = platform::open(ACCESS).err();
                    }
                });
            }
            for p in &self.status.paused {
                banner(ui, |ui| {
                    ui.label(format!("{} devices are left alone while {} is running. Quit it to use them here.", p.brand, p.program));
                });
            }
        }
        if let Some(report) = self.crash.clone() {
            banner(ui, |ui| self.crash_banner(ui, &report));
        }
    }

    fn crash_banner(&mut self, ui: &mut egui::Ui, report: &std::path::Path) {
        // Tests don't open anything.
        let real = self.tray_running.is_some();
        ui.strong("Hidra crashed.");
        ui.label("What happened is in a report on this computer. It is not sent anywhere. To get it fixed, open an issue on GitHub and add the report.");
        ui.horizontal(|ui| {
            let mut open = |what: &str| {
                if real {
                    self.save_error = platform::open(what).err();
                }
            };
            if ui.button("Show the report").clicked() {
                open(&report.to_string_lossy());
            }
            if ui.button("Report it on GitHub").clicked() {
                open("https://github.com/exori90/hidra/issues/new");
            }
            if ui.button("Close").clicked() {
                if let Some(dir) = report.parent() {
                    crash::mark_seen(dir);
                }
                self.crash = None;
            }
        });
    }
}

const ACCESS: &str = if cfg!(target_os = "macos") {
    "https://github.com/exori90/hidra/blob/main/docs/macos.md#permissions"
} else {
    "https://github.com/exori90/hidra/blob/main/docs/linux.md#access-to-devices"
};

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
        if self.welcome {
            self.finish_welcome();
        }
        self.save();
    }
}
