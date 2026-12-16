//! Glorious wireless mice: the battery. Protocol notes: docs/protocol/glorious.md.

mod battery;

use battery::{Mouse, MODELS};
use hidra_core::Device;
use hidra_hid::raw::RawLink;
use hidra_hid::{enumerate, Brand, Found, HidApi, Notify, Skipped, Supported};

pub struct Glorious;

impl Brand for Glorious {
    fn name(&self) -> &'static str {
        "Glorious"
    }

    /// Asking for the battery doesn't disturb Glorious' own program.
    fn blocked_by(&self) -> Vec<String> {
        Vec::new()
    }

    fn discover(&self, api: &HidApi, _: &Notify) -> Found {
        let (mut devices, mut skipped) = (Vec::new(), Vec::new());
        let mut vids: Vec<u16> = MODELS.iter().map(|m| m.vid).collect();
        vids.dedup();
        for dev in vids.into_iter().flat_map(|vid| enumerate(api, vid)) {
            // Others use the same chips, so unknown ones aren't worth a word.
            let Some(m) = MODELS.iter().find(|m| (m.vid, m.pid) == (dev.vid, dev.pid)) else { continue };
            match RawLink::connect(api, &dev, None, None, m.speaks.report()) {
                Ok(wire) => devices.push(Device { key: format!("{:04x}-{:04x}-{}", dev.vid, dev.pid, dev.serial), name: m.name.into(), driver: Box::new(Mouse::new(m.speaks, wire)), mouse: None }),
                Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
            }
        }
        Found { devices, skipped, ..Found::default() }
    }

    fn supported(&self) -> Vec<Supported> {
        MODELS.iter().map(|m| Supported { kind: "mouse".into(), name: m.name.into(), features: vec!["battery"], tested: false }).collect()
    }

    /// Nothing is ever changed.
    fn restore_all(&self) {}
}
