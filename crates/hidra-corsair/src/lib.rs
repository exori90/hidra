//! Corsair: everything the app knows about this brand. The protocol codecs are
//! in `corsair-proto`, the device table in `corsair-devices`.

mod discover;
pub mod driver;
pub mod icue;
mod mouse;
mod nxp_keyboard;
mod nxp_mouse;
mod nxp_pad;
pub mod onboard;
mod receiver;
pub mod safety;

use corsair_devices::{DeviceInfo, Protocol, DEVICES};
pub use discover::command_channel;
use receiver::Receiver;
use std::sync::Arc;
pub use driver::{BragiDriver, HeadsetLegacyDriver, NxpDriver, UltralightDriver};
use hidra_core::SharedTransport;
use hidra_hid::{Brand, Found, HidApi, Notify, Supported};

pub struct Corsair;

impl Brand for Corsair {
    fn name(&self) -> &'static str {
        "Corsair"
    }

    /// Two programs on one device confuse request/reply matching.
    fn blocked_by(&self) -> Vec<String> {
        icue::running()
    }

    fn discover(&self, api: &HidApi, notify: &Notify) -> Found {
        discover::discover(api, notify)
    }

    fn supported(&self) -> Vec<Supported> {
        DEVICES.iter().filter(|d| d.in_scope).filter_map(supported).collect()
    }

    fn restore_all(&self) {
        safety::restore_all();
        nxp_mouse::restore_all();
    }
}

fn supported(d: &DeviceInfo) -> Option<Supported> {
    let kind = match d.category {
        // The devices behind a receiver are listed themselves. Some headsets
        // are only known by the name of their receiver.
        "receiver" => return None,
        "headset-receiver" if d.name == "HEADSET DONGLE" => return None,
        "headset-receiver" => "headset",
        "stand" => "headset stand",
        k => k,
    };
    let model = corsair_devices::model(d.pid);
    // Some mice exist with and without a cable under one name.
    let mut name = title_case(d.name);
    if d.wireless && DEVICES.iter().any(|o| o.in_scope && !o.wireless && o.name == d.name && o.category == d.category) {
        name.push_str(" Wireless");
    }
    let mut features = Vec::new();
    if let Some(m) = model {
        let buttons = if m.keyboard.is_some() { "G-keys" } else { "buttons" };
        features.extend((!m.buttons.is_empty()).then_some(&buttons).into_iter().chain(m.dpi_range.map(|_| &"DPI")).chain((!m.leds.is_empty()).then_some(&"lighting")));
    }
    let talks = matches!(d.protocol, Protocol::Bragi | Protocol::Nxp | Protocol::HeadsetLegacy | Protocol::SabreUltralight) && d.name != "SABRE V3 PRO";
    if talks && (d.wireless || d.name == "VOID (family)") {
        features.push("battery");
    }
    Some(Supported { kind: kind.into(), name, features, tested: model.is_some_and(|m| m.tested) })
}

/// What a Bragi device needs for writes (software mode, key map).
#[derive(Clone)]
pub struct BragiControl {
    pub transport: SharedTransport,
    pub target: u8,
    pub packet_size: usize,
    /// The receiver the device is behind, if any.
    pub receiver: Option<Arc<Receiver>>,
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
