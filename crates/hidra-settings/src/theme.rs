//! Look of the window: Windows' own font, roomy spacing, one accent colour.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(0x2B, 0x74, 0xD6);
/// A full battery.
pub const GOOD: Color32 = Color32::from_rgb(0x3F, 0xA9, 0x5A);

/// Family for headings; falls back to the normal font.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

/// The background of a card, one step off the panel.
pub fn card_fill(dark: bool) -> Color32 {
    if dark { Color32::from_gray(35) } else { Color32::WHITE }
}

/// Text that does something when clicked.
pub fn link_colour(dark: bool) -> Color32 {
    if dark { Color32::from_rgb(0x74, 0xB0, 0xF8) } else { Color32::from_rgb(0x1C, 0x5F, 0xB8) }
}

/// A tick box that is easy to see, blue when it is on.
pub fn check(ui: &mut egui::Ui, on: &mut bool, text: impl Into<String>) -> egui::Response {
    let text = egui::RichText::new(text).color(ui.visuals().text_color());
    let blue = *on;
    ui.scope(|ui| {
        if blue {
            fill_blue(ui);
        }
        ui.checkbox(on, text)
    })
    .inner
}

/// One of several choices, blue when it is the one.
pub fn radio<T: PartialEq>(ui: &mut egui::Ui, now: &mut T, value: T, text: &str) -> egui::Response {
    let text = egui::RichText::new(text).color(ui.visuals().text_color());
    ui.scope(|ui| {
        if *now == value {
            fill_blue(ui);
        }
        ui.radio_value(now, value, text)
    })
    .inner
}

fn fill_blue(ui: &mut egui::Ui) {
    let w = &mut ui.visuals_mut().widgets;
    for w in [&mut w.inactive, &mut w.hovered, &mut w.active] {
        w.bg_fill = ACCENT;
        w.bg_stroke = Stroke::new(1.0, ACCENT);
        w.fg_stroke = Stroke::new(2.0, Color32::WHITE);
    }
}

/// A button that adds something or opens something, next to others that choose.
pub fn quiet<'a>(ui: &egui::Ui, text: &str) -> egui::Button<'a> {
    egui::Button::new(egui::RichText::new(text).color(link_colour(ui.visuals().dark_mode))).frame_when_inactive(false)
}

/// The button most people want in a dialog.
pub fn primary<'a>(text: &str) -> egui::Button<'a> {
    egui::Button::new(egui::RichText::new(text).color(Color32::WHITE)).fill(ACCENT)
}

/// A small square button with only an icon. Its name is for screen readers and the tooltip.
pub fn icon_button(ui: &mut egui::Ui, icon: &str, name: &str, enabled: bool) -> egui::Response {
    let b = egui::Button::new(egui::RichText::new(icon).size(16.0)).min_size(Vec2::splat(30.0)).frame_when_inactive(false);
    let r = ui.scope(|ui| {
        ui.spacing_mut().button_padding.x = 7.0;
        ui.add_enabled(enabled, b)
    });
    let r = r.inner;
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, name));
    r.on_hover_text(name)
}

/// A dialog in front of the window.
pub fn dialog<R>(ui: &egui::Ui, id: &'static str, add: impl FnOnce(&mut egui::Ui) -> R) -> egui::ModalResponse<R> {
    let frame = egui::Frame::popup(ui.style()).inner_margin(20).corner_radius(12);
    egui::Modal::new(egui::Id::unique(id)).frame(frame).show(ui.ctx(), add)
}

/// A group of things that belong together.
pub fn card<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    let v = ui.visuals();
    let frame = egui::Frame::new().fill(card_fill(v.dark_mode)).stroke(Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color)).corner_radius(10).inner_margin(16);
    let r = frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui)
    });
    ui.add_space(10.0);
    r.inner
}

/// A card with an icon, a title and a line of help.
pub fn section<R>(ui: &mut egui::Ui, icon: &str, title: &str, help: &str, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new(icon).size(18.0).color(ACCENT));
            ui.label(egui::RichText::new(title).family(bold()));
        });
        if !help.is_empty() {
            ui.label(egui::RichText::new(help).small().weak());
        }
        ui.add_space(4.0);
        add(ui)
    })
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
    // The icons, in every text.
    egui_phosphor::add_to_fonts(&mut fonts, egui_phosphor::Variant::Regular);
    let mut bold_family = fonts.families[&FontFamily::Proportional].clone();
    for (name, file) in [("segoe", "segoeui.ttf"), ("segoe-bold", "seguisb.ttf")] {
        let dir = std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into());
        let Ok(bytes) = std::fs::read(std::path::Path::new(&dir).join("Fonts").join(file)) else { continue };
        fonts.font_data.insert(name.into(), Arc::new(FontData::from_owned(bytes)));
        if name == "segoe" {
            fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, name.into());
        }
        bold_family.insert(0, name.into());
    }
    fonts.families.insert(bold(), bold_family);
    ctx.set_fonts(fonts);

    for theme in [Theme::Dark, Theme::Light] {
        ctx.style_mut_of(theme, |s| style(s, theme == Theme::Dark));
    }
}

fn style(s: &mut egui::Style, dark: bool) {
    s.text_styles = [
        (TextStyle::Heading, FontId::new(22.0, bold())),
        (TextStyle::Body, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Button, FontId::new(15.0, FontFamily::Proportional)),
        (TextStyle::Small, FontId::new(12.5, FontFamily::Proportional)),
        (TextStyle::Monospace, FontId::new(14.0, FontFamily::Monospace)),
    ]
    .into();
    s.spacing.item_spacing = Vec2::new(8.0, 8.0);
    s.spacing.button_padding = Vec2::new(12.0, 6.0);
    s.spacing.interact_size.y = 30.0;
    s.spacing.slider_width = 260.0;
    s.spacing.icon_width = 18.0;
    s.spacing.icon_width_inner = 10.0;
    s.spacing.icon_spacing = 8.0;

    let g = Color32::from_gray;
    let (panel, card, hover, line, weak, text) =
        if dark { (g(28), g(43), g(54), g(62), g(165), g(235)) } else { (g(246), g(255), g(236), g(214), g(95), g(25)) };
    let v = &mut s.visuals;
    v.panel_fill = panel;
    v.window_fill = panel;
    v.weak_text_color = Some(weak);
    v.error_fg_color = if dark { Color32::from_rgb(0xF2, 0x6D, 0x62) } else { Color32::from_rgb(0xC0, 0x2B, 0x22) };
    v.hyperlink_color = link_colour(dark);
    v.selection.bg_fill = ACCENT;
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    for (w, fill) in [
        (&mut v.widgets.noninteractive, panel),
        (&mut v.widgets.inactive, card),
        (&mut v.widgets.hovered, hover),
        (&mut v.widgets.active, hover),
        (&mut v.widgets.open, hover),
    ] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.bg_stroke = Stroke::new(1.0, line);
        w.fg_stroke = Stroke::new(1.0, text);
        w.corner_radius = CornerRadius::same(6);
        w.expansion = 0.0;
    }
    // Slider rails and checkboxes need to stand out from the panel.
    v.widgets.inactive.bg_fill = if dark { g(78) } else { line };
    v.slider_trailing_fill = true;
}
