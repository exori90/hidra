//! Older (NXP) mice as the app sees them. Most writes get no answer, so the
//! only proof that one worked is the mouse itself.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use corsair_proto::nxp::{self, DpiStage};
use hidra_core::{ButtonSource, ModelInfo, Mouse, MouseControl, SharedTransport, TakenOver, TransportError};
use hidra_hid::Handle;

/// A device we hold.
pub trait Restore: Send + Sync {
    /// Give it back. Does nothing the second time.
    fn restore(&self);
}

/// Every mouse and keyboard we hold, for `restore_all`.
static HELD: Mutex<Vec<Weak<dyn Restore>>> = Mutex::new(Vec::new());

pub fn register(held: Arc<dyn Restore>) -> Result<(), TransportError> {
    let mut all = HELD.lock().map_err(|_| poisoned())?;
    all.retain(|h| h.strong_count() > 0);
    all.push(Arc::downgrade(&held));
    Ok(())
}

/// Without a heartbeat for this long the PC was asleep, and the mouse may have
/// lost its power and our settings. It can't be asked.
pub const SLEPT: Duration = Duration::from_secs(45);

pub struct NxpMouse {
    model: &'static ModelInfo,
    transport: SharedTransport,
    events: Option<Handle>,
}

impl NxpMouse {
    pub fn new(model: &'static ModelInfo, transport: SharedTransport, events: Option<Handle>) -> Self {
        Self { model, transport, events }
    }

    fn enter(&self) -> Result<Arc<Held>, TransportError> {
        let held = Arc::new(Held {
            model: self.model,
            transport: self.transport.clone(),
            before: Mutex::new(None),
            seen: Mutex::new(Instant::now()),
            restored: AtomicBool::new(false),
        });
        // Register first, so a crash right after the write can't leak.
        register(held.clone())?;
        held.send(&nxp::set_software_mode(true))?;
        Ok(held)
    }
}

impl Mouse for NxpMouse {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let events = self.events.take().ok_or_else(|| TransportError("no event collection".into()))?;
        Ok((self.enter()?, Box::new(Buttons { events, model: self.model })))
    }

    /// These mice can't tell which mode they are in, and we don't write to a
    /// mouse that nothing is configured for.
    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        Ok(false)
    }
}

/// A mouse in software mode; undoes everything when it drops.
struct Held {
    model: &'static ModelInfo,
    transport: SharedTransport,
    /// The DPI stage in use when we came, as the mouse described it.
    before: Mutex<Option<DpiStage>>,
    seen: Mutex<Instant>,
    restored: AtomicBool,
}

pub fn poisoned() -> TransportError {
    TransportError("poisoned".into())
}

impl Held {
    fn send(&self, payload: &[u8]) -> Result<(), TransportError> {
        self.transport.lock().map_err(|_| poisoned())?.send(payload)
    }

    fn get(&self, request: &[u8]) -> Result<Option<Vec<u8>>, TransportError> {
        self.transport.lock().map_err(|_| poisoned())?.request(request, &|r| r.starts_with(request))
    }

    fn stage(&self) -> Result<Option<DpiStage>, TransportError> {
        let Some(n) = self.get(&nxp::GET_STAGE)?.as_deref().and_then(nxp::parse_stage) else { return Ok(None) };
        Ok(self.get(&nxp::get_dpi(n))?.as_deref().and_then(nxp::parse_dpi))
    }
}

impl Restore for Held {
    fn restore(&self) {
        if self.restored.swap(true, Ordering::SeqCst) {
            return;
        }
        let all_normal = vec![1; self.model.buttons.len()];
        let dpi = self.before.lock().ok().and_then(|b| *b);
        let undo = dpi.map(|d| nxp::set_dpi(&d).to_vec()).into_iter();
        let undo = undo.chain(nxp::set_key_input(self.model.button_ids, &all_normal)).chain([nxp::set_software_mode(false).to_vec()]);
        for payload in undo {
            let _ = self.send(&payload);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.restore();
    }
}

/// Give back everything we hold. Safe to call more than once.
pub fn restore_all() {
    let all = HELD.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default();
    for h in all.iter().filter_map(Weak::upgrade) {
        h.restore();
    }
}

impl MouseControl for Held {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        let before = std::mem::replace(&mut *self.seen.lock().map_err(|_| poisoned())?, Instant::now());
        Ok(before.elapsed() < SLEPT)
    }

    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError> {
        let mut map = map.to_vec();
        for &p in self.model.protected {
            if let Some(b) = map.get_mut(usize::from(p)) {
                *b = 1;
            }
        }
        self.send(&nxp::set_key_input(self.model.button_ids, &map).ok_or_else(|| TransportError("key map does not fit".into()))?)
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        self.send(&nxp::set_colors(self.model.led_ids, leds).ok_or_else(|| TransportError("wrong number of lights".into()))?)
    }

