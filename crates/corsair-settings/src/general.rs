//! The General page: start with Windows and the battery warning.

use eframe::egui::{self, RichText};

use crate::{platform, theme, SettingsApp};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "General", "The app itself.");
    // Tests don't look at the real machine.
    let state = if app.tray_running.is_some() { platform::autostart() } else { Some(false) };
    if let Some(mut on) = state {
        if ui.checkbox(&mut on, "Start with Windows").changed() {
            app.save_error = platform::set_autostart(on).err();
        }
        ui.label(RichText::new("Your buttons, lights and DPI steps work while the app is running.").small().weak());
    }
    ui.add_space(14.0);
    ui.label(RichText::new("Battery").family(theme::bold()));
    ui.label(RichText::new("Only for wireless devices.").small().weak());
    ui.horizontal(|ui| {
        let l = ui.label("Warn me at");
        ui.add(egui::Slider::new(&mut app.cfg.low_battery_percent, 0..=50).suffix(" %")).labelled_by(l.id);
    });
}
