//! What the window asks the system: programs with an open window, the tray app,
//! and file dialogs. Read-only except for starting at login and starting the tray
//! app.

#[cfg(windows)]
mod imp {
    use hidra_config::window;
    use windows_sys::core::BOOL;
    use windows_sys::Win32::Foundation::{HWND, LPARAM};
    use windows_sys::Win32::Foundation::POINT;
    use windows_sys::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTONULL};
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, FindWindowW, GetCursorPos, GetWindowLongPtrW, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic, IsWindowVisible,
        SetForegroundWindow, SetWindowLongPtrW, ShowWindow, GWL_EXSTYLE, SW_RESTORE, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    };

    /// Parts of Windows that always have a window, and ourselves.
    const HIDDEN: &[&str] =
        &["ApplicationFrameHost.exe", "TextInputHost.exe", "explorer.exe", "hidra-settings.exe", "msedgewebview2.exe"];

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(Some(0)).collect()
    }

    pub fn tray_running() -> bool {
        let class = wide("hidra-session");
        // SAFETY: valid NUL-terminated class name.
        unsafe { !FindWindowW(class.as_ptr(), std::ptr::null()).is_null() }
    }

    /// Whether there is a screen here, in pixels. One may have been unplugged.
    pub fn on_a_screen([x, y]: [f32; 2]) -> bool {
        // SAFETY: no pointers.
        unsafe { !MonitorFromPoint(POINT { x: x as i32, y: y as i32 }, MONITOR_DEFAULTTONULL).is_null() }
    }

    /// Where the pointer is, in pixels.
    pub fn pointer() -> Option<[f32; 2]> {
        let mut p = POINT { x: 0, y: 0 };
        // SAFETY: a local that outlives the call.
        (unsafe { GetCursorPos(&mut p) } != 0).then_some([p.x as f32, p.y as f32])
    }

    /// Keep the widget out of Alt+Tab, and the keyboard with the program in front when
    /// someone clicks on it. The window library forgets this when it changes something
    /// else, so it is asked for again and again.
    pub fn style_widget() {
        let Some(h) = window::find_title(window::WIDGET_TITLE) else { return };
        // SAFETY: our own window; only the style bits change.
        unsafe {
            let style = GetWindowLongPtrW(h, GWL_EXSTYLE);
            let want = (style | (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) as isize) & !(WS_EX_APPWINDOW as isize);
            if style != want {
                SetWindowLongPtrW(h, GWL_EXSTYLE, want);
            }
        }
    }

    /// Be the only settings window. If there is one already, also one that is
    /// still opening, bring it to the front instead and return false.
    pub fn only_window() -> bool {
        for _ in 0..200 {
            if window::claim() {
                return true;
            }
            if let Some(h) = window::find() {
                // SAFETY: the handle is only passed back; a stale one is refused.
                unsafe {
                    if IsIconic(h) != 0 {
                        ShowWindow(h, SW_RESTORE);
                    }
                    SetForegroundWindow(h);
                }
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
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
            hidra_core::processes::processes().into_iter().filter(|(pid, _)| pids.binary_search(pid).is_ok()).map(|(_, name)| name).collect();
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
        hidra_config::own_exe().map(|p| p.with_file_name("hidra.exe")).map_err(|e| e.to_string())
    }

    pub fn start_tray() -> Result<(), String> {
        window::open(&tray_exe()?.to_string_lossy(), "--background")
    }

    /// Open a file or web page in the program for it.
    pub fn open(what: &str) -> Result<(), String> {
        window::open(what, "")
    }

    /// Open a file that was installed with this program.
    pub fn open_next_to_us(name: &str) -> Result<(), String> {
        let exe = hidra_config::own_exe().map_err(|e| e.to_string())?;
        open(&exe.with_file_name(name).to_string_lossy())
    }

    pub fn autostart() -> bool {
        hidra_config::autostart::enabled()
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        hidra_config::autostart::set(&tray_exe()?, on)
    }
}

#[cfg(unix)]
mod imp {
    #[cfg(target_os = "linux")]
    use hidra_config::linux::desktop;
    #[cfg(target_os = "macos")]
    use hidra_config::macos::desktop;
    use hidra_config::window;

    pub fn tray_running() -> bool {
        window::holder(window::APP).is_some()
    }

    /// The system keeps windows on a screen by itself.
    pub fn on_a_screen(_: [f32; 2]) -> bool {
        true
    }

    /// Where the pointer is, in pixels, if we have to move the widget ourselves.
    pub fn pointer() -> Option<[f32; 2]> {
        #[cfg(target_os = "linux")]
        return desktop::pointer();
        #[cfg(target_os = "macos")]
        None
    }

    /// Only Windows needs this.
    pub fn style_widget() {}

    /// Be the only settings window, or bring the one there is to the front.
    pub fn only_window() -> bool {
        for _ in 0..200 {
            if window::claim() {
                return true;
            }
            if let Some(pid) = window::holder(window::SETTINGS) {
                window::signal(pid, window::SHOW);
                return false;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        false
    }

    pub fn open_programs() -> Vec<String> {
        desktop::open_programs()
    }

    pub fn pick_program() -> Option<String> {
        rfd::FileDialog::new().set_title("Choose a program").pick_file().map(|p| p.display().to_string())
    }

    fn tray_exe() -> Result<std::path::PathBuf, String> {
        hidra_config::own_exe().map(|p| p.with_file_name("hidra")).map_err(|e| e.to_string())
    }

    pub fn start_tray() -> Result<(), String> {
        window::open(&tray_exe()?.to_string_lossy(), "--background")
    }

    /// Open a file or web page in the program for it.
    pub fn open(what: &str) -> Result<(), String> {
        window::open(what, "")
    }

    /// Open a file that was installed with this program: next to it, or where
    /// packages and app bundles put texts.
    pub fn open_next_to_us(name: &str) -> Result<(), String> {
        let exe = hidra_config::own_exe().map_err(|e| e.to_string())?;
        let places = [exe.with_file_name(name), exe.with_file_name("../share/doc/hidra").join(name), exe.with_file_name("../Resources").join(name)];
        let file = places.iter().find(|p| p.exists()).ok_or_else(|| format!("{name} is missing"))?;
        open(&file.to_string_lossy())
    }

    pub fn autostart() -> bool {
        hidra_config::autostart::enabled()
    }

    pub fn set_autostart(on: bool) -> Result<(), String> {
        hidra_config::autostart::set(&tray_exe()?, on)
    }
}

/// How people here say "start at login".
pub const AUTOSTART: &str = if cfg!(windows) { "Start with Windows" } else { "Start at login" };

/// Where to save a profile. Asks before replacing a file.
pub fn save_profile(name: &str) -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_title("Save the profile").set_file_name(name).add_filter("Hidra profiles", &[crate::share::EXTENSION]).save_file()
}

pub fn pick_profile() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new().set_title("Choose a profile").add_filter("Hidra profiles", &[crate::share::EXTENSION]).pick_file()
}

pub use imp::*;
