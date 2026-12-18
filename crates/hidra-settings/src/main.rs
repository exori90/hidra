//! hidra-settings: the settings window, opened from the tray.
//!
//! It only edits the config file. The tray app owns the devices, notices the
//! saved file and applies it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use hidra_settings::{platform, theme, SettingsApp, TITLE};
use eframe::egui;

fn main() -> eframe::Result {
    // The tray app starts us like this, because checking a download is not a job
    // for a program with special rights.
    if std::env::args().any(|a| a == "--check-update") {
        std::process::exit(i32::from(hidra_update::check().is_err()));
    }
    // Before anything starts a thread.
    #[cfg(unix)]
    listen();
    let mut error = None;
    if std::env::args().any(|a| a == "--install-update") {
        match hidra_update::install() {
            Ok(()) => return Ok(()),
            Err(e) => error = Some(e),
        }
    }
    // A click on the tray icon: the quick panel, one at a time.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--panel") {
        #[cfg(windows)]
        if !hidra_config::window::claim_panel() {
            return Ok(());
        }
        let at = args.get(i + 1..i + 3).and_then(|xy| Some([xy[0].parse().ok()?, xy[1].parse().ok()?]));
        return panel(at);
    }
    if args.iter().any(|a| a == "--widget") {
        return if hidra_config::window::claim_widget() { widget() } else { Ok(()) };
    }
    if !platform::only_window() {
        return Ok(());
    }
    #[cfg(windows)]
    hidra_config::set_app_id();
    hidra_config::crash::install(if cfg!(windows) { "hidra-settings.exe" } else { "hidra-settings" }, env!("CARGO_PKG_VERSION"), || {});
    hidra_config::migrate();
    const ICON: u32 = 64;
    let icon = egui::IconData { rgba: hidra_core::icon::app_icon(ICON), width: ICON, height: ICON };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(TITLE).with_icon(icon).with_app_id("hidra").with_inner_size([980.0, 720.0]).with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "hidra-settings",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            #[cfg(unix)]
            let _ = WINDOW.set(cc.egui_ctx.clone());
            Ok(Box::new(SettingsApp::open(hidra_config::config_path()).with_tray_check().with_welcome().with_error(error)))
        }),
    )
}

fn panel(at: Option<[f32; 2]>) -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(hidra_settings::panel::TITLE)
            .with_app_id("hidra-panel")
            .with_inner_size([340.0, 200.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_always_on_top()
            .with_taskbar(false)
            // Shown once it is in its place.
            .with_visible(false),
        ..Default::default()
    };
    eframe::run_native(
        "hidra-panel",
        options,
        Box::new(move |cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(hidra_settings::panel::Panel::new(SettingsApp::open(hidra_config::config_path()), at)))
        }),
    )
}

/// The window library has no way to say this on X11. The window isn't shown yet.
#[cfg(target_os = "linux")]
fn never_focus(cc: &eframe::CreationContext) {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let id = match cc.window_handle().map(|h| h.as_raw()) {
        Ok(RawWindowHandle::Xlib(h)) => h.window as u32,
        Ok(RawWindowHandle::Xcb(h)) => h.window.get(),
        _ => return,
    };
    if let Err(e) = hidra_config::linux::desktop::never_focus(id) {
        eprintln!("the widget may take the keyboard: {e}");
    }
}

fn widget() -> eframe::Result {
    // Wayland lets no window choose its place or stay on top. X11 does, and desktops with
    // Wayland have it too.
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some_and(|d| !d.is_empty()) {
        std::env::remove_var("WAYLAND_DISPLAY");
        std::env::remove_var("WAYLAND_SOCKET");
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(hidra_config::window::WIDGET_TITLE)
            .with_app_id("hidra-widget")
            .with_inner_size([200.0, 60.0])
            .with_decorations(false)
            .with_resizable(false)
            .with_transparent(true)
            .with_has_shadow(false)
            .with_always_on_top()
            .with_taskbar(false)
            // A game keeps the keyboard.
            .with_window_type(egui::X11WindowType::Notification)
            .with_active(false)
            // Shown once it is in its place.
            .with_visible(false),
        #[cfg(target_os = "macos")]
        event_loop_builder: Some(Box::new(|b| {
            winit::platform::macos::EventLoopBuilderExtMacOS::with_activate_ignoring_other_apps(b, false);
        })),
        ..Default::default()
    };
    eframe::run_native(
        "hidra-widget",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            #[cfg(unix)]
            let _ = WINDOW.set(cc.egui_ctx.clone());
            #[cfg(target_os = "linux")]
            never_focus(cc);
            Ok(Box::new(hidra_settings::widget::Widget::new(hidra_config::config_path())))
        }),
    )
}

#[cfg(unix)]
static WINDOW: std::sync::OnceLock<egui::Context> = std::sync::OnceLock::new();

/// The tray app closes this window, and starting the settings again brings it to
/// the front. Both come as signals.
#[cfg(unix)]
fn listen() {
    use hidra_config::{unix::on_signals, window::SHOW};
    /// SIGTERM, SIGINT and SIGHUP.
    const END: [i32; 3] = [15, 2, 1];
    on_signals(&[END[0], END[1], END[2], SHOW], |signal| {
        if let Some(w) = WINDOW.get() {
            use egui::ViewportCommand::{Close, Focus, Minimized};
            let commands = if signal == SHOW { vec![Minimized(false), Focus] } else { vec![Close] };
            commands.into_iter().for_each(|c| w.send_viewport_cmd(c));
            w.request_repaint();
        }
        if END.contains(&signal) {
            // A hidden window doesn't draw, and so wouldn't see it. Changes are
            // saved a moment after they are made.
            std::thread::sleep(std::time::Duration::from_secs(3));
            std::process::exit(0);
        }
    });
}
