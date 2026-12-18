//! The widget: a small window on top of the others with the batteries, the profile and so on.
//! The tray app starts it when the rules say so; it closes by itself when they don't.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{self, pos2, vec2, Color32, FontFamily, FontId, Galley, Pos2, Rect, Sense, Stroke, Vec2, ViewportCommand};
use egui_phosphor::regular as icon;
use hidra_config::status::{self, Battery, Status};
use hidra_config::widget::{self, Place, Size, WidgetConfig};
use hidra_config::{battery, window};

use crate::{home, platform, theme};

/// Seconds between looks at the settings and at what the tray app sees.
const LOOK: f64 = 1.0;
/// How often to ask for a place before living with the one the system gives.
const TRIES: u8 = 5;
/// Looks without a move after which nobody holds it any more.
const STILL: u8 = 10;
/// Space from the corner of the screen to start with: above the taskbar.
const START: Vec2 = vec2(16.0, 64.0);

pub struct Widget {
    config: PathBuf,
    cfg: WidgetConfig,
    status: Status,
    looked: f64,
    place: Option<Place>,
    /// Where the window should be, in pixels, and how often we asked for that.
    target: Option<([f32; 2], u8)>,
    shown: bool,
    /// The size we asked for, in pixels.
    sized: Option<Vec2>,
    /// Someone is moving it: where it was at the last look, and for how many looks.
    moved: Option<([f32; 2], u8)>,
    /// Where the button went down, until it moves.
    pressed: Option<egui::Pos2>,
    /// Where in the window it was taken, in pixels, if we move it and not the system.
    grabbed: Option<[f32; 2]>,
    /// A finger moves it, and the system's pointer is somewhere else.
    touched: bool,
    locked: bool,
}

impl Widget {
    pub fn new(config: PathBuf) -> Self {
        Self { config, cfg: WidgetConfig::default(), status: Status::default(), looked: -LOOK, place: None, target: None, shown: false, sized: None, moved: None, pressed: None, grabbed: None, touched: false, locked: false }
    }

