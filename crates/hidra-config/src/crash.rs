//! Crash reports. They are text files on this computer and are never sent
//! anywhere; the settings window shows them, and the user decides.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

/// Reports the user has not seen yet start with this.
const NEW: &str = "crash-";
const SEEN: &str = "seen-";
const KEEP: usize = 5;
const LOG_LINES: usize = 60;

pub fn dir() -> PathBuf {
    crate::log_dir().join("crashes")
}

/// Reports whose name starts with `prefix`, newest first. The names hold the time.
fn reports(dir: &Path, prefix: &str) -> Vec<PathBuf> {
    let files = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.path());
    let mut found: Vec<PathBuf> = files.filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with(prefix))).collect();
    found.sort();
    found.reverse();
    found
}

/// The newest report, unless the user has seen it.
pub fn unseen(dir: &Path) -> Option<PathBuf> {
    reports(dir, NEW).into_iter().next()
}

pub fn mark_seen(dir: &Path) {
    for p in reports(dir, NEW) {
        let name = p.file_name().unwrap_or_default().to_string_lossy().replacen(NEW, SEEN, 1);
        let _ = std::fs::rename(&p, p.with_file_name(name));
    }
    reports(dir, SEEN).iter().skip(KEEP).for_each(|p| drop(std::fs::remove_file(p)));
}

const HOME: &str = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
const HOME_NAME: &str = if cfg!(windows) { "%USERPROFILE%" } else { "~" };

/// Keep the name of the user out of it, which is in the path of their folders.
fn without_home(text: &str, home: &str) -> String {
    if home.is_empty() { text.into() } else { text.replace(home, HOME_NAME).replace(&home.replace('\\', "\\\\"), HOME_NAME) }
}

fn last_lines(text: &str, n: usize) -> String {
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(n)..].join("\n")
}

/// `when` is also the file name, so it must sort by time.
fn write(dir: &Path, when: &str, body: &str) -> std::io::Result<PathBuf> {
    std::fs::create_dir_all(dir)?;
    reports(dir, NEW).iter().skip(KEEP - 1).for_each(|p| drop(std::fs::remove_file(p)));
    let path = dir.join(format!("{NEW}{when}.txt"));
    std::fs::write(&path, without_home(body, &std::env::var(HOME).unwrap_or_default()))?;
    Ok(path)
}

struct Setup {
    program: &'static str,
    version: &'static str,
    after: Box<dyn Fn() + Send + Sync>,
}

static SETUP: OnceLock<Setup> = OnceLock::new();

/// Write a report when this program crashes, then do `after`. The program
/// ends after that: with a thread missing it would only look alive.
pub fn install(program: &'static str, version: &'static str, after: impl Fn() + Send + Sync + 'static) {
    if SETUP.set(Setup { program, version, after: Box::new(after) }).is_err() {
        return;
    }
    std::panic::set_hook(Box::new(|info| {
        crashed(&info.to_string());
        std::process::exit(101);
    }));
    sys::watch();
}

fn crashed(what: &str) {
    static ONCE: AtomicBool = AtomicBool::new(false);
    if ONCE.swap(true, Ordering::SeqCst) {
        // Another thread is at it, or this one crashed again in `after`.
        // Give that a chance to finish.
        std::thread::sleep(std::time::Duration::from_secs(10));
        return;
    }
    let Some(s) = SETUP.get() else { return };
    tracing::error!("crash: {what}");
    let (when, file) = sys::now();
    let log = std::fs::read(crate::log_dir().join("hidra.log")).unwrap_or_default();
    let body = format!(
        "Hidra {} ({})\n{}\n{when}\n\n{what}\nThread: {}\n\nStack:\n{}\n\nEnd of the log:\n{}\n",
        s.version,
        s.program,
        sys::version(),
        std::thread::current().name().unwrap_or("without a name"),
        sys::stack().join("\n"),
        last_lines(&String::from_utf8_lossy(&log), LOG_LINES)
    );
    if let Err(e) = write(&dir(), &file, &body) {
        tracing::error!("cannot write the crash report: {e}");
    }
    (s.after)();
}

