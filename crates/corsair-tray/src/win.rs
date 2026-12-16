//! Windows glue: message loop wake-up, hot-plug notifications, single
//! instance, toasts, and starting programs without administrator rights.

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

// --- administrator rights --------------------------------------------------
//
// Windows drops injected keys while a program that runs as administrator is in
// front, unless the sender is one too. So the login task starts this app as
// administrator. Everything it starts runs with the user's normal rights.

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: only built from handles we own.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

fn process_token(process: HANDLE, access: u32) -> std::io::Result<OwnedHandle> {
    let mut token: HANDLE = std::ptr::null_mut();
    // SAFETY: `process` is a live process handle and `token` a valid out pointer.
    if unsafe { windows_sys::Win32::System::Threading::OpenProcessToken(process, access, &mut token) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(OwnedHandle(token))
}

/// Whether this process runs as administrator.
pub fn is_elevated() -> bool {
    use windows_sys::Win32::Security::{GetTokenInformation, TokenElevation, TOKEN_ELEVATION, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    // SAFETY: the pseudo handle is always valid.
    let Ok(token) = process_token(unsafe { GetCurrentProcess() }, TOKEN_QUERY) else { return false };
    let mut e = TOKEN_ELEVATION { TokenIsElevated: 0 };
    let mut len = 0;
    let size = std::mem::size_of::<TOKEN_ELEVATION>() as u32;
    // SAFETY: buffer and size belong together.
    let ok = unsafe { GetTokenInformation(token.0, TokenElevation, (&raw mut e).cast(), size, &mut len) } != 0;
    ok && e.TokenIsElevated != 0
}

/// Start a program with the user's normal rights, also when this app runs as
/// administrator. It never falls back to starting it as administrator.
pub fn start_program(program: &std::path::Path, arg: Option<&std::path::Path>) -> std::io::Result<()> {
    const ERROR_ELEVATION_REQUIRED: i32 = 740;
    let start = |program: &std::path::Path, arg: Option<&std::path::Path>| {
        if is_elevated() {
            start_as_shell_user(program, arg)
        } else {
            std::process::Command::new(program).args(arg).spawn().map(drop)
        }
    };
    match start(program, arg) {
        // The program itself asks for administrator rights. Explorer shows
        // Windows' usual question for it.
        Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) && arg.is_none() => {
            start(&windows_dir().join("explorer.exe"), Some(program))
        }
        r => r,
    }
}

pub fn windows_dir() -> std::path::PathBuf {
    std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()).into()
}

/// Start a program with the rights of the desktop (Explorer), which belongs to
/// the logged-in user and doesn't run as administrator.
fn start_as_shell_user(program: &std::path::Path, arg: Option<&std::path::Path>) -> std::io::Result<()> {
    use windows_sys::Win32::Security::{
        DuplicateTokenEx, SecurityImpersonation, TokenPrimary, TOKEN_ADJUST_DEFAULT, TOKEN_ADJUST_SESSIONID, TOKEN_ASSIGN_PRIMARY,
        TOKEN_DUPLICATE, TOKEN_QUERY,
    };
    use windows_sys::Win32::System::Threading::{
        CreateProcessWithTokenW, OpenProcess, PROCESS_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, STARTUPINFOW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

    let quote = |p: &std::path::Path| format!("\"{}\"", p.display());
    let mut line = quote(program);
    if let Some(a) = arg {
        line += &format!(" {}", quote(a));
    }
    let mut line = wide(&line);
    let dir = program.parent().filter(|d| d.is_dir()).map(|d| wide(&d.to_string_lossy()));

    // SAFETY: every pointer is to a live local; handles are checked before use
    // and closed by OwnedHandle.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let shell = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if shell.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let shell = OwnedHandle(shell);
        let token = process_token(shell.0, TOKEN_DUPLICATE)?;
        let access = TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_DUPLICATE | TOKEN_ADJUST_DEFAULT | TOKEN_ADJUST_SESSIONID;
        let mut primary: HANDLE = std::ptr::null_mut();
        if DuplicateTokenEx(token.0, access, std::ptr::null(), SecurityImpersonation, TokenPrimary, &mut primary) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let primary = OwnedHandle(primary);
        let si = STARTUPINFOW { cb: std::mem::size_of::<STARTUPINFOW>() as u32, ..std::mem::zeroed() };
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let dir = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        if CreateProcessWithTokenW(primary.0, 0, std::ptr::null(), line.as_mut_ptr(), 0, std::ptr::null(), dir, &si, &mut pi) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        drop((OwnedHandle(pi.hProcess), OwnedHandle(pi.hThread)));
    }
    Ok(())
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

// --- settings file ---------------------------------------------------------

/// Call `changed` whenever a file in `dir` is created, renamed or written.
/// Waits on a Windows notification on its own thread; no polling.
pub fn watch_dir(dir: std::path::PathBuf, changed: impl Fn() + Send + 'static) {
    use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, WAIT_OBJECT_0};
    use windows_sys::Win32::Storage::FileSystem::{
        FindFirstChangeNotificationW, FindNextChangeNotification, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
    };
    use windows_sys::Win32::System::Threading::{WaitForSingleObject, INFINITE};
    let path = wide(&dir.to_string_lossy());
    std::thread::spawn(move || {
        // SAFETY: valid NUL-terminated path; the handle is only used by this
        // thread and lives for the process.
        unsafe {
            let h = FindFirstChangeNotificationW(path.as_ptr(), 0, FILE_NOTIFY_CHANGE_FILE_NAME | FILE_NOTIFY_CHANGE_LAST_WRITE);
            if h == INVALID_HANDLE_VALUE {
                tracing::warn!("cannot watch the settings folder; use Refresh now after a change");
                return;
            }
            while WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 {
                // One save is several file operations; let them finish.
                std::thread::sleep(std::time::Duration::from_millis(300));
                if FindNextChangeNotification(h) == 0 {
                    break;
                }
                changed();
            }
        }
    });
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

// --- foreground program (per-app profiles) ---------------------------------

static FOREGROUND: OnceLock<Sender<Cmd>> = OnceLock::new();

/// File name of the program that owns `hwnd`, e.g. "game.exe".
fn exe_of_window(hwnd: windows_sys::Win32::Foundation::HWND) -> Option<String> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
    let mut pid = 0u32;
    // SAFETY: hwnd comes from the system; a stale one just yields pid 0. The
    // process handle is closed before returning.
    unsafe {
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == 0 {
            return None;
        }
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, buf.as_mut_ptr(), &mut len) != 0;
        CloseHandle(h);
        if !ok {
            return None;
        }
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        path.rsplit('\\').next().map(str::to_string)
    }
}

