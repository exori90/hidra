//! The Battery page: how full each battery is, was over the last weeks, and how long it lasts.

use hidra_config::battery::{self, History, Stretch, DAY};
use eframe::egui::{self, pos2, Align2, Color32, Mesh, Rect, RichText, Sense, Shape, Stroke, TextStyle};

use crate::{theme, SettingsApp};

/// Name, seconds shown, seconds between two ticks, and what the left end is.
type Span = (&'static str, u64, u64, &'static str);
const SPANS: &[Span] = &[("Day", DAY, DAY / 4, "a day ago"), ("Week", 7 * DAY, DAY, "a week ago"), ("Month", 30 * DAY, 5 * DAY, "30 days ago")];
/// The tray app saves at least this often, with some time to spare.
const FRESH: u64 = 15 * 60;

#[derive(Default)]
pub struct State {
    pub batteries: Vec<History>,
    span: Option<usize>,
}

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    crate::heading(ui, "Battery", "How full your wireless devices were. Where the line stops, the device was off or Hidra didn't run.");
    let st = &mut app.batteries;
    let chosen = st.span.unwrap_or(1);
    ui.horizontal(|ui| {
        for (i, (name, ..)) in SPANS.iter().enumerate() {
            if ui.add(egui::Button::new(*name).selected(i == chosen)).clicked() {
                st.span = Some(i);
            }
        }
    });
    ui.add_space(8.0);
    let now = battery::now();
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        for h in &st.batteries {
            let Some(last) = h.log.last() else { continue };
            let icon = if last.charging { egui_phosphor::regular::BATTERY_CHARGING } else { egui_phosphor::regular::BATTERY_HIGH };
            theme::section(ui, icon, &h.name, "", |ui| {
                ui.label(RichText::new(summary(h, last, now)).weak());
                if h.estimate().is_some() {
                    ui.label(RichText::new(format!("~ is an estimate. It only tells its level in steps of {}%, so Hidra goes by how long earlier steps lasted.", h.step)).small().weak());
                }
                graph(ui, h, now, SPANS[chosen]);
            });
        }
    });
}

pub fn summary(h: &History, last: &Stretch, now: u64) -> String {
    let p = h.text(last.percent);
    let left = h.left().map(battery::left_text);
    match (now.saturating_sub(last.to), last.charging) {
        (0..=FRESH, true) => format!("{p}, charging"),
        (0..=FRESH, false) => match left {
            Some(l) => format!("{p}, {l}"),
            None => format!("{p}. How long it lasts shows here after some more use."),
        },
        (s, _) => format!("{p} when it was last on, {}{}", ago(s), left.map(|l| format!(", {l}")).unwrap_or_default()),
    }
}

/// The same in a few words.
pub fn brief(h: &History, last: &Stretch, now: u64) -> String {
    let p = h.text(last.percent);
    match (now.saturating_sub(last.to), last.charging) {
        (0..=FRESH, true) => format!("{p}, charging"),
        (0..=FRESH, false) => h.left().map_or(p.clone(), |l| format!("{p}, {}", battery::left_text(l))),
        (s, _) => format!("{p}, last on {}", ago(s)),
    }
}

fn ago(seconds: u64) -> String {
    let (n, unit) = match seconds {
        0..120 => return "just now".into(),
        120..7200 => (seconds / 60, "minutes"),
        7200..172_800 => (seconds / 3600, "hours"),
        _ => (seconds / DAY, "days"),
    };
    format!("{n} {unit} ago")
}

