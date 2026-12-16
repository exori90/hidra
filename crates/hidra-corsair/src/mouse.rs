//! Bragi mice and keyboards as the app sees them: taking one over is software mode plus the
//! event collection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use corsair_proto::bragi::{self, Event, Mode};
use hidra_core::model::{KeyboardInfo, LightFormat};
use hidra_core::{ButtonSource, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};
use hidra_hid::Handle;

use crate::safety::{self, SoftwareModeGuard};
use crate::BragiControl;

/// Seconds without use after which a wireless mouse is sent to sleep.
const SLEEP_AFTER: u16 = 15 * 60;

pub struct BragiMouse {
    model: &'static ModelInfo,
    ctl: BragiControl,
    events: Option<Handle>,
}

impl BragiMouse {
    pub fn new(model: &'static ModelInfo, ctl: BragiControl, events: Option<Handle>) -> Self {
        Self { model, ctl, events }
    }

    fn enter(&self) -> Result<Held, TransportError> {
        let receiver = self.ctl.receiver.as_ref().map(|r| r.enter()).transpose()?;
        let guard = SoftwareModeGuard::enter(self.ctl.transport.clone(), self.ctl.target, self.ctl.packet_size)?;
        Ok(Held { guard, receiver, asleep: AtomicBool::new(false), model: self.model, keys: Mutex::new((vec![1; self.model.buttons.len()], false)) })
    }
}

impl Mouse for BragiMouse {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        if !self.model.has_keys() {
            return Ok((Arc::new(self.enter()?), Box::new(NoButtons)));
        }
        let Some(events) = self.events.take() else {
            self.tidy_up()?;
            return Err(TransportError("no event collection".into()));
        };
        Ok((Arc::new(self.enter()?), Box::new(Buttons { events, model: self.model, held: 0, turned: false, from: self.ctl.receiver.as_ref().map(|_| self.ctl.target - bragi::TARGET_SELF) })))
    }

    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        match safety::mode(&self.ctl.transport, self.ctl.target)? {
            Some(m) if m != Mode::Hardware as u16 => {
                let held = self.enter()?;
                // Restore an all-enabled key map too, in case a crash left one.
                if self.model.has_keys() {
                    held.set_key_map(&vec![1; self.model.buttons.len()])?;
                }
                held.guard.release()?;
                Ok(true)
            }
            _ => Ok(false),
        }
    }
}

/// A mouse in software mode; the guard undoes everything when it drops.
struct Held {
    guard: SoftwareModeGuard,
    /// After `guard`, so the receiver is given back last.
    receiver: Option<Arc<SoftwareModeGuard>>,
    /// We sent it to sleep. Don't talk to it until it is used again.
    asleep: AtomicBool,
    model: &'static ModelInfo,
    /// Keyboards: the last key map, and whether the Windows key is locked.
    keys: Mutex<(Vec<u8>, bool)>,
}

impl Held {
    fn asleep(&self) -> bool {
        self.asleep.load(Ordering::SeqCst)
    }

    /// Change what `write_keyboard_map` goes by, and write it.
    fn set_keys(&self, k: &KeyboardInfo, change: impl FnOnce(&mut (Vec<u8>, bool))) -> Result<(), TransportError> {
        let mut keys = self.keys.lock().map_err(|_| TransportError("poisoned".into()))?;
        change(&mut keys);
        self.guard.set_raw_key_map(&keyboard_map(self.model, k, &keys.0, keys.1), keyboard_map(self.model, k, &[], false))
    }
}

/// The map for all keys of a keyboard. The lowest bit is whether a key works
/// normally; only buttons and the Windows keys ever lose it.
fn keyboard_map(model: &ModelInfo, k: &KeyboardInfo, buttons: &[u8], locked: bool) -> Vec<u8> {
    let (count, normal, modifier) = k.key_map;
    let mut map: Vec<u8> = (0..count)
        .map(|key| match key {
            105..=107 | 109..=111 | 122 => modifier,
            // Numbers without a key.
            0..=3 | 115..=121 => 1,
            _ => normal,
        })
        .collect();
    let bound = model.button_ids.iter().zip(buttons).filter(|(_, &on)| on == 0).map(|(id, _)| id);
    for &key in bound.chain(k.windows_keys.iter().filter(|_| locked)) {
        if let Some(v) = map.get_mut(usize::from(key)) {
            *v &= !1;
        }
    }
    map
}

