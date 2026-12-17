//! The quick panel: a small window next to the tray icon with the batteries, and the profile,
//! equalizer and DPI step to switch to. The tray app does the switching; this only asks.

use eframe::egui::{self, Rect, RichText, Sense, Stroke};
use egui_phosphor::regular as icon;
use hidra_config::request::{self, Request};
use hidra_core::settings::{Control, EQUALIZER};

use crate::home::{self, Line};
use crate::{theme, SettingsApp};

pub const TITLE: &str = "Hidra panel";
const WIDTH: f32 = 340.0;
/// Seconds between looks at what the tray app saw.
const LOOK: f64 = 2.0;

pub struct Panel {
    app: SettingsApp,
    /// Where the tray icon was clicked, in pixels.
    at: Option<[f32; 2]>,
    /// The size it was put in place for.
    placed: Option<egui::Vec2>,
    focused: bool,
    looked: f64,
    /// What was chosen here, until the tray app says so too.
    equalizer: Option<String>,
    dpi: Option<usize>,
    /// Where requests go; tests use their own.
    requests: std::path::PathBuf,
    /// Opens the settings window.
    open: Box<dyn Fn()>,
    error: Option<String>,
}

impl Panel {
    pub fn new(app: SettingsApp, at: Option<[f32; 2]>) -> Self {
        let open = || {
            if let Ok(exe) = std::env::current_exe() {
                let _ = std::process::Command::new(exe).spawn();
            }
        };
        Self { app, at, placed: None, focused: false, looked: -LOOK, equalizer: None, dpi: hidra_config::load_dpi_stage(), requests: request::path(), open: Box::new(open), error: None }
    }

    /// For tests: requests go to this file, and nothing opens.
    pub fn sending_to(mut self, path: std::path::PathBuf) -> Self {
        self.requests = path;
        self.open = Box::new(|| {});
        self.looked = f64::INFINITY;
        self.dpi = None;
        self
    }

    fn ask(&mut self, r: &Request) {
        self.error = request::send(&self.requests, r).err().map(|e| format!("Hidra didn't get that: {e}"));
    }

    pub fn show(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        let now = ctx.input(|i| i.time);
        if now - self.looked >= LOOK {
            self.looked = now;
            self.app.look_for_devices();
            if let Ok(cfg) = hidra_config::load_from(&self.app.path) {
                self.app.cfg = cfg;
            }
            self.dpi = hidra_config::load_dpi_stage().or(self.dpi);
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOK));
        // Gone when someone clicks elsewhere, or presses Escape.
        let focused = ctx.input(|i| i.viewport().focused).unwrap_or(false);
        if (self.focused && !focused) || ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
        self.focused |= focused;

