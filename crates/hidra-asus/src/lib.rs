//! ASUS ROG and TUF devices. Protocol notes: docs/protocol/asus.md.

mod keyboard;
mod keys;
mod mouse;

use hidra_core::descriptor::ReportKind;
use hidra_core::{panel, Device};
use hidra_hid::raw::RawLink;
use hidra_hid::{enumerate, Brand, Found, HidApi, Notify, PhysicalDevice, Skipped, Supported};
use keyboard::Lit;
use mouse::{Mouse, HARPE_2, MICE, OMNI, OMNI_INTERFACE, OMNI_MOUSE};

/// ASUS has many other devices, so unknown ones aren't worth a word.
const VID: u16 = 0x0B05;

/// Known, but not built: see the protocol notes.
const PLANNED: &[(&str, &str)] = &[("keyboard", "ROG Claymore"), ("mouse", "ROG Gladius II Origin PNK LTD")];

pub struct Asus;

/// A mouse, by itself or behind a shared receiver.
fn connect_mouse(api: &HidApi, dev: &PhysicalDevice, key: String, about: &'static mouse::Model, id: u8) -> Result<Device, String> {
    let interface = if id == 0 { about.interface } else { OMNI_INTERFACE };
    let wire = RawLink::connect(api, dev, Some(interface), None, (ReportKind::Output, id, 62))?;
    let found = panel::device(key, about.model(), Mouse::new(about, wire, id));
    Ok(if about.has_lights() { found } else { Device { mouse: None, ..found } })
}

impl Brand for Asus {
    fn name(&self) -> &'static str {
        "ASUS"
    }

    /// Armoury Crate may keep running: whoever sets a light last wins.
    fn blocked_by(&self) -> Vec<String> {
        Vec::new()
    }

    fn discover(&self, api: &HidApi, _: &Notify) -> Found {
        let (mut devices, mut skipped) = (Vec::new(), Vec::new());
        for dev in enumerate(api, VID) {
            let key = format!("{:04x}-{}", dev.pid, dev.serial);
            let found = if let Some(m) = MICE.iter().find(|m| m.pid == dev.pid) {
                connect_mouse(api, &dev, key, m, 0)
            } else if let Some(m) = keyboard::MODELS.iter().find(|m| m.pid == dev.pid) {
                RawLink::connect(api, &dev, m.interface, m.page, (ReportKind::Output, m.report(), 62))
                    .and_then(|wire| Lit::new(m, wire).map_err(|e| e.to_string()))
                    .map(|lit| panel::device(key, lit.model(), lit))
            } else if dev.pid == OMNI {
                let paired = RawLink::connect(api, &dev, Some(OMNI_INTERFACE), None, (ReportKind::Output, 1, 3));
                let paired = paired.and_then(|mut wire| mouse::ask_receiver(&mut wire).map_err(|e| e.to_string()));
                // It answers for one mouse at a time.
                paired.and_then(|pids| match pids.iter().find_map(|pid| mouse::paired(*pid)) {
                    Some(m) => connect_mouse(api, &dev, key, m, OMNI_MOUSE),
                    None => Err(format!("receiver without a mouse we know: {pids:04X?}")),
                })
            } else if let (HARPE_2, Some(m)) = (dev.pid, mouse::paired(dev.pid)) {
                connect_mouse(api, &dev, key, m, OMNI_MOUSE)
            } else {
                continue;
            };
            match found {
                Ok(d) => devices.push(d),
                Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
            }
        }
        Found { devices, skipped, ..Found::default() }
    }

    fn supported(&self) -> Vec<Supported> {
        let one = |kind: &str, name: &str, features| Supported { kind: kind.into(), name: name.into(), features, tested: false };
        let mice = mouse::all().map(|m| one("mouse", m.name, m.features()));
        let lights = keyboard::MODELS.iter().map(|m| one(m.kind().name(), m.name, vec!["lighting"]));
        let planned = PLANNED.iter().map(|(kind, name)| one(kind, name, Vec::new()));
        mice.chain(lights).chain(planned).collect()
    }

    fn restore_all(&self) {
        panel::restore_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_entry_per_device() {
        let mut ids: Vec<_> = mouse::all().map(|m| m.pid).chain(keyboard::MODELS.iter().map(|m| m.pid)).chain([OMNI, HARPE_2]).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
