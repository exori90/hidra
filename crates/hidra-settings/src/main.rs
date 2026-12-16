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
    let mut error = None;
    if std::env::args().any(|a| a == "--install-update") {
        match hidra_update::install() {
            Ok(()) => return Ok(()),
            Err(e) => error = Some(e),
        }
    }
    if !platform::only_window() {
        return Ok(());
    }
    #[cfg(windows)]
    hidra_config::set_app_id();
    #[cfg(windows)]
    hidra_config::crash::install("hidra-settings.exe", env!("CARGO_PKG_VERSION"), || {});
    hidra_config::migrate();
    const ICON: u32 = 64;
    let icon = egui::IconData { rgba: hidra_core::icon::app_icon(ICON), width: ICON, height: ICON };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(TITLE).with_icon(icon).with_inner_size([980.0, 720.0]).with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "hidra-settings",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::open(hidra_config::config_path()).with_tray_check().with_welcome().with_error(error)))
        }),
    )
}
