//! Mousepads and headset stands of the older (NXP) kind: only lights.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

use corsair_proto::nxp;
use hidra_core::panel::NoButtons;
use hidra_core::{ModelInfo, Mouse, MouseControl, SharedTransport, TakenOver, TransportError};

use crate::nxp_mouse::{poisoned, register, Restore, SLEPT};

pub struct NxpPad {
    model: &'static ModelInfo,
    transport: SharedTransport,
}

impl NxpPad {
    pub fn new(model: &'static ModelInfo, transport: SharedTransport) -> Self {
        Self { model, transport }
    }
}

impl Mouse for NxpPad {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let held = Arc::new(Held { leds: self.model.leds.len(), transport: self.transport.clone(), seen: Mutex::new(Instant::now()), restored: AtomicBool::new(false) });
        // Register first, so a crash right after the write can't leak.
        register(held.clone())?;
        held.send(&nxp::set_software_mode(true))?;
        Ok((held, Box::new(NoButtons)))
    }

    /// It can't tell which mode it is in.
    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        Ok(false)
    }
}

struct Held {
    leds: usize,
    transport: SharedTransport,
    seen: Mutex<Instant>,
    restored: AtomicBool,
}

impl Held {
    fn send(&self, payload: &[u8]) -> Result<(), TransportError> {
        self.transport.lock().map_err(|_| poisoned())?.send(payload)
    }
}

impl Restore for Held {
    fn restore(&self) {
        if !self.restored.swap(true, Ordering::SeqCst) {
            let _ = self.send(&nxp::set_software_mode(false));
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

    fn set_key_map(&self, _: &[u8]) -> Result<(), TransportError> {
        Ok(())
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        if leds.len() != self.leds {
            return Err(TransportError("wrong number of lights".into()));
        }
        self.send(&nxp::pad_colors(leds))
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        Ok(false)
    }

    fn set_dpi(&self, _: u16) -> Result<(), TransportError> {
        Err(TransportError("no DPI here".into()))
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;

    #[test]
    fn lights_and_nothing_else() {
        let dev = FakeTransport::new().on(&[0x07], None);
        let log = Arc::clone(&dev.sent);
        let (held, _) = NxpPad::new(corsair_devices::model(0x0A34).unwrap(), share(dev)).take_over().unwrap();
        held.set_lighting(&[[1, 2, 3]; 9]).unwrap();
        assert!(held.set_lighting(&[[1, 2, 3]]).is_err());
        drop(held);
        let sent = log.lock().unwrap().clone();
        assert_eq!(sent.len(), 3);
        assert_eq!((&sent[0][..], &sent[2][..]), (&[0x07, 0x04, 0x02][..], &[0x07, 0x04, 0x01][..]));
        assert_eq!((sent[1].len(), &sent[1][..7]), (4 + 27, &[0x07, 0x22, 20, 0, 1, 2, 3][..]));
    }
}
