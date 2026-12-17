//! Turn enumerated Corsair HID devices into `hidra_core::Device`s with drivers.
//!
//! Only devices the table knows and marks in scope are opened. Unknown
//! product IDs are left to `corsair-probe`; the app never guesses.

use std::sync::Arc;
use std::time::Duration;

use hidra_core::model::Kind;
use hidra_core::{share, Device};
use corsair_devices::{lookup, model, DeviceInfo, Protocol};
use corsair_proto::{bragi, ultralight};
use hidra_core::descriptor::{Collection, ReportKind};
use hidra_core::framing::{self, Framing};

use hidra_hid::{enumerate, Channel, Found, Handle, HidApi, Notify, PhysicalDevice, Skipped};

use crate::driver::PairedDevice;
use crate::mouse::BragiMouse;
use crate::nxp_keyboard::NxpKeyboard;
use crate::nxp_mouse::NxpMouse;
use crate::nxp_pad::NxpPad;
use crate::receiver::{self, Receiver, Watcher};
use crate::{product_name, title_case, BragiControl, BragiDriver, HeadsetLegacyDriver, NxpDriver, UltralightDriver};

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

/// Speaks another protocol than the V2, one nobody has described fully.
const SABRE_V3_PRO: u16 = 0x2B43;
/// Receiver and mouse (olh).
const SABRE_V2_RECEIVERS: [(u16, u16); 3] = [(0x2B2A, 0x2B28), (0x2B34, 0x2B29), (0x2B35, 0x2B25)];

fn ultralight_channel(api: &HidApi, dev: &PhysicalDevice) -> Option<Channel> {
    dev.collections.iter().filter(|c| c.is_vendor()).find_map(|c| {
        let handle = Handle::open(api, c).ok()?;
        let framing = handle.collections().ok()?.iter().find_map(|c| framing::with_report(c, ultralight::REPORT))?;
        Some(Channel { handle, framing, timeout: Duration::from_millis(500) })
    })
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

/// The vendor collection with input report 3, which carries the button events of
/// older mice and keyboards. Which interface it is on under Windows is not known.
fn nxp_events(api: &HidApi, dev: &PhysicalDevice) -> Option<Handle> {
    dev.collections.iter().filter(|c| c.is_vendor()).filter_map(|c| Handle::open(api, c).ok()).find(|h| {
        h.collections().is_ok_and(|cs| cs.iter().any(|c| c.is_vendor() && c.reports_of(ReportKind::Input).any(|r| r.id == 3)))
    })
}

/// Only models with a file in `data/models` can be taken over.
fn mouse(pid: u16, ctl: BragiControl, events: Option<Handle>) -> Option<Box<dyn hidra_core::Mouse>> {
    // Behind a receiver keyboards want their colours in yet another way (olh).
    let model = model(pid).filter(|m| m.keyboard.is_none() || ctl.receiver.is_none())?;
    Some(Box::new(BragiMouse::new(model, ctl, events)))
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
pub fn discover(api: &HidApi, notify: &Notify) -> Found {
    let mut devices = Vec::new();
    let mut skipped = Vec::new();
    let mut watchers: Vec<Box<dyn Send>> = Vec::new();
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
        if !info.in_scope || matches!(info.protocol, Protocol::None | Protocol::Legacy) || dev.pid == SABRE_V3_PRO {
            skipped.push(skip("not supported"));
            continue;
        }
        if info.protocol == Protocol::SabreUltralight {
            // A receiver belongs to one mouse and doesn't say which.
            let mouse = SABRE_V2_RECEIVERS.iter().find(|(r, _)| *r == dev.pid).map(|(_, m)| *m);
            match ultralight_channel(api, &dev) {
                Some(c) => devices.push(Device {
                    key: format!("{:04x}-{}", dev.pid, dev.serial),
                    name: product_name(mouse.unwrap_or(dev.pid)),
                    driver: Box::new(UltralightDriver::new(share(c), mouse.is_some())),
                    mouse: None,
                }),
                None => skipped.push(skip("no usable vendor collection")),
            }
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
                let is_mouse_receiver = info.category == "receiver" || model(dev.pid).is_some_and(|m| m.is_receiver);
                if is_mouse_receiver || info.category == "headset-receiver" {
                    let receiver = is_mouse_receiver.then(|| Arc::new(Receiver::new(t.clone(), packet_size)));
                    let known = receiver.as_ref().and_then(|_| receiver::connected(&t));
                    let mut paired = me.paired().unwrap_or_default();
                    // A mouse that just woke up may need a moment to answer.
                    let expected = known.map_or(0, |k| (k & 0xFE).count_ones() as usize);
                    for _ in 0..2 {
                        if paired.len() < expected {
                            std::thread::sleep(Duration::from_millis(700));
                            paired = me.paired().unwrap_or_default();
                        }
                    }
                    if model(dev.pid).is_some() {
                        // This receiver belongs to one mouse and has its product ID.
                        paired = vec![PairedDevice { target: 0x09, pid: dev.pid }];
                    }
                    for p in &paired {
                        let ctl = BragiControl { transport: t.clone(), target: p.target, packet_size, receiver: receiver.clone() };
                        devices.push(Device {
                            key: key(p.target),
                            name: product_name(p.pid),
                            driver: Box::new(BragiDriver::new(t.clone(), p.target)),
                            mouse: receiver.as_ref().and_then(|_| mouse(p.pid, ctl, event_collection(api, &dev))),
                        });
                    }
                    if is_mouse_receiver {
                        let complete = paired.len() >= expected;
                        watchers.push(Box::new(Watcher::start(t.clone(), event_collection(api, &dev), known, complete, notify.clone())));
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
                    let is_mouse = model(dev.pid).is_some_and(|m| m.kind == Kind::Mouse);
                    devices.push(Device {
                        key: key(0x08),
                        name,
                        driver: Box::new(if is_mouse { me.for_mouse() } else { me }),
                        mouse: mouse(dev.pid, BragiControl { transport: t.clone(), target: bragi::TARGET_SELF, packet_size, receiver: None }, event_collection(api, &dev)),
                    });
                }
            }
            Protocol::Nxp => {
                let t = share(channel);
                devices.push(Device {
                    key: key(0x08),
                    name,
                    driver: Box::new(NxpDriver::new(t.clone())),
                    mouse: model(dev.pid).map(|m| -> Box<dyn hidra_core::Mouse> {
                        if matches!(m.kind, Kind::Mousepad | Kind::Stand) {
                            return Box::new(NxpPad::new(m, t));
                        }
                        match NxpKeyboard::new(m, t.clone(), m.keyboard.and_then(|_| nxp_events(api, &dev))) {
                            Some(k) => Box::new(k),
                            None => Box::new(NxpMouse::new(m, t, nxp_events(api, &dev))),
                        }
                    }),
                });
            }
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
    Found { devices, skipped, watchers }
}
