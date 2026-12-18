//! The Hotkeys page: keys that switch the profile or the equalizer from any program.

use eframe::egui::{self, RichText};
use hidra_core::binds::{parse_action, Action};

use egui_phosphor::regular as icon;

use crate::{actions, record, theme, SettingsApp};

#[derive(Default)]
pub struct State {
    /// Waiting for the keys of this hotkey, or of a new one.
    pub recording: Option<Option<String>>,
    problem: Option<String>,
}

/// Why these keys can't be a hotkey. They would be gone for all other programs.
fn problem(keys: &str) -> Option<&'static str> {
    let Ok(Action::Keys(k)) = parse_action(keys) else { return Some("That key doesn't work here.") };
    let (last, held) = k.split_last()?;
    let function_key = (0x70..=0x87).contains(last);
    let held = held.iter().any(|k| matches!(k, 0x11 | 0x12 | 0x5B));
    (!function_key && !held).then_some("Hold Ctrl or Alt with it, or you can't type this key any more.")
}

/// Take the next key press while recording, before any widget sees it.
pub fn record_keys(app: &mut SettingsApp, ui: &egui::Ui) {
    let st = &mut app.hotkeys;
    let Some(old) = &st.recording else { return };
    let Some(keys) = record::take(ui).into_iter().next() else { return };
    if keys == "esc" || keys == "escape" {
        st.recording = None;
        return;
    }
    st.problem = problem(&keys).map(String::from);
    if st.problem.is_none() {
        let action = old.as_ref().and_then(|k| app.cfg.hotkeys.remove(k)).unwrap_or_else(|| "profile:next".into());
        app.cfg.hotkeys.insert(keys, action);
        st.recording = None;
    }
}

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "Hotkeys", "Keys that switch the profile or the equalizer, whatever program you are in. A button can do it too.");
    if std::env::var("XDG_SESSION_TYPE").is_ok_and(|t| t == "wayland") {
        ui.label("Your desktop uses Wayland, where hotkeys only work in some programs. Use a button instead.");
        ui.add_space(8.0);
    }
    let (profiles, presets) = app.switches();
    let all: Vec<(String, String)> = profiles.into_iter().chain(presets).map(|(_, a)| (actions::describe(&a), a)).collect();
    theme::card(ui, |ui| keys(app, ui, &all));
    theme::check(ui, &mut app.cfg.show_changes, "Show for a moment what was switched");
    ui.label(RichText::new("What you switch to stays until you open a program that has another profile, or switch back.").small().weak());
}

fn keys(app: &mut SettingsApp, ui: &mut egui::Ui, all: &[(String, String)]) {
    let mut remove = None;
    if app.cfg.hotkeys.is_empty() {
        ui.label(RichText::new("No hotkeys yet.").weak());
    }
    egui::Grid::new("hotkeys").num_columns(3).spacing([14.0, 10.0]).show(ui, |ui| {
        for (keys, action) in &mut app.cfg.hotkeys {
            let st = &mut app.hotkeys;
            let recording = st.recording.as_ref() == Some(&Some(keys.clone()));
            let text = if recording { "Press the keys now...".into() } else { actions::describe(keys) };
            let b = ui.add(egui::Button::new(text).selected(recording).min_size([190.0, 34.0].into())).on_hover_text("Click to change the keys");
            if b.clicked() {
                st.recording = (!recording).then(|| Some(keys.clone()));
                st.problem = None;
            }
            let combo = egui::ComboBox::from_id_salt(keys).width(240.0).selected_text(actions::describe(action)).show_ui(ui, |ui| {
                for (text, a) in all {
                    ui.selectable_value(action, a.clone(), text);
                }
            });
            combo.response.labelled_by(b.id);
            if theme::icon_button(ui, icon::TRASH, "Remove", true).clicked() {
                remove = Some(keys.clone());
            }
            ui.end_row();
        }
    });
    if let Some(k) = remove {
        app.cfg.hotkeys.remove(&k);
    }
    let st = &mut app.hotkeys;
    let recording = st.recording == Some(None);
    let text = if recording { "Press the keys now..." } else { "+ Add a hotkey" };
    if ui.add(egui::Button::new(text).selected(recording)).clicked() {
        st.recording = (!recording).then_some(None);
        st.problem = None;
    }
    if let Some(p) = &st.problem {
        ui.colored_label(ui.visuals().error_fg_color, p);
    }
}

#[cfg(test)]
mod tests {
    use super::problem;

    #[test]
    fn keys_people_type_with_are_not_taken() {
        for keys in ["a", "shift+a", "space"] {
            assert!(problem(keys).is_some(), "{keys}");
        }
        for keys in ["ctrl+alt+p", "F9", "shift+F9", "alt+1"] {
            assert!(problem(keys).is_none(), "{keys}");
        }
    }
}
