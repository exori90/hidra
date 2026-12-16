//! Turn enumerated Corsair HID devices into `hidra_core::Device`s with drivers.
//!
//! Only devices the table knows and marks in scope are opened. Unknown
//! product IDs are left to `corsair-probe`; the app never guesses.

use std::time::Duration;

use hidra_core::{share, Device};
use corsair_devices::{lookup, model, DeviceInfo, Protocol};
use corsair_proto::bragi;
use hidra_core::descriptor::{Collection, ReportKind};
use hidra_core::framing::{self, Framing};

use hidra_hid::{enumerate, Channel, Handle, HidApi, PhysicalDevice, Skipped};

use crate::mouse::BragiMouse;
use crate::{product_name, title_case, BragiControl, BragiDriver, HeadsetLegacyDriver, NxpDriver};

/// Open the vendor collection used for commands. Prefers the interface the
/// table names; otherwise the first vendor collection with an output report.
pub fn command_channel(api: &HidApi, dev: &PhysicalDevice, info: &DeviceInfo) -> Option<(Channel, Vec<Collection>)> {
    let mut found: Vec<(i32, Handle, Framing, Vec<Collection>)> = Vec::new();
    for c in dev.collections.iter().filter(|c| c.is_vendor()) {
        let Ok(h) = Handle::open(api, c) else { continue };
        let Ok(colls) = h.collections() else { continue };
        if let Some(f) = colls.iter().find(|x| x.is_vendor()).and_then(framing::derive) {
            found.push((c.interface, h, f, colls));
        }
    }
    let idx = found
        .iter()
        .position(|(i, ..)| info.interface.is_some_and(|t| *i == i32::from(t)))
        .or(if found.is_empty() { None } else { Some(0) })?;
    let (_, handle, framing, colls) = found.swap_remove(idx);
    Some((Channel { handle, framing, timeout: Duration::from_millis(500) }, colls))
}

/// The input-only vendor collection that carries button events (MI_02 on
/// Bragi mice).
pub fn event_collection(api: &HidApi, dev: &PhysicalDevice) -> Option<Handle> {
    dev.collections
        .iter()
        .filter(|c| c.is_vendor())
        .filter_map(|c| Handle::open(api, c).ok())
        .find(|h| {
            h.collections().is_ok_and(|cs| {
                cs.iter().any(|c| c.is_vendor())
                    && cs.iter().all(|c| c.reports_of(ReportKind::Output).next().is_none())
            })
        })
}

/// Only models with a file in `data/models` can be taken over.
fn mouse(pid: u16, ctl: BragiControl, events: Option<Handle>) -> Option<Box<dyn hidra_core::Mouse>> {
    Some(Box::new(BragiMouse::new(model(pid)?, ctl, events)))
}

/// Framing for the VOID battery request: output report 0xC9, input 0x64.
fn headset_legacy_framing(colls: &[Collection]) -> Option<Framing> {
    let len = |kind, id| {
        colls.iter().flat_map(|c| c.reports_of(kind)).find(|r| r.id == id).map(|r| r.bytes())
    };
    Some(Framing::Numbered {
        out_id: 0xC9,
        out_len: len(ReportKind::Output, 0xC9)?,
        in_id: 0x64,
        in_len: len(ReportKind::Input, 0x64).unwrap_or(4),
    })
}

/// Enumerate and build devices. Opening and descriptor reads send nothing;
/// receivers are asked (GET only) which devices are paired.
pub fn discover(api: &HidApi) -> (Vec<Device>, Vec<Skipped>) {
    let mut devices = Vec::new();
    let mut skipped = Vec::new();
    for dev in enumerate(api, corsair_proto::CORSAIR_VID) {
        let skip = |reason: &str| Skipped { pid: dev.pid, reason: reason.to_string() };
        if !dev.is_physical() {
            skipped.push(skip("virtual device"));
            continue;
        }
        let Some(info) = lookup(dev.pid) else {
            skipped.push(skip("unknown product ID (run corsair-probe)"));
            continue;
        };
        if !info.in_scope || matches!(info.protocol, Protocol::None | Protocol::Legacy | Protocol::SabreUltralight) {
            skipped.push(skip("not supported"));
            continue;
        }
        let Some((mut channel, colls)) = command_channel(api, &dev, info) else {
            skipped.push(skip("no usable vendor collection"));
            continue;
        };
        let key = |target: u8| format!("{:04x}-{}-{target:02x}", dev.pid, dev.serial);
        let name = title_case(info.name);
        match info.protocol {
            Protocol::Bragi => {
                let packet_size = channel.framing.packet_size();
                let t = share(channel);
                let me = BragiDriver::new(t.clone(), bragi::TARGET_SELF);
                if info.category.ends_with("receiver") {
                    let paired = me.paired().unwrap_or_default();
                    for p in &paired {
                        devices.push(Device {
                            key: key(p.target),
                            name: product_name(p.pid),
                            driver: Box::new(BragiDriver::new(t.clone(), p.target)),
                            mouse: mouse(p.pid, BragiControl { transport: t.clone(), target: p.target, packet_size }, None),
                        });
                    }
                    // Headset receivers may not report a bitfield: the headset
                    // is target 0x09 (hsc).
                    if paired.is_empty() && info.category == "headset-receiver" {
                        devices.push(Device {
                            key: key(0x09),
                            name: name.trim_end_matches(" (receiver)").to_string(),
                            driver: Box::new(BragiDriver::new(t.clone(), 0x09)),
                            mouse: None,
                        });
                    }
                } else {
                    devices.push(Device {
                        key: key(0x08),
                        name,
                        driver: Box::new(me),
                        mouse: mouse(dev.pid, BragiControl { transport: t.clone(), target: bragi::TARGET_SELF, packet_size }, event_collection(api, &dev)),
                    });
                }
            }
            Protocol::Nxp => devices.push(Device {
                key: key(0x08),
                name,
                driver: Box::new(NxpDriver::new(share(channel))),
                mouse: None,
            }),
            Protocol::HeadsetLegacy => match headset_legacy_framing(&colls) {
                Some(f) => {
                    channel.framing = f;
                    devices.push(Device {
                        key: key(0x08),
                        name,
                        driver: Box::new(HeadsetLegacyDriver::new(share(channel))),
                        mouse: None,
                    });
                }
                None => skipped.push(skip("no 0xC9 output report")),
            },
            Protocol::None | Protocol::Legacy | Protocol::SabreUltralight => unreachable!(),
        }
    }
    (devices, skipped)
}