    /// Read everything again. False if it is time to close.
    fn look(&mut self) -> bool {
        // A file that is being edited may not be readable just now.
        if let Ok(c) = hidra_config::load_from(&self.config) {
            self.cfg = c.widget;
        }
        self.status = status::load(&status::path());
        if self.moved.is_none() {
            let place = widget::load_place(&widget::place_path());
            if place != self.place {
                self.place = place;
                self.target = None;
            }
        }
        platform::tray_running() && self.cfg.shows(&self.status, battery::now())
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOK));
        if now - self.looked >= LOOK {
            self.looked = now;
            if !self.look() {
                ctx.send_viewport_cmd(ViewportCommand::Close);
                return;
            }
            if self.shown {
                platform::style_widget();
            }
            self.keep_place(&ctx);
        }

        let placing = self.status.placing(battery::now());
        let locked = self.cfg.locked && !placing;
        // It shows that it can be taken.
        let lit = placing || (!locked && (self.moved.is_some() || ctx.input(|i| i.pointer.has_pointer())));
        let used = contents(ui, &self.cfg, &self.status, lit).rect;
        if locked != self.locked {
            self.locked = locked;
            ctx.send_viewport_cmd(ViewportCommand::MousePassthrough(locked));
        }
        if !locked {
            let r = ui.interact(used, ui.scope_id().with("move"), Sense::click()).on_hover_cursor(egui::CursorIcon::Grab);
            if r.double_clicked() {
                open_settings();
            }
            self.start_move(&ctx);
            if let Some(g) = self.grabbed {
                self.follow(&ctx, g);
            }
        }
        self.put(&ctx, used.size());
    }

    /// Start once someone holds the button and moves. All of the window is for that.
    fn start_move(&mut self, ctx: &egui::Context) {
        let press = |e: &egui::Event| match e {
            egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } => Some(pressed.then_some(*pos)),
            _ => None,
        };
        if let Some(p) = ctx.input(|i| i.events.iter().rev().find_map(press)) {
            self.pressed = p;
        }
        let far = |p: egui::Pos2| last_pos(ctx).is_some_and(|q| (q - p).length() > 4.0);
        if !self.pressed.is_some_and(far) {
            return;
        }
        self.pressed = None;
        let Some(at) = corner(ctx) else { return };
        self.moved = Some((at, 0));
        if cfg!(windows) || platform::pointer().is_some() {
            // Windows would bring it to the front, away from the game, and not every window
            // manager on Linux moves a window of this kind.
            let ppp = ctx.pixels_per_point();
            let seen = last_pos(ctx).map(|p| [at[0] + p.x * ppp, at[1] + p.y * ppp]);
            // Where the pointer was a moment ago is near enough.
            let close = |p: [f32; 2], q: [f32; 2]| (p[0] - q[0]).abs().max((p[1] - q[1]).abs()) < 100.0;
            self.touched = !platform::pointer().zip(seen).is_some_and(|(p, q)| close(p, q));
            self.grabbed = self.pointer(ctx).map(|p| [p[0] - at[0], p[1] - at[1]]);
        } else {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag);
        }
    }

    /// Where the pointer or finger is on the screen, in pixels.
    fn pointer(&self, ctx: &egui::Context) -> Option<[f32; 2]> {
        if !self.touched {
            return platform::pointer();
        }
        let (c, p, ppp) = (corner(ctx)?, last_pos(ctx)?, ctx.pixels_per_point());
        Some([c[0] + p.x * ppp, c[1] + p.y * ppp])
    }

    /// Keep it under the pointer until the button is let go.
    fn follow(&mut self, ctx: &egui::Context, grabbed: [f32; 2]) {
        if !ctx.input(|i| i.pointer.any_down()) {
            self.grabbed = None;
            return;
        }
        if !ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::PointerMoved(_)))) {
            return;
        }
        let Some(p) = self.pointer(ctx) else { return };
        let ppp = ctx.pixels_per_point();
        ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2((p[0] - grabbed[0]) / ppp, (p[1] - grabbed[1]) / ppp)));
    }

    /// Remember where someone has moved it, each time it stays there for a moment.
    fn keep_place(&mut self, ctx: &egui::Context) {
        let (Some((before, still)), Some(at)) = (self.moved, corner(ctx)) else { return };
        if !near(before, at) {
            self.moved = Some((at, 0));
            return;
        }
        // Not every system tells us when the button is let go.
        let held = ctx.input(|i| i.pointer.any_down()) && still < STILL;
        self.moved = held.then_some((at, still + 1));
        if self.target.is_some_and(|(t, _)| near(t, at)) {
            return;
        }
        let ppp = ctx.pixels_per_point();
        let (size, screen) = ctx.input(|i| (i.viewport().outer_rect.map(|r| r.size() * ppp), i.viewport().monitor_size.map(|m| m * ppp)));
        let (Some(size), Some(screen)) = (size, screen) else { return };
        let place = Place::of(at, size.into(), screen.into());
        if let Err(e) = widget::save_place(&widget::place_path(), &place) {
            eprintln!("{e}");
        }
        self.place = Some(place);
        self.target = Some((at, TRIES));
    }

    /// As large as what is in it, and where it belongs.
    fn put(&mut self, ctx: &egui::Context, size: Vec2) {
        let ppp = ctx.pixels_per_point();
        let screen = ctx.input(|i| i.viewport().monitor_size);
        let size = size.ceil();
        if self.sized.replace(size * ppp) != Some(size * ppp) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
        }
        if self.moved.is_none() {
            let place = self.place.filter(|p| platform::on_a_screen(p.corner([8.0, 8.0])));
            let want = match (place, screen) {
                (Some(p), _) => Some(p.corner((size * ppp).into())),
                (None, Some(s)) => Some(((s - size - START) * ppp).into()),
                (None, None) => None,
            };
            if let Some(want) = want {
                let tries = self.target.filter(|(t, _)| near(*t, want)).map_or(0, |(_, n)| n);
                let there = corner(ctx).is_some_and(|c| near(c, want));
                if !there && tries < TRIES {
                    // In points of the screen it is on now, which may not be the one it goes to.
                    ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(want[0] / ppp, want[1] / ppp)));
                    ctx.request_repaint();
                }
                self.target = Some((want, if there { tries } else { tries.saturating_add(1).min(TRIES) }));
            }
        }
        if !self.shown {
            self.shown = true;
            self.looked -= LOOK / 2.0;
            ctx.send_viewport_cmd(ViewportCommand::Visible(true));
        }
    }
}

