//! Linux glue: the main loop and what wakes it, hot-plug and notices.
//! The same functions as in `win.rs`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex};

use hidra_config::linux;

pub use crate::unix::*;
use crate::worker::Cmd;

/// Wakes the main thread.
#[derive(Clone)]
pub struct Waker(Sender<()>);

impl Waker {
    pub fn wake(&self) {
        let _ = self.0.send(());
    }
}

/// The main thread's side of it.
pub struct MainLoop {
    woken: Receiver<()>,
    ending: Arc<AtomicBool>,
}

/// Call this before anything starts a thread. At logoff and shutdown the system
/// asks programs to end with a signal, and so does `hidra --quit`.
pub fn main_loop() -> (Waker, MainLoop) {
    let (tx, woken) = channel();
    let ending = Arc::new(AtomicBool::new(false));
    let (waker, end) = (Waker(tx), Arc::clone(&ending));
    let w = Mutex::new(waker.clone());
    linux::on_signals(&[libc::SIGTERM, libc::SIGINT, libc::SIGHUP], move |_| {
        end.store(true, Ordering::SeqCst);
        w.lock().unwrap().wake();
    });
    (waker, MainLoop { woken, ending })
}

impl MainLoop {
    /// Calls `on_wake` for each wake-up, until it returns false or the app has to
    /// end.
    pub fn run(&self, mut on_wake: impl FnMut() -> bool) {
        while self.woken.recv().is_ok() {
            while self.woken.try_recv().is_ok() {}
            if self.ending.load(Ordering::SeqCst) || !on_wake() {
                return;
            }
        }
    }
}

/// For the log.
pub fn about() -> String {
    let var = |v| std::env::var(v).unwrap_or_else(|_| "?".into());
    format!("{} on {}", var("XDG_CURRENT_DESKTOP"), var("XDG_SESSION_TYPE"))
}

/// Tell the worker when a HID device comes or goes, or when we are let in to one:
/// that happens a moment after it came.
pub fn register_hotplug(tx: Sender<Cmd>) {
    linux::watch_devices(move || {
        let _ = tx.send(Cmd::Rediscover);
    });
}

pub fn track_foreground(tx: Sender<Cmd>) {
    linux::desktop::watch_front(move |program| {
        let _ = tx.send(Cmd::Foreground(program));
    });
}

/// Call `changed` whenever a file in `dir` is created, renamed or written.
pub fn watch_dir(dir: PathBuf, changed: impl Fn() + Send + 'static) {
    linux::watch_dir(dir, changed);
}

/// On its own thread, because the desktop may take its time to answer.
pub fn toast(title: &str, text: &str) {
    notify(title, text, None);
}

/// A notice that the desktop shows for a moment and doesn't keep. A new one replaces it.
pub fn popup(title: &str, text: &str) {
    static LAST: Mutex<u32> = Mutex::new(0);
    notify(title, text, Some(&LAST));
}

fn notify(title: &str, text: &str, popup: Option<&'static Mutex<u32>>) {
    let (title, text) = (title.to_string(), text.to_string());
    std::thread::spawn(move || {
        let show = || -> zbus::Result<()> {
            let mut hints = HashMap::from([("desktop-entry", zbus::zvariant::Value::from("hidra"))]);
            hints.extend(popup.map(|_| ("transient", true.into())));
            let mut last = popup.map(|p| p.lock().unwrap());
            let replaces = last.as_deref().copied().unwrap_or_default();
            let message = ("Hidra", replaces, "hidra", title.as_str(), text.as_str(), [""; 0].as_slice(), hints, popup.map_or(-1i32, |_| 1600));
            const NAME: &str = "org.freedesktop.Notifications";
            let reply = zbus::blocking::Connection::session()?.call_method(Some(NAME), "/org/freedesktop/Notifications", Some(NAME), "Notify", &message)?;
            if let Some(last) = last.as_deref_mut() {
                *last = reply.body().deserialize()?;
            }
            Ok(())
        };
        if let Err(e) = show() {
            tracing::warn!("no notice: {e}");
        }
    });
}
