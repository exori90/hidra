//! SteelSeries devices. Protocol notes: docs/protocol/steelseries.md.

mod arctis;
mod arctis_pro;
mod lights;
mod mouse;
mod mouse_models;

use std::sync::Arc;

use arctis::{Arctis, Protocol};
use arctis_pro::ArctisPro;
use hidra_core::descriptor::ReportKind;
use hidra_core::framing::{self, Framing};
use hidra_core::{Device, TransportError};
use hidra_hid::{enumerate, Brand, Found, Handle, HidApi, Notify, PhysicalDevice, Skipped, Supported};
use lights::{LightDriver, LightModel, Lit, LIGHTS};
use mouse::{Link as MouseLink, MouseDriver, SteelMouse};
use mouse_models::{MouseModel, MICE};

const VID: u16 = 0x1038;

enum Speaks {
    /// The base station whose replies don't name their question.
    ArctisPro,
    Arctis(&'static Protocol),
}

/// A model and where it takes commands.
struct Model {
    pid: u16,
    name: &'static str,
    interface: i32,
    /// `None` = any vendor page.
    usage_page: Option<u16>,
    speaks: Speaks,
    tested: bool,
}

const fn model(pid: u16, name: &'static str, interface: i32, usage_page: Option<u16>, protocol: &'static Protocol) -> Model {
    Model { pid, name, interface, usage_page, speaks: Speaks::Arctis(protocol), tested: false }
}

const FF43: Option<u16> = Some(0xFF43);
const FFC0: Option<u16> = Some(0xFFC0);

/// Product IDs from `hsc`.
const MODELS: &[Model] = &[
    Model { pid: 0x1290, name: "Arctis Pro Wireless", interface: 0, usage_page: Some(0xFF00), speaks: Speaks::ArctisPro, tested: true },
    model(0x12B3, "Arctis 1 Wireless", 3, FF43, &arctis::ARCTIS_1),
    model(0x12B6, "Arctis 1 Wireless", 3, FF43, &arctis::ARCTIS_1), // Xbox
    model(0x12D7, "Arctis 7X", 3, FF43, &arctis::ARCTIS_1),
    model(0x12D5, "Arctis 7P", 3, FF43, &arctis::ARCTIS_1),
    model(0x1260, "Arctis 7", 5, FF43, &arctis::ARCTIS_7),
    model(0x12AD, "Arctis 7", 5, FF43, &arctis::ARCTIS_7), // 2019
    model(0x1252, "Arctis Pro (2019)", 5, FF43, &arctis::ARCTIS_7),
    model(0x1280, "Arctis Pro GameDAC", 5, FF43, &arctis::ARCTIS_7),
    model(0x220E, "Arctis 7+", 3, FFC0, &arctis::ARCTIS_7_PLUS),
    model(0x2212, "Arctis 7+", 3, FFC0, &arctis::ARCTIS_7_PLUS), // PS5
    model(0x2216, "Arctis 7+", 3, FFC0, &arctis::ARCTIS_7_PLUS), // Xbox
    model(0x2236, "Arctis 7+", 3, FFC0, &arctis::ARCTIS_7_PLUS), // Destiny
    model(0x2269, "Arctis Nova 3P Wireless", 3, FFC0, &arctis::NOVA_3P),
    model(0x226D, "Arctis Nova 3X Wireless", 3, FFC0, &arctis::NOVA_3P),
    model(0x2232, "Arctis Nova 5", 3, FFC0, &arctis::NOVA_5),
    model(0x2253, "Arctis Nova 5X", 3, FFC0, &arctis::NOVA_5),
    model(0x2202, "Arctis Nova 7", 3, FFC0, &arctis::NOVA_7),
    model(0x223A, "Arctis Nova 7", 3, FFC0, &arctis::NOVA_7), // Diablo IV
    model(0x227A, "Arctis Nova 7", 3, FFC0, &arctis::NOVA_7), // World of Warcraft
    model(0x22A1, "Arctis Nova 7", 3, FFC0, &arctis::NOVA_7_PERCENT), // firmware of January 2026
    model(0x22A9, "Arctis Nova 7", 3, FFC0, &arctis::NOVA_7_PERCENT), // Diablo IV, same firmware
    model(0x227E, "Arctis Nova 7 Gen 2", 3, FFC0, &arctis::NOVA_7_GEN_2),
    model(0x2206, "Arctis Nova 7X", 3, FFC0, &arctis::NOVA_7),
    model(0x22A4, "Arctis Nova 7X", 3, FFC0, &arctis::NOVA_7),
    model(0x2258, "Arctis Nova 7X", 3, FFC0, &arctis::NOVA_7_PERCENT),
    model(0x229E, "Arctis Nova 7X", 3, FFC0, &arctis::NOVA_7_PERCENT),
    model(0x22A5, "Arctis Nova 7X", 3, FFC0, &arctis::NOVA_7_PERCENT),
    model(0x22AD, "Arctis Nova 7X", 3, FFC0, &arctis::NOVA_7_PERCENT),
    model(0x220A, "Arctis Nova 7P", 3, FFC0, &arctis::NOVA_7P),
    model(0x2298, "Arctis Nova 7P", 3, FFC0, &arctis::NOVA_7P_PERCENT),
    model(0x22A7, "Arctis Nova 7P", 3, FFC0, &arctis::NOVA_7P_PERCENT),
    model(0x12E0, "Arctis Nova Pro Wireless", 4, None, &arctis::NOVA_PRO_WIRELESS),
    model(0x12E5, "Arctis Nova Pro Wireless", 4, None, &arctis::NOVA_PRO_WIRELESS), // Xbox
    model(0x2290, "Arctis Nova Pro Omni", 3, FFC0, &arctis::NOVA_PRO_OMNI),
    model(0x230A, "Arctis GameBuds", 3, FFC0, &arctis::GAMEBUDS),
];

/// Known, but not built: the Arctis 9 has its own battery scale and sidetone
/// curve, the Nova 3 has a cable and takes feature reports.
const PLANNED: &[&str] = &["Arctis 9", "Arctis Nova 3"];

/// Known, but not built: the Rival 5 seems to store every change by itself.
const PLANNED_MICE: &[&str] = &["Rival 5"];

/// Nobody says whether these store their colours, or the commands aren't clear.
const PLANNED_KEYBOARDS: &[&str] = &["Apex", "Apex 350", "Apex M750", "Apex Pro Gen 3"];

/// Find the collection that takes commands.
fn connect(api: &HidApi, dev: &PhysicalDevice, interface: i32, usage_page: Option<u16>, report: u8) -> Result<Link, String> {
    let mut reason = "no command collection".to_string();
    for c in dev.collections.iter().filter(|c| c.interface == interface && c.is_vendor() && usage_page.is_none_or(|u| u == c.usage_page)) {
        let found = Handle::open(api, c).and_then(|h| Ok((h.collections()?, h)));
        match found {
            Ok((colls, handle)) => {
                // Windows gives each collection its own path, so this is it.
                if let Some(framing) = colls.iter().find_map(|c| framing::with_report(c, report)) {
                    let features = colls.iter().flat_map(|c| c.reports_of(ReportKind::Feature));
                    let feature_len = features.filter(|r| r.id == 0).map(|r| r.bytes()).max().unwrap_or(0);
                    return Ok(Link { handle, framing, feature_len });
                }
            }
            Err(e) => reason = e.to_string(),
        }
    }
    Err(reason)
}

/// Raw access to a device or its receiver.
pub trait Wire: Send {
    /// Send a command, without the report ID.
    fn write(&mut self, payload: &[u8]) -> Result<(), TransportError>;
    /// One report as it came in, or an empty vector after `timeout_ms`.
    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError>;
    /// How much fits in a feature report; 0 if there is none.
    fn feature_len(&self) -> usize {
        0
    }
    /// Send a command as a feature report.
    fn feature(&mut self, _payload: &[u8]) -> Result<(), TransportError> {
        Err(TransportError("no feature reports".into()))
    }
}

pub struct Link {
    handle: Handle,
    framing: Framing,
    feature_len: usize,
}

impl Wire for Link {
    fn write(&mut self, payload: &[u8]) -> Result<(), TransportError> {
        let report = self.framing.frame(payload).ok_or_else(|| TransportError("command too long".into()))?;
        self.handle.write(&report).map_err(|e| TransportError(e.to_string()))
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError> {
        self.handle.read_timeout(64, timeout_ms).map_err(|e| TransportError(e.to_string()))
    }

    fn feature_len(&self) -> usize {
        self.feature_len
    }

    /// Always as long as the device says: it ignores shorter ones.
    fn feature(&mut self, payload: &[u8]) -> Result<(), TransportError> {
        if payload.len() > self.feature_len {
            return Err(TransportError("command too long".into()));
        }
        let mut report = vec![0; self.feature_len + 1];
        report[1..=payload.len()].copy_from_slice(payload);
        self.handle.send_feature(&report).map_err(|e| TransportError(e.to_string()))
    }
}

pub struct SteelSeries;

impl Brand for SteelSeries {
    fn name(&self) -> &'static str {
        "SteelSeries"
    }

