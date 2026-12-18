//! Which programs have a window, and which is in front.
//!
//! X11 says so. Wayland doesn't tell programs about each other, but most games
//! run in its X11 part (Steam, Proton, Wine), which still does. With any other
//! window in front, X11 says that there is none.

use hidra_core::processes::processes;
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{Atom, AtomEnum, ChangeWindowAttributesAux, ConnectionExt, EventMask, PropMode, Window};
use x11rb::properties::WmHints;
use x11rb::protocol::Event;
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

struct Desktop {
    x: RustConnection,
    root: Window,
}

impl Desktop {
    fn open() -> Result<Self> {
        let (x, screen) = x11rb::connect(None)?;
        let root = x.setup().roots[screen].root;
        Ok(Self { x, root })
    }

    fn atom(&self, name: &str) -> Result<Atom> {
        Ok(self.x.intern_atom(false, name.as_bytes())?.reply()?.atom)
    }

    fn numbers(&self, window: Window, property: &str) -> Result<Vec<u32>> {
        let p = self.x.get_property(false, window, self.atom(property)?, AtomEnum::ANY, 0, 4096)?.reply()?;
        Ok(p.value32().map(Iterator::collect).unwrap_or_default())
    }

    /// The program a window belongs to.
    fn program(&self, window: Window) -> Option<String> {
        let pid = self.numbers(window, "_NET_WM_PID").ok()?.first().copied();
        let name = pid.and_then(|pid| processes().into_iter().find(|(p, _)| *p == pid)).map(|(_, name)| name);
        name.or_else(|| {
            // In a sandbox a process has other numbers. The class comes after the
            // name of the window, each with a 0 at the end.
            let p = self.x.get_property(false, window, AtomEnum::WM_CLASS, AtomEnum::STRING, 0, 1024).ok()?.reply().ok()?;
            let class = p.value.split(|b| *b == 0).nth(1)?;
            (!class.is_empty()).then(|| String::from_utf8_lossy(class).into_owned())
        })
    }

    fn in_front(&self) -> Option<String> {
        let window = self.numbers(self.root, "_NET_ACTIVE_WINDOW").ok()?.first().copied().filter(|w| *w != 0)?;
        self.program(window)
    }
}

/// Ask the window manager to leave the keyboard where it is, when this window of ours comes
/// up and when someone clicks on it. Call it before the window shows.
pub fn never_focus(window: Window) -> Result<()> {
    let d = Desktop::open()?;
    // A time of 0 says that nobody asked for this window just now.
    d.x.change_property32(PropMode::REPLACE, window, d.atom("_NET_WM_USER_TIME")?, AtomEnum::CARDINAL, &[0])?.check()?;
    let mut hints = WmHints::get(&d.x, window)?.reply()?.unwrap_or_default();
    hints.input = Some(false);
    hints.set(&d.x, window)?.check()?;
    Ok(())
}

/// Where the pointer is on the screen, in pixels. `None` without X11.
pub fn pointer() -> Option<[f32; 2]> {
    thread_local! {
        // Asked for again and again while something is dragged.
        static DESKTOP: Option<Desktop> = Desktop::open().ok();
    }
    DESKTOP.with(|d| {
        let d = d.as_ref()?;
        let p = d.x.query_pointer(d.root).ok()?.reply().ok()?;
        Some([p.root_x.into(), p.root_y.into()])
    })
}

/// Names of the programs with a window, sorted.
pub fn open_programs() -> Vec<String> {
    let names = |d: Desktop| Ok(d.numbers(d.root, "_NET_CLIENT_LIST")?.into_iter().filter_map(|w| d.program(w)).collect());
    let mut names: Vec<String> = Desktop::open().and_then(names).unwrap_or_default();
    names.retain(|n| n != crate::window::SETTINGS);
    names.sort_by_key(|n| n.to_lowercase());
    names.dedup();
    names
}

/// Call `changed` with the program in front, now and whenever that is another
/// one. "" means none, or one that we can't see.
pub fn watch_front(changed: impl Fn(String) + Send + 'static) {
    std::thread::spawn(move || {
        let watch = || -> Result<()> {
            let d = Desktop::open()?;
            let active = d.atom("_NET_ACTIVE_WINDOW")?;
            d.x.change_window_attributes(d.root, &ChangeWindowAttributesAux::new().event_mask(EventMask::PROPERTY_CHANGE))?.check()?;
            let mut last = None;
            loop {
                let now = d.in_front().unwrap_or_default();
                if last.as_ref() != Some(&now) {
                    changed(now.clone());
                    last = Some(now);
                }
                while !matches!(d.x.wait_for_event()?, Event::PropertyNotify(e) if e.atom == active) {}
            }
        };
        if let Err(e) = watch() {
            tracing::warn!("profiles won't follow the program in front: {e}");
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[ignore = "opens an xterm; needs X11 and a window manager"]
    fn a_window_comes_to_the_front() {
        let (tx, rx) = std::sync::mpsc::channel();
        watch_front(move |p| {
            let _ = tx.send(p);
        });
        let wait = || rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!(wait(), "");
        let mut xterm = std::process::Command::new("xterm").spawn().unwrap();
        assert_eq!(wait(), "xterm");
        assert_eq!(open_programs(), ["xterm"]);
        xterm.kill().unwrap();
        xterm.wait().unwrap();
    }
}
