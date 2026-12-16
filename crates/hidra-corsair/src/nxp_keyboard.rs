//! Older (NXP) keyboards. They don't answer writes either, so this has much in
//! common with `nxp_mouse`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use corsair_proto::nxp::{self, KeyMode};
use hidra_core::model::{KeyboardInfo, LightFormat};
use hidra_core::{ButtonSource, ModelInfo, Mouse, MouseControl, SharedTransport, TakenOver, TransportError};
use hidra_hid::Handle;

use crate::nxp_mouse::{poisoned, register, Restore, SLEPT};

/// Keys have numbers below this.
const KEYS: u8 = 144;
/// The keyboard needs a moment after a change of mode (ckb).
const PAUSE: Duration = Duration::from_millis(30);

pub struct NxpKeyboard {
    model: &'static ModelInfo,
    info: KeyboardInfo,
    transport: SharedTransport,
    events: Option<Handle>,
}

impl NxpKeyboard {
    /// `None` if the model is no keyboard.
    pub fn new(model: &'static ModelInfo, transport: SharedTransport, events: Option<Handle>) -> Option<Self> {
        Some(Self { model, info: model.keyboard?, transport, events })
    }

    fn enter(&self) -> Result<Arc<Held>, TransportError> {
        let held = Arc::new(Held {
            model: self.model,
            info: self.info,
            transport: self.transport.clone(),
            keys: Mutex::new(Keys { buttons: vec![1; self.model.buttons.len()], locked: false }),
            seen: Mutex::new(Instant::now()),
            restored: AtomicBool::new(false),
        });
        // Register first, so a crash right after the write can't leak.
        register(held.clone())?;
        held.send([nxp::set_software_mode(true)])?;
        std::thread::sleep(PAUSE);
        held.write_keys()?;
        Ok(held)
    }
}

impl Mouse for NxpKeyboard {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let events = self.events.take().ok_or_else(|| TransportError("no event collection".into()))?;
        Ok((self.enter()?, Box::new(KeyEvents { events, model: self.model })))
    }

    /// It can't tell which mode it is in, and we don't write to a keyboard that
    /// nothing is configured for.
    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        Ok(false)
    }
}

struct Keys {
    /// 1 = works as usual, 0 = only reports to us; one per button.
    buttons: Vec<u8>,
    /// The Windows keys are off.
    locked: bool,
}

struct Held {
    model: &'static ModelInfo,
    info: KeyboardInfo,
    transport: SharedTransport,
    keys: Mutex<Keys>,
    seen: Mutex<Instant>,
    restored: AtomicBool,
}

impl Held {
    fn send<P: AsRef<[u8]>>(&self, packets: impl IntoIterator<Item = P>) -> Result<(), TransportError> {
        let mut t = self.transport.lock().map_err(|_| poisoned())?;
        packets.into_iter().try_for_each(|p| t.send(p.as_ref()))
    }

    /// Say for every key what it does, so that typing doesn't depend on what
    /// the keyboard does by itself in software mode.
    fn write_keys(&self) -> Result<(), TransportError> {
        let keys = self.keys.lock().map_err(|_| poisoned())?;
        let bound = self.model.button_ids.iter().zip(&keys.buttons).filter(|(_, &normal)| normal == 0).map(|(id, _)| *id);
        let locked = self.info.windows_keys.iter().copied().filter(|_| keys.locked);
        let ours: Vec<u8> = bound.chain(locked).chain(self.info.functions.iter().map(|f| f.key)).collect();
        let all: Vec<_> = (0..KEYS).map(|k| (k, if ours.contains(&k) { KeyMode::Event } else { KeyMode::Normal })).collect();
        self.send(nxp::set_keys(&all))
    }
}

