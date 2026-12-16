//! SteelSeries headsets. Protocol notes: docs/protocol/steelseries.md.

mod arctis_pro;

use hidra_core::{framing, Device};
use hidra_hid::{enumerate, Brand, Handle, HidApi, Skipped, Supported};

const VID: u16 = 0x1038;

/// A model and where it takes commands.
struct Model {
    pid: u16,
    name: &'static str,
    interface: i32,
    usage_page: u16,
    tested: bool,
}

/// All of these speak the protocol in `arctis_pro`.
const MODELS: &[Model] = &[Model { pid: 0x1290, name: "Arctis Pro Wireless", interface: 0, usage_page: 0xFF00, tested: true }];

/// Headsets with documented protocols that aren't built yet (hsc). Each line of
/// names shares a protocol.
const PLANNED: &[&str] = &[
    "Arctis 1 Wireless", "Arctis 7X", "Arctis 7P",
    "Arctis 7", "Arctis Pro (2019)", "Arctis Pro GameDAC",
    "Arctis 7+",
    "Arctis 9",
    "Arctis GameBuds",
    "Arctis Nova 3",
    "Arctis Nova 3P Wireless", "Arctis Nova 3X Wireless",
    "Arctis Nova 5", "Arctis Nova 5X",
    "Arctis Nova 7", "Arctis Nova 7X", "Arctis Nova 7P",
    "Arctis Nova Pro Wireless",
    "Arctis Nova Pro Omni",
];

pub struct SteelSeries;

impl Brand for SteelSeries {
    fn name(&self) -> &'static str {
        "SteelSeries"
    }

    /// SteelSeries' own program may keep running: `arctis_pro` tells its
    /// replies from ours.
    fn blocked_by(&self) -> Vec<String> {
        Vec::new()
    }

    fn discover(&self, api: &HidApi) -> (Vec<Device>, Vec<Skipped>) {
        let (mut devices, mut skipped) = (Vec::new(), Vec::new());
        for dev in enumerate(api, VID) {
            let found = (|| {
                let m = MODELS.iter().find(|m| m.pid == dev.pid).ok_or("not supported")?;
                let c = dev.collections.iter().find(|c| c.interface == m.interface && c.usage_page == m.usage_page).ok_or("no command collection")?;
                let handle = Handle::open(api, c).map_err(|e| e.to_string())?;
                let colls = handle.collections().map_err(|e| e.to_string())?;
                let framing = colls.iter().find_map(framing::derive).ok_or("no output report")?;
                Ok::<_, String>((m, arctis_pro::Link::new(handle, framing)))
            })();
            match found {
                Ok((m, link)) => devices.push(Device {
                    key: format!("{:04x}-{}", dev.pid, dev.serial),
                    name: m.name.into(),
                    driver: Box::new(arctis_pro::ArctisPro::new(link)),
                    mouse: None,
                }),
                Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
            }
        }
        (devices, skipped)
    }

    fn supported(&self) -> Vec<Supported> {
        let features = vec!["battery", "sidetone", "automatic switch-off"];
        let built = MODELS.iter().map(|m| Supported { kind: "headset".into(), name: m.name.into(), features: features.clone(), tested: m.tested });
        let planned = PLANNED.iter().map(|n| Supported { kind: "headset".into(), name: n.to_string(), features: Vec::new(), tested: false });
        built.chain(planned).collect()
    }

    /// Nothing is taken over.
    fn restore_all(&self) {}
}
