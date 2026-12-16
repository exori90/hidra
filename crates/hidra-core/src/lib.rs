//! Family drivers and the device model (docs/architecture.md).
//!
//! Drivers talk to hardware only through [`Transport`], so they can be tested
//! with [`fake::FakeTransport`] replaying recorded exchanges. Milestone 2
//! scope: battery only, GET requests only.

#![deny(unsafe_op_in_unsafe_fn)]

pub mod binds;
pub mod driver;
pub mod fake;
pub mod icon;
pub mod icue;
pub mod lighting;
pub mod onboard;
pub mod safety;

pub use corsair_proto::battery::ChargeState;
pub use driver::{BragiDriver, Driver, HeadsetLegacyDriver, NxpDriver};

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
}

/// Unsolicited input reports (button events) from a device's event
/// collection.
pub trait EventSource: Send {
    /// One report, or an empty vector after `timeout_ms`.
    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError>;
}

/// What a Bragi device needs for writes (software mode, key map).
#[derive(Clone)]
pub struct BragiControl {
    pub transport: SharedTransport,
    pub target: u8,
    pub packet_size: usize,
}

/// A transport shared by a receiver and its paired devices.
pub type SharedTransport = Arc<Mutex<Box<dyn Transport>>>;

pub fn share(t: impl Transport + 'static) -> SharedTransport {
    Arc::new(Mutex::new(Box::new(t)))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// `None` when the device reports a state but no usable level
    /// (e.g. a headset that is switched off).
    pub percent: Option<u8>,
    pub state: ChargeState,
}

/// A device the app shows: a directly connected peripheral, or a device paired
/// to a receiver (which then shares the receiver's transport).
pub struct Device {
    /// Stable identity across polls: product ID, serial and target.
    pub key: String,
    pub pid: u16,
    pub name: String,
    pub category: String,
    pub driver: Box<dyn Driver>,
    /// Bragi devices: what software binds need.
    pub bragi: Option<BragiControl>,
    /// The event collection, when the device has one we can open.
    pub events: Option<Box<dyn EventSource>>,
}

impl std::fmt::Debug for Device {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Device").field("key", &self.key).field("name", &self.name).finish()
    }
}

/// Display name for a product ID: the table's name, else a hex placeholder.
pub fn product_name(pid: u16) -> String {
    match corsair_devices::lookup(pid) {
        Some(i) => title_case(i.name),
        None => format!("Corsair device {pid:04X}"),
    }
}

/// Product words Corsair itself writes in capitals.
const KEEP_UPPER: &[&str] = &["VOID", "SCUF", "MAKR"];

/// "SCIMITAR RGB ELITE" -> "Scimitar RGB Elite". Short all-caps words and
/// words with digits (RGB, K70, HS80) stay as they are.
pub fn title_case(name: &str) -> String {
    name.split(' ')
        .map(|w| {
            if w.len() <= 3 || KEEP_UPPER.contains(&w) || w.chars().any(|c| c.is_ascii_digit()) || !w.chars().all(|c| c.is_ascii_uppercase()) {
                w.to_string()
            } else {
                let mut c = w.chars();
                let first = c.next().unwrap();
                first.to_string() + &c.as_str().to_ascii_lowercase()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(test)]
mod tests {
    #[test]
    fn title_case() {
        assert_eq!(super::title_case("SCIMITAR RGB ELITE"), "Scimitar RGB Elite");
        assert_eq!(super::title_case("HS80 MAX WIRELESS"), "HS80 MAX Wireless");
        assert_eq!(super::title_case("VOID (family)"), "VOID (family)");
    }
}
