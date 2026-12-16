//! corsair-settings: the settings window, opened from the tray.
//!
//! It only edits the config file. The tray app owns the devices, notices the
//! saved file and applies it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use corsair_settings::{platform, theme, SettingsApp, TITLE};
use eframe::egui;

fn main() -> eframe::Result {
    if platform::focus_existing(TITLE) {
        return Ok(());
    }
    const ICON: u32 = 64;
    let icon = egui::IconData { rgba: corsair_core::icon::app_icon(ICON), width: ICON, height: ICON };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_title(TITLE).with_icon(icon).with_inner_size([980.0, 720.0]).with_min_inner_size([900.0, 560.0]),
        ..Default::default()
    };
    eframe::run_native(
        "corsair-settings",
        options,
        Box::new(|cc| {
            theme::apply(&cc.egui_ctx);
            Ok(Box::new(SettingsApp::open(corsair_config::config_path()).with_tray_check()))
        }),
    )
}
