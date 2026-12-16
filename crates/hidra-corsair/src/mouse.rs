//! Bragi mice as the app sees them: taking one over is software mode plus the
//! event collection.

use std::sync::Arc;

use corsair_proto::bragi::{self, Event, Mode};
use hidra_core::{ButtonSource, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};
use hidra_hid::Handle;

use crate::safety::{self, SoftwareModeGuard};
use crate::BragiControl;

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
        let guard = SoftwareModeGuard::enter(self.ctl.transport.clone(), self.ctl.target, self.ctl.packet_size)?;
        Ok(Held { guard, protected: self.model.protected })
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
        Ok((Arc::new(self.enter()?), Box::new(Buttons(events))))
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
    protected: &'static [u8],
}

impl MouseControl for Held {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        self.guard.heartbeat()?;
        // Something else (sleep, a USB reset) may have put the mouse back in
        // hardware mode, where the binds do nothing. No answer proves nothing.
        Ok(!matches!(self.guard.mode(), Ok(Some(m)) if m != Mode::Software as u16))
    }

    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError> {
        self.guard.set_key_map(map, self.protected)
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        self.guard.set_lighting(leds)
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        self.guard.ensure_full_brightness()
    }

    fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        self.guard.set_dpi(value)
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        self.guard.dpi()
    }
}

struct Buttons(Handle);

impl ButtonSource for Buttons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        let data = self.0.read_timeout(65, timeout_ms).map_err(|e| TransportError(e.to_string()))?;
        Ok(match bragi::parse_event(&data) {
            Some(Event::Buttons(bits)) => Some(bits),
            _ => None,
        })
    }
}
