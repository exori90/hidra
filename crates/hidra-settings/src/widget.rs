//! The widget: a small window on top of the others with the batteries, the profile and so on.
//! The tray app starts it when the rules say so; it closes by itself when they don't.

use std::path::PathBuf;

use eframe::egui::{self, pos2, vec2, Color32, Rect, RichText, Sense, Stroke, Vec2, ViewportCommand};
use egui_phosphor::regular as icon;
use hidra_config::status::{self, Status};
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
            ctx.set_zoom_factor(zoom(self.cfg.size));
            if self.shown {
                platform::style_widget();
            }
            self.keep_place(&ctx);
        }

        let used = ui.scope(|ui| contents(ui, &self.cfg, &self.status)).response.rect;
        let locked = self.cfg.locked && !self.status.placing(battery::now());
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

fn zoom(size: Size) -> f32 {
    match size {
        Size::Small => 0.85,
        Size::Normal => 1.0,
        Size::Large => 1.35,
    }
}

/// What the widget looks like. The settings show it too, to see what one gets.
pub fn contents(ui: &mut egui::Ui, cfg: &WidgetConfig, s: &Status) {
    let fill = ui.visuals().panel_fill.to_opaque();
    let alpha = (u16::from(cfg.opacity) * 255 / 100) as u8;
    let fill = Color32::from_rgba_unmultiplied(fill.r(), fill.g(), fill.b(), alpha);
    let line = Stroke::new(1.0, ui.visuals().widgets.noninteractive.bg_stroke.color.gamma_multiply(f32::from(alpha) / 255.0));
    egui::Frame::new().fill(fill).stroke(line).corner_radius(10).inner_margin(egui::Margin::symmetric(12, 8)).show(ui, |ui| {
        ui.style_mut().interaction.selectable_labels = false;
        ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Extend);
        ui.spacing_mut().item_spacing = vec2(8.0, 4.0);
        ui.spacing_mut().interact_size.y = 18.0;
        let mut empty = true;
        ui.vertical(|ui| {
            let batteries: Vec<_> = cfg.batteries(s).filter(|_| cfg.batteries).collect();
            if !batteries.is_empty() {
                empty = false;
                egui::Grid::new("widget-batteries").num_columns(3).spacing([10.0, 4.0]).show(ui, |ui| {
                    for b in batteries {
                        ui.label(home::short(&b.name));
                        ui.horizontal(|ui| {
                            level(ui, b.percent);
                            ui.label(RichText::new(format!("{} %", b.percent)).family(theme::bold()));
                            if b.charging {
                                ui.label(RichText::new(icon::LIGHTNING).color(theme::GOOD));
                            }
                        });
                        if let Some(left) = b.left.filter(|_| cfg.time_left) {
                            ui.label(RichText::new(battery::left_text(left)).small().weak());
                        }
                        ui.end_row();
                    }
                });
            }
            let dpi = s.dpi.map(|d| format!("{d} DPI"));
            let rows = [(cfg.profile, icon::CARDS, &s.profile), (cfg.equalizer, icon::EQUALIZER, &s.equalizer), (cfg.dpi, icon::GAUGE, &dpi)];
            for (_, icon, text) in rows.into_iter().filter(|r| r.0) {
                let Some(text) = text else { continue };
                empty = false;
                ui.horizontal(|ui| {
                    ui.label(RichText::new(icon).color(theme::ACCENT));
                    ui.label(text);
                });
            }
            if empty {
                ui.label(RichText::new("Nothing to show right now").weak());
            }
        });
    });
}

/// A small bar that is as full as the battery.
fn level(ui: &mut egui::Ui, percent: u8) {
    let (bar, _) = ui.allocate_exact_size(vec2(48.0, 6.0), Sense::hover());
    ui.painter().rect_filled(bar, 3.0, ui.visuals().widgets.inactive.bg_fill);
    let fill = Rect::from_min_size(bar.min, vec2(bar.width() * f32::from(percent.min(100)) / 100.0, bar.height()));
    ui.painter().rect_filled(fill, 3.0, home::battery_colour(ui, percent));
}
