//! The Home page: a card for each device with what it does right now, and the profile in use.

use eframe::egui::{self, Color32, CornerRadius, Rect, RichText, Sense, Stroke};
use egui_phosphor::regular as icon;
use hidra_config::{Config, Effect};
use hidra_core::model::Kind;
use hidra_core::settings::{Control, Owner, EQUALIZER};
use hidra_core::ModelInfo;

use crate::{actions, batteries, theme, Page, SettingsApp};

const MIN_WIDTH: f32 = 280.0;
const MARGIN: f32 = 16.0;

/// One card.
pub(crate) struct Device {
    pub name: String,
    pub icon: &'static str,
    /// Where a click goes, with the mouse or keyboard to show there.
    page: Page,
    mouse: Option<usize>,
    pub lines: Vec<Line>,
    pub connected: bool,
}

pub(crate) enum Line {
    Text(String),
    Colours(String, Vec<Color32>),
    /// Percent and text.
    Battery(u8, String),
}

/// The protocol in brackets only matters to developers.
pub(crate) fn short(name: &str) -> &str {
    name.split(" (").next().unwrap_or(name)
}

fn same(a: &str, b: &str) -> bool {
    short(a).trim().eq_ignore_ascii_case(short(b).trim())
}

pub fn effect_name(e: Effect) -> &'static str {
    match e {
        Effect::Own => "Its own lights",
        Effect::Off => "Lights off",
        Effect::Static => "Steady colour",
        Effect::Breathing => "Breathing",
        Effect::Cycle => "Colour cycle",
        Effect::Rainbow => "Rainbow",
        Effect::Music => "Music",
        Effect::Screen => "Screen colours",
    }
}

pub(crate) fn kind_icon(k: Kind) -> &'static str {
    match k {
        Kind::Mouse => icon::MOUSE,
        Kind::Keyboard => icon::KEYBOARD,
        Kind::Mousepad => icon::SQUARES_FOUR,
        Kind::Stand => icon::HEADPHONES,
        Kind::Headset => icon::HEADSET,
    }
}

/// From here on a battery is low, in percent.
pub(crate) const LOW: u8 = 35;

/// Red when nearly empty, yellow when low.
pub(crate) fn battery_colour(ui: &egui::Ui, percent: u8) -> Color32 {
    match percent {
        0..=15 => ui.visuals().error_fg_color,
        16..=LOW => ui.visuals().warn_fg_color,
        _ => theme::GOOD,
    }
}

/// The profile the tray app uses, by its place.
pub(crate) fn in_use(app: &SettingsApp) -> usize {
    let cfg = &app.cfg;
    let title = app.status.profile.as_deref().unwrap_or_default();
    (0..cfg.profiles.len()).find(|i| cfg.profile_title(*i) == title).unwrap_or(0)
}

fn model_lines(cfg: &Config, profile: usize, m: &ModelInfo) -> Vec<Line> {
    let mut lines = Vec::new();
    if !m.leds.is_empty() {
        let l = cfg.lighting_for(m);
        let colours = match l.effect {
            Effect::Static | Effect::Breathing => l.colors(m.leds).into_iter().map(|[r, g, b]| Color32::from_rgb(r, g, b)).collect(),
            Effect::Rainbow | Effect::Cycle => [[255, 0, 0], [255, 208, 0], [0, 255, 0], [0, 128, 255], [144, 0, 255]].map(|[r, g, b]| Color32::from_rgb(r, g, b)).to_vec(),
            Effect::Music => l.colors(m.leds).into_iter().map(|[r, g, b]| Color32::from_rgb(r, g, b)).collect(),
            Effect::Own | Effect::Off | Effect::Screen => Vec::new(),
        };
        let mut colours: Vec<Color32> = colours;
        colours.dedup();
        colours.truncate(8);
        lines.push(Line::Colours(format!("{}, {}%", effect_name(l.effect), l.brightness), colours));
    }
    if m.dpi_range.is_some() {
        let steps: Vec<_> = cfg.dpi.stages.iter().map(u16::to_string).collect();
        lines.push(Line::Text(format!("DPI {}", steps.join(" · "))));
    }
    if !m.buttons.is_empty() {
        let p = &cfg.profiles[profile];
        let bound = m.buttons.iter().filter(|b| p.binds.keys().any(|k| k.trim().eq_ignore_ascii_case(b))).count();
        let what = if m.keyboard.is_some() { "keys" } else { "buttons" };
        lines.push(Line::Text(match bound {
            0 => format!("All {what} as usual"),
            1 => format!("1 of its {what} has an action"),
            n => format!("{n} of its {what} have an action"),
        }));
    }
    lines
}

