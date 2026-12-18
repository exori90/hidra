//! The Lighting page. Changes show on the device itself as they are made; the
//! dots show the same colours in the window.

use hidra_config::{color_text, parse_color, Effect, LightingConfig};
use hidra_core::lighting::{frame_live, Live};
use hidra_core::model::{Kind, KeyboardInfo, KEY_PLACES};
use hidra_core::ModelInfo;
use eframe::egui::{self, Color32, Rect, RichText, Sense, Stroke, Vec2};

use crate::theme;

const EFFECTS: &[(&str, Effect)] = &[
    ("Rainbow", Effect::Rainbow),
    ("Colour cycle", Effect::Cycle),
    ("Steady colour", Effect::Static),
    ("Breathing", Effect::Breathing),
    ("Off", Effect::Off),
    #[cfg(windows)]
    ("Music", Effect::Music),
    #[cfg(windows)]
    ("Screen colours", Effect::Screen),
    ("", Effect::Own),
];

/// What the window shows for the music and screen effects: a beat, and a sunset.
fn pretend(t: f32) -> Live {
    let beat = (t * 2.5).fract();
    let screen = (0..16).map(|i| [255, 60 + i * 8, 40 + i * 4]).chain((0..16).map(|i| [40, 80 + i * 6, 200])).map(|c| c.map(|v: u16| v.min(255) as u8)).collect();
    Live { level: 0.25 + 0.75 * (1.0 - beat) * (1.0 - beat), screen }
}

const SWATCHES: &[(&str, [u8; 3])] = &[
    ("White", [255, 255, 255]),
    ("Red", [255, 0, 0]),
    ("Orange", [255, 96, 0]),
    ("Yellow", [255, 208, 0]),
    ("Green", [0, 255, 0]),
    ("Cyan", [0, 255, 255]),
    ("Blue", [0, 64, 255]),
    ("Purple", [144, 0, 255]),
    ("Pink", [255, 0, 128]),
];

pub fn show(light: &mut LightingConfig, ui: &mut egui::Ui, model: &ModelInfo) {
    let own = match model.kind {
        Kind::Mouse => "Mouse's own",
        Kind::Keyboard => "Keyboard's own",
        Kind::Mousepad => "Mousepad's own",
        Kind::Stand => "Stand's own",
        Kind::Headset => "Headset's own",
    };
    // Four next to each other, all of the same width.
    let gap = ui.spacing().item_spacing.x;
    let width = ((ui.available_width() - 3.0 * gap) / 4.0).floor().clamp(96.0, 180.0);
    egui::Grid::new("effects").spacing([gap, gap]).show(ui, |ui| {
        for (i, (text, effect)) in EFFECTS.iter().enumerate() {
            let text = if *effect == Effect::Own { own } else { *text };
            let b = egui::Button::new(text).selected(light.effect == *effect).min_size([width, 40.0].into());
            if ui.add(b).clicked() {
                light.effect = *effect;
            }
            if i % 4 == 3 {
                ui.end_row();
            }
        }
    });
    let help = match light.effect {
        Effect::Own => Some("The app leaves the lights alone. They may stay dark."),
        Effect::Music => Some("As bright as the sound your computer plays. A keyboard shows it as a bar. Below is an example."),
        Effect::Screen => Some("The colours on your main screen, from left to right over a keyboard. Below is an example."),
        _ => None,
    };
    if let Some(help) = help {
        ui.label(RichText::new(help).weak());
    }
    if matches!(light.effect, Effect::Own | Effect::Off) {
        return;
    }
    ui.add_space(8.0);
    let brush_id = egui::Id::unique("key-brush");
    let mut brush = ui.data(|d| d.get_temp(brush_id)).unwrap_or([255, 0, 0]);
    match model.keyboard {
        Some(k) => keyboard(light, ui, &k, brush),
        None => preview(light, ui, model),
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let l = ui.label("Brightness");
        ui.add(egui::Slider::new(&mut light.brightness, 5..=100).suffix("%")).labelled_by(l.id);
    });
    if light.effect.uses_colors() {
        if model.keyboard.is_some() {
            key_colors(light, ui, &mut brush);
            ui.data_mut(|d| d.insert_temp(brush_id, brush));
        } else {
            colors(light, ui, model);
        }
    }
}