impl Restore for Held {
    fn restore(&self) {
        if self.restored.swap(true, Ordering::SeqCst) {
            return;
        }
        let normal = |k| match self.info.functions.iter().find(|f| f.key == k) {
            Some(f) if f.action == "keyboard:lock" => KeyMode::Lock,
            Some(_) => KeyMode::Light,
            None => KeyMode::Normal,
        };
        let all: Vec<_> = (0..KEYS).map(|k| (k, normal(k))).collect();
        let _ = self.send(nxp::set_keys(&all));
        // ckb found that once is not always enough.
        for _ in 0..2 {
            std::thread::sleep(PAUSE);
            let _ = self.send([nxp::set_software_mode(false)]);
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.restore();
    }
}

impl MouseControl for Held {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        let before = std::mem::replace(&mut *self.seen.lock().map_err(|_| poisoned())?, Instant::now());
        Ok(before.elapsed() < SLEPT)
    }

    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError> {
        self.keys.lock().map_err(|_| poisoned())?.buttons = map.to_vec();
        self.write_keys()
    }

    fn set_windows_lock(&self, on: bool) -> Result<(), TransportError> {
        self.keys.lock().map_err(|_| poisoned())?.locked = on;
        self.write_keys()
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        self.send(match self.info.lights {
            LightFormat::Nxp24 => nxp::key_colors_24(leds),
            LightFormat::Nxp9 => nxp::key_colors_9(leds),
            LightFormat::Zones => nxp::zone_colors(leds),
            LightFormat::Planar | LightFormat::Rgb | LightFormat::Own => return Err(TransportError("not a light format of this protocol".into())),
        })
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        Ok(false)
    }

    fn set_dpi(&self, _: u16) -> Result<(), TransportError> {
        Err(TransportError("a keyboard has no DPI".into()))
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        Ok(None)
    }
}

struct KeyEvents {
    events: Handle,
    model: &'static ModelInfo,
}

impl ButtonSource for KeyEvents {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        let data = self.events.read_timeout(65, timeout_ms).map_err(|e| TransportError(e.to_string()))?;
        Ok((data.first() == Some(&3)).then(|| self.model.key_bits(|k| nxp::key_down(&data, k))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;

    /// The mode last written for each key.
    fn modes(sent: &[Vec<u8>]) -> Vec<u8> {
        let mut m = vec![0; KEYS.into()];
        for p in sent.iter().filter(|p| p[..2] == [0x07, 0x40]) {
            assert_eq!(p.len(), 4 + 2 * usize::from(p[2]));
            p[4..].chunks(2).for_each(|c| m[usize::from(c[0])] = c[1]);
        }
        m
    }

    #[test]
    fn typing_keys_always_type() {
        let dev = FakeTransport::new().on(&[0x07], None).on(&[0x7F], None);
        let log = Arc::clone(&dev.sent);
        let sent = || log.lock().unwrap().clone();
        // K95 RGB: G1 is key 120; lock 96, brightness 71, Windows 61 and 68.
        let held = NxpKeyboard::new(corsair_devices::model(0x1B11).unwrap(), share(dev), None).unwrap().enter().unwrap();
        assert_eq!(sent()[0], [0x07, 0x04, 0x02]);
        let only_events = |m: Vec<u8>| -> Vec<usize> {
            assert!(m.iter().all(|&b| b == 0x40 || b == 0x80));
            (0..m.len()).filter(|&k| m[k] == 0x40).collect()
        };
        assert_eq!(only_events(modes(&sent())), [71, 96]);
        let mut map = vec![1; held.model.buttons.len()];
        map[0] = 0;
        held.set_key_map(&map).unwrap();
        held.set_windows_lock(true).unwrap();
        assert_eq!(only_events(modes(&sent())), [61, 68, 71, 96, 120]);
        held.set_lighting(&[[255; 3]; 144]).unwrap();
        drop(held);
        let all = sent();
        let m = modes(&all);
        assert_eq!((m[71], m[96]), (1, 8));
        assert!(m.iter().enumerate().all(|(k, &b)| b == 0x80 || k == 71 || k == 96));
        assert_eq!(all[all.len() - 2..], [[0x07, 0x04, 0x01], [0x07, 0x04, 0x01]]);
    }
}
