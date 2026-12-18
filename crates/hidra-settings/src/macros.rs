//! The Macros page: the list of macros, and the steps of the selected one.

use hidra_config::{Config, MacroConfig, Repeat};
use hidra_core::binds::MAX_WAIT;
use eframe::egui::{self, Align, Layout, RichText};
use egui_phosphor::regular as icon;

use crate::actions::{self, describe, kind, Kind};
use crate::{platform, record, theme, Page, SettingsApp};

const REPEATS: &[(Repeat, &str, &str)] = &[
    (Repeat::Once, "Once", "Plays to the end, also when you let go."),
    (Repeat::Held, "While held", "Starts over until you let go."),
    (Repeat::Toggle, "Until pressed again", "Starts over until you press the button once more."),
];

/// A key plays for this long by itself, so a recorded pause is this much shorter.
const KEY_TIME: f64 = 0.04;

#[derive(Default)]
pub struct State {
    selected: Option<String>,
    /// The name as typed; not the macro's name yet when that is taken or empty.
    name: String,
    /// While recording, when the last key came.
    pub recording: Option<Option<f64>>,
    skip_pauses: bool,
}

impl State {
    fn select(&mut self, name: Option<String>) {
        self.name = name.clone().unwrap_or_default();
        self.selected = name;
        self.recording = None;
    }
}

/// Go to the page, to this macro or to a new one if there are none.
pub fn open(app: &mut SettingsApp, name: Option<&str>) {
    app.page = Page::Macros;
    app.buttons.recording = false;
    if app.cfg.macros.is_empty() {
        add(app);
    } else {
        let name = name.and_then(|n| find(&app.cfg, n)).or_else(|| app.cfg.macros.keys().next().cloned());
        app.macros.select(name);
    }
}

fn find(cfg: &Config, name: &str) -> Option<String> {
    cfg.macros.keys().find(|k| k.eq_ignore_ascii_case(name)).cloned()
}

fn add(app: &mut SettingsApp) {
    let name = (1..).map(|i| format!("Macro {i}")).find(|n| find(&app.cfg, n).is_none()).unwrap_or_default();
    app.cfg.macros.insert(name.clone(), MacroConfig::default());
    app.macros.select(Some(name));
}

/// Change the binds that play `old`: to another name, or back to normal.
fn rebind(cfg: &mut Config, old: &str, new: Option<&str>) {
    let is_old = |a: &str| kind(a) == Kind::Macro && a.trim()[6..].trim().eq_ignore_ascii_case(old);
    for p in &mut cfg.profiles {
        match new {
            Some(n) => p.binds.values_mut().filter(|a| is_old(a)).for_each(|a| *a = format!("macro:{n}")),
            None => p.binds.retain(|_, a| !is_old(a)),
        }
    }
}

pub fn rename(cfg: &mut Config, old: &str, new: &str) {
    if let Some(m) = cfg.macros.remove(old) {
        cfg.macros.insert(new.into(), m);
        rebind(cfg, old, Some(new));
    }
}

/// Add the key presses to the steps while recording, before any widget sees
/// them.
pub fn record_keys(app: &mut SettingsApp, ui: &egui::Ui) {
    let st = &mut app.macros;
    let (Some(last), Some(m)) = (&mut st.recording, st.selected.as_ref().and_then(|n| app.cfg.macros.get_mut(n))) else { return };
    let now = ui.input(|i| i.time);
    for key in record::take(ui) {
        recorded(last, !st.skip_pauses, &mut m.steps, now, key);
    }
}

/// A key or click, after the pause since the one before.
fn recorded(last: &mut Option<f64>, pauses: bool, steps: &mut Vec<String>, now: f64, step: String) {
    let pause = last.map_or(0.0, |t| now - t - KEY_TIME);
    let ms = ((pause * 100.0).round() as u32).saturating_mul(10).min(MAX_WAIT);
    if ms > 0 && pauses {
        steps.push(format!("wait {ms}"));
    }
    steps.push(step);
    *last = Some(now);
}

