//! Look of the window: Windows' own font, roomy spacing, one accent colour.

use std::sync::Arc;

use eframe::egui::{self, Color32, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle, Theme, Vec2};

pub const ACCENT: Color32 = Color32::from_rgb(0x2F, 0x7D, 0xE1);

/// Family for headings; falls back to the normal font.
pub fn bold() -> FontFamily {
    FontFamily::Name("bold".into())
}

pub fn apply(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();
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

    let g = Color32::from_gray;
    let (panel, card, hover, line, weak, text) =
        if dark { (g(28), g(43), g(54), g(62), g(165), g(235)) } else { (g(246), g(255), g(236), g(214), g(95), g(25)) };
    let v = &mut s.visuals;
    v.panel_fill = panel;
    v.window_fill = panel;
    v.weak_text_color = Some(weak);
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
