//! The General page: start at login, updates and the battery warning.

use std::sync::mpsc::{channel, Receiver, TryRecvError};

use eframe::egui;
use hidra_config::updates::{self, version_text, Version};

use egui_phosphor::regular as icon;

use crate::{platform, theme, SettingsApp};

/// The form for "my device works, or doesn't", with our version filled in.
const REPORT: &str = concat!("https://github.com/exori90/hidra/issues/new?template=device.yml&version=", env!("CARGO_PKG_VERSION"));

type Checked = Result<Option<Version>, String>;

/// "Check now" and what came of it.
#[derive(Default)]
pub struct Update {
    running: Option<Receiver<Checked>>,
    checked: Option<Checked>,
}

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "General", "The app itself.");
    // Tests don't look at the real machine.
    let real = app.tray_running.is_some();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        theme::section(ui, icon::POWER, "Start", "Your buttons, lights and DPI steps work while the app is running.", |ui| {
            let mut on = real && platform::autostart();
            if theme::check(ui, &mut on, platform::AUTOSTART).changed() {
                app.save_error = platform::set_autostart(on).err();
            }
        });
        theme::section(ui, icon::ARROW_CIRCLE_UP, "Updates", &format!("This is version {}.", env!("CARGO_PKG_VERSION")), |ui| {
            look_for_updates(app, ui);
            update(app, ui, real);
        });
        theme::section(ui, icon::BATTERY_WARNING, "Battery", "Only for wireless devices. 0% is never. One that only knows big steps, such as 25%, also warns at its last step.", |ui| {
            let cfg = &mut app.cfg;
            egui::Grid::new("alerts").num_columns(2).spacing([14.0, 10.0]).show(ui, |ui| {
                let l = ui.label("Warn me at");
                ui.add(egui::Slider::new(&mut cfg.low_battery_percent, 0..=50).suffix("%")).labelled_by(l.id);
                ui.end_row();
                let l = ui.label("And again at");
                ui.add(egui::Slider::new(&mut cfg.very_low_battery_percent, 0..=50).suffix("%")).labelled_by(l.id);
                ui.end_row();
                cfg.very_low_battery_percent = cfg.very_low_battery_percent.min(cfg.low_battery_percent);
            });
            theme::check(ui, &mut cfg.full_battery_notice, "Tell me when a device is fully charged");
        });
        theme::section(ui, icon::CHAT_CIRCLE_TEXT, "Your devices", "Most devices have never been tried with Hidra. It helps to know that yours works, too.", |ui| {
            if ui.link("Tell us how Hidra does with your device").on_hover_text("Opens a form on GitHub").clicked() && real {
                app.save_error = platform::open(REPORT).err();
            }
        });
        theme::section(ui, icon::SCALES, "Licences", "Hidra is free software, under the MIT or Apache 2.0 licence as you like.", |ui| {
            if ui.link("Licences of the libraries in it").clicked() && real {
                app.save_error = platform::open_next_to_us("LICENSES-THIRD-PARTY.txt").err();
            }
        });
    });
}

pub fn look_for_updates(app: &mut SettingsApp, ui: &mut egui::Ui) {
    theme::check(ui, &mut app.cfg.check_updates, "Look for new versions by itself").on_hover_text("Asks GitHub a few times a day. Nothing is installed until you say so.");
}

fn update(app: &mut SettingsApp, ui: &mut egui::Ui, real: bool) {
    if let Some(rx) = &app.update.running {
        match rx.try_recv() {
            Err(TryRecvError::Empty) => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label("Looking for a new version...");
                });
                return;
            }
            r => {
                app.update.checked = Some(r.unwrap_or_else(|e| Err(e.to_string())));
                app.update.running = None;
            }
        }
    }
    let ready = real.then(|| updates::pending(&updates::dir())).flatten();
    ui.horizontal(|ui| {
        if let Some((v, _)) = ready {
            if ui.button(format!("{} version {}", if cfg!(windows) { "Install" } else { "Get" }, version_text(v))).clicked() {
                app.save();
                app.save_error = hidra_update::install().err();
            }
            return;
        }
        if ui.button("Check now").clicked() && real {
            let (tx, rx) = channel();
            let ctx = ui.ctx().clone();
            std::thread::spawn(move || {
                let _ = tx.send(hidra_update::check());
                ctx.request_repaint();
            });
            app.update.running = Some(rx);
        }
        match &app.update.checked {
            Some(Ok(_)) => drop(ui.label("You have the newest version.")),
            Some(Err(e)) => drop(ui.colored_label(ui.visuals().error_fg_color, e)),
            None => {}
        }
    });
}