/// While recording: a place to click with any mouse button, which goes into the macro.
fn click_pad(ui: &mut egui::Ui, last: &mut Option<f64>, pauses: bool, steps: &mut Vec<String>) {
    let (rect, r) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 64.0), egui::Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Place for clicks"));
    let v = ui.visuals();
    let stroke = egui::Stroke::new(1.0, if r.hovered() { theme::ACCENT } else { v.widgets.inactive.bg_stroke.color });
    ui.painter().rect(rect, 8.0, v.extreme_bg_color, stroke, egui::StrokeKind::Inside);
    let text = "Click here with the mouse buttons for the macro: left, right, middle, back or forward";
    ui.painter().text(rect.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(13.0), v.weak_text_color());
    let clicks: Vec<(egui::PointerButton, f64)> = ui.input(|i| {
        i.events
            .iter()
            .filter_map(|e| match e {
                egui::Event::PointerButton { pos, button, pressed: true, .. } if rect.contains(*pos) => Some((*button, i.time)),
                _ => None,
            })
            .collect()
    });
    for (button, now) in clicks {
        let step = match button {
            egui::PointerButton::Primary => "mouse:left",
            egui::PointerButton::Secondary => "mouse:right",
            egui::PointerButton::Middle => "mouse:middle",
            egui::PointerButton::Extra1 => "mouse:back",
            egui::PointerButton::Extra2 => "mouse:forward",
        };
        recorded(last, pauses, steps, now, step.into());
    }
}

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "Macros", "A macro does several things in a row. Give it to a button on the Buttons or Keys page.");
    if app.macros.selected.as_ref().is_none_or(|n| !app.cfg.macros.contains_key(n)) {
        let first = app.cfg.macros.keys().next().cloned();
        app.macros.select(first);
    }
    ui.horizontal_top(|ui| {
        ui.vertical(|ui| {
            ui.set_width(190.0);
            let names: Vec<_> = app.cfg.macros.keys().cloned().collect();
            for n in names {
                let on = app.macros.selected.as_ref() == Some(&n);
                if ui.add(crate::row_button(ui, on, &n, 34.0).truncate()).clicked() && !on {
                    app.macros.select(Some(n));
                }
            }
            if ui.button("+ New macro").clicked() {
                add(app);
            }
        });
        ui.add_space(14.0);
        ui.vertical(|ui| {
            ui.set_width(ui.available_width());
            editor(app, ui);
        });
    });
}

fn editor(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let Some(name) = app.macros.selected.clone() else { return };
    let mut delete = false;
    ui.horizontal(|ui| {
        let l = ui.label("Name:");
        let r = ui.add(egui::TextEdit::singleline(&mut app.macros.name).desired_width(220.0)).labelled_by(l.id);
        if r.changed() {
            let new = app.macros.name.trim().to_string();
            if !new.is_empty() && find(&app.cfg, &new).is_none_or(|n| n == name) {
                rename(&mut app.cfg, &name, &new);
                app.macros.selected = Some(new);
            }
        }
        delete = ui.button("Delete").clicked();
    });
    if delete {
        app.cfg.macros.remove(&name);
        rebind(&mut app.cfg, &name, None);
        app.macros.select(None);
        return;
    }
    let st = &mut app.macros;
    let Some((name, m)) = st.selected.as_ref().and_then(|n| Some((n, app.cfg.macros.get_mut(n)?))) else { return };
    let typed = st.name.trim();
    if typed != name {
        let why = if typed.is_empty() { "A macro needs a name." } else { "Another macro has this name." };
        ui.colored_label(ui.visuals().warn_fg_color, why);
    }

    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label("Plays:");
        for (r, text, _) in REPEATS {
            if ui.add(egui::Button::new(*text).selected(m.repeat == *r)).clicked() {
                m.repeat = *r;
            }
        }
    });
    if let Some((.., help)) = REPEATS.iter().find(|(r, ..)| *r == m.repeat) {
        ui.label(RichText::new(*help).small().weak());
    }

    ui.add_space(8.0);
    ui.horizontal_wrapped(|ui| {
        let text = if st.recording.is_some() { "Stop recording" } else { "Record keys and clicks" };
        if ui.add(egui::Button::new(text).selected(st.recording.is_some())).clicked() {
            st.recording = if st.recording.is_some() { None } else { Some(None) };
        }
        let mut add = None;
        if ui.button("+ Pause").clicked() {
            add = Some("wait 100".to_string());
        }
        if ui.button("+ Text").clicked() {
            add = Some("text:".into());
        }
        ui.menu_button("+ Click", |ui| add = pick(ui, actions::MOUSE).or(add.take()));
        ui.menu_button("+ Media", |ui| add = pick(ui, actions::MEDIA).or(add.take()));
        ui.menu_button("+ More keys", |ui| {
            egui::ScrollArea::vertical().max_height(240.0).show(ui, |ui| {
                for k in actions::OTHER_KEYS {
                    if ui.button(actions::key_label(k)).clicked() {
                        add = Some((*k).into());
                    }
                }
            });
        });
        if ui.button("+ Program").clicked() {
            add = platform::pick_program().map(|p| format!("launch:{p}"));
        }
        if let Some(a) = add {
            m.steps.push(a);
            st.recording = None;
        }
    });
    let mut pauses = !st.skip_pauses;
    theme::check(ui, &mut pauses, "Record the pauses between them too");
    st.skip_pauses = !pauses;
    if let Some(last) = &mut st.recording {
        click_pad(ui, last, pauses, &mut m.steps);
    }

    ui.add_space(8.0);
    ui.label(RichText::new("Steps").family(theme::bold()));
    if m.steps.is_empty() {
        let text = if st.recording.is_some() { "Press the keys now, or click in the place above." } else { "Nothing yet. Record keys and clicks, or add a step above." };
        ui.label(RichText::new(text).weak());
    }
    egui::ScrollArea::vertical().auto_shrink(false).stick_to_bottom(st.recording.is_some()).show(ui, |ui| steps(ui, &mut m.steps));
}

