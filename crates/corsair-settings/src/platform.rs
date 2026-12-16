//! What the window asks Windows: programs with an open window, the tray app,
//! and file dialogs. Read-only except for starting the tray app.

#[cfg(windows)]
mod imp {
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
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
        let mut names: Vec<String> = pids.into_iter().filter_map(exe_name).collect();
        names.retain(|n| !HIDDEN.iter().any(|h| h.eq_ignore_ascii_case(n)));
        names.sort_by_key(|n| n.to_ascii_lowercase());
        names.dedup_by(|a, b| a.eq_ignore_ascii_case(b));
        names
    }

    fn exe_name(pid: u32) -> Option<String> {
        // SAFETY: the process handle is checked and closed; the buffer length
        // is passed along.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            let path = ok.then(|| String::from_utf16_lossy(&buf[..len as usize]))?;
            path.rsplit('\\').next().map(str::to_string)
        }
    }

    pub fn pick_program() -> Option<String> {
        rfd::FileDialog::new()
            .set_title("Choose a program")
            .add_filter("Programs", &["exe"])
            .pick_file()
            .map(|p| p.display().to_string())
    }

    /// Start the tray app through its scheduled task, which gives it the rights
    /// it needs without a question from Windows. Without the task (a build that
    /// isn't installed) start the exe next to this one.
    pub fn start_tray() -> Result<(), String> {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let task = std::process::Command::new("schtasks.exe")
            .args(["/run", "/tn", "\\corsair-tray\\Start"])
            .creation_flags(CREATE_NO_WINDOW)
            .output();
        if task.is_ok_and(|o| o.status.success()) {
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?.with_file_name("corsair-tray.exe");
        std::process::Command::new(exe).spawn().map(drop).map_err(|e| e.to_string())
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
    pub fn start_tray() -> Result<(), String> {
        Err("not supported on this system".into())
    }
}

pub use imp::*;
