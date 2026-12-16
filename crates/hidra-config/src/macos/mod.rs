//! What both programs need from macOS.

pub mod desktop;

use std::path::PathBuf;
use std::time::Duration;

use notify::{RecursiveMode, Watcher};

pub use crate::unix::on_signals;

/// Call `changed` when a file in `dir` comes, goes or is written. Waits on a thread
/// of its own; no polling.
pub fn watch_dir(dir: PathBuf, changed: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        let (tx, rx) = std::sync::mpsc::channel();
        let watcher = notify::recommended_watcher(tx).and_then(|mut w| w.watch(&dir, RecursiveMode::NonRecursive).map(|()| w));
        // Watches for as long as it exists.
        let _watcher = match watcher {
            Ok(w) => w,
            Err(e) => return tracing::warn!("cannot watch {}: {e}", dir.display()),
        };
        while let Ok(event) = rx.recv() {
            if event.is_ok_and(|e| e.kind.is_access()) {
                continue;
            }
            // More comes right after it.
            std::thread::sleep(Duration::from_millis(300));
            while rx.try_recv().is_ok() {}
            changed();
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
        watch_dir(dir.clone(), move || {
            let _ = tx.send(());
        });
        std::thread::sleep(Duration::from_secs(2));
        while rx.try_recv().is_ok() {}
        std::fs::write(dir.join("a"), "x").unwrap();
        rx.recv_timeout(Duration::from_secs(10)).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
