//! Which of our programs run, and how they reach each other: a locked file per
//! program says which process it is, and signals tell that process what to do.
//! The lock is gone when the process is, however it ended.

use std::fs::File;
use std::os::fd::AsRawFd;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub const TITLE: &str = "Hidra settings";
pub const WIDGET_TITLE: &str = "Hidra widget";
pub const APP: &str = "hidra";
pub const SETTINGS: &str = "hidra-settings";
const WIDGET: &str = "hidra-widget";

/// Opens files and web pages in the program for them.
const OPENER: &str = if cfg!(target_os = "macos") { "open" } else { "xdg-open" };

/// Asks the settings program to come to the front.
pub const SHOW: i32 = libc::SIGUSR1;

fn lock_file(name: &str) -> PathBuf {
    let dir = std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from).filter(|d| d.is_dir()).unwrap_or_else(crate::log_dir);
    let _ = std::fs::create_dir_all(&dir);
    dir.join(format!("{name}.lock"))
}

fn whole_file() -> libc::flock {
    // SAFETY: plain data, for which zero means "from the start to the end".
    let mut l: libc::flock = unsafe { std::mem::zeroed() };
    l.l_type = libc::F_WRLCK as _;
    l
}

/// Become the one settings program. False if there is one already.
pub fn claim() -> bool {
    claim_name(SETTINGS)
}

/// Become the one widget. False if there is one already.
pub fn claim_widget() -> bool {
    claim_name(WIDGET)
}

/// Whether the settings window is open, or about to be.
pub fn settings_running() -> bool {
    holder(SETTINGS).is_some()
}

pub fn widget_running() -> bool {
    holder(WIDGET).is_some()
}

pub fn close_widget() -> bool {
    end(WIDGET)
}

/// Be the only process with this name. The file stays open on purpose, so the
/// lock lives as long as the process.
pub fn claim_name(name: &str) -> bool {
    let Ok(file) = File::options().create(true).truncate(false).write(true).open(lock_file(name)) else { return false };
    // SAFETY: an open file and a lock that outlives the call.
    let ours = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_SETLK, &whole_file()) } == 0;
    if ours {
        std::mem::forget(file);
    }
    ours
}

/// The process that claimed `name`. Never ask for our own: closing the file
/// again would end our lock.
pub fn holder(name: &str) -> Option<i32> {
    let file = File::options().read(true).write(true).open(lock_file(name)).ok()?;
    let mut lock = whole_file();
    // SAFETY: an open file and a lock that outlives the call.
    let asked = unsafe { libc::fcntl(file.as_raw_fd(), libc::F_GETLK, &mut lock) } == 0;
    (asked && i64::from(lock.l_type) != i64::from(libc::F_UNLCK)).then_some(lock.l_pid)
}

pub fn signal(pid: i32, signal: i32) {
    // SAFETY: no memory involved.
    unsafe { libc::kill(pid, signal) };
}

/// Ask a program of ours to end the normal way, and wait for it. False if it is
/// still there after five seconds.
pub fn end(name: &str) -> bool {
    for i in 0..100 {
        let Some(pid) = holder(name) else { return true };
        // Again now and then: one that is still starting may have missed it.
        if i % 20 == 0 {
            signal(pid, libc::SIGTERM);
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

/// Close the settings program; it saves first.
pub fn close() -> bool {
    end(SETTINGS)
}

fn is_program(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Start a program that goes on without us.
pub fn start(program: &Path, args: &[&str]) -> std::io::Result<()> {
    let mut c = Command::new(program);
    c.args(args).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    if let Some(dir) = program.parent().filter(|d| d.is_dir()) {
        c.current_dir(dir);
    }
    // SAFETY: setsid may be called between fork and exec.
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        })
    };
    let mut child = c.spawn()?;
    // Someone has to look when it ends, or it stays around as a zombie.
    std::thread::spawn(move || child.wait());
    Ok(())
}

/// Open a program, file or web page the way a double click does.
pub fn open(what: &str, args: &str) -> Result<(), String> {
    let path = Path::new(what);
    let r = if is_program(path) {
        start(path, &args.split_whitespace().collect::<Vec<_>>())
    } else if path.extension().is_some_and(|e| e == "desktop") {
        start(Path::new("gio"), &["launch", what])
    } else {
        // A command such as `steam` is fine too.
        let found = std::env::var_os("PATH").and_then(|p| std::env::split_paths(&p).map(|d| d.join(what)).find(|p| is_program(p)));
        match found.filter(|_| !what.contains('/')) {
            Some(p) => start(&p, &args.split_whitespace().collect::<Vec<_>>()),
            None => start(Path::new(OPENER), &[what]),
        }
    };
    r.map_err(|e| format!("cannot open {what}: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_at_a_time() {
        let name = format!("hidra-test-{}", std::process::id());
        assert_eq!(holder(&name), None);
        // Another process has to hold it: a process doesn't see its own lock.
        // SAFETY: the child only makes system calls and ends without cleaning up.
        let child = unsafe { libc::fork() };
        if child == 0 {
            claim_name(&name);
            std::thread::sleep(std::time::Duration::from_secs(20));
            // SAFETY: as above.
            unsafe { libc::_exit(0) };
        }
        let seen = (0..100).find_map(|_| {
            std::thread::sleep(std::time::Duration::from_millis(20));
            holder(&name)
        });
        assert_eq!(seen, Some(child));
        assert!(!claim_name(&name));
        signal(child, libc::SIGKILL);
        // SAFETY: waits for our own child.
        unsafe { libc::waitpid(child, std::ptr::null_mut(), 0) };
        assert_eq!(holder(&name), None);
        assert!(claim_name(&name));
        let _ = std::fs::remove_file(lock_file(&name));
    }
}