impl MouseControl for Held {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        if let Some(r) = &self.receiver {
            r.heartbeat()?;
            // In software mode the mouse doesn't go to sleep by itself (olh).
            let idle = self.guard.idle().ok().flatten();
            if self.asleep.load(Ordering::SeqCst) {
                // Once awake it has to be taken over again.
                return Ok(idle.is_none_or(|s| s >= SLEEP_AFTER));
            }
            if idle.is_some_and(|s| s >= SLEEP_AFTER) {
                self.asleep.store(true, Ordering::SeqCst);
                // If it refuses it stays on, and is taken over again when used.
                let _ = self.guard.sleep();
                return Ok(true);
            }
        }
        self.guard.heartbeat()?;
        // Something else (sleep, a USB reset) may have put the mouse back in
        // hardware mode, where the binds do nothing. No answer proves nothing.
        Ok(!matches!(self.guard.mode(), Ok(Some(m)) if m != Mode::Software as u16))
    }

    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError> {
        if self.asleep() {
            return Ok(());
        }
        match &self.model.keyboard {
            Some(k) => self.set_keys(k, |keys| keys.0 = map.to_vec()),
            None => self.guard.set_key_map(map, self.model.protected),
        }
    }

    fn set_windows_lock(&self, on: bool) -> Result<(), TransportError> {
        self.model.keyboard.as_ref().map_or(Ok(()), |k| self.set_keys(k, |keys| keys.1 = on))
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        if self.asleep() {
            return Ok(());
        }
        match self.model.keyboard.map(|k| k.lights) {
            Some(LightFormat::Rgb) => self.guard.set_key_lighting(leds),
            _ => self.guard.set_lighting(leds),
        }
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        self.guard.ensure_full_brightness()
    }

    fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        if self.asleep() { Ok(()) } else { self.guard.set_dpi(value) }
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        self.guard.dpi()
    }
}

/// For devices with lights only.
pub struct NoButtons;

impl ButtonSource for NoButtons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        std::thread::sleep(std::time::Duration::from_millis(timeout_ms.max(1) as u64));
        Ok(None)
    }
}

struct Buttons {
    events: Handle,
    model: &'static ModelInfo,
    /// The buttons that were down last.
    held: u32,
    /// The wheel turned a step; the next read ends it.
    turned: bool,
    /// Behind a receiver, events start with the number of the device.
    from: Option<u8>,
}