#[cfg(windows)]
mod sys {
    use windows_sys::Wdk::System::SystemServices::RtlGetVersion;
    use windows_sys::Win32::Foundation::{HMODULE, MAX_PATH};
    use windows_sys::Win32::System::Diagnostics::Debug::{RtlCaptureStackBackTrace, SetUnhandledExceptionFilter, EXCEPTION_POINTERS};
    use windows_sys::Win32::System::LibraryLoader::{
        GetModuleFileNameW, GetModuleHandleExW, GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
    };
    use windows_sys::Win32::System::SystemInformation::{GetLocalTime, OSVERSIONINFOW};

    pub fn watch() {
        // SAFETY: the filter is a plain function that lives as long as the program.
        unsafe { SetUnhandledExceptionFilter(Some(filter)) };
    }

    /// For crashes outside of Rust, such as in a driver's DLL.
    unsafe extern "system" fn filter(e: *const EXCEPTION_POINTERS) -> i32 {
        const EXECUTE_HANDLER: i32 = 1;
        // SAFETY: Windows passes valid pointers for the duration of the call.
        let (code, at) = unsafe {
            let r = &*(*e).ExceptionRecord;
            (r.ExceptionCode, r.ExceptionAddress as usize)
        };
        super::crashed(&format!("exception {code:#010x} at {}", place(at)));
        EXECUTE_HANDLER
    }

    /// For people, and for the file name.
    pub fn now() -> (String, String) {
        // SAFETY: plain data filled in by Windows.
        let t = unsafe {
            let mut t = std::mem::zeroed();
            GetLocalTime(&mut t);
            t
        };
        let date = format!("{:04}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay);
        (format!("{date} {:02}:{:02}:{:02}", t.wHour, t.wMinute, t.wSecond), format!("{date}-{:02}{:02}{:02}", t.wHour, t.wMinute, t.wSecond))
    }

    pub fn version() -> String {
        // SAFETY: the size is set as the function asks.
        unsafe {
            let mut v: OSVERSIONINFOW = std::mem::zeroed();
            v.dwOSVersionInfoSize = size_of::<OSVERSIONINFOW>() as u32;
            RtlGetVersion(&mut v);
            format!("Windows {}.{}.{}", v.dwMajorVersion, v.dwMinorVersion, v.dwBuildNumber)
        }
    }

    /// Where the program was. Names need the symbols that tools/Publish.ps1
    /// keeps; the addresses here are what to look up in them.
    pub fn stack() -> Vec<String> {
        let mut frames = [std::ptr::null_mut(); 62];
        // SAFETY: the length matches the array.
        let n = unsafe { RtlCaptureStackBackTrace(1, frames.len() as u32, frames.as_mut_ptr(), std::ptr::null_mut()) };
        frames[..usize::from(n)].iter().map(|f| place(*f as usize)).collect()
    }

    /// File and offset of an address, like "hidra.exe+0x1234".
    fn place(at: usize) -> String {
        let mut module: HMODULE = std::ptr::null_mut();
        let mut name = [0u16; MAX_PATH as usize];
        // SAFETY: the address is only looked up; the length matches the buffer.
        let n = unsafe {
            let flags = GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT;
            if GetModuleHandleExW(flags, at as *const u16, &mut module) == 0 {
                return format!("{at:#x}");
            }
            GetModuleFileNameW(module, name.as_mut_ptr(), name.len() as u32)
        };
        let path = String::from_utf16_lossy(&name[..n as usize]);
        format!("{}+{:#x}", path.rsplit('\\').next().unwrap_or_default(), at - module as usize)
    }

    #[cfg(test)]
    mod tests {
        #[test]
        fn addresses_have_a_file() {
            assert!(super::stack().iter().any(|f| f.contains(".exe+0x")), "{:?}", super::stack());
            assert!(super::version().starts_with("Windows 10."));
        }
    }
}

#[cfg(unix)]
mod sys {
    use std::ffi::CStr;

