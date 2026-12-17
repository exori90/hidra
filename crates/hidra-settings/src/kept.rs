//! Pages for settings that a device keeps by itself. Each stays as it is until the user
//! hands it to the app.

use eframe::egui::{self, RichText};
use hidra_config::devices::DeviceSettings;
use hidra_config::Values;
use hidra_core::settings::{Control, Setting};

use crate::theme;

pub fn show(cfg: &mut Values, ui: &mut egui::Ui, title: &str, device: &DeviceSettings) {
    crate::heading(ui, title, &device.name);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for s in &device.settings {
            setting(cfg, ui, s, device.now.get(&s.id).copied());
            ui.add_space(14.0);
        }
        let note = "Unticked settings stay as they are in the device. Changes reach it when it is switched on.";
        ui.label(RichText::new(note).small().weak());
    });
}

fn setting(cfg: &mut Values, ui: &mut egui::Ui, s: &Setting, now: Option<u16>) {
    let mut title = s.name.clone();
    if let Some(first) = title.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    ui.label(RichText::new(title).family(theme::bold()));
    ui.label(RichText::new(&s.help).small().weak());

    let mut on = cfg.contains_key(&s.id);
    if ui.checkbox(&mut on, format!("Set the {}", s.name)).changed() {
        if on {
            cfg.insert(s.id.clone(), now.unwrap_or(s.first));
        } else {
            cfg.remove(&s.id);
        }
    }
    let wanted = cfg.get_mut(&s.id).map(|v| {
        *v = control(ui, s, *v);
        *v
    });
    if let Some(now) = now.filter(|n| wanted.is_none_or(|w| !s.same(w, *n))) {
        ui.label(RichText::new(format!("Now: {}", text(s, now))).small().weak());
    }
}

fn text(s: &Setting, value: u16) -> String {
    match &s.control {
        Control::Level(_) if value == 0 => "Off".into(),
        Control::Level(_) => value.to_string(),
        Control::Choice(c) => c.iter().find(|c| c.0 == value).map(|c| c.1.clone()).unwrap_or_default(),
    }
}

/// Returns the new value. One the device doesn't have is only shown as the nearest, since
/// another device may have it.
fn control(ui: &mut egui::Ui, s: &Setting, mut value: u16) -> u16 {
    ui.horizontal(|ui| match &s.control {
        Control::Level(max) => {
            let l = ui.label("Level");
            let name = |v: f64, _: std::ops::RangeInclusive<usize>| text(s, v as u16);
            let mut shown = s.fit(value);
            if ui.add(egui::Slider::new(&mut shown, 0..=*max).custom_formatter(name)).labelled_by(l.id).changed() {
                value = shown;
            }
        }
        Control::Choice(choices) => {
            let mut shown = s.fit(value);
            egui::ComboBox::from_id_salt(&s.id).width(180.0).selected_text(text(s, shown)).show_ui(ui, |ui| {
                for (v, name) in choices {
                    if ui.selectable_value(&mut shown, *v, name).changed() {
                        value = *v;
                    }
                }
            });
        }
    });
    value
}
