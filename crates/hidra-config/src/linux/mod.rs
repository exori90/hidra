//! What both programs need from Linux.

pub mod desktop;

use std::path::PathBuf;
use std::time::Duration;

use inotify::{Inotify, WatchMask};

/// Call `on` for each of these signals instead of ending. Call this before any
/// thread is started, because threads take over what their creator blocks.
pub fn on_signals(signals: &[i32], on: impl Fn(i32) + Send + 'static) {
    // SAFETY: the set is made by sigemptyset before anything reads it.
    let set = unsafe {
        let mut set = std::mem::zeroed();
        libc::sigemptyset(&mut set);
        for s in signals {
            libc::sigaddset(&mut set, *s);
        }
        libc::pthread_sigmask(libc::SIG_BLOCK, &set, std::ptr::null_mut());
        set
    };
    std::thread::spawn(move || loop {
        let mut signal = 0;
        // SAFETY: both outlive the call.
        if unsafe { libc::sigwait(&set, &mut signal) } == 0 {
            on(signal);
        }
    });
}

/// What can happen to a file: it comes, goes, or gets other rights.
const COMES_OR_GOES: WatchMask = WatchMask::CREATE.union(WatchMask::MOVED_TO).union(WatchMask::DELETE).union(WatchMask::ATTRIB);

/// Call `changed` when a file in `dir` comes, goes or is written.
pub fn watch_dir(dir: PathBuf, changed: impl Fn() + Send + 'static) {
    watch(dir, COMES_OR_GOES.union(WatchMask::CLOSE_WRITE), |_| true, changed);
}

/// Call `changed` when a HID device comes or goes, or when we are let in to one. Not
/// when one is written to: we do that ourselves, and would go round in circles.
pub fn watch_devices(changed: impl Fn() + Send + 'static) {
    watch("/dev".into(), COMES_OR_GOES, |name| name.starts_with("hidraw"), changed);
}

/// Waits on a thread of its own; no polling.
fn watch(dir: PathBuf, what: WatchMask, matters: impl Fn(&str) -> bool + Send + 'static, changed: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        let watch = Inotify::init().and_then(|i| i.watches().add(&dir, what).map(|_| i));
        let mut watch = match watch {
            Ok(w) => w,
            Err(e) => return tracing::warn!("cannot watch {}: {e}", dir.display()),
        };
        loop {
            let mut look = |w: &mut Inotify, wait| {
                let events = if wait { w.read_events_blocking(&mut buffer) } else { w.read_events(&mut buffer) };
                events.map(|mut e| e.any(|e| e.name.and_then(|n| n.to_str()).is_some_and(&matters)))
            };
            match look(&mut watch, true) {
                Ok(true) => {
                    // More comes right after it.
                    std::thread::sleep(Duration::from_millis(300));
                    while look(&mut watch, false).is_ok() {}
                    changed();
                }
                Ok(false) => {}
                Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                Err(e) => return tracing::warn!("no longer watching {}: {e}", dir.display()),
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn writing_to_a_device_is_no_change() {
        let dir = std::env::temp_dir().join(format!("hidra-devices-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a"), "").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        watch(dir.clone(), COMES_OR_GOES, |_| true, move || {
            let _ = tx.send(());
        });
        std::thread::sleep(Duration::from_millis(200));
        std::fs::write(dir.join("a"), "x").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(700)).is_err());
        std::fs::remove_file(dir.join("a")).unwrap();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn changes_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("hidra-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        watch(dir.clone(), COMES_OR_GOES.union(WatchMask::CLOSE_WRITE), |n| n.starts_with('a'), move || {
            let _ = tx.send(());
        });
        std::thread::sleep(Duration::from_millis(200));
        std::fs::write(dir.join("b"), "").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(700)).is_err());
        for _ in 0..3 {
            std::fs::write(dir.join("a"), "x").unwrap();
        }
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(700)).is_err(), "once for all three");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
