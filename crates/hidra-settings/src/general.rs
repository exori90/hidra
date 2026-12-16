//! The General page: start with Windows, updates and the battery warning.

use std::sync::mpsc::{channel, Receiver, TryRecvError};

use eframe::egui::{self, RichText};
use hidra_config::updates::{self, version_text, Version};

use crate::{platform, theme, SettingsApp};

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
    let mut on = real && platform::autostart();
    if ui.checkbox(&mut on, "Start with Windows").changed() {
        app.save_error = platform::set_autostart(on).err();
    }
    ui.label(RichText::new("Your buttons, lights and DPI steps work while the app is running.").small().weak());
    ui.add_space(14.0);

    ui.label(RichText::new("Updates").family(theme::bold()));
    ui.label(RichText::new(format!("This is version {}.", env!("CARGO_PKG_VERSION"))).small().weak());
    look_for_updates(app, ui);
    update(app, ui, real);
    ui.add_space(14.0);

    ui.label(RichText::new("Battery").family(theme::bold()));
    ui.label(RichText::new("Only for wireless devices.").small().weak());
    ui.horizontal(|ui| {
        let l = ui.label("Warn me at");
        ui.add(egui::Slider::new(&mut app.cfg.low_battery_percent, 0..=50).suffix(" %")).labelled_by(l.id);
    });
    ui.add_space(14.0);

    ui.label(RichText::new("Licences").family(theme::bold()));
    ui.label(RichText::new("Hidra is free software, under the MIT or Apache 2.0 licence as you like.").small().weak());
    if ui.link("Licences of the libraries in it").clicked() && real {
        app.save_error = platform::open_next_to_us("LICENSES-THIRD-PARTY.txt").err();
    }
}

pub fn look_for_updates(app: &mut SettingsApp, ui: &mut egui::Ui) {
    ui.checkbox(&mut app.cfg.check_updates, "Look for new versions by itself").on_hover_text("Asks GitHub a few times a day. Nothing is installed until you say so.");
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
            if ui.button(format!("Install version {}", version_text(v))).clicked() {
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