    /// Crashes outside of Rust end the program; there is little such code in it.
    pub fn watch() {}

    /// For people, and for the file name.
    pub fn now() -> (String, String) {
        // SAFETY: plain data filled in by the system.
        let t = unsafe {
            let (now, mut t) = (libc::time(std::ptr::null_mut()), std::mem::zeroed());
            libc::localtime_r(&now, &mut t);
            t
        };
        let date = format!("{:04}-{:02}-{:02}", t.tm_year + 1900, t.tm_mon + 1, t.tm_mday);
        (format!("{date} {:02}:{:02}:{:02}", t.tm_hour, t.tm_min, t.tm_sec), format!("{date}-{:02}{:02}{:02}", t.tm_hour, t.tm_min, t.tm_sec))
    }

    /// Such as "macOS 26.1, arm64".
    #[cfg(target_os = "macos")]
    pub fn version() -> String {
        let run = |program: &str, arg: &str| std::process::Command::new(program).arg(arg).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
        format!("macOS {}, {}", run("/usr/bin/sw_vers", "-productVersion"), std::env::consts::ARCH)
    }

    /// Such as "Ubuntu 24.04.1 LTS, Linux 6.8.0, wayland, GNOME".
    #[cfg(target_os = "linux")]
    pub fn version() -> String {
        let release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
        let name = release.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).unwrap_or("unknown").trim_matches('"').to_string();
        let kernel = std::fs::read_to_string("/proc/sys/kernel/osrelease").unwrap_or_default();
        let desktop = ["XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP"].map(|v| std::env::var(v).unwrap_or_else(|_| "?".into()));
        format!("{name}, Linux {}, {}", kernel.trim(), desktop.join(", "))
    }

    /// Where the program was. Names need the symbols that the build keeps; the
    /// addresses here are what to look up in them.
    pub fn stack() -> Vec<String> {
        let mut frames = [std::ptr::null_mut(); 62];
        // SAFETY: the length matches the array.
        let n = unsafe { libc::backtrace(frames.as_mut_ptr(), frames.len() as i32) };
        frames[1..n.max(1) as usize].iter().map(|f| place(*f as usize)).collect()
    }

    /// File and offset of an address, like "hidra+0x1234".
    fn place(at: usize) -> String {
        // SAFETY: the address is only looked up, and the name lives as long as
        // the file is loaded, which it is while it is on the stack.
        unsafe {
            let mut info: libc::Dl_info = std::mem::zeroed();
            if libc::dladdr(at as *const _, &mut info) == 0 || info.dli_fname.is_null() {
                return format!("{at:#x}");
            }
            let path = CStr::from_ptr(info.dli_fname).to_string_lossy();
            format!("{}+{:#x}", path.rsplit('/').next().unwrap_or_default(), at - info.dli_fbase as usize)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_are_shown_once_and_few_are_kept() {
        let dir = std::env::temp_dir().join(format!("hidra-crash-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(unseen(&dir), None);
        for i in 0..8 {
            write(&dir, &format!("2026-12-16-00000{i}"), "x").unwrap();
        }
        assert_eq!(reports(&dir, NEW).len(), KEEP);
        assert!(unseen(&dir).unwrap().ends_with("crash-2026-12-16-000007.txt"));
        mark_seen(&dir);
        assert_eq!(unseen(&dir), None);
        write(&dir, "2026-12-17-000000", "x").unwrap();
        mark_seen(&dir);
        assert_eq!(reports(&dir, SEEN).len(), KEEP);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn what_goes_in() {
        assert_eq!(without_home(r#"C:\Users\Ann\x "C:\\Users\\Ann\\y""#, r"C:\Users\Ann"), format!(r#"{HOME_NAME}\x "{HOME_NAME}\\y""#));
        assert_eq!(last_lines("a\nb\nc", 2), "b\nc");
        assert_eq!(last_lines("a", 2), "a");
    }
}
