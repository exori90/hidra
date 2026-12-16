//! The Lighting page. Changes show on the device itself as they are made; the
//! dots show the same colours in the window.

use hidra_config::{color_text, parse_color, Effect, LightingConfig};
use hidra_core::lighting::frame;
use hidra_core::ModelInfo;
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

use crate::theme;

const EFFECTS: &[(&str, Effect)] = &[
    ("Rainbow", Effect::Rainbow),
    ("Colour cycle", Effect::Cycle),
    ("Steady colour", Effect::Static),
    ("Breathing", Effect::Breathing),
    ("Off", Effect::Off),
    ("", Effect::Own),
];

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

const KEYBOARD_DOTS: usize = 15;

pub fn show(light: &mut LightingConfig, ui: &mut egui::Ui, model: &ModelInfo) {
    if model.leds.is_empty() {
        crate::heading(ui, "Lighting", &format!("This {}'s lights can't be changed here.", model.kind()));
        return;
    }
    crate::heading(ui, "Lighting", &format!("Changes show on the {} right away.", model.kind()));
    let own = if model.keyboard.is_some() { "Keyboard's own" } else { "Mouse's own" };
    ui.horizontal_wrapped(|ui| {
        for (text, effect) in EFFECTS {
            let text = if *effect == Effect::Own { own } else { *text };
            let b = egui::Button::new(text).selected(light.effect == *effect).min_size([112.0, 42.0].into());
            if ui.add(b).clicked() {
                light.effect = *effect;
            }
        }
    });
    if light.effect == Effect::Own {
        ui.label(RichText::new("The app leaves the lights alone. They may stay dark.").weak());
    }
    if matches!(light.effect, Effect::Own | Effect::Off) {
        return;
    }
    ui.add_space(8.0);
    preview(light, ui, model);
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let l = ui.label("Brightness");
        ui.add(egui::Slider::new(&mut light.brightness, 5..=100).suffix(" %")).labelled_by(l.id);
    });
    if light.effect.uses_colors() {
        colors(light, ui, model);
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
    if model.leds.len() < 2 {
        return;
    }
    if ui.checkbox(&mut each, "Use a different colour for each light").changed() {
        light.zones = if each { model.leds.iter().map(|l| (l.to_string(), light.color.clone())).collect() } else { Default::default() };
    }
    if !each {
        return;
    }
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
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
    let mut colors = light.colors(model.leds);
    // A keyboard gets a row of dots from its left to its right.
    if model.keyboard.is_some() {
        colors = vec![colors[0]; KEYBOARD_DOTS];
    }
    let Some(now) = frame(light.effect, &colors, &[], light.brightness, t) else { return };
    ui.horizontal(|ui| {
        if model.keyboard.is_some() {
            ui.spacing_mut().item_spacing.x = 4.0;
            for c in now {
                let (rect, _) = ui.allocate_exact_size(Vec2::splat(34.0), Sense::hover());
                ui.painter().rect_filled(rect, 6.0, rgb(c));
                ui.painter().rect_stroke(rect, 6.0, ui.visuals().widgets.inactive.bg_stroke, egui::StrokeKind::Inside);
            }
            return;
        }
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