/// The colour for all keys, and the one to paint single keys with.
fn key_colors(light: &mut LightingConfig, ui: &mut egui::Ui, brush: &mut [u8; 3]) {
    ui.add_space(8.0);
    ui.label(RichText::new("Colour").family(theme::bold()));
    let mut main = parse_color(&light.color).unwrap_or([255; 3]);
    if color_row(ui, "All keys", &mut main) {
        light.color = color_text(main);
    }
    ui.add_space(8.0);
    ui.label(RichText::new("Colour for single keys").family(theme::bold()));
    ui.label(RichText::new("Pick a colour here, then click the keys above or drag over them.").small().weak());
    color_row(ui, "Single keys", brush);
    let clear = ui.add_enabled(!light.zones.is_empty(), egui::Button::new("Give all keys the same colour"));
    if clear.clicked() {
        light.zones.clear();
    }
}

/// The keyboard with its colours. Keys take the brush's colour when the effect
/// uses colours.
fn keyboard(light: &mut LightingConfig, ui: &mut egui::Ui, k: &KeyboardInfo, brush: [u8; 3]) {
    let t = ui.input(|i| i.time) as f32;
    let colors = light.colors(k.light_names);
    let Some(now) = frame_live(light.effect, &colors, k.positions, light.brightness, t, &pretend(t)) else { return };
    // Left edge, row and width, in quarters of a key.
    let zones = k.light_names.first().is_some_and(|n| n.starts_with("Zone "));
    let mut keys: Vec<(&str, [u8; 3], [f32; 3])> = Vec::new();
    for (i, (name, c)) in k.light_names.iter().zip(now).enumerate() {
        if zones {
            let w = 90.0 / k.light_names.len() as f32;
            keys.push((name, c, [i as f32 * w, 0.0, w]));
        } else if let Some(p) = KEY_PLACES.iter().find(|p| p.name == *name).filter(|_| keys.iter().all(|k| k.0 != *name)) {
            keys.push((name, c, [p.left, p.row, p.width].map(f32::from)));
        }
    }
    let mut rows: Vec<u8> = keys.iter().map(|k| k.2[1] as u8).collect();
    rows.sort_unstable();
    rows.dedup();
    let unit = (ui.available_width() / 90.0).min(9.0);
    let height = unit * 4.0;
    let (board, _) = ui.allocate_exact_size(Vec2::new(unit * 90.0, height * rows.len() as f32), Sense::hover());
    let paints = light.effect.uses_colors();
    let held = ui.input(|i| i.pointer.primary_down().then(|| i.pointer.interact_pos()).flatten());
    for (name, c, [left, row, width]) in keys {
        let line = rows.iter().position(|r| f32::from(*r) == row).unwrap_or(0) as f32;
        let place = Rect::from_min_size(board.min + Vec2::new(left * unit, line * height), Vec2::new(width * unit, height));
        let sense = if paints { Sense::click() } else { Sense::hover() };
        let r = ui.interact(place, ui.scope_id().with(("key", name)), sense).on_hover_text(name);
        r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, paints, format!("{name} key")));
        // While dragging, the key the drag started on has the pointer, so look
        // where it is. A press that began elsewhere, such as in the colour
        // picker, must not paint.
        let started_here = ui.input(|i| i.pointer.press_origin()).is_some_and(|p| board.contains(p));
        let over = started_here && held.is_some_and(|p| place.contains(p)) && ui.ui_contains_pointer();
        if paints && (r.clicked() || over) {
            paint_key(light, name, brush);
        }
        let cell = place.shrink(1.0);
        let dark = u32::from(c[0]) * 3 + u32::from(c[1]) * 6 + u32::from(c[2]) < 1100;
        let text = name.trim_start_matches("Num ").trim_start_matches("Left ").trim_start_matches("Right ");
        let text = if name == "Num Lock" { "Num" } else { text };
        let ink = if dark { Color32::from_gray(225) } else { Color32::BLACK };
        let p = ui.painter().with_clip_rect(cell.intersect(ui.clip_rect()));
        p.rect_filled(cell, 4.0, rgb(c));
        p.rect_stroke(cell, 4.0, ui.visuals().widgets.inactive.bg_stroke, egui::StrokeKind::Inside);
        p.text(cell.center(), egui::Align2::CENTER_CENTER, text, egui::FontId::proportional(if text.len() > 3 { 10.0 } else { 12.0 }), ink);
    }
    if light.effect.animated() {
        ui.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

/// A key with the colour of all keys needs no entry, so it follows that colour.
fn paint_key(light: &mut LightingConfig, name: &str, brush: [u8; 3]) {
    light.zones.retain(|k, _| !k.trim().eq_ignore_ascii_case(name));
    if parse_color(&light.color) != Some(brush) {
        light.zones.insert(name.into(), color_text(brush));
    }
}

fn colors(light: &mut LightingConfig, ui: &mut egui::Ui, model: &ModelInfo) {
    ui.add_space(8.0);
    ui.label(RichText::new("Colour").family(theme::bold()));
    let mut main = parse_color(&light.color).unwrap_or([255; 3]);
    let mut each = !light.zones.is_empty();
    if !each && color_row(ui, "All lights", &mut main) {
        light.color = color_text(main);
    }
    if theme::check(ui, &mut each, "Use a different colour for each light").changed() {
        light.zones = if each { model.leds.iter().map(|l| (l.to_string(), light.color.clone())).collect() } else { Default::default() };
    }
    if !each {
        return;
    }
    egui::Grid::new("zones").num_columns(2).spacing([14.0, 8.0]).show(ui, |ui| {
        for &led in model.leds {
            let key = light.zones.keys().find(|k| k.trim().eq_ignore_ascii_case(led)).cloned().unwrap_or_else(|| led.into());
            let mut c = light.zones.get(&key).and_then(|c| parse_color(c)).unwrap_or(main);
            ui.label(led);
            if color_row(ui, led, &mut c) {
                light.zones.insert(key, color_text(c));
            }
            ui.end_row();
        }
    });
}

/// Ready-made colours, then a picker for any other.
fn color_row(ui: &mut egui::Ui, what: &str, c: &mut [u8; 3]) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        for (name, swatch) in SWATCHES {
            let on = *c == *swatch;
            let (rect, r) = ui.allocate_exact_size(Vec2::splat(28.0), Sense::click());
            let r = r.on_hover_text(*name);
            let label = format!("{what}: {name}");
            r.widget_info(|| egui::WidgetInfo::selected(egui::Role::ColorWell, true, on, &label));
            let (center, paint) = (rect.center(), ui.painter());
            paint.circle_filled(center, 10.0, rgb(*swatch));
            if on || r.has_focus() {
                paint.circle_stroke(center, 12.5, Stroke::new(2.5, theme::ACCENT));
            } else {
                paint.circle_stroke(center, 10.0, ui.visuals().widgets.inactive.bg_stroke);
            }
            if r.clicked() {
                *c = *swatch;
                changed = true;
            }
        }
        ui.push_id(what, |ui| {
            let l = ui.label(RichText::new("Other:").small().weak());
            changed |= ui.color_edit_button_srgb(c).labelled_by(l.id).changed();
        });
    });
    changed
}

fn preview(light: &LightingConfig, ui: &mut egui::Ui, model: &ModelInfo) {
    let t = ui.input(|i| i.time) as f32;
    let colors = light.colors(model.leds);
    let Some(now) = frame_live(light.effect, &colors, &[], light.brightness, t, &pretend(t)) else { return };
    ui.horizontal_wrapped(|ui| {
        for (led, c) in model.leds.iter().zip(now) {
            ui.allocate_ui(Vec2::new(92.0, 62.0), |ui| {
                ui.vertical_centered(|ui| {
                    let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                    ui.painter().circle_filled(rect.center(), 15.0, rgb(c));
                    ui.painter().circle_stroke(rect.center(), 15.0, ui.visuals().widgets.inactive.bg_stroke);
                    ui.label(RichText::new(*led).small().weak());
                });
            });
        }
    });
    if light.effect.animated() {
        ui.request_repaint_after(std::time::Duration::from_millis(50));
    }
}

fn rgb([r, g, b]: [u8; 3]) -> Color32 {
    Color32::from_rgb(r, g, b)
}
