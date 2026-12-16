//! HyperX devices. Protocol notes: docs/protocol/hyperx.md.

mod headset;
mod keys;
mod lights;

use std::time::Duration;

use headset::{Cloud, Speaks};
use hidra_core::descriptor::{Report, ReportKind};
use hidra_core::{panel, Device, TransportError};
use hidra_hid::{enumerate, Brand, Found, Handle, HidApi, Notify, PhysicalDevice, Skipped, Supported};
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

/// Raw access to a device or its receiver. Reports start with their ID, 0 if the
/// device doesn't number them, and are made as long as the device wants them.
pub trait Wire: Send {
    fn write(&mut self, report: &[u8]) -> Result<(), TransportError>;
    fn feature(&mut self, report: &[u8]) -> Result<(), TransportError>;
    /// One report as it came in, or an empty vector after `timeout_ms`.
    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError>;
    /// Time the device needs between two reports.
    fn pause(&mut self, time: Duration) {
        std::thread::sleep(time);
    }
}

struct Link {
    handle: Handle,
    reports: Vec<Report>,
}

/// `report` with zeros up to the length the device says, or `None` if it has no
/// such report or it is too long.
fn fit(reports: &[Report], kind: ReportKind, report: &[u8]) -> Option<Vec<u8>> {
    let len = reports.iter().find(|r| r.kind == kind && r.id == report[0])?.bytes() + 1;
    let mut full = report.to_vec();
    full.resize(len.max(report.len()), 0);
    (full.len() == len).then_some(full)
}

impl Link {
    fn fit(&self, kind: ReportKind, report: &[u8]) -> Result<Vec<u8>, TransportError> {
        fit(&self.reports, kind, report).ok_or_else(|| TransportError(format!("no room for report {:02X}", report[0])))
    }
}

impl Wire for Link {
    fn write(&mut self, report: &[u8]) -> Result<(), TransportError> {
        self.handle.write(&self.fit(ReportKind::Output, report)?).map_err(|e| TransportError(e.to_string()))
    }

    fn feature(&mut self, report: &[u8]) -> Result<(), TransportError> {
        self.handle.send_feature(&self.fit(ReportKind::Feature, report)?).map_err(|e| TransportError(e.to_string()))
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError> {
        self.handle.read_timeout(256, timeout_ms).map_err(|e| TransportError(e.to_string()))
    }
}

/// Find the collection with a report of this kind and number that is long enough.
fn connect(
    api: &HidApi,
    dev: &PhysicalDevice,
    interface: Option<i32>,
    usage_page: Option<u16>,
    (kind, id, len): (ReportKind, u8, usize),
) -> Result<Link, String> {
    let mut reason = "no command collection".to_string();
    let fits = |c: &&hidra_hid::CollectionInfo| interface.is_none_or(|i| i == c.interface) && usage_page.is_none_or(|u| u == c.usage_page);
    for c in dev.collections.iter().filter(fits) {
        match Handle::open(api, c).and_then(|h| Ok((h.collections()?, h))) {
            Ok((colls, handle)) => {
                let reports: Vec<Report> = colls.into_iter().flat_map(|c| c.reports).collect();
                if reports.iter().any(|r| r.kind == kind && r.id == id && r.bytes() >= len) {
                    return Ok(Link { handle, reports });
                }
            }
            Err(e) => reason = e.to_string(),
        }
    }
    Err(reason)
}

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
                connect(api, &dev, Some(m.interface), m.usage_page, m.report()).map(|wire| panel::device(key, m.model(), Lit { about: m, wire }))
            } else if let Some(m) = HEADSETS.iter().find(|m| (m.vid, m.pid) == (dev.vid, dev.pid)) {
                let kind = if m.speaks == Speaks::Cloud3 { ReportKind::Feature } else { ReportKind::Output };
                connect(api, &dev, m.interface, None, (kind, m.speaks.report(), 2)).map(|wire| Device {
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
    fn reports_are_made_to_fit() {
        let reports = [Report { id: 6, kind: ReportKind::Output, bits: 5 * 8 }, Report { id: 7, kind: ReportKind::Feature, bits: 8 }];
        assert_eq!(fit(&reports, ReportKind::Output, &[6, 1]), Some(vec![6, 1, 0, 0, 0, 0]));
        assert_eq!(fit(&reports, ReportKind::Output, &[6, 1, 2, 3, 4, 5, 6]), None);
        assert_eq!(fit(&reports, ReportKind::Output, &[7, 1]), None);
        assert_eq!(fit(&reports, ReportKind::Feature, &[7, 1]), Some(vec![7, 1]));
    }

    #[test]
    fn one_entry_per_device() {
        let mut ids: Vec<_> = HEADSETS.iter().map(|m| (m.vid, m.pid)).chain(LIGHTS.iter().map(|m| (m.vid, m.pid))).collect();
        let n = ids.len();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), n);
    }
}
