//! Bragi mice as the app sees them: taking one over is software mode plus the
//! event collection.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use corsair_proto::bragi::{self, Event, Mode};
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
        Ok(Held { guard, receiver, asleep: AtomicBool::new(false), protected: self.model.protected })
    }
}

impl Mouse for BragiMouse {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let Some(events) = self.events.take() else {
            self.tidy_up()?;
            return Err(TransportError("no event collection".into()));
        };
        Ok((Arc::new(self.enter()?), Box::new(Buttons { events, from: self.ctl.receiver.as_ref().map(|_| self.ctl.target - bragi::TARGET_SELF) })))
    }

    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        match safety::mode(&self.ctl.transport, self.ctl.target)? {
            Some(m) if m != Mode::Hardware as u16 => {
                let held = self.enter()?;
                // Restore an all-enabled key map too, in case a crash left one.
                held.set_key_map(&vec![1; self.model.buttons.len()])?;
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
    protected: &'static [u8],
}

impl Held {
    fn asleep(&self) -> bool {
        self.asleep.load(Ordering::SeqCst)
    }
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
        if self.asleep() { Ok(()) } else { self.guard.set_key_map(map, self.protected) }
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        if self.asleep() { Ok(()) } else { self.guard.set_lighting(leds) }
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

struct Buttons {
    events: Handle,
    /// Behind a receiver, events start with the number of the device.
    from: Option<u8>,
}

impl ButtonSource for Buttons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        let data = self.events.read_timeout(65, timeout_ms).map_err(|e| TransportError(e.to_string()))?;
        if self.from.is_some() && self.from != data.first().copied() {
            return Ok(None);
        }
        Ok(match bragi::parse_event(&data) {
            Some(Event::Buttons(bits)) => Some(bits),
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