fn pick(ui: &mut egui::Ui, list: &[(&str, &str)]) -> Option<String> {
    list.iter().filter(|(text, _)| ui.button(*text).clicked()).map(|(_, a)| a.to_string()).last()
}

fn steps(ui: &mut egui::Ui, steps: &mut Vec<String>) {
    let (mut remove, mut swap) = (None, None);
    let last = steps.len().saturating_sub(1);
    for (i, s) in steps.iter_mut().enumerate() {
        ui.push_id(i, |ui| {
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::TRASH, "Remove", true).clicked() {
                        remove = Some(i);
                    }
                    if theme::icon_button(ui, icon::ARROW_DOWN, "Down", i < last).clicked() {
                        swap = Some(i);
                    }
                    if theme::icon_button(ui, icon::ARROW_UP, "Up", i > 0).clicked() {
                        swap = Some(i - 1);
                    }
                    ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}.", i + 1)).weak());
                        step(ui, s);
                    });
                });
            });
        });
    }
    if let Some(i) = swap {
        steps.swap(i, i + 1);
    }
    if let Some(i) = remove {
        steps.remove(i);
    }
}

fn step(ui: &mut egui::Ui, s: &mut String) {
    if let Some(mut ms) = s.strip_prefix("wait ").and_then(|n| n.trim().parse::<u32>().ok()) {
        let l = ui.label("Pause");
        if ui.add(egui::DragValue::new(&mut ms).range(0..=MAX_WAIT).speed(5).suffix(" ms")).labelled_by(l.id).changed() {
            *s = format!("wait {ms}");
        }
    } else if let Some(mut text) = s.strip_prefix("text:").map(str::to_string) {
        let l = ui.label("Type");
        let edit = egui::TextEdit::singleline(&mut text).hint_text("The text to type").desired_width(ui.available_width());
        if ui.add(edit).labelled_by(l.id).changed() {
            *s = format!("text:{text}");
        }
    } else {
        ui.add(egui::Label::new(describe(s)).truncate());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_config::ProfileConfig;

    #[test]
    fn binds_follow_a_macro() {
        let binds = [("A", "macro:one"), ("B", "macro:Two"), ("C", "F1")].map(|(b, a)| (b.to_string(), a.to_string()));
        let mut c = Config { profiles: vec![ProfileConfig { binds: binds.into(), ..Default::default() }], ..Config::default() };
        c.macros.insert("One".into(), MacroConfig::default());
        rename(&mut c, "One", "Three");
        assert_eq!(c.profiles[0].binds["A"], "macro:Three");
        assert!(c.macros.contains_key("Three") && c.macros.len() == 1);
        rebind(&mut c, "Three", None);
        assert_eq!(c.profiles[0].binds.keys().collect::<Vec<_>>(), ["B", "C"]);
    }

    #[test]
    fn every_step_the_page_adds_is_valid() {
        let lists = actions::MOUSE.iter().chain(actions::MEDIA).map(|(_, a)| *a);
        for a in lists.chain(actions::OTHER_KEYS.iter().copied()).chain(["wait 100", "text:", "launch:x.exe"]) {
            assert!(hidra_core::binds::parse_step(a).is_ok(), "{a}");
        }
    }
}
