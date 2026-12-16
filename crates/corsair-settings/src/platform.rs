//! What the window asks Windows: programs with an open window, the tray app,
//! and file dialogs. Read-only except for "Start with Windows"
//! and starting the tray app.

#[cfg(windows)]
mod imp {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    /// Parts of Windows that always have a window, and ourselves.
    const HIDDEN: &[&str] =
        &["ApplicationFrameHost.exe", "TextInputHost.exe", "explorer.exe", "corsair-settings.exe", "msedgewebview2.exe"];

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn tray_running() -> bool {
        let class = wide("corsair-tray-session");
        // SAFETY: valid NUL-terminated class name.
        unsafe { !FindWindowW(class.as_ptr(), std::ptr::null()).is_null() }
    }

    /// Bring an already open settings window to the front.
    pub fn focus_existing(title: &str) -> bool {
        let title = wide(title);
        // SAFETY: valid NUL-terminated title; the handle is only passed back.
        unsafe {
            let h = FindWindowW(std::ptr::null(), title.as_ptr());
            if h.is_null() {
                return false;
            }
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            SetForegroundWindow(h);
            true
        }
    }

    unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the Vec passed by `open_programs`, alive for the call.
        unsafe {
            if IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 {
                let mut pid = 0;
                GetWindowThreadProcessId(hwnd, &mut pid);
                (*(out as *mut Vec<u32>)).push(pid);
            }
        }
        1
    }

    /// File names of programs that have a window open, sorted.
    pub fn open_programs() -> Vec<String> {
        let mut pids: Vec<u32> = Vec::new();
        // SAFETY: the callback only runs during this call.
        unsafe { EnumWindows(Some(collect), &mut pids as *mut Vec<u32> as LPARAM) };
        pids.sort_unstable();
        pids.dedup();
        let mut names: Vec<String> =
            corsair_core::icue::processes().into_iter().filter(|(pid, _)| pids.binary_search(pid).is_ok()).map(|(_, name)| name).collect();
        names.retain(|n| !HIDDEN.iter().any(|h| h.eq_ignore_ascii_case(n)));
        names.sort_by_key(|n| n.to_ascii_lowercase());
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        names
    }

    pub fn pick_program() -> Option<String> {
        rfd::FileDialog::new()
            .set_title("Choose a program")
            .add_filter("Programs", &["exe"])
            .pick_file()
            .map(|p| p.display().to_string())
    }

    /// The tray app's exe, next to this one.
    fn tray_exe() -> Result<std::path::PathBuf, String> {
        std::env::current_exe().map(|p| p.with_file_name("corsair-tray.exe")).map_err(|e| e.to_string())
    }

    /// Through the shell: Windows refuses to start an exe with uiAccess in the
    /// plain way.
    pub fn start_tray() -> Result<(), String> {
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let (exe, args) = (wide(&tray_exe()?.to_string_lossy()), wide("--background"));
        let null = std::ptr::null();
        // SAFETY: valid NUL-terminated strings.
        let r = unsafe { ShellExecuteW(std::ptr::null_mut(), null, exe.as_ptr(), args.as_ptr(), null, SW_SHOWNORMAL) } as usize;
        // Above 32 means success, by the function's own documentation.
        if r > 32 { Ok(()) } else { Err(format!("cannot start corsair-tray.exe ({r})")) }
    }

    pub fn autostart() -> bool {
        corsair_config::autostart::enabled()
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        corsair_config::autostart::set(&tray_exe()?, on)
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn tray_running() -> bool {
        true
    }
    pub fn focus_existing(_: &str) -> bool {
        false
    }
    pub fn open_programs() -> Vec<String> {
        Vec::new()
    }
    pub fn pick_program() -> Option<String> {
        None
    }
    pub fn autostart() -> bool {
        false
    }
    pub fn set_autostart(_: bool) -> Result<(), String> {
        Err("not supported on this system".into())
    }
    pub fn start_tray() -> Result<(), String> {
        Err("not supported on this system".into())
    }
}

pub use imp::*;