fn near(a: [f32; 2], b: [f32; 2]) -> bool {
    (a[0] - b[0]).abs() < 2.0 && (a[1] - b[1]).abs() < 2.0
}

/// The upper left corner of the window, in pixels.
fn corner(ctx: &egui::Context) -> Option<[f32; 2]> {
    let ppp = ctx.pixels_per_point();
    ctx.input(|i| i.viewport().outer_rect).map(|r| [r.min.x * ppp, r.min.y * ppp])
}

/// Where the pointer was last, also if it has left the window since.
fn last_pos(ctx: &egui::Context) -> Option<egui::Pos2> {
    let moved = |e: &egui::Event| if let egui::Event::PointerMoved(p) = e { Some(*p) } else { None };
    ctx.input(|i| i.events.iter().rev().find_map(moved).or(i.pointer.latest_pos()))
}

fn open_settings() {
    if let Ok(exe) = hidra_config::own_exe() {
        let _ = window::open(&exe.to_string_lossy(), "");
    }
}

fn scale(size: Size) -> f32 {
    match size {
        Size::Small => 0.85,
        Size::Normal => 1.0,
        Size::Large => 1.35,
    }
}

/// With batteries it is at least this wide, so that the bars say something.
const WIDTH: f32 = 196.0;
/// Where longer names are cut off, and the profile and so on get a second line.
const MAX_WIDTH: f32 = 300.0;
const PAD: Vec2 = vec2(14.0, 12.0);
/// From the left edge of the icons to the names.
const INDENT: f32 = 28.0;
const BAR: f32 = 4.0;

/// The colours of the widget, and how to draw text that can be read over anything.
struct Ink {
    text: Color32,
    weak: Color32,
    icon: Color32,
    track: Color32,
    halo: Color32,
}

impl Ink {
    fn new(v: &egui::Visuals, opacity: u8) -> Self {
        let back = v.panel_fill;
        // The less background there is, the more each letter needs one of its own.
        let bare = (f32::from(100 - opacity.min(100)) / 60.0).min(1.0);
        let (text, part) = (v.text_color(), |alpha| v.text_color().gamma_multiply(alpha));
        Self { text, weak: v.weak_text_color().lerp_to_gamma(text, bare), icon: text.lerp_to_gamma(v.weak_text_color(), 0.3 * (1.0 - bare)), track: part(0.2), halo: back.gamma_multiply(0.7 * bare) }
    }

    fn draw(&self, p: &egui::Painter, at: Pos2, text: &Arc<Galley>, colour: Color32) {
        if self.halo.a() > 0 {
            for i in 0..16 {
                // Eight directions, close by and a little further.
                let by = Vec2::angled(std::f32::consts::FRAC_PI_4 * i as f32) * if i < 8 { 0.8 } else { 1.6 };
                p.galley_with_override_text_color(at + by, text.clone(), self.halo);
            }
        }
        p.galley_with_override_text_color(at, text.clone(), colour);
    }
}

fn capital(mut text: String) -> String {
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// A battery, laid out: how long it lasts, what is on the right, and its name below the
/// bar. Without the first, its name takes that place, or the bar does.
struct Row<'a> {
    battery: &'a Battery,
    icon: Arc<Galley>,
    main: Option<Arc<Galley>>,
    /// The first is something we don't know.
    unknown: bool,
    percent: Arc<Galley>,
    below: Option<Arc<Galley>>,
}

