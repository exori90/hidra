//! The Headset page. A headset can't tell how it is set now, so each setting
//! stays as it is until the user hands it to the app.

use eframe::egui::{self, RichText};
use hidra_config::headset::HeadsetState;
use hidra_config::HeadsetConfig;

use crate::theme;

const FIRST_SIDETONE: u8 = 3;
const FIRST_AUTO_OFF: u16 = 30;

pub fn show(cfg: &mut HeadsetConfig, ui: &mut egui::Ui, state: &HeadsetState) {
    crate::heading(ui, "Headset", &state.name);
    let info = &state.info;

    if info.sidetone_max > 0 {
        ui.label(RichText::new("Sidetone").family(theme::bold()));
        ui.label(RichText::new("How loud you hear your own voice.").small().weak());
        choice(ui, "Set the sidetone", &mut cfg.sidetone, FIRST_SIDETONE.min(info.sidetone_max).max(info.sidetone_max / 3));
        if let Some(level) = &mut cfg.sidetone {
            ui.horizontal(|ui| {
                let l = ui.label("Level");
                let off = |v: f64, _: std::ops::RangeInclusive<usize>| if v == 0.0 { "Off".into() } else { format!("{v}") };
                ui.add(egui::Slider::new(level, 0..=info.sidetone_max).custom_formatter(off)).labelled_by(l.id);
            });
        }
        ui.add_space(14.0);

    }

    if !info.auto_off.is_empty() {
        ui.label(RichText::new("Automatic switch-off").family(theme::bold()));
        ui.label(RichText::new("Saves the battery when you leave the headset on.").small().weak());
        choice(ui, "Set the switch-off time", &mut cfg.auto_off_minutes, info.nearest_auto_off(FIRST_AUTO_OFF).1);
        if let Some(minutes) = &mut cfg.auto_off_minutes {
            let text = |m: u16| if m == 0 { "Never".to_string() } else { format!("After {m} minute{}", if m == 1 { "" } else { "s" }) };
            egui::ComboBox::from_id_salt("auto_off").selected_text(text(info.nearest_auto_off(*minutes).1)).show_ui(ui, |ui| {
                for &m in &info.auto_off {
                    ui.selectable_value(minutes, m, text(m));
                }
            });
        }
        ui.add_space(14.0);
    }
    let note = "Unticked settings stay as they are in the headset. Changes reach the headset when it is switched on.";
    ui.label(RichText::new(note).small().weak());
}

fn choice<T>(ui: &mut egui::Ui, text: &str, value: &mut Option<T>, first: T) {
    let mut on = value.is_some();
    if ui.checkbox(&mut on, text).changed() {
        *value = on.then_some(first);
    }
}
