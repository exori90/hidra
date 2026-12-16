//! The first thing a new user sees: what was found, and the choices to make
//! once.

use eframe::egui::{self, RichText};

use crate::{platform, theme, SettingsApp};

const SUPPORTED: &str = "https://github.com/exori90/hidra/blob/main/docs/supported-devices.md";

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "Welcome to Hidra", "One small app for the mice, keyboards and headsets of several brands.");

    ui.label(RichText::new("Found on this computer").family(theme::bold()));
    if app.status.devices.is_empty() {
        ui.label("Nothing yet. Plug a device in or switch it on, and it shows up here.");
    }
    for d in &app.status.devices {
        ui.label(format!("•  {d}"));
    }
    if ui.link("Which devices work?").on_hover_text("Opens the list on GitHub").clicked() {
        app.save_error = platform::open(SUPPORTED).err();
    }
    ui.add_space(14.0);

    ui.label(RichText::new("Good to know").family(theme::bold()));
    for line in [
        "Nothing on your devices changes until you change it here.",
        "Most devices go back to how they were when you quit Hidra. Unplug the others to undo what you set.",
        if cfg!(windows) {
            "Hidra stays next to the clock. Click the blue mouse there to open this window."
        } else {
            "Hidra stays in the panel or menu bar. Click the blue mouse there to open this window, or start Hidra again."
        },
    ] {
        ui.label(format!("•  {line}"));
    }
    ui.add_space(14.0);

    let real = app.tray_running.is_some();
    let mut on = real && platform::autostart();
    if ui.checkbox(&mut on, platform::AUTOSTART).changed() && real {
        app.save_error = platform::set_autostart(on).err();
    }
    crate::general::look_for_updates(app, ui);
    ui.add_space(18.0);

    let start = egui::Button::new(RichText::new("Get started").color(egui::Color32::WHITE)).fill(theme::ACCENT).min_size([0.0, 38.0].into());
    if ui.add(start).clicked() {
        app.finish_welcome();
    }
    if real {
        // The tray app may still be looking.
        ui.request_repaint_after(std::time::Duration::from_secs(1));
    }
}