        let used = ui
            .scope(|ui| {
                ui.set_width(WIDTH - 32.0);
                self.contents(ui);
            })
            .response
            .rect;
        self.place(&ctx, egui::vec2(WIDTH, used.height() + 32.0));
    }

    /// Next to the tray icon: above it at the bottom of the screen, below it at the top.
    fn place(&mut self, ctx: &egui::Context, size: egui::Vec2) {
        if self.placed.is_some_and(|p| (p - size).length() < 1.0) {
            return;
        }
        self.placed = Some(size);
        ctx.send_viewport_cmd(egui::ViewportCommand::InnerSize(size));
        let (screen, scale) = ctx.input(|i| (i.viewport().monitor_size, i.viewport().native_pixels_per_point.unwrap_or(1.0)));
        if let (Some([x, y]), Some(screen)) = (self.at, screen) {
            let (x, y) = (x / scale, y / scale);
            let left = (x - size.x / 2.0).clamp(8.0, (screen.x - size.x - 8.0).max(8.0));
            let top = if y > screen.y / 2.0 { y - size.y - 16.0 } else { y + 16.0 };
            ctx.send_viewport_cmd(egui::ViewportCommand::OuterPosition(egui::pos2(left, top.clamp(8.0, (screen.y - size.y - 8.0).max(8.0)))));
        }
        ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
        ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    }

    fn contents(&mut self, ui: &mut egui::Ui) {
        ui.style_mut().interaction.selectable_labels = false;
        ui.horizontal(|ui| {
            ui.label(RichText::new("Hidra").size(18.0).family(theme::bold()));
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                let b = ui.add(egui::Button::new(format!("{}  Settings", icon::GEAR_SIX)));
                if b.clicked() {
                    (self.open)();
                    ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                }
            });
        });
        ui.add_space(4.0);
        let list = home::devices(&self.app);
        if list.is_empty() {
            ui.label(RichText::new("No devices yet. They show here once Hidra finds them.").weak());
        }
        for d in list.iter().filter(|d| d.connected) {
            device(ui, d);
        }
        self.profiles(ui);
        self.equalizer(ui);
        self.dpi(ui);
        if let Some(e) = &self.error {
            ui.colored_label(ui.visuals().error_fg_color, e);
        }
    }

    fn profiles(&mut self, ui: &mut egui::Ui) {
        let cfg = &self.app.cfg;
        if cfg.profiles.len() < 2 {
            return;
        }
        let now = home::in_use(&self.app);
        let titles: Vec<String> = (0..cfg.profiles.len()).map(|i| cfg.profile_title(i)).collect();
        if let Some(i) = choices(ui, icon::CARDS, "Profile", &titles, Some(now)) {
            self.ask(&Request::Profile { index: i });
            self.app.status.profile = Some(titles[i].clone());
        }
    }

    fn equalizer(&mut self, ui: &mut egui::Ui) {
        let found = self.app.devices.iter().find_map(|k| {
            let s = k.settings.iter().find(|s| s.id == EQUALIZER && s.quick)?;
            let Control::Choice(c) = &s.control else { return None };
            let now = k.now.get(EQUALIZER).and_then(|v| c.iter().find(|p| p.0 == *v)).map(|p| p.1.clone());
            Some((c.iter().map(|p| p.1.clone()).collect::<Vec<_>>(), now))
        });
        let Some((names, now)) = found else { return };
        let now = self.equalizer.clone().or(now);
        if let Some(i) = choices(ui, icon::EQUALIZER, "Equalizer", &names, names.iter().position(|n| Some(n) == now.as_ref())) {
            self.ask(&Request::Equalizer { name: names[i].clone() });
            self.equalizer = Some(names[i].clone());
        }
    }

    fn dpi(&mut self, ui: &mut egui::Ui) {
        if !self.app.mice.iter().any(|m| m.dpi_range.is_some()) {
            return;
        }
        let cfg = self.app.cfg.with_profile(Some(home::in_use(&self.app)));
        let steps: Vec<String> = cfg.dpi.stages.iter().map(u16::to_string).collect();
        if let Some(i) = choices(ui, icon::GAUGE, "DPI", &steps, self.dpi.filter(|d| *d < steps.len())) {
            self.ask(&Request::Dpi { step: i });
            self.dpi = Some(i);
        }
    }
}

fn device(ui: &mut egui::Ui, d: &home::Device) {
    theme::card(ui, |ui| {
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.horizontal(|ui| {
            ui.label(RichText::new(d.icon).size(20.0).color(theme::ACCENT));
            ui.add(egui::Label::new(RichText::new(&d.name).family(theme::bold())).truncate());
        });
        let battery = d.lines.iter().find_map(|l| if let Line::Battery(p, t) = l { Some((*p, t)) } else { None });
        match battery {
            Some((p, text)) => {
                let (bar, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 6.0), Sense::hover());
                ui.painter().rect_filled(bar, 3.0, ui.visuals().widgets.inactive.bg_fill);
                let fill = Rect::from_min_size(bar.min, egui::vec2(bar.width() * f32::from(p) / 100.0, bar.height()));
                ui.painter().rect_filled(fill, 3.0, home::battery_colour(ui, p));
                ui.add(egui::Label::new(RichText::new(text).weak()).truncate());
            }
            None => {
                let first = d.lines.iter().find_map(|l| if let Line::Text(t) | Line::Colours(t, _) = l { Some(t) } else { None });
                if let Some(t) = first {
                    ui.add(egui::Label::new(RichText::new(t).weak()).truncate());
                }
            }
        }
    });
}

/// A row of buttons, one of them chosen. Returns the one clicked, if it wasn't chosen.
fn choices(ui: &mut egui::Ui, icon: &str, title: &str, names: &[String], now: Option<usize>) -> Option<usize> {
    let mut picked = None;
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new(icon).color(theme::ACCENT));
        ui.label(RichText::new(title).family(theme::bold()));
    });
    ui.horizontal_wrapped(|ui| {
        for (i, n) in names.iter().enumerate() {
            let on = now == Some(i);
            let b = ui.add(egui::Button::new(n).selected(on).stroke(if on { Stroke::NONE } else { ui.visuals().widgets.inactive.bg_stroke }));
            let b = b.on_hover_text(format!("{title}: {n}"));
            if b.clicked() && !on {
                picked = Some(i);
            }
        }
    });
    picked
}
