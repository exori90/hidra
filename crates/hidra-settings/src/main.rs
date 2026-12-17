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
    // A click on the tray icon: the quick panel, as often as it is clicked.
    let args: Vec<String> = std::env::args().collect();
    if let Some(i) = args.iter().position(|a| a == "--panel") {
        let at = args.get(i + 1..i + 3).and_then(|xy| Some([xy[0].parse().ok()?, xy[1].parse().ok()?]));
        return panel(at);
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