    /// SteelSeries' own program may keep running: `arctis_pro` tells its
    /// replies from ours. The others show what was set last.
    fn blocked_by(&self) -> Vec<String> {
        Vec::new()
    }

    fn discover(&self, api: &HidApi, notify: &Notify) -> Found {
        let (mut devices, mut skipped) = (Vec::new(), Vec::new());
        for dev in enumerate(api, VID) {
            let key = format!("{:04x}-{}", dev.pid, dev.serial);
            if let Some(about) = MouseModel::find(dev.pid) {
                match connect(api, &dev, about.family.interface, about.family.usage_page, 0) {
                    Ok(wire) => {
                        let link = MouseLink::new(about, wire);
                        devices.push(Device {
                            key,
                            name: about.name.into(),
                            driver: Box::new(MouseDriver { link: Arc::clone(&link), notify: Arc::clone(notify) }),
                            mouse: Some(Box::new(SteelMouse { model: about.model(), link })),
                        });
                    }
                    Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
                }
                continue;
            }
            if let Some(about) = LightModel::find(dev.pid) {
                match connect(api, &dev, about.interface, about.usage_page, 0) {
                    Ok(wire) => {
                        let link = lights::Link::new(about, wire);
                        devices.push(Device {
                            key,
                            name: about.name.into(),
                            driver: Box::new(LightDriver(Arc::clone(&link))),
                            mouse: Some(Box::new(Lit { model: about.model(), link })),
                        });
                    }
                    Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
                }
                continue;
            }
            let Some(m) = MODELS.iter().find(|m| m.pid == dev.pid) else {
                skipped.push(Skipped { pid: dev.pid, reason: "not supported".into() });
                continue;
            };
            let report = match m.speaks {
                Speaks::ArctisPro => 0,
                Speaks::Arctis(p) => p.report,
            };
            match connect(api, &dev, m.interface, m.usage_page, report) {
                Ok(link) => devices.push(Device {
                    key,
                    name: m.name.into(),
                    driver: match m.speaks {
                        Speaks::ArctisPro => Box::new(ArctisPro::new(link)),
                        Speaks::Arctis(p) => Box::new(Arctis::new(p, link)),
                    },
                    mouse: None,
                }),
                Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
            }
        }
        Found { devices, skipped, ..Found::default() }
    }

