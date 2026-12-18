//! The Widget page: what the small window on top of the others shows, when, and how it looks.

use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Shape, Slider};
use egui_phosphor::regular as icon;
use hidra_config::request::{self, Request};
use hidra_config::status::{Battery, Status};
use hidra_config::widget::{self, Size};
use hidra_core::model::Kind;

use crate::{home, theme, SettingsApp};

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "Widget", "A small window that stays on top of the others. Put it where you like.");
    theme::check(ui, &mut app.cfg.widget.on, "Show the widget");
    ui.add_space(8.0);
    if !app.cfg.widget.on {
        return;
    }
    // It stays in sight while one changes it, if there is room.
    let room = ui.available_height() > 480.0;
    if room {
        preview(app, ui);
    }
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        if !room {
            preview(app, ui);
        }
        theme::section(ui, icon::LIST_CHECKS, "What it shows", "", |ui| what(app, ui));
        theme::section(ui, icon::CLOCK, "When it shows", "", |ui| when(app, ui));
        theme::section(ui, icon::PALETTE, "How it looks", "", |ui| look(app, ui));
        theme::section(ui, icon::ARROWS_OUT_CARDINAL, "Where it is", "Drag it where you want it. It comes back there.", |ui| place(app, ui));
    });
}

/// The widget in front of something like a desktop, to see through it.
fn preview(app: &SettingsApp, ui: &mut egui::Ui) {
    let (status, real) = example(app);
    let behind = ui.painter().add(egui::Shape::Noop);
    let top = ui.cursor().min;
    let width = ui.available_width();
    ui.add_space(20.0);
    let widget = ui.horizontal(|ui| {
        ui.add_space(24.0);
        crate::widget::contents(ui, &app.cfg.widget, &status, false).rect
    });
    let widget = widget.inner;
    ui.add_space(12.0);
    let desk = Rect::from_min_max(top, pos2(top.x + width, widget.bottom() + 20.0));
    let window = Rect::from_min_max(pos2(widget.center().x, desk.top() + 14.0), pos2(desk.right() - 24.0, desk.bottom() - 14.0));
    let bar = Rect::from_min_size(window.min, vec2(window.width(), 18.0));
    let grey = Color32::from_gray;
    let mut shapes = vec![
        Shape::rect_filled(desk, 10.0, Color32::from_rgb(0x2C, 0x4A, 0x6E)),
        Shape::rect_filled(window, 6.0, grey(238)),
        Shape::rect_filled(bar, egui::CornerRadius { nw: 6, ne: 6, sw: 0, se: 0 }, grey(206)),
    ];
    // Its text, as far as there is room.
    let lines = ((window.height() - 34.0) / 14.0).max(0.0) as usize;
    let left = window.left() + 14.0;
    shapes.extend((0..lines).map(|i| {
        let end = window.right() - [20.0, 70.0, 40.0, 130.0][i % 4];
        let y = bar.bottom() + 12.0 + 14.0 * i as f32;
        Shape::rect_filled(Rect::from_min_max(pos2(left, y), pos2(end.max(left), y + 5.0)), 2.0, grey(200))
    }));
    ui.painter().set(behind, Shape::Vec(shapes));
    if !real {
        ui.label(RichText::new("An example. Yours shows what Hidra sees.").small().weak());
    }
    ui.add_space(8.0);
}

/// What the tray app sees, or something to look at if it sees nothing yet.
fn example(app: &SettingsApp) -> (Status, bool) {
    let s = &app.status;
    if !s.batteries.is_empty() || s.dpi.is_some() || s.equalizer.is_some() {
        return (s.clone(), true);
    }
    let battery = |kind: Kind, name: &str, percent, left| Battery { name: name.into(), kind: Some(kind), percent, step: 1, left: Some(left), ..Battery::default() };
    let status = Status {
        batteries: vec![battery(Kind::Mouse, "Mouse", 64, 30 * 3600), battery(Kind::Headset, "Headset", 15, 4 * 3600)],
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
    theme::check(ui, &mut w.batteries, "Batteries");
    if w.batteries {
        ui.indent("which", |ui| {
            for n in &names {
                let mut on = !w.hidden.contains(n);
                if theme::check(ui, &mut on, home::short(n)).changed() {
                    w.hidden.retain(|h| h != n);
                    if !on {
                        w.hidden.push(n.clone());
                    }
                }
            }
            theme::check(ui, &mut w.estimate, "How long they will last").on_hover_text("Going by how fast each battery went down before. A new device needs some hours of use first.");
            theme::check(ui, &mut w.names, "The names of the devices").on_hover_text("Two devices with the same icon always have them");
        });
    }
    theme::check(ui, &mut w.profile, "The profile in use");
    theme::check(ui, &mut w.equalizer, "The equalizer of the headset");
    theme::check(ui, &mut w.dpi, "The DPI of the mouse").on_hover_text("Only for mice whose DPI Hidra sets");
}

fn when(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let titles: Vec<String> = (0..app.cfg.profiles.len()).map(|i| app.cfg.profile_title(i)).collect();
    let w = &mut app.cfg.widget;
    theme::radio(ui, &mut w.always, true, "Always");
    theme::radio(ui, &mut w.always, false, "Only while one of these is true");
    if w.always {
        return;
    }
    ui.indent("rules", |ui| {
        ui.horizontal(|ui| {
            let mut on = w.below > 0;
            let c = theme::check(ui, &mut on, "A battery is at or below");
            if c.changed() {
                w.below = if on { 20 } else { 0 };
            }
            if on {
                ui.add(Slider::new(&mut w.below, 1..=100).suffix("%")).labelled_by(c.id);
            }
        });
        theme::check(ui, &mut w.charging, "A battery is charging");
        ui.horizontal_wrapped(|ui| {
            ui.label("This profile is in use:");
            for t in &titles {
                let mut on = w.profiles.contains(t);
                let c = theme::check(ui, &mut on, t);
                if c.changed() {
                    w.profiles.retain(|p| p != t);
                    if on {
                        w.profiles.push(t.clone());
                    }
                }
            }
        });
        theme::check(ui, &mut w.switched, "The profile, equalizer or DPI has just changed");
        theme::check(ui, &mut w.devices, "A device has just come or gone").on_hover_text("For wireless devices it can take a minute until Hidra notices");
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
    let w = &mut app.cfg.widget;
    ui.horizontal(|ui| {
        ui.label("Size");
        for (size, name) in [(Size::Small, "Small"), (Size::Normal, "Normal"), (Size::Large, "Large")] {
            if ui.add(egui::Button::new(name).selected(w.size == size)).clicked() {
                w.size = size;
            }
        }
    });
    ui.horizontal(|ui| {
        let l = ui.label("Background");
        ui.add(Slider::new(&mut w.opacity, 20..=100).suffix("%")).labelled_by(l.id);
    });
}

fn place(app: &mut SettingsApp, ui: &mut egui::Ui) {
    // Tests have no widget to move.
    let real = app.tray_running.is_some();
    let w = &mut app.cfg.widget;
    theme::check(ui, &mut w.locked, "Lock it").on_hover_text("It stays in its place, and clicks go to what is behind it");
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