fn graph(ui: &mut egui::Ui, h: &History, now: u64, (_, span, tick, start): Span) {
    let (full, r) = ui.allocate_exact_size([ui.available_width().min(760.0), 150.0].into(), Sense::hover());
    let label = format!("Battery of {}", h.name);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, &label));
    // Room for "100%" on the left and the times below.
    let plot = Rect::from_min_max(full.min + egui::vec2(44.0, 8.0), full.max - egui::vec2(8.0, 22.0));
    let from = now.saturating_sub(span);
    let x = |t: u64| plot.left() + plot.width() * (t.max(from) - from) as f32 / span as f32;
    let y = |p: u8| plot.bottom() - plot.height() * f32::from(p) / 100.0;

    let v = ui.visuals();
    let (weak, line) = (v.weak_text_color(), Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color));
    let font = TextStyle::Small.resolve(ui.style());
    let paint = ui.painter();
    for p in [0, 50, 100] {
        paint.hline(plot.x_range(), y(p), line);
        paint.text(pos2(plot.left() - 8.0, y(p)), Align2::RIGHT_CENTER, format!("{p}%"), font.clone(), weak);
    }
    for t in (1..span / tick).map(|i| now - i * tick) {
        paint.vline(x(t), (plot.bottom() - 4.0)..=plot.bottom(), line);
    }
    paint.text(pos2(plot.left(), plot.bottom() + 5.0), Align2::LEFT_TOP, start, font.clone(), weak);
    paint.text(pos2(plot.right(), plot.bottom() + 5.0), Align2::RIGHT_TOP, "now", font, weak);

    let log: Vec<&Stretch> = h.log.iter().filter(|s| s.to >= from).collect();
    // One line for as long as it was on.
    for on in log.chunk_by(|a, b| a.to == b.from) {
        let mut points = Vec::new();
        for s in on {
            points.extend([pos2(x(s.from), y(s.percent)), pos2(x(s.to), y(s.percent))]);
        }
        let (first, last) = (points[0], points[points.len() - 1]);
        if last.x - first.x < 2.0 {
            // Too short for a line, and it has to show anyway.
            let dot = Rect::from_min_max(pos2(first.x - 1.0, first.y.min(last.y) - 1.0), pos2(first.x + 1.0, first.y.max(last.y) + 1.0));
            paint.rect_filled(dot, 0.0, theme::ACCENT);
        } else {
            let wash = Color32::from_rgba_unmultiplied(theme::ACCENT.r(), theme::ACCENT.g(), theme::ACCENT.b(), 26);
            // As one mesh, or there would be a seam at every step.
            let mut area = Mesh::default();
            for p in &points {
                area.colored_vertex(*p, wash);
                area.colored_vertex(pos2(p.x, plot.bottom()), wash);
            }
            for i in (0..points.len() as u32 - 1).map(|i| i * 2) {
                area.add_triangle(i, i + 1, i + 2);
                area.add_triangle(i + 1, i + 2, i + 3);
            }
            paint.add(area);
            paint.add(Shape::line(points, Stroke::new(2.0, theme::ACCENT)));
        }
    }

    let Some(mouse) = r.hover_pos().filter(|p| plot.x_range().contains(p.x)) else { return };
    let t = from + (f64::from((mouse.x - plot.left()) / plot.width()) * span as f64) as u64;
    // Within reach of the pointer, as a short time is only a pixel wide.
    let reach = (span as f32 * 4.0 / plot.width()) as u64;
    let far = |s: &Stretch| s.from.saturating_sub(t).max(t.saturating_sub(s.to));
    let near = log.iter().min_by_key(|s| far(s)).filter(|s| far(s) <= reach);
    paint.vline(mouse.x, plot.y_range(), Stroke::new(1.0, weak));
    let text = match near {
        Some(s) => {
            paint.circle(pos2(mouse.x, y(s.percent)), 4.0, theme::ACCENT, Stroke::new(2.0, ui.visuals().panel_fill));
            format!("{}%{}", s.percent, if s.charging { ", charging" } else { "" })
        }
        None => "Off".into(),
    };
    r.on_hover_ui_at_pointer(|ui| {
        ui.label(RichText::new(text).family(theme::bold()));
        ui.label(RichText::new(ago(now.saturating_sub(t))).small().weak());
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn says_what_it_knows() {
        let s = |to, percent, charging| Stretch { from: to - 100, to, percent, charging };
        let h = History { name: "Mouse".into(), step: 1, log: vec![s(1000, 40, false)] };
        assert_eq!(summary(&h, &h.log[0], 1100), "40%. How long it lasts shows here after some more use.");
        assert_eq!(summary(&h, &s(1000, 60, true), 1100), "60%, charging");
        assert_eq!(summary(&h, &h.log[0], 1000 + 3 * DAY), "40% when it was last on, 3 days ago");
        assert_eq!([1100, 1000 + 3 * DAY].map(|t| brief(&h, &h.log[0], t)), ["40%", "40%, last on 3 days ago"]);
        assert_eq!([60, 600, 7200, 2 * DAY].map(ago), ["just now", "10 minutes ago", "2 hours ago", "2 days ago"]);
    }
}
