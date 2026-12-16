//! corsair-settings: the settings window, opened from the tray menu.
//!
//! It only edits the config file. The tray app owns the devices, notices the
//! saved file and applies it.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Mouse buttons and settings")
            .with_inner_size([780.0, 660.0])
            .with_min_inner_size([620.0, 420.0]),
        ..Default::default()
    };
    eframe::run_native(
        "corsair-settings",
        options,
        Box::new(|_| Ok(Box::new(corsair_settings::SettingsApp::open(corsair_config::config_path())))),
    )
}