/// The card for a name, made if there is none.
fn find(name: &str, out: &mut Vec<Device>) -> usize {
    match out.iter().position(|d| same(&d.name, name)) {
        Some(i) => i,
        None => {
            out.push(Device { name: short(name).into(), icon: icon::DEVICES, page: Page::General, mouse: None, lines: Vec::new(), connected: true });
            out.len() - 1
        }
    }
}

pub(crate) fn devices(app: &SettingsApp) -> Vec<Device> {
    let profile = in_use(app);
    let cfg = app.cfg.with_profile(Some(profile));
    let mut out: Vec<Device> = Vec::new();
    for n in &app.status.devices {
        find(n, &mut out);
    }
    for (n, m) in app.mice.iter().enumerate() {
        let i = find(m.name, &mut out);
        let d = &mut out[i];
        d.icon = kind_icon(m.kind);
        d.mouse = Some(n);
        d.page = [(Page::Buttons, !m.buttons.is_empty()), (Page::Lighting, !m.leds.is_empty()), (Page::Dpi, m.dpi_range.is_some())].iter().find(|p| p.1).map_or(Page::General, |p| p.0);
        d.lines = model_lines(&cfg, profile, m);
    }
    for k in &app.devices {
        let i = find(&k.name, &mut out);
        let d = &mut out[i];
        if k.owner == Owner::Headset {
            d.icon = icon::HEADSET;
            d.page = Page::Headset;
        }
        let equalizer = k.settings.iter().find(|s| s.id == EQUALIZER).zip(k.now.get(EQUALIZER));
        if let Some((Control::Choice(c), v)) = equalizer.map(|(s, v)| (&s.control, v)) {
            if let Some((_, name)) = c.iter().find(|c| c.0 == *v) {
                d.lines.push(Line::Text(format!("Equalizer: {name}")));
            }
        }
    }
    let now = hidra_config::battery::now();
    for h in &app.batteries.batteries {
        let Some(last) = h.log.last() else { continue };
        let i = find(&h.name, &mut out);
        let d = &mut out[i];
        if let Some(k) = app.status.batteries.iter().find(|b| same(&b.name, &d.name)).and_then(|b| b.kind) {
            d.icon = kind_icon(k);
        }
        if d.page == Page::General {
            d.page = Page::Battery;
        }
        d.lines.insert(0, Line::Battery(h.estimate().unwrap_or(last.percent), batteries::brief(h, last, now)));
    }
    // What the tray app doesn't see now, if it says what it sees.
    if !app.status.devices.is_empty() {
        for d in &mut out {
            d.connected = app.status.devices.iter().any(|n| same(n, &d.name));
        }
        out.sort_by_key(|d| !d.connected);
    }
    out
}

pub fn show(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let profile = in_use(app);
    crate::title(ui, icon::HOUSE_SIMPLE, "Your devices");
    ui.horizontal(|ui| {
        ui.label(RichText::new("Profile in use:").weak());
        ui.label(RichText::new(app.cfg.profile_title(profile)).color(theme::ACCENT).family(theme::bold()));
    });
    ui.add_space(12.0);
    let list = devices(app);
    egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
        // Two cards side by side, or one in a narrow window.
        let columns = if ui.available_width() > 2.0 * MIN_WIDTH + 12.0 { 2.0 } else { 1.0 };
        let width = (ui.available_width() - 12.0 * (columns - 1.0)) / columns - 1.0;
        if list.is_empty() {
            theme::card(ui, |ui| {
                ui.label(RichText::new("No devices yet").family(theme::bold()));
                ui.label(RichText::new("Plug in a mouse, keyboard or headset. It shows here once Hidra finds it.").weak());
            });
        }
        let spacing = std::mem::replace(&mut ui.spacing_mut().item_spacing, [12.0, 12.0].into());
        for row in list.chunks(columns as usize) {
            // As high as the fullest one next to it needs.
            let height = row.iter().map(height).fold(0.0, f32::max);
            ui.horizontal(|ui| {
                for d in row {
                    if card(ui, d, [width, height]).clicked() {
                        app.page = d.page;
                        if let Some(m) = d.mouse {
                            app.mouse = m;
                        }
                    }
                }
            });
        }
        ui.spacing_mut().item_spacing = spacing;
        ui.add_space(4.0);
        switching(app, ui);
    });
}

