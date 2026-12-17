//! The icon next to the clock and its menu. What they show is the same on every
//! system; drawing them is up to `tray_native.rs` and `tray_linux.rs`.

use crate::icon;

#[cfg(any(windows, target_os = "macos"))]
#[path = "tray_native.rs"]
mod imp;
#[cfg(target_os = "linux")]
#[path = "tray_linux.rs"]
mod imp;

pub use imp::Tray;

/// What someone chose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Settings,
    /// The quick panel, from a click at this place on the screen, in pixels.
    Panel(i32, i32),
    Autostart,
    Refresh,
    OpenConfig,
    OpenLog,
    Update,
    Quit,
}

pub const AUTOSTART: &str = if cfg!(windows) { "Start with Windows" } else { "Start at login" };

/// In the order of the menu.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct View {
    /// [`icon::SIZE`] squared, as red, green, blue and alpha.
    pub icon: Vec<u8>,
    pub tooltip: String,
    /// Text of the update item, if there is an update.
    pub update: Option<String>,
    pub lines: Vec<String>,
    pub autostart: bool,
}

/// A battery when there is one to show, else the app's own icon.
pub fn picture(lowest: Option<(u8, hidra_core::ChargeState)>, warn_at: u8) -> Vec<u8> {
    match lowest {
        Some((p, s)) => icon::battery_rgba(Some(p), Some(s), warn_at),
        None => hidra_core::icon::app_icon(icon::SIZE),
    }
}
