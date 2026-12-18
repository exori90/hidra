//! Windows glue: message loop wake-up, hot-plug notifications, single
//! instance, toasts, and starting programs.

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::sync::OnceLock;

use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Register_Notification, CM_NOTIFY_ACTION, CM_NOTIFY_ACTION_DEVICEINTERFACEARRIVAL,
    CM_NOTIFY_ACTION_DEVICEINTERFACEREMOVAL, CM_NOTIFY_EVENT_DATA, CM_NOTIFY_FILTER,
    CM_NOTIFY_FILTER_TYPE_DEVICEINTERFACE, CR_SUCCESS, HCMNOTIFICATION,
};
use windows_sys::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
use windows_sys::Win32::Foundation::HANDLE;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, PostThreadMessageW, TranslateMessage, MSG, WM_APP,
};

use crate::worker::Cmd;

pub const WM_WAKE: u32 = WM_APP + 1;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

/// Wakes the main thread.
#[derive(Clone)]
pub struct Waker(u32);

impl Waker {
    pub fn wake(&self) {
        // SAFETY: posting a message with no pointers to a thread id.
        unsafe { PostThreadMessageW(self.0, WM_WAKE, 0, 0) };
    }
}

/// The main thread's message loop.
pub struct MainLoop(std::marker::PhantomData<*const ()>);

/// For the thread that calls this.
pub fn main_loop() -> (Waker, MainLoop) {
    // SAFETY: no arguments, no preconditions.
    (Waker(unsafe { GetCurrentThreadId() }), MainLoop(std::marker::PhantomData))
}

impl MainLoop {
    /// Calls `on_wake` for each wake-up; tray and menu messages are dispatched to
    /// their hidden windows. Ends when `on_wake` returns false or Windows asks.
    pub fn run(&self, mut on_wake: impl FnMut() -> bool) {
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
}

/// False if there is another instance. `wait` for one that is ending.
pub fn single_instance(wait: bool) -> bool {
    let tries = if wait { 100 } else { 1 };
    (0..tries).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        hidra_config::window::claim_name("Local\\hidra-single-instance")
    })
}

// --- rights ----------------------------------------------------------------
//
// Windows drops injected keys while a program that runs as administrator is in
// front, unless the sender has "uiAccess". Windows gives that to our installed,
// signed exe because its manifest asks for it (see build.rs). It is not
// administrator rights, but it isn't nothing either, so programs we start don't
// get it.

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        // SAFETY: only built from handles we own.
        unsafe { windows_sys::Win32::Foundation::CloseHandle(self.0) };
    }
}

/// Whether our keys reach programs that run as administrator.
fn has_ui_access() -> bool {
    use windows_sys::Win32::Security::{GetTokenInformation, TokenUIAccess, TOKEN_QUERY};
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
    let mut token: HANDLE = std::ptr::null_mut();
    let mut value = 0u32;
    let mut len = 0;
    // SAFETY: the pseudo handle is always valid; buffer and size belong
    // together; the token is closed by OwnedHandle.
    unsafe {
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return false;
        }
        let token = OwnedHandle(token);
        GetTokenInformation(token.0, TokenUIAccess, (&raw mut value).cast(), 4, &mut len) != 0 && value != 0
    }
}

/// For the log.
pub fn about() -> String {
    format!("uiAccess: {}", has_ui_access())
}

/// Show the settings file in an editor that everyone has.
pub fn open_config(file: &Path) -> std::io::Result<()> {
    start_program(&windows_dir().join("System32\\notepad.exe"), &[&file.to_string_lossy()])
}

pub fn open_folder(folder: &Path) -> std::io::Result<()> {
    start_program(&windows_dir().join("explorer.exe"), &[&folder.to_string_lossy()])
}

fn windows_dir() -> PathBuf {
    std::env::var_os("SystemRoot").unwrap_or_else(|| "C:\\Windows".into()).into()
}

/// Let the next window, the quick panel, come to the front. The click on the icon gave us
/// that right; Windows only passes it on when asked.
pub fn pass_the_front() {
    // SAFETY: no pointers.
    unsafe { windows_sys::Win32::UI::WindowsAndMessaging::AllowSetForegroundWindow(windows_sys::Win32::UI::WindowsAndMessaging::ASFW_ANY) };
}

/// Start a program with the user's normal rights, whatever this app has.
pub fn start_program(program: &Path, args: &[&str]) -> std::io::Result<()> {
    const ERROR_ELEVATION_REQUIRED: i32 = 740;
    match start_under_explorer(program, args) {
        // The program itself asks for administrator rights. Explorer shows
        // Windows' usual question for it.
        Err(e) if e.raw_os_error() == Some(ERROR_ELEVATION_REQUIRED) && args.is_empty() => {
            start_under_explorer(&windows_dir().join("explorer.exe"), &[&program.to_string_lossy()])
        }
        r => r,
    }
}