unsafe extern "system" fn foreground_cb(
    _hook: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK,
    _event: u32,
    hwnd: windows_sys::Win32::Foundation::HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if let (Some(tx), Some(exe)) = (FOREGROUND.get(), exe_of_window(hwnd)) {
        let _ = tx.send(Cmd::Foreground(exe));
    }
}

/// Report foreground program changes to the worker. Needs this thread's
/// message loop; the hook lives for the whole process.
pub fn track_foreground(tx: Sender<Cmd>) {
    use windows_sys::Win32::UI::Accessibility::SetWinEventHook;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, EVENT_SYSTEM_FOREGROUND, WINEVENT_OUTOFCONTEXT};
    // SAFETY: GetForegroundWindow has no preconditions.
    if let Some(exe) = exe_of_window(unsafe { GetForegroundWindow() }) {
        let _ = tx.send(Cmd::Foreground(exe));
    }
    if FOREGROUND.set(tx).is_err() {
        return;
    }
    // SAFETY: out-of-context hook with a static callback.
    let h = unsafe {
        SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, std::ptr::null_mut(), Some(foreground_cb), 0, 0, WINEVENT_OUTOFCONTEXT)
    };
    if h.is_null() {
        tracing::warn!("foreground hook failed; per-app profiles won't switch");
    }
}

// --- session end -------------------------------------------------------------

unsafe extern "system" fn session_wndproc(
    hwnd: windows_sys::Win32::Foundation::HWND,
    msg: u32,
    wparam: usize,
    lparam: isize,
) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::{DefWindowProcW, PostQuitMessage, WM_CLOSE, WM_ENDSESSION, WM_QUERYENDSESSION};
    match msg {
        WM_QUERYENDSESSION => 1,
        // From `corsair-tray --quit`: quit normally, which restores the
        // devices.
        WM_CLOSE => {
            // SAFETY: ends this thread's own message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                tracing::info!("session ending: restoring devices");
                corsair_core::safety::restore_all();
            }
            0
        }
        // SAFETY: forwarding the arguments we were given.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

const SESSION_CLASS: &str = "corsair-tray-session";

/// Ask the running instance to quit the normal way and wait until it has.
/// False if it is still there after five seconds.
pub fn quit_running_instance() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW, WM_CLOSE};
    let class = wide(SESSION_CLASS);
    // SAFETY: valid NUL-terminated class name; posting carries no pointers.
    let find = || unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
    for _ in 0..50 {
        let hwnd = find();
        if hwnd.is_null() {
            return true;
        }
        // SAFETY: as above.
        unsafe { PostMessageW(hwnd, WM_CLOSE, 0, 0) };
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    false
}

/// A hidden top-level window, so Windows tells us about logoff and shutdown
/// (message-only windows don't get those broadcasts).
pub fn watch_session_end() {
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, RegisterClassW, WNDCLASSW, WS_OVERLAPPED};
    let class = wide(SESSION_CLASS);
    // SAFETY: class and window names outlive the calls; the window is never
    // shown and lives for the process.
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null());
        let wc = WNDCLASSW {
            lpfnWndProc: Some(session_wndproc),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&wc);
        let hwnd = CreateWindowExW(0, class.as_ptr(), class.as_ptr(), WS_OVERLAPPED, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), instance, std::ptr::null());
        if hwnd.is_null() {
            tracing::warn!("session-end window failed");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use corsair_core::binds::{select_profile, Profile};

    /// Runs the real foreground hook next to a normally used desktop, opens
    /// nothing, and prints the profile each program would get:
    /// `cargo test -p corsair-tray -- --ignored --nocapture foreground`
    #[test]
    #[ignore = "needs someone switching programs for 90 seconds"]
    fn foreground() {
        let (tx, rx) = std::sync::mpsc::channel();
        track_foreground(tx);
        let ui = current_thread_id();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(90));
            post_wake(ui);
        });
        message_loop(|| false);
        let seen: Vec<String> = rx.try_iter().filter_map(|c| if let Cmd::Foreground(f) = c { Some(f) } else { None }).collect();
        let profile = |name: &str, apps: Vec<String>| Profile { name: name.into(), apps, binds: Default::default() };
        let profiles = [profile("default", vec![]), profile("first program", seen.first().cloned().into_iter().collect())];
        for exe in &seen {
            println!("{exe} -> {}", select_profile(&profiles, Some(exe)).unwrap().name);
        }
        assert!(!seen.is_empty());
    }
}
