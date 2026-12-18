//! Finding the settings window from another process: the tray app closes it on
//! Quit, and a second settings program shows the first one's window instead of
//! opening its own.
//!
//! The window takes a moment to appear, so a mutex says whether the program is
//! there at all.

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND};
use windows_sys::Win32::System::Threading::{CreateMutexW, OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE};
use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};

pub const TITLE: &str = "Hidra settings";
pub const WIDGET_TITLE: &str = "Hidra widget";
/// The quick panel's title, as `hidra_settings::panel::TITLE` sets it.
pub const PANEL_TITLE: &str = "Hidra panel";
/// What winit calls its windows. Keeps a folder window of the same name out.
const CLASS: &str = "Window Class";
// Debug builds have their own, so that the tests run next to the installed app.
const MUTEX: &str = if cfg!(debug_assertions) { "Local\\hidra-settings-single-instance-debug" } else { "Local\\hidra-settings-single-instance" };
const WIDGET_MUTEX: &str = if cfg!(debug_assertions) { "Local\\hidra-widget-single-instance-debug" } else { "Local\\hidra-widget-single-instance" };
const PANEL_MUTEX: &str = if cfg!(debug_assertions) { "Local\\hidra-panel-single-instance-debug" } else { "Local\\hidra-panel-single-instance" };

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Become the one settings program. False if there is one already.
pub fn claim() -> bool {
    claim_name(MUTEX)
}

/// Become the one widget. False if there is one already.
pub fn claim_widget() -> bool {
    claim_name(WIDGET_MUTEX)
}

/// Become the one quick panel. The newest click wins: a panel that is already
/// there, maybe one that never got the keyboard and so never closes by itself,
/// is closed first. False if another new panel got there first.
pub fn claim_panel() -> bool {
    if claim_name(PANEL_MUTEX) {
        return true;
    }
    close_title(PANEL_MUTEX, PANEL_TITLE);
    claim_name(PANEL_MUTEX)
}

/// Be the only process with this mutex. The handle is leaked on purpose, so the
/// mutex lives as long as the process.
pub fn claim_name(name: &str) -> bool {
    let name = wide(name);
    // SAFETY: valid NUL-terminated name, default security; the handle is
    // closed only when it isn't kept.
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if taken && !h.is_null() {
            CloseHandle(h);
        }
        !taken && !h.is_null()
    }
}

/// Open a program, file or web page the way a double click does. Windows starts
/// programs with uiAccess, like the tray app, only in this way.
pub fn open(what: &str, args: &str) -> Result<(), String> {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let (file, args) = (wide(what), wide(args));
    let null = std::ptr::null();
    // SAFETY: valid NUL-terminated strings.
    let r = unsafe { ShellExecuteW(std::ptr::null_mut(), null, file.as_ptr(), args.as_ptr(), null, SW_SHOWNORMAL) } as usize;
    // Above 32 means success, by the function's own documentation.
    if r > 32 { Ok(()) } else { Err(format!("cannot open {what} ({r})")) }
}

/// Whether the settings window is open, or about to be.
pub fn settings_running() -> bool {
    running(MUTEX)
}

pub fn widget_running() -> bool {
    running(WIDGET_MUTEX)
}

fn running(mutex: &str) -> bool {
    let name = wide(mutex);
    // SAFETY: valid NUL-terminated name; the handle is closed again.
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        !h.is_null() && CloseHandle(h) != 0
    }
}

pub fn find() -> Option<HWND> {
    find_title(TITLE)
}

pub fn find_title(title: &str) -> Option<HWND> {
    let (class, title) = (wide(CLASS), wide(title));
    // SAFETY: valid NUL-terminated strings.
    let h = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
    (!h.is_null()).then_some(h)
}

/// Close the settings program the normal way, so it saves first. Also catches
/// one that is still starting. False if it is still there after a while, for
/// example with a file dialog open.
pub fn close() -> bool {
    close_title(MUTEX, TITLE)
}

pub fn close_widget() -> bool {
    close_title(WIDGET_MUTEX, WIDGET_TITLE)
}

fn close_title(mutex: &str, title: &str) -> bool {
    for _ in 0..100 {
        if !running(mutex) {
            return true;
        }
        if let Some(h) = find_title(title) {
            // SAFETY: plain message to a window handle; a stale one is refused.
            unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}