    /// Nothing is stored that could dim our colours.
    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        Ok(false)
    }

    /// Changes the stage in use, in the mouse's working memory only.
    fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        let mut before = self.before.lock().map_err(|_| poisoned())?;
        let stage = match *before {
            Some(s) => s,
            None => {
                let s = self.stage()?.ok_or_else(|| TransportError("the mouse doesn't tell its DPI".into()))?;
                *before = Some(s);
                s
            }
        };
        self.send(&nxp::set_dpi(&stage.with_dpi(value)))
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        Ok(self.stage()?.map(|s| s.dpi()))
    }
}

struct Buttons {
    events: Handle,
    model: &'static ModelInfo,
}

impl ButtonSource for Buttons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        let data = self.events.read_timeout(65, timeout_ms).map_err(|e| TransportError(e.to_string()))?;
        Ok(nxp::parse_buttons(&data, self.model.button_ids))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;

    #[test]
    fn takes_over_and_gives_back() {
        let stage = [0x0E, 0x13, 0xD2, 0x00, 0x00, 0xDC, 0x05, 0xDC, 0x05, 1, 2, 3];
        let dev = FakeTransport::new()
            .on(&[0x07], None)
            .on(&[0x0E, 0x13, 0x02, 0x00], Some(&[0x0E, 0x13, 0x02, 0x00, 0x02]))
            .on(&[0x0E, 0x13, 0xD2, 0x00], Some(&stage));
        let log = Arc::clone(&dev.sent);
        // M65 PRO RGB: 8 buttons, 3 lights.
        let mouse = NxpMouse::new(corsair_devices::model(0x1B2E).unwrap(), share(dev), None);
        let held = mouse.enter().unwrap();
        assert!(held.heartbeat().unwrap());
        // Left is protected, so it stays on.
        held.set_key_map(&[0, 1, 1, 0, 1, 1, 1, 1]).unwrap();
        held.set_lighting(&[[9, 8, 7]; 3]).unwrap();
        assert!(held.set_lighting(&[[9, 8, 7]]).is_err());
        held.set_dpi(800).unwrap();
        held.set_dpi(1600).unwrap();
        drop(held);
        let sent = log.lock().unwrap().clone();
        assert_eq!(sent[0], [0x07, 0x04, 0x02]);
        assert_eq!(sent[1][..12], [0x07, 0x40, 8, 0, 1, 0x80, 2, 0x80, 3, 0x80, 4, 0x40]);
        assert_eq!(sent[2], [0x07, 0x22, 3, 1, 1, 9, 8, 7, 2, 9, 8, 7, 3, 9, 8, 7]);
        assert_eq!(sent[5], [0x07, 0x13, 0xD2, 0, 0, 0x20, 0x03, 0x20, 0x03, 1, 2, 3]);
        assert_eq!(sent[6][5..9], [0x40, 0x06, 0x40, 0x06]);
        let n = sent.len();
        assert_eq!(sent[n - 3], [0x07, 0x13, 0xD2, 0, 0, 0xDC, 0x05, 0xDC, 0x05, 1, 2, 3]);
        assert!(sent[n - 2][4..].chunks(2).all(|b| b[1] == 0x80));
        assert_eq!(sent[n - 1], [0x07, 0x04, 0x01]);
    }

    #[test]
    fn dpi_is_left_alone_if_it_cant_be_undone() {
        let dev = FakeTransport::new().on(&[0x07], None).on(&[0x0E], None);
        let log = Arc::clone(&dev.sent);
        let held = NxpMouse::new(corsair_devices::model(0x1B2E).unwrap(), share(dev), None).enter().unwrap();
        assert!(held.set_dpi(800).is_err());
        assert!(!log.lock().unwrap().iter().any(|s| s[..2] == [0x07, 0x13]));
    }
}
