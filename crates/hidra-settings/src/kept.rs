//! Pages for settings that a device keeps by itself. Each stays as it is until the user
//! hands it to the app.

use eframe::egui::{self, RichText};
use hidra_config::devices::DeviceSettings;
use hidra_config::Values;
use hidra_core::settings::{Control, Setting};

use crate::theme;

pub fn show(cfg: &mut Values, ui: &mut egui::Ui, device: &DeviceSettings) {
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for s in &device.settings {
            let now = device.now.get(&s.id).copied();
            setting(cfg, ui, s, now.unwrap_or(s.first), now);
        }
        let note = "Unticked settings stay as they are in the device. Changes reach it when it is switched on.";
        ui.label(RichText::new(note).small().weak());
    });
}

/// What can be different for a program. `all` is what the other programs get.
pub fn for_profile(cfg: &mut Values, all: &Values, ui: &mut egui::Ui, device: &DeviceSettings) {
    for s in device.settings.iter().filter(|s| s.quick) {
        let first = all.get(&s.id).or(device.now.get(&s.id)).copied().unwrap_or(s.first);
        setting(cfg, ui, s, first, None);
    }
    ui.label(RichText::new("It goes back when the program isn't in front any more. The other settings are the same for all programs.").small().weak());
}

/// `first` is what it starts with when the user takes it over.
fn setting(cfg: &mut Values, ui: &mut egui::Ui, s: &Setting, first: u16, now: Option<u16>) {
    let mut title = s.name.clone();
    if let Some(letter) = title.get_mut(..1) {
        letter.make_ascii_uppercase();
    }
    theme::section(ui, icon(&s.id), &title, &s.help, |ui| body(cfg, ui, s, first, now));
}

fn icon(id: &str) -> &'static str {
    use egui_phosphor::regular as i;
    match id {
        "equalizer" => i::EQUALIZER,
        "polling_rate" => i::TIMER,
        "lift_off" | "angle_snap" => i::CROSSHAIR,
        "sidetone" | "mic_volume" | "noise_gate" => i::MICROPHONE,
        _ if id.contains("sleep") || id.contains("off") => i::MOON,
        _ if id.contains("light") || id.contains("led") => i::LIGHTBULB,
        _ if id.contains("volume") || id.contains("gain") => i::SPEAKER_HIGH,
        _ => i::SLIDERS_HORIZONTAL,
    }
}

fn body(cfg: &mut Values, ui: &mut egui::Ui, s: &Setting, first: u16, now: Option<u16>) {
    let mut on = cfg.contains_key(&s.id);
    if theme::check(ui, &mut on, format!("Set the {}", s.name)).changed() {
        if on {
            cfg.insert(s.id.clone(), first);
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
