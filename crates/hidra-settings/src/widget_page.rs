//! The Widget page: what the small window on top of the others shows, when, and how it looks.

use eframe::egui::{self, RichText, Slider};
use egui_phosphor::regular as icon;
use hidra_config::request::{self, Request};
use hidra_config::status::{Battery, Status};
use hidra_config::widget::{self, Size};

use crate::{home, theme, SettingsApp};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "Widget", "A small window that stays on top of the others. Put it where you like.");
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        ui.checkbox(&mut app.cfg.widget.on, "Show the widget");
        ui.add_space(8.0);
        if !app.cfg.widget.on {
            return;
        }
        theme::section(ui, icon::EYE, "This is how it looks", "", |ui| {
            let (status, real) = example(app);
            crate::widget::contents(ui, &app.cfg.widget, &status);
            if !real {
                ui.label(RichText::new("An example. Yours shows what Hidra sees.").small().weak());
            }
        });
        theme::section(ui, icon::LIST_CHECKS, "What it shows", "", |ui| what(app, ui));
        theme::section(ui, icon::CLOCK, "When it shows", "", |ui| when(app, ui));
        theme::section(ui, icon::ARROWS_OUT_CARDINAL, "Place and look", "Drag it where you want it. It comes back there.", |ui| look(app, ui));
    });
}

/// What the tray app sees, or something to look at if it sees nothing yet.
fn example(app: &SettingsApp) -> (Status, bool) {
    let s = &app.status;
    if !s.batteries.is_empty() || s.dpi.is_some() || s.equalizer.is_some() {
        return (s.clone(), true);
    }
    let battery = |name: &str, percent, left| Battery { name: name.into(), percent, step: 1, left: Some(left), ..Battery::default() };
    let status = Status {
        batteries: vec![battery("Mouse", 64, 30 * 3600), battery("Headset", 15, 4 * 3600)],
        profile: Some(app.cfg.profile_title(home::in_use(app))),
        equalizer: Some("Music".into()),
        dpi: Some(1600),
        ..Status::default()
    };
    (status, false)
}

fn what(app: &mut SettingsApp, ui: &mut egui::Ui) {
    // Those that are on, and those that were.
    let mut names: Vec<String> = app.status.batteries.iter().map(|b| b.name.clone()).chain(app.batteries.batteries.iter().map(|h| h.name.clone())).collect();
    names.sort();
    names.dedup();
    let w = &mut app.cfg.widget;
    ui.checkbox(&mut w.batteries, "Batteries");
    if w.batteries {
        ui.indent("which", |ui| {
            for n in &names {
                let mut on = !w.hidden.contains(n);
                if ui.checkbox(&mut on, home::short(n)).changed() {
                    w.hidden.retain(|h| h != n);
                    if !on {
                        w.hidden.push(n.clone());
                    }
                }
            }
            ui.checkbox(&mut w.time_left, "How long they will last");
        });
    }
    ui.checkbox(&mut w.profile, "The profile in use");
    ui.checkbox(&mut w.equalizer, "The equalizer of the headset");
    ui.checkbox(&mut w.dpi, "The DPI of the mouse").on_hover_text("Only for mice whose DPI Hidra sets");
}

fn when(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let titles: Vec<String> = (0..app.cfg.profiles.len()).map(|i| app.cfg.profile_title(i)).collect();
    let w = &mut app.cfg.widget;
    ui.radio_value(&mut w.always, true, "Always");
    ui.radio_value(&mut w.always, false, "Only while one of these is true");
    if w.always {
        return;
    }
    ui.indent("rules", |ui| {
        ui.horizontal(|ui| {
            let mut on = w.below > 0;
            let c = ui.checkbox(&mut on, "A battery is at or below");
            if c.changed() {
                w.below = if on { 20 } else { 0 };
            }
            if on {
                ui.add(Slider::new(&mut w.below, 1..=100).suffix(" %")).labelled_by(c.id);
            }
        });
        ui.checkbox(&mut w.charging, "A battery is charging");
        ui.horizontal_wrapped(|ui| {
            ui.label("This profile is in use:");
            for t in &titles {
                let mut on = w.profiles.contains(t);
                let c = ui.checkbox(&mut on, t);
                if c.changed() {
                    w.profiles.retain(|p| p != t);
                    if on {
                        w.profiles.push(t.clone());
                    }
                }
            }
        });
        ui.checkbox(&mut w.switched, "The profile, equalizer or DPI has just changed");
        ui.checkbox(&mut w.devices, "A device has just come or gone").on_hover_text("For wireless devices it can take a minute until Hidra notices");
        if w.switched || w.devices {
            ui.horizontal(|ui| {
                let l = ui.label("After a change, show it for");
                ui.add(Slider::new(&mut w.seconds, 2..=60).suffix(" s")).labelled_by(l.id);
            });
        }
    });
    if !w.can_show() {
        ui.colored_label(ui.visuals().warn_fg_color, "Choose at least one, or it never shows.");
    }
}

fn look(app: &mut SettingsApp, ui: &mut egui::Ui) {
    // Tests have no widget to move.
    let real = app.tray_running.is_some();
    let w = &mut app.cfg.widget;
    ui.horizontal(|ui| {
        ui.label("Size");
        for (size, name) in [(Size::Small, "Small"), (Size::Normal, "Normal"), (Size::Large, "Large")] {
            ui.selectable_value(&mut w.size, size, name);
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label("Background");
        ui.add(Slider::new(&mut w.opacity, 20..=100).suffix(" %")).labelled_by(l.id);
    });
    ui.checkbox(&mut w.locked, "Lock it").on_hover_text("It stays in its place, and clicks go to what is behind it");
    ui.horizontal(|ui| {
        let show = ui.button("Show it for a minute to move it").on_hover_text("Also when it is locked, or when it wouldn't show now");
        if show.clicked() && real {
            app.save();
            app.save_error = request::send(&request::path(), &Request::Place).err().map(|e| e.to_string());
        }
        if ui.button("Back to the corner").on_hover_text("At the bottom right of the main screen").clicked() && real {
            let _ = std::fs::remove_file(widget::place_path());
        }
    });
    ui.label(RichText::new("Double-click the widget to open these settings. Games that have the screen for themselves (exclusive full screen) cover it.").small().weak());
}
