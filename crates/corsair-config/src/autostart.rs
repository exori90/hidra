//! Start with Windows: one value under the user's Run key. The installer
//! writes the same value.

use std::path::Path;

use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};

const KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const VALUE: &str = "corsair-tray";

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn enabled() -> bool {
    let (key, value) = (wide(KEY), wide(VALUE));
    let mut size = 0u32;
    // SAFETY: size query with a null buffer.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) == 0
    }
}

/// Start `exe` (the tray app) with Windows, or stop doing so.
pub fn set(exe: &Path, on: bool) -> Result<(), String> {
    let (key, value) = (wide(KEY), wide(VALUE));
    let r = if on {
        let data = wide(&format!("\"{}\" --background", exe.display()));
        // SAFETY: valid NUL-terminated strings; size in bytes including NUL.
        unsafe { RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32) }
    } else {
        // SAFETY: valid NUL-terminated strings. 2 = it wasn't there.
        match unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) } {
            2 => 0,
            r => r,
        }
    };
    if r == 0 { Ok(()) } else { Err(format!("cannot change the Run key ({r})")) }
}
