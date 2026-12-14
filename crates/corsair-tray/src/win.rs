//! Windows glue: message loop wake-up, hot-plug notifications, the Run key,
//! single instance, toasts.

use std::ffi::c_void;
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Register_Notification, CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
    CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
use windows_sys::Win32::Foundation::{GetLastError, ERROR_ALREADY_EXISTS, HANDLE};
use windows_sys::Win32::System::Registry::{
    RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ,
};
use windows_sys::Win32::System::Threading::{CreateMutexW, GetCurrentThreadId};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostThreadMessageW, TranslateMessage, MSG, WM_APP,
};

use crate::worker::Cmd;

pub const WM_WAKE: u32 = WM_APP + 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

pub fn current_thread_id() -> u32 {
    // SAFETY: no arguments, no preconditions.
    unsafe { GetCurrentThreadId() }
}

/// Wake the UI thread's message loop.
pub fn post_wake(thread: u32) {
    // SAFETY: posting a message with no pointers to a thread id.
    unsafe { PostThreadMessageW(thread, WM_WAKE, 0, 0) };
}

/// Run the message loop. `on_wake` is called for our wake messages; tray and
/// menu messages are dispatched to their hidden windows. Returns when
/// `on_wake` returns false.
pub fn message_loop(mut on_wake: impl FnMut() -> bool) {
    // SAFETY: standard Win32 loop on a zeroed MSG owned by this frame.
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            if msg.hwnd.is_null() && msg.message == WM_WAKE {
                if !on_wake() {
                    return;
                }
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// False if another instance holds the mutex. The handle is leaked on purpose
/// so the mutex lives as long as the process.
pub fn single_instance() -> bool {
    let name = wide("Local\\corsair-tray-single-instance");
    // SAFETY: valid NUL-terminated name, default security.
    unsafe {
        let h: HANDLE = CreateMutexW(std::ptr::null(), 0, name.as_ptr());
        !(h.is_null() || GetLastError() == ERROR_ALREADY_EXISTS)
    }
}

// --- hot-plug --------------------------------------------------------------

static HOTPLUG: OnceLock<Sender<Cmd>> = OnceLock::new();

unsafe extern "system" fn hotplug_cb(
    _h: HCMNOTIFICATION,
    _ctx: *const c_void,
    action: CM_NOTIFY_ACTION,
    _data: *const CM_NOTIFY_EVENT_DATA,
    _size: u32,
) -> u32 {
    if action == CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL || action == CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL {
        if let Some(tx) = HOTPLUG.get() {
            let _ = tx.send(Cmd::Rediscover);
        }
    }
    0
}

/// Ask Windows to tell the worker when any HID interface arrives or leaves.
/// The registration lives for the whole process.
pub fn register_hotplug(tx: Sender<Cmd>) {
    if HOTPLUG.set(tx).is_err() {
        return;
    }
    let mut filter = CM_NOTIFY_FILTER {
        cbSize: std::mem::size_of::<CM_NOTIFY_FILTER>() as u32,
        FilterType: CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE,
        ..Default::default()
    };
    filter.u.DeviceInterface.ClassGuid = GUID_DEVINTERFACE_HID;
    let mut handle: HCMNOTIFICATION = std::ptr::null_mut();
    // SAFETY: filter is fully initialised, the callback is a static fn and
    // only touches a OnceLock'd Sender.
    let r = unsafe { CM_Register_Notification(&filter, std::ptr::null(), Some(hotplug_cb), &mut handle) };
    if r != CR_SUCCESS {
        tracing::warn!("hot-plug registration failed ({r}); use Refresh now");
    }
}

// --- autostart (HKCU Run key) ---------------------------------------------

const RUN_KEY: &str = "Software\\Microsoft\\Windows\\CurrentVersion\\Run";
const RUN_VALUE: &str = "corsair-tray";

pub fn autostart_enabled() -> bool {
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    let mut size = 0u32;
    // SAFETY: size query with a null buffer.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), std::ptr::null_mut(), &mut size) == 0
    }
}

pub fn set_autostart(on: bool) -> Result<(), String> {
    let (key, value) = (wide(RUN_KEY), wide(RUN_VALUE));
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let data = wide(&format!("\"{}\"", exe.display()));
        // SAFETY: valid NUL-terminated strings; size in bytes including NUL.
        let r = unsafe {
            RegSetKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), REG_SZ, data.as_ptr().cast(), (data.len() * 2) as u32)
        };
        if r != 0 { Err(format!("RegSetKeyValueW failed ({r})")) } else { Ok(()) }
    } else {
        // SAFETY: valid NUL-terminated strings.
        let r = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr()) };
        if r != 0 && r != 2 { Err(format!("RegDeleteKeyValueW failed ({r})")) } else { Ok(()) }
    }
}

// --- notifications ---------------------------------------------------------

pub fn toast(title: &str, text: &str) {
    use tauri_winrt_notification::Toast;
    // Unpackaged apps need a registered AppUserModelID; PowerShell's is the
    // documented stand-in until we have a Start Menu shortcut of our own.
    if let Err(e) = Toast::new(Toast::POWERSHELL_APP_ID).title(title).text1(text).show() {
        tracing::warn!("toast failed: {e}");
    }
}
