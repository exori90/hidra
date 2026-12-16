//! Wooting keyboards: their lights. Protocol notes: docs/protocol/wooting.md.

mod keyboard;

use hidra_core::descriptor::ReportKind;
use hidra_core::model::Kind;
use hidra_core::panel;
use hidra_hid::raw::RawLink;
use hidra_hid::{enumerate, Brand, Found, HidApi, Notify, Skipped, Supported};
use keyboard::{find, Keyboard, Speaks, MODELS};

/// The first two keyboards with their first firmware.
const OLD: u16 = 0x03EB;
const NEW: u16 = 0x31E3;

/// The command collection of firmware before and from 2.12 on.
const PAGE: u16 = 0x1337;
const NEW_PAGE: u16 = 0xFF55;

pub struct Wooting;

impl Brand for Wooting {
    fn name(&self) -> &'static str {
        "Wooting"
    }

    /// Wootility may keep running: whoever sets a light last wins.
    fn blocked_by(&self) -> Vec<String> {
        Vec::new()
    }

    fn discover(&self, api: &HidApi, _: &Notify) -> Found {
        let (mut devices, mut skipped) = (Vec::new(), Vec::new());
        // The maker of the chip in old ones has that number, and many products.
        let old = enumerate(api, OLD).into_iter().filter(|d| d.pid >= 0xFF00);
        for dev in old.chain(enumerate(api, NEW)) {
            let Some(layout) = find(dev.vid == OLD, dev.pid) else {
                skipped.push(Skipped { pid: dev.pid, reason: "not supported".into() });
                continue;
            };
            let first = if dev.vid == OLD { Speaks::First } else { Speaks::Second };
            let ways = [(NEW_PAGE, 1, Speaks::Third), (PAGE, 0, first)];
            let link = ways.into_iter().filter(|(page, ..)| dev.collections.iter().any(|c| c.usage_page == *page)).map(|(page, id, speaks)| {
                let link = RawLink::connect(api, &dev, None, Some(page), (ReportKind::Feature, id, 7))?;
                Keyboard::new(layout, speaks, link).ok_or("no report for colours".to_string())
            });
            match link.reduce(Result::or).unwrap_or(Err("no command collection".into())) {
                Ok(k) => devices.push(panel::device(format!("{:04x}-{}", dev.pid, dev.serial), layout.model(), k)),
                Err(reason) => skipped.push(Skipped { pid: dev.pid, reason }),
            }
        }
        Found { devices, skipped, ..Found::default() }
    }

    fn supported(&self) -> Vec<Supported> {
        let one = |m: &keyboard::Model| Supported { kind: Kind::Keyboard.name().into(), name: m.name.into(), features: vec!["lighting"], tested: false };
        MODELS.iter().map(one).collect()
    }

    fn restore_all(&self) {
        panel::restore_all();
    }
}