/// Each argument in its own quotes, or the program would take them for one.
fn command_line(program: &Path, args: &[&str]) -> String {
    args.iter().fold(format!("\"{}\"", program.display()), |line, a| format!("{line} \"{a}\""))
}

/// Start a program as a child of the desktop (Explorer). It gets Explorer's
/// rights, which are the user's normal ones, instead of ours.
fn start_under_explorer(program: &Path, args: &[&str]) -> std::io::Result<()> {
    use windows_sys::Win32::System::Threading::{
        CreateProcessW, DeleteProcThreadAttributeList, InitializeProcThreadAttributeList, OpenProcess, UpdateProcThreadAttribute,
        EXTENDED_STARTUPINFO_PRESENT, PROCESS_CREATE_PROCESS, PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_PARENT_PROCESS, STARTUPINFOEXW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetShellWindow, GetWindowThreadProcessId};

    let mut line = wide(&command_line(program, args));
    let dir = program.parent().filter(|d| d.is_dir()).map(|d| wide(&d.to_string_lossy()));

    // SAFETY: every pointer is to a live local; the attribute list lives in
    // `list`, which is big enough as Windows told us, and is deleted before it
    // and the parent handle go away.
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetShellWindow(), &mut pid);
        let parent = OpenProcess(PROCESS_CREATE_PROCESS, 0, pid);
        if parent.is_null() {
            return Err(std::io::Error::last_os_error());
        }
        let parent = OwnedHandle(parent);

        let mut size = 0;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
        let mut list = vec![0usize; size.div_ceil(std::mem::size_of::<usize>())];
        let list = list.as_mut_ptr().cast();
        if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut si: STARTUPINFOEXW = std::mem::zeroed();
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.lpAttributeList = list;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let dir = dir.as_ref().map_or(std::ptr::null(), |d| d.as_ptr());
        let ok = UpdateProcThreadAttribute(
            list,
            0,
            PROC_THREAD_ATTRIBUTE_PARENT_PROCESS as usize,
            (&raw const parent.0).cast(),
            std::mem::size_of::<HANDLE>(),
            std::ptr::null_mut(),
            std::ptr::null(),
        ) != 0
            && CreateProcessW(
                std::ptr::null(),
                line.as_mut_ptr(),
                std::ptr::null(),
                std::ptr::null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT,
                std::ptr::null(),
                dir,
                (&raw const si).cast(),
                &mut pi,
            ) != 0;
        let err = std::io::Error::last_os_error();
        DeleteProcThreadAttributeList(list);
        if !ok {
            return Err(err);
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
pub fn watch_dir(dir: PathBuf, changed: impl Fn() + Send + 'static) {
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

pub use crate::popup::show as popup;

pub fn toast(title: &str, text: &str) {
    use tauri_winrt_notification::Toast;
    // Windows shows nothing for an app that was never installed.
    if let Err(e) = Toast::new(hidra_config::APP_ID).title(title).text1(text).show() {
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
            // Runs as administrator, or protects itself.
            return hidra_core::processes::processes().into_iter().find(|(p, _)| *p == pid).map(|(_, name)| name);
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
        // From `hidra --quit`: quit normally, which restores the
        // devices.
        WM_CLOSE => {
            // SAFETY: ends this thread's own message loop.
            unsafe { PostQuitMessage(0) };
            0
        }
        WM_ENDSESSION => {
            if wparam != 0 {
                tracing::info!("session ending: restoring devices");
                crate::brands::restore_all();
            }
            0
        }
        // SAFETY: forwarding the arguments we were given.
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

const SESSION_CLASS: &str = "hidra-session";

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
    use hidra_core::binds::select_profile;

    #[test]
    fn arguments_stay_apart() {
        let line = command_line(Path::new(r"C:\Program Files\Hidra\a.exe"), &["--panel", "10", "20"]);
        assert_eq!(line, r#""C:\Program Files\Hidra\a.exe" "--panel" "10" "20""#);
    }

    /// Runs the real foreground hook next to a normally used desktop, opens
    /// nothing, and prints the profile each program would get:
    /// `cargo test -p hidra -- --ignored --nocapture foreground`
    #[test]
    #[ignore = "needs someone switching programs for 90 seconds"]
    fn foreground() {
        let (tx, rx) = std::sync::mpsc::channel();
        track_foreground(tx);
        let (waker, main_loop) = main_loop();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_secs(90));
            waker.wake();
        });
        main_loop.run(|| false);
        let seen: Vec<String> = rx.try_iter().filter_map(|c| if let Cmd::Foreground(f) = c { Some(f) } else { None }).collect();
        let apps = [vec![], seen.first().cloned().into_iter().collect()];
        for exe in &seen {
            println!("{exe} -> {}", ["default", "first program"][select_profile(apps.iter().map(Vec::as_slice), Some(exe)).unwrap()]);
        }
        assert!(!seen.is_empty());
    }
}