    fn supported(&self) -> Vec<Supported> {
        let features = |m: &Model| match m.speaks {
            Speaks::ArctisPro => vec!["battery", "sidetone", "automatic switch-off", "equalizer presets", "microphone light", "base station screen"],
            Speaks::Arctis(p) => p.features(),
        };
        let built = MODELS.iter().map(|m| Supported { kind: "headset".into(), name: m.name.into(), features: features(m), tested: m.tested });
        let planned = PLANNED.iter().map(|n| Supported { kind: "headset".into(), name: n.to_string(), features: Vec::new(), tested: false });
        let mice = MICE.iter().map(|m| Supported { kind: "mouse".into(), name: m.name.into(), features: m.features(), tested: false });
        let planned_mice = PLANNED_MICE.iter().map(|n| Supported { kind: "mouse".into(), name: n.to_string(), features: Vec::new(), tested: false });
        let lights = LIGHTS.iter().map(|m| Supported { kind: m.kind().name().into(), name: m.name.into(), features: vec!["lighting"], tested: false });
        let planned_keyboards = PLANNED_KEYBOARDS.iter().map(|n| Supported { kind: "keyboard".into(), name: n.to_string(), features: Vec::new(), tested: false });
        built.chain(planned).chain(mice).chain(planned_mice).chain(lights).chain(planned_keyboards).collect()
    }

    /// Only keyboards can go back to their own lighting. The others don't say
    /// what they were set to.
    fn restore_all(&self) {
        lights::restore_all();
    }
}