fn height(d: &Device) -> f32 {
    let line = |l: &Line| if matches!(l, Line::Battery(..)) { 34.0 } else { 24.0 };
    let off = if d.connected { 0.0 } else { 22.0 };
    2.0 * MARGIN + 34.0 + off + d.lines.iter().map(line).sum::<f32>().max(24.0)
}

fn card(ui: &mut egui::Ui, d: &Device, size: [f32; 2]) -> egui::Response {
    let (rect, r) = ui.allocate_exact_size(size.into(), Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Settings of {}", d.name)));
    let v = ui.visuals();
    let stroke = if r.hovered() { Stroke::new(1.0, theme::ACCENT) } else { Stroke::new(1.0, v.widgets.noninteractive.bg_stroke.color) };
    ui.painter().rect(rect, CornerRadius::same(10), theme::card_fill(v.dark_mode), stroke, egui::StrokeKind::Inside);
    let inner = rect.shrink(MARGIN);
    let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).layout(egui::Layout::top_down(egui::Align::Min)));
    let ui = &mut ui;
    if !d.connected {
        ui.multiply_opacity(0.55);
    }
    // The card takes the click, not the text on it.
    ui.style_mut().interaction.selectable_labels = false;
    ui.spacing_mut().item_spacing = [8.0, 4.0].into();
    ui.spacing_mut().interact_size.y = 20.0;
    ui.horizontal(|ui| {
        ui.label(RichText::new(d.icon).size(22.0).color(theme::ACCENT));
        ui.add(egui::Label::new(RichText::new(&d.name).family(theme::bold())).truncate());
    });
    if !d.connected {
        ui.label(RichText::new("Not connected").small().weak());
    }
    ui.add_space(2.0);
    for line in &d.lines {
        match line {
            Line::Text(t) => drop(ui.add(egui::Label::new(RichText::new(t).weak()).truncate())),
            Line::Colours(t, colours) => {
                ui.horizontal(|ui| {
                    for c in colours {
                        let (dot, _) = ui.allocate_exact_size([12.0, 12.0].into(), Sense::hover());
                        ui.painter().circle(dot.center(), 6.0, *c, Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color));
                    }
                    ui.add(egui::Label::new(RichText::new(t).weak()).truncate());
                });
            }
            Line::Battery(p, t) => {
                let (bar, _) = ui.allocate_exact_size([inner.width(), 6.0].into(), Sense::hover());
                let colour = battery_colour(ui, *p);
                ui.painter().rect_filled(bar, 3.0, ui.visuals().widgets.inactive.bg_fill);
                ui.painter().rect_filled(Rect::from_min_size(bar.min, [bar.width() * f32::from(*p) / 100.0, bar.height()].into()), 3.0, colour);
                ui.add(egui::Label::new(RichText::new(t).weak()).truncate());
            }
        }
    }
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// How to switch, so that people find it.
fn switching(app: &mut SettingsApp, ui: &mut egui::Ui) {
    let cfg = &app.cfg;
    let mut ways: Vec<(String, String)> = cfg.hotkeys.iter().map(|(k, a)| (actions::describe(k), actions::describe(a))).collect();
    for p in &cfg.profiles {
        for (b, a) in &p.binds {
            if a.trim().get(..8).is_some_and(|s| s.eq_ignore_ascii_case("profile:")) || a.trim().get(..10).is_some_and(|s| s.eq_ignore_ascii_case("equalizer:")) {
                ways.push((b.clone(), actions::describe(a)));
            }
        }
    }
    ways.sort();
    ways.dedup();
    let mut go = false;
    theme::card(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(RichText::new(icon::ARROWS_LEFT_RIGHT).size(18.0).color(theme::ACCENT));
            ui.label(RichText::new("Quick switching").family(theme::bold()));
        });
        if ways.is_empty() {
            ui.label(RichText::new("Give a button or a hotkey the job of switching the profile or the equalizer, and it shows here.").weak());
        } else {
            egui::Grid::new("ways").num_columns(2).spacing([20.0, 4.0]).show(ui, |ui| {
                for (how, what) in ways.iter().take(6) {
                    ui.label(how);
                    ui.label(RichText::new(what).weak());
                    ui.end_row();
                }
            });
        }
        go = ui.link("Set up hotkeys").clicked();
    });
    if go {
        app.page = Page::Hotkeys;
    }
}
