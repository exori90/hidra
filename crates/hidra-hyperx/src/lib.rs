//! HyperX devices. Protocol notes: docs/protocol/hyperx.md.

mod headset;
mod keys;
mod lights;

use headset::{Cloud, Speaks};
use hidra_core::descriptor::ReportKind;
use hidra_core::{panel, Device};
use hidra_hid::raw::RawLink;
use hidra_hid::{enumerate, Brand, Found, HidApi, Notify, Skipped, Supported};
use lights::{LightModel, Lit, LIGHTS};

/// HyperX was Kingston's, and is HP's. HP has many other devices, so unknown
/// ones are only worth a word if they are Kingston's.
const KINGSTON: u16 = 0x0951;
const HP: u16 = 0x03F0;

struct HeadsetModel {
    vid: u16,
    pid: u16,
    name: &'static str,
    /// `None` = whichever has the right report.
    interface: Option<i32>,
    speaks: Speaks,
}

const fn headset(vid: u16, pid: u16, name: &'static str, interface: Option<i32>, speaks: Speaks) -> HeadsetModel {
    HeadsetModel { vid, pid, name, interface, speaks }
}

const HEADSETS: &[HeadsetModel] = &[
    headset(HP, 0x0696, "Cloud II Wireless", Some(0), Speaks::Cloud2),
    headset(HP, 0x018B, "Cloud II Wireless", Some(0), Speaks::Cloud2),
    headset(HP, 0x089D, "Cloud III", None, Speaks::Cloud3),
    headset(HP, 0x03CC, "Cloud III", None, Speaks::Cloud3),
    headset(HP, 0x02CC, "Cloud III S Wireless", Some(3), Speaks::Cloud3S),
    headset(HP, 0x098D, "Cloud Alpha Wireless", None, Speaks::CloudAlpha),
    headset(HP, 0x08BE, "Cloud Alpha 2 Wireless", Some(2), Speaks::CloudAlpha2),
    headset(KINGSTON, 0x16C4, "Cloud Flight", None, Speaks::CloudFlight),
    headset(KINGSTON, 0x1723, "Cloud Flight", None, Speaks::CloudFlight),
];

/// Known, but not built: both want to be asked for an input report first, which
/// our HID library can't do on Windows.
const PLANNED: &[&str] = &["Cloud II Wireless (Kingston)", "Cloud Alpha S"];

pub struct HyperX;

impl Brand for HyperX {
    fn name(&self) -> &'static str {
        "HyperX"
    }

    /// HyperX' own program may keep running: whoever sets a light last wins.
    fn blocked_by(&self) -> Vec<String> {
        Vec::new()
    }

    fn discover(&self, api: &HidApi, _: &Notify) -> Found {
        let (mut devices, mut skipped) = (Vec::new(), Vec::new());
        for dev in [KINGSTON, HP].into_iter().flat_map(|vid| enumerate(api, vid)) {
            let key = format!("{:04x}-{:04x}-{}", dev.vid, dev.pid, dev.serial);
            let found = if let Some(m) = LightModel::find(dev.vid, dev.pid) {
                RawLink::connect(api, &dev, Some(m.interface), m.usage_page, m.report()).map(|wire| panel::device(key, m.model(), Lit { about: m, wire }))
            } else if let Some(m) = HEADSETS.iter().find(|m| (m.vid, m.pid) == (dev.vid, dev.pid)) {
                let kind = if m.speaks == Speaks::Cloud3 { ReportKind::Feature } else { ReportKind::Output };
                RawLink::connect(api, &dev, m.interface, None, (kind, m.speaks.report(), 2)).map(|wire| Device {
                    key,
                    name: m.name.into(),
                    driver: Box::new(Cloud::new(m.speaks, wire)),
                    mouse: None,
                })
            } else if dev.vid == KINGSTON {
                Err("not supported".into())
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
        let headsets = HEADSETS.iter().map(|m| one("headset", m.name, m.speaks.features()));
        let planned = PLANNED.iter().map(|n| one("headset", n, Vec::new()));
        let lights = LIGHTS.iter().map(|m| one(m.kind.name(), m.name, vec!["lighting"]));
        headsets.chain(planned).chain(lights).collect()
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
        let mut ids: Vec<_> = HEADSETS.iter().map(|m| (m.vid, m.pid)).chain(LIGHTS.iter().map(|m| (m.vid, m.pid))).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
