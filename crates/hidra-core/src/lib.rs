//! What every brand shares: the device model, button actions, lighting
//! effects, and the traits a brand module implements (docs/architecture.md).
//!
//! Drivers talk to hardware only through [`Transport`], so they can be tested
//! with [`fake::FakeTransport`] replaying recorded exchanges.

#![deny(unsafe_op_in_unsafe_fn)]

mod battery;
pub mod binds;
pub mod descriptor;
pub mod fake;
pub mod framing;
pub mod icon;
pub mod lighting;
pub mod model;
pub mod panel;
pub mod processes;
pub mod settings;

pub use battery::{Battery, ChargeState};
pub use model::{ButtonGroup, ModelInfo};

use std::sync::{Arc, Mutex};

#[derive(Debug)]
pub struct TransportError(pub String);

impl std::fmt::Display for TransportError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for TransportError {}

/// One command channel to a device. Framing is the transport's business; the
/// payload is the protocol body (for Bragi `[target, command, ...]`).
pub trait Transport: Send {
    /// Send `payload` and return the first reply payload that `is_reply`
    /// accepts, or `None` on timeout.
    fn request(
        &mut self,
        payload: &[u8],
        is_reply: &dyn Fn(&[u8]) -> bool,
    ) -> Result<Option<Vec<u8>>, TransportError>;

    /// Send `payload` to a device that doesn't answer it.
    fn send(&mut self, payload: &[u8]) -> Result<(), TransportError> {
        self.request(payload, &|_| true).map(|_| ())
    }
}

/// A transport shared by a receiver and its paired devices.
pub type SharedTransport = Arc<Mutex<Box<dyn Transport>>>;

pub fn share(t: impl Transport + 'static) -> SharedTransport {
    Arc::new(Mutex::new(Box::new(t)))
}

pub trait Driver: Send {
    /// `Ok(None)` when the device has no battery (wired device, property not
    /// supported) or doesn't answer.
    fn battery(&mut self) -> Result<Option<Battery>, TransportError>;

    /// Percent between two battery levels the device can report.
    fn battery_step(&self) -> u8 {
        1
    }

    /// Takes settings although it reports no battery, as a wired headset does.
    fn always_on(&self) -> bool {
        false
    }

    /// The settings of a headset, if this is one that has any.
    fn headset(&mut self) -> Option<&mut dyn Headset> {
        None
    }

    /// What the device keeps by itself and the user can set.
    fn settings(&mut self) -> Option<Box<dyn settings::Settings + '_>> {
        self.headset().map(|h| Box::new(settings::Simple(h)) as _)
    }
}

/// What can be set on most headsets.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeadsetInfo {
    /// Loudest sidetone; 0 if it can't be set. Level 0 is off.
    pub sidetone_max: u8,
    /// Possible times for automatic switch-off in minutes, ascending; 0 is
    /// never. Empty if it can't be set.
    pub auto_off: Vec<u16>,
}

impl HeadsetInfo {
    /// The longest possible time up to `minutes`, and its place in the list.
    pub fn nearest_auto_off(&self, minutes: u16) -> (usize, u16) {
        self.auto_off.iter().copied().enumerate().rfind(|(_, m)| *m <= minutes).unwrap_or((0, 0))
    }
}

/// Settings the headset stores itself. It can't be asked for them.
pub trait Headset {
    fn info(&self) -> HeadsetInfo;
    fn set_sidetone(&mut self, level: u8) -> Result<(), TransportError>;
    fn set_auto_off(&mut self, minutes: u16) -> Result<(), TransportError>;
}

/// The button states of a mouse or keyboard we have taken over.
pub trait ButtonSource: Send {
    /// One bit per button (keyboards: see [`ModelInfo::key_bits`]), or `None` if nothing changed within `timeout_ms`.
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError>;
}

/// A mouse or keyboard we have taken over. Dropping it gives it back as it was.
pub trait MouseControl: Send + Sync {
    /// Keep the mouse ours; call this at least every 20 s. `false` if
    /// something else took it away.
    fn heartbeat(&self) -> Result<bool, TransportError>;
    /// 1 = the button works as usual, 0 = it only reports to us.
    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError>;
    /// Switch the Windows key of a keyboard off or on again.
    fn set_windows_lock(&self, _on: bool) -> Result<(), TransportError> {
        Ok(())
    }
    /// Show live colours, one per LED in the model's order; keyboards: one per
    /// key.
    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError>;
    /// Let the device play an effect by itself, with one colour per LED.
    /// `false`: it can't, so send it frames with [`Self::set_lighting`].
    fn show_effect(&self, _effect: lighting::Effect, _colors: &[[u8; 3]], _brightness: u8) -> Result<bool, TransportError> {
        Ok(false)
    }
    /// Make sure the device's own brightness doesn't dim our colours. True if
    /// it had to be changed.
    fn ensure_full_brightness(&self) -> Result<bool, TransportError>;
    /// Set the live DPI on both axes.
    fn set_dpi(&self, value: u16) -> Result<(), TransportError>;
    /// Give a mouse with [`ModelInfo::dpi_steps`] all steps and the one to use,
    /// since it goes through them itself. `false`: it doesn't, so set each one
    /// with [`Self::set_dpi`].
    fn set_dpi_steps(&self, _steps: &[u16], _at: usize) -> Result<bool, TransportError> {
        Ok(false)
    }
    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError>;
}

/// What taking a mouse over gives.
pub type TakenOver = (Arc<dyn MouseControl>, Box<dyn ButtonSource>);

/// A mouse or keyboard whose buttons, lights and DPI the app can handle.
pub trait Mouse: Send {
    fn model(&self) -> &'static ModelInfo;
    /// Take the mouse over. Works once per discovery.
    fn take_over(&mut self) -> Result<TakenOver, TransportError>;
    /// Put the mouse back to normal if a crash or another program left it
    /// taken over. True if it was.
    fn tidy_up(&mut self) -> Result<bool, TransportError>;
}

/// A device the app shows: a directly connected peripheral, or a device paired
/// to a receiver (which then shares the receiver's transport).
pub struct Device {
    /// Stable identity across polls: product ID, serial and target.
    pub key: String,
    pub name: String,
    pub driver: Box<dyn Driver>,
    pub mouse: Option<Box<dyn Mouse>>,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device").field("key", &self.key).field("name", &self.name).finish()
    }
}