impl ButtonSource for Buttons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        if std::mem::take(&mut self.turned) {
            return Ok(Some(self.held));
        }
        let data = self.events.read_timeout(65, timeout_ms).map_err(|e| TransportError(e.to_string()))?;
        if self.from.is_some() && self.from != data.first().copied() {
            return Ok(None);
        }
        Ok(match bragi::parse_event(&data) {
            Some(Event::Buttons(bits)) => {
                self.held = if self.model.keyboard.is_some() { self.model.key_bits(|k| bragi::key_down(&data, k)) } else { bits };
                Some(self.held)
            }
            Some(Event::Wheel { up }) if self.model.keyboard.is_some_and(|k| k.wheel) => {
                self.turned = true;
                Some(self.held | self.model.wheel_bit(up))
            }
            _ => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::receiver::Receiver;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;

    fn behind_receiver(idle: u16) -> (Held, Arc<std::sync::Mutex<Vec<Vec<u8>>>>) {
        let [lo, hi] = idle.to_le_bytes();
        let mut dev = FakeTransport::new()
            .on(&[0x09, 0x02, 0x40], Some(&[0x01, 0x02, 0x00, lo, hi]))
            .on(&[0x09, 0x02, 0x03], Some(&[0x01, 0x02, 0x00, 0x02, 0x00]));
        for t in [0x08, 0x09] {
            for c in [0x01, 0x05, 0x06, 0x0D, 0x12] {
                dev = dev.on(&[t, c], Some(&[0x00, c, 0x00]));
            }
        }
        let log = Arc::clone(&dev.sent);
        let t = share(dev);
        let receiver = Some(Arc::new(Receiver::new(t.clone(), 64)));
        let ctl = BragiControl { transport: t, target: 0x09, packet_size: 64, receiver };
        let held = BragiMouse::new(corsair_devices::model(0x1BDB).unwrap(), ctl, None).enter().unwrap();
        (held, log)
    }

    fn mode(target: u8, mode: u8) -> Vec<u8> {
        vec![target, 0x01, 0x03, 0x00, mode]
    }

    #[test]
    fn keyboards_keep_typing() {
        let mut dev = FakeTransport::new();
        for c in [0x01, 0x05, 0x06, 0x07, 0x0D, 0x12] {
            dev = dev.on(&[0x08, c], Some(&[0x00, c, 0x00]));
        }
        let log = Arc::clone(&dev.sent);
        // K100 AIR: G1 is key 131; normal keys have 57 in the map, modifiers 63.
        let model = corsair_devices::model(0x1BAB).unwrap();
        let ctl = BragiControl { transport: share(dev), target: 0x08, packet_size: 64, receiver: None };
        let held = BragiMouse::new(model, ctl, None).enter().unwrap();
        // The maps written, put together again.
        let maps = || -> Vec<Vec<u8>> {
            let mut maps: Vec<Vec<u8>> = Vec::new();
            for p in log.lock().unwrap().iter().filter(|p| p.get(2) == Some(&1)) {
                match p[1] {
                    0x06 => maps.push(p[7..].to_vec()),
                    0x07 => maps.last_mut().unwrap().extend(&p[3..]),
                    _ => {}
                }
            }
            maps
        };
        held.set_key_map(&[0, 1, 1, 1]).unwrap();
        held.set_windows_lock(true).unwrap();
        held.set_lighting(&[[1, 2, 3]; 137]).unwrap();
        let m = maps();
        assert_eq!(m[0].len(), 135);
        assert_eq!((m[0][4], m[0][108], m[0][122], m[0][131], m[0][132]), (57, 57, 63, 56, 57));
        assert_eq!((m[1][4], m[1][108], m[1][131]), (57, 56, 56));
        assert!(log.lock().unwrap().contains(&vec![0x08, 0x0D, 0x00, 0x22, 0x00]));
        drop(held);
        assert!(maps().last().unwrap().iter().all(|b| b & 1 == 1), "every key works again");
        assert_eq!(log.lock().unwrap().last().unwrap(), &mode(0x08, 1));
    }

    #[test]
    fn a_mousepad_only_gets_colours() {
        let mut dev = FakeTransport::new();
        for c in [0x01, 0x05, 0x06, 0x0D] {
            dev = dev.on(&[0x08, c], Some(&[0x00, c, 0x00]));
        }
        let log = Arc::clone(&dev.sent);
        let ctl = BragiControl { transport: share(dev), target: 0x08, packet_size: 64, receiver: None };
        let (held, _) = BragiMouse::new(corsair_devices::model(0x1B9B).unwrap(), ctl, None).take_over().unwrap();
        held.set_lighting(&[[1, 2, 3], [4, 5, 6], [7, 8, 9]]).unwrap();
        drop(held);
        let sent = log.lock().unwrap().clone();
        assert!(sent.contains(&vec![0x08, 0x06, 0x00, 9, 0, 0, 0, 1, 4, 7, 2, 5, 8, 3, 6, 9]));
        assert!(!sent.iter().any(|p| p[1] == 0x0D && p[3] == 0x02), "no key map");
        assert_eq!(sent.last().unwrap(), &mode(0x08, 1));
    }

    #[test]
    fn receiver_first_and_back_last() {
        let (held, log) = behind_receiver(5);
        assert!(held.heartbeat().unwrap());
        drop(held);
        let sent = log.lock().unwrap().clone();
        assert_eq!(sent[..2], [mode(0x08, 2), mode(0x09, 2)]);
        assert!(sent.contains(&vec![0x08, 0x12]) && sent.contains(&vec![0x09, 0x12]));
        assert_eq!(sent[sent.len() - 2..], [mode(0x09, 1), mode(0x08, 1)]);
    }

    #[test]
    fn an_unused_mouse_goes_to_sleep_and_is_left_alone() {
        let (held, log) = behind_receiver(SLEEP_AFTER);
        assert!(held.heartbeat().unwrap());
        assert_eq!(log.lock().unwrap().last().unwrap(), &mode(0x09, 4));
        held.set_lighting(&[[1, 2, 3]]).unwrap();
        assert!(held.heartbeat().unwrap());
        assert_eq!(log.lock().unwrap().iter().filter(|s| **s == mode(0x09, 4)).count(), 1);
        assert!(!log.lock().unwrap().iter().any(|s| s[1] == 0x06));
    }
}