/// What the widget looks like. The settings show it too, to see what one gets. `lit`: it
/// can be moved now.
pub fn contents(ui: &mut egui::Ui, cfg: &WidgetConfig, s: &Status, lit: bool) -> egui::Response {
    let k = scale(cfg.size);
    let ink = Ink::new(ui.visuals(), cfg.opacity);
    let layout = |text: &str, size: f32, family: FontFamily| ui.painter().layout_no_wrap(text.into(), FontId::new(size * k, family), Color32::PLACEHOLDER);
    let normal = |text: &str, size| layout(text, size, FontFamily::Proportional);

    let mut said: Vec<String> = Vec::new();
    let rows: Vec<Row> = cfg
        .batteries(s)
        .filter(|_| cfg.batteries)
        .map(|b| {
            let name = home::short(&b.name);
            // It isn't running out while it charges.
            let time = match b.left {
                _ if b.charging => "Charging".into(),
                Some(left) => capital(battery::left_text(left)),
                None => "No estimate yet".into(),
            };
            let time = cfg.estimate.then_some(time);
            said.push(format!("{name} {}%{}", b.percent, time.as_ref().map(|t| format!(", {t}")).unwrap_or_default()));
            let called = cfg.names(b, s).then(|| name.to_string());
            let unknown = time.is_some() && b.left.is_none() && !b.charging;
            let (main, below) = if time.is_some() { (time, called) } else { (called, None) };
            let cut = |text: String, size: f32| {
                let mut job = egui::text::LayoutJob::simple_singleline(text, FontId::new(size * k, FontFamily::Proportional), Color32::PLACEHOLDER);
                job.wrap = egui::text::TextWrapping::truncate_at_width((MAX_WIDTH - 2.0 * PAD.x - INDENT - 70.0) * k);
                ui.painter().layout_job(job)
            };
            Row {
                battery: b,
                icon: normal(b.kind.map_or(icon::BATTERY_HIGH, home::kind_icon), 19.0),
                main: main.map(|t| cut(t, 14.0)),
                unknown,
                percent: layout(&if b.charging { format!("{} {}%", icon::LIGHTNING, b.percent) } else { format!("{}%", b.percent) }, 14.0, theme::bold()),
                below: below.map(|t| cut(t, 11.5)),
            }
        })
        .collect();

    let dpi = s.dpi.map(|d| format!("{d} DPI"));
    let facts = [(cfg.profile, icon::CARDS, &s.profile), (cfg.equalizer, icon::EQUALIZER, &s.equalizer), (cfg.dpi, icon::GAUGE, &dpi)];
    let mut facts: Vec<(Arc<Galley>, Arc<Galley>)> = facts
        .into_iter()
        .filter_map(|(on, icon, text)| Some((icon, text.as_ref().filter(|_| on)?)))
        .map(|(icon, text)| {
            said.push(text.clone());
            (normal(icon, 14.0), normal(text, 13.0))
        })
        .collect();
    if rows.is_empty() && facts.is_empty() {
        said.push("Nothing to show right now".into());
        facts.push((normal(icon::MOON, 14.0), normal("Nothing to show right now", 13.0)));
    }

    // How wide, then how high.
    let (pad, indent, bar) = (PAD * k, INDENT * k, BAR * k);
    let (between, near, line_gap) = (14.0 * k, 6.0 * k, 5.0 * k);
    let fact_width = |f: &(Arc<Galley>, Arc<Galley>)| f.0.size().x + near + f.1.size().x;
    let one_line = facts.iter().map(fact_width).sum::<f32>() + between * facts.len().saturating_sub(1) as f32;
    let widest_fact = facts.iter().map(fact_width).fold(0.0, f32::max);
    let least = if rows.is_empty() { 0.0 } else { WIDTH * k - 2.0 * pad.x };
    let inner = rows.iter().map(|r| indent + r.main.as_ref().map_or(0.0, |m| m.size().x).max(r.below.as_ref().map_or(0.0, |b| b.size().x)) + 16.0 * k + r.percent.size().x).fold(least, f32::max);
    let inner = inner.max(one_line.min(MAX_WIDTH * k - 2.0 * pad.x)).max(widest_fact);
    let row_height = |r: &Row| r.main.as_ref().map_or(r.percent.size().y, |m| m.size().y + 4.0 * k + bar) + r.below.as_ref().map_or(0.0, |b| 3.0 * k + b.size().y);
    let mut lines: Vec<Vec<_>> = Vec::new();
    let mut x = f32::INFINITY;
    for f in facts {
        let w = fact_width(&f);
        if x + w > inner + 0.5 {
            lines.push(Vec::new());
            x = 0.0;
        }
        x += w + between;
        lines.last_mut().expect("just added").push(f);
    }
    let fact_height = lines.iter().flatten().map(|f| f.1.size().y.max(f.0.size().y)).fold(0.0, f32::max);
    let row_gap = 11.0 * k;
    let rule = if rows.is_empty() || lines.is_empty() { 0.0 } else { 19.0 * k };
    let height = rows.iter().map(row_height).sum::<f32>() + row_gap * rows.len().saturating_sub(1) as f32 + rule + fact_height * lines.len() as f32 + line_gap * lines.len().saturating_sub(1) as f32;

    let (rect, r) = ui.allocate_exact_size((vec2(inner, height) + 2.0 * pad).ceil(), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, format!("Widget: {}", said.join(", "))));
    let v = ui.visuals();
    let fill = v.panel_fill.gamma_multiply(f32::from(cfg.opacity) / 100.0);
    let line = if lit { Stroke::new(1.5, theme::ACCENT) } else { Stroke::new(1.0, v.text_color().gamma_multiply(0.14)) };
    let p = ui.painter();
    p.rect(rect, 12.0 * k, fill, line, egui::StrokeKind::Inside);

    let (left, right) = (rect.left() + pad.x, rect.right() - pad.x);
    let mut y = rect.top() + pad.y;
    for r in &rows {
        let low = r.battery.percent <= home::LOW && !r.battery.charging;
        let colour = home::battery_colour(ui, r.battery.percent);
        let x = left + indent;
        let first = r.main.as_ref().map_or(r.percent.size().y, |m| m.size().y + 4.0 * k + bar);
        ink.draw(p, pos2(left, y + (first - r.icon.size().y) / 2.0), &r.icon, ink.icon);
        let strong = if r.battery.charging { theme::GOOD } else if low { colour } else { ink.text };
        let percent = right - r.percent.size().x;
        ink.draw(p, pos2(percent, y), &r.percent, strong);
        let track = match &r.main {
            Some(m) => {
                ink.draw(p, pos2(x, y), m, if r.unknown { ink.weak } else { ink.text });
                Rect::from_min_max(pos2(x, y + first - bar), pos2(right, y + first))
            }
            // All in one line.
            None => Rect::from_min_max(pos2(x, y + (first - bar) / 2.0), pos2(percent - 10.0 * k, y + (first + bar) / 2.0)),
        };
        p.rect_filled(track, bar / 2.0, ink.track);
        // Never less than a dot.
        let full = (track.width() * f32::from(r.battery.percent.min(100)) / 100.0).max(bar);
        p.rect_filled(Rect::from_min_size(track.min, vec2(full, bar)), bar / 2.0, if r.battery.charging { theme::GOOD } else { colour });
        y += first;
        if let Some(b) = &r.below {
            ink.draw(p, pos2(x, y + 3.0 * k), b, ink.weak);
            y += 3.0 * k + b.size().y;
        }
        y += row_gap;
    }
    if rule > 0.0 {
        y += rule / 2.0 - row_gap;
        p.hline(left..=right, y, Stroke::new(1.0, ink.track));
        y += rule / 2.0;
    }
    for facts in &lines {
        let mut x = left;
        for (icon, text) in facts {
            ink.draw(p, pos2(x, y + (fact_height - icon.size().y) / 2.0), icon, ink.icon);
            x += icon.size().x + near;
            ink.draw(p, pos2(x, y + (fact_height - text.size().y) / 2.0), text, ink.text);
            x += text.size().x + between;
        }
        y += fact_height + line_gap;
    }
    r
}
