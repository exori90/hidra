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
/// What winit calls its windows. Keeps a folder window of the same name out.
const CLASS: &str = "Window Class";
const MUTEX: &str = "Local\\hidra-settings-single-instance";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Become the one settings program. False if there is one already. The handle
/// is leaked on purpose, so the mutex lives as long as the process.
pub fn claim() -> bool {
    let name = wide(MUTEX);
    // SAFETY: valid NUL-terminated name, default security; the handle is
    // closed only when it isn't kept.
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        let taken = GetLastError() == ERROR_ALREADY_EXISTS;
        if taken && !h.is_null() {
            CloseHandle(h);
        }
        !taken
    }
}

fn running() -> bool {
    let name = wide(MUTEX);
    // SAFETY: valid NUL-terminated name; the handle is closed again.
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, name.as_ptr());
        !h.is_null() && CloseHandle(h) != 0
    }
}

pub fn find() -> Option<HWND> {
    let (class, title) = (wide(CLASS), wide(TITLE));
    // SAFETY: valid NUL-terminated strings.
    let h = unsafe { FindWindowW(class.as_ptr(), title.as_ptr()) };
    (!h.is_null()).then_some(h)
}

/// Close the settings program the normal way, so it saves first. Also catches
/// one that is still starting. False if it is still there after a while, for
/// example with a file dialog open.
pub fn close() -> bool {
    for _ in 0..100 {
        if !running() {
            return true;
        }
        if let Some(h) = find() {
            // SAFETY: plain message to a window handle; a stale one is refused.
            unsafe { PostMessageW(h, WM_CLOSE, 0, 0) };
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}
