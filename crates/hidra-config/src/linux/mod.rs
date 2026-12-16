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

/// Call `changed` when a file in `dir` whose name `matters` comes, goes or
/// changes. Waits on a thread of its own; no polling.
pub fn watch_dir(dir: PathBuf, matters: impl Fn(&str) -> bool + Send + 'static, changed: impl Fn() + Send + 'static) {
    const WHAT: WatchMask = WatchMask::CREATE.union(WatchMask::CLOSE_WRITE).union(WatchMask::MOVED_TO).union(WatchMask::DELETE).union(WatchMask::ATTRIB);
    std::thread::spawn(move || {
        let mut buffer = [0; 4096];
        let watch = Inotify::init().and_then(|i| i.watches().add(&dir, WHAT).map(|_| i));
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
    fn changes_in_a_folder() {
        let dir = std::env::temp_dir().join(format!("hidra-watch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        watch_dir(dir.clone(), |n| n.starts_with('a'), move || {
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
