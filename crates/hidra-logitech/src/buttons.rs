//! The buttons a device can report to us instead of acting on them.

use hidra_core::model::{Group, Kind};

use crate::hidpp::{be16, feature, Event, Fail, Link};
use crate::lights::numbered;

/// Bits in what the app gets.
const MOST: usize = 32;
/// Buttons a gaming mouse can report.
const MOST_GAMING: usize = 16;

/// The factory profile in the ROM of a gaming mouse, and where its buttons are.
const ROM_PROFILE: [u8; 2] = [0x01, 0x01];
const ROM_BUTTONS: u16 = 32;

enum Way {
    /// `feature::BUTTONS`, for gaming mice.
    Gaming,
    /// `feature::CONTROLS`, with the ID of each control.
    Office(Vec<u16>),
    /// `feature::G_KEYS`
    GKeys,
}

pub struct Buttons {
    way: Way,
    pub names: Vec<String>,
    /// Can't be bound, so that nobody loses their left button.
    pub protected: Vec<u8>,
    pub dpi: Option<u8>,
    pub dpi_back: Option<u8>,
    /// The index events of this feature come with.
    events: u8,
}

/// What an office mouse calls its controls.
fn control_name(id: u16) -> String {
    match id {
        0x50 => "Left".into(),
        0x51 => "Right".into(),
        0x52 => "Middle".into(),
        0x53 | 0x54 => "Back".into(),
        0x56 | 0x57 => "Forward".into(),
        0x5A | 0x5B => "Wheel left".into(),
        0x5C | 0x5D => "Wheel right".into(),
        0xC3 | 0xD0 => "Gesture".into(),
        0xC4 => "Wheel mode".into(),
        0xED | 0xFD => "DPI".into(),
        _ => format!("Button {id}"),
    }
}

/// What a button does from the factory, as its name.
fn factory_name(entry: &[u8], number: usize) -> String {
    let name = match *entry {
        [0x80, 1, hi, lo] => match u16::from_be_bytes([hi, lo]) {
            1 => "Left",
            2 => "Right",
            4 => "Middle",
            8 => "Back",
            16 => "Forward",
            _ => "",
        },
        [0x90, what, ..] => match what {
            1 => "Wheel left",
            2 => "Wheel right",
            3 => "DPI +",
            4 => "DPI -",
            5 => "DPI",
            7 => "Sniper",
            8..=10 => "Profile",
            _ => "",
        },
        _ => "",
    };
    if name.is_empty() { format!("Button {number}") } else { name.into() }
}

impl Buttons {
    pub fn read(link: &Link, kind: Kind) -> Result<Option<Self>, Fail> {
        let b = if let Some(events) = link.find(feature::BUTTONS)?.filter(|_| kind == Kind::Mouse) {
            let count = usize::from(link.call(feature::BUTTONS, 0, &[])?[0]).min(MOST_GAMING);
            Self::new(Way::Gaming, factory_names(link, count)?, events)
        } else if let Some(events) = link.find(feature::CONTROLS)?.filter(|_| kind == Kind::Mouse) {
            let mut ids = Vec::new();
            for i in 0..link.call(feature::CONTROLS, 0, &[])?[0] {
                let r = link.call(feature::CONTROLS, 1, &[i])?;
                // Can be diverted, and is a real button.
                if r[4] & 0x20 != 0 && r[4] & 0x80 == 0 && ids.len() < MOST {
                    ids.push(be16(&r));
                }
            }
            let names = ids.iter().map(|&id| control_name(id)).collect();
            Self::new(Way::Office(ids), names, events)
        } else if let Some(events) = link.find(feature::G_KEYS)? {
            let count = usize::from(link.call(feature::G_KEYS, 0, &[])?[0]).min(MOST);
            // A keyboard next to it may have a G1 too.
            let before = if kind == Kind::Headset { "Headset " } else { "" };
            Self::new(Way::GKeys, (1..=count).map(|n| format!("{before}G{n}")).collect(), events)
        } else {
            return Ok(None);
        };
        Ok(Some(b).filter(|b| !b.names.is_empty()))
    }

    fn new(way: Way, names: Vec<String>, events: u8) -> Self {
        let find = |what: &[&str]| names.iter().position(|n| what.contains(&n.as_str())).map(|i| i as u8);
        Self {
            dpi: find(&["DPI", "DPI +"]),
            dpi_back: find(&["DPI -"]),
            protected: find(&["Left"]).into_iter().collect(),
            names: numbered(names),
            way,
            events,
        }
    }

    pub fn groups(&self, kind: Kind) -> Vec<Group> {
        let free: Vec<u8> = (0..self.names.len() as u8).filter(|b| !self.protected.contains(b)).collect();
        let name = if kind == Kind::Mouse { "Buttons" } else { "G-keys" };
        if free.is_empty() { Vec::new() } else { vec![Group { name: name.into(), columns: if kind == Kind::Mouse { 2 } else { 3 }, buttons: free }] }
    }

    /// 1 = the button works as usual, 0 = it only reports to us.
    pub fn set(&self, link: &Link, map: &[u8]) -> Result<(), Fail> {
        match &self.way {
            Way::Gaming => {
                let numbers: Vec<u8> = (0..self.names.len()).map(|i| if map.get(i) == Some(&0) && !self.protected.contains(&(i as u8)) { 0 } else { i as u8 + 1 }).collect();
                link.call(feature::BUTTONS, 4, &numbers)?;
                link.call(feature::BUTTONS, if map.contains(&0) { 1 } else { 2 }, &[])?;
            }
            Way::Office(ids) => {
                for (i, id) in ids.iter().enumerate() {
                    let [hi, lo] = id.to_be_bytes();
                    let ours = map.get(i) == Some(&0) && !self.protected.contains(&(i as u8));
                    // Bit 1 says that bit 0 counts. Bit 2 would store it for good.
                    link.call(feature::CONTROLS, 3, &[hi, lo, 2 | u8::from(ours)])?;
                }
            }
            Way::GKeys => {
                link.call(feature::G_KEYS, 2, &[u8::from(map.contains(&0))])?;
            }
        }
        Ok(())
    }

    /// The buttons that are down, if this event says so.
    pub fn pressed(&self, e: &Event) -> Option<u32> {
        if e.feature != self.events || e.function != 0 || e.params.len() < 4 {
            return None;
        }
        let p = &e.params;
        Some(match &self.way {
            Way::Gaming => be16(p).into(),
            Way::Office(ids) => {
                let down: Vec<u16> = p.as_chunks::<2>().0.iter().take(4).map(|v| be16(v)).collect();
                ids.iter().enumerate().map(|(i, id)| u32::from(down.contains(id)) << i).sum()
            }
            Way::GKeys => u32::from_le_bytes([p[0], p[1], p[2], p[3]]),
        })
    }
}

fn factory_names(link: &Link, count: usize) -> Result<Vec<String>, Fail> {
    let mut rom = Vec::new();
    if link.has(feature::PROFILES)? {
        for part in 0..count.div_ceil(4) {
            let [hi, lo] = (ROM_BUTTONS + part as u16 * 16).to_be_bytes();
            match link.call(feature::PROFILES, 5, &[ROM_PROFILE[0], ROM_PROFILE[1], hi, lo]) {
                Ok(r) => rom.extend_from_slice(&r[..16]),
                Err(Fail::Refused(_)) => break,
                Err(e) => return Err(e),
            }
        }
    }
    // Without a left button in it, this is no list of buttons.
    if !rom.as_chunks::<4>().0.contains(&[0x80, 1, 0, 1]) {
        rom = (0..5u8).flat_map(|b| [0x80, 1, 0, 1 << b]).collect();
    }
    Ok((0..count).map(|i| factory_name(rom.get(i * 4..i * 4 + 4).unwrap_or(&[]), i + 1)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;
    use std::sync::Arc;

    fn event(b: &Buttons, params: &[u8]) -> Option<u32> {
        b.pressed(&Event { feature: b.events, function: 0, params: params.to_vec() })
    }

    #[test]
    fn gaming_mouse() {
        let first = [0x80, 1, 0, 1, 0x80, 1, 0, 2, 0x80, 1, 0, 4, 0x90, 4, 0, 0];
        let then = [0x90, 3, 0, 0, 0x80, 2, 0, 5, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF];
        let fake = Fake::default()
            .on(feature::BUTTONS, 0, &[], &[6])
            .takes(feature::BUTTONS, &[1, 2, 4])
            .on(feature::PROFILES, 5, &[1, 1, 0, 32], &first)
            .on(feature::PROFILES, 5, &[1, 1, 0, 48], &then);
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        let b = Buttons::read(&link, Kind::Mouse).unwrap().unwrap();
        assert_eq!(b.names, ["Left", "Right", "Middle", "DPI -", "DPI +", "Button 6"]);
        assert_eq!((b.dpi, b.dpi_back, b.protected.as_slice()), (Some(4), Some(3), &[0][..]));
        assert_eq!(b.groups(Kind::Mouse)[0].buttons, [1, 2, 3, 4, 5]);
        log.lock().unwrap().clear();
        b.set(&link, &[0, 1, 1, 0, 1, 1]).unwrap();
        b.set(&link, &[1; 6]).unwrap();
        let sent: Vec<_> = log.lock().unwrap().iter().map(|(_, f, p)| (*f, p[..6].to_vec())).collect();
        assert_eq!(sent, [(4, vec![1, 2, 3, 0, 5, 6]), (1, vec![0; 6]), (4, vec![1, 2, 3, 4, 5, 6]), (2, vec![0; 6])]);
        assert_eq!(event(&b, &[0, 0b1001, 0, 0]), Some(0b1001));
    }

    #[test]
    fn office_mouse() {
        let fake = Fake::default()
            .on(feature::CONTROLS, 0, &[], &[4])
            .on(feature::CONTROLS, 1, &[0], &[0, 0x50, 0, 0x38, 0x01])
            .on(feature::CONTROLS, 1, &[1], &[0, 0x53, 0, 0x3C, 0x21])
            .on(feature::CONTROLS, 1, &[2], &[0, 0xC3, 0, 0xA9, 0x31])
            .on(feature::CONTROLS, 1, &[3], &[0, 0xD7, 0, 0xB4, 0xA0])
            .takes(feature::CONTROLS, &[3]);
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        let b = Buttons::read(&link, Kind::Mouse).unwrap().unwrap();
        assert_eq!(b.names, ["Back", "Gesture"]);
        log.lock().unwrap().clear();
        b.set(&link, &[0, 1]).unwrap();
        let sent: Vec<_> = log.lock().unwrap().iter().map(|(_, f, p)| (*f, p[..5].to_vec())).collect();
        assert_eq!(sent, [(3, vec![0, 0x53, 3, 0, 0]), (3, vec![0, 0xC3, 2, 0, 0])]);
        assert_eq!(event(&b, &[0, 0xC3, 0, 0, 0, 0, 0, 0]), Some(0b10));
        assert_eq!(event(&b, &[0; 8]), Some(0));
    }

    #[test]
    fn g_keys_are_ours_only_while_one_is_bound() {
        let fake = Fake::default().on(feature::G_KEYS, 0, &[], &[3]).takes(feature::G_KEYS, &[2]);
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        assert_eq!(Buttons::read(&link, Kind::Keyboard).unwrap().unwrap().names, ["G1", "G2", "G3"]);
        let b = Buttons::read(&link, Kind::Headset).unwrap().unwrap();
        assert_eq!(b.names[0], "Headset G1");
        log.lock().unwrap().clear();
        b.set(&link, &[1, 0, 1]).unwrap();
        b.set(&link, &[1, 1, 1]).unwrap();
        assert_eq!(log.lock().unwrap().iter().map(|l| l.2[0]).collect::<Vec<_>>(), [1, 0]);
        assert_eq!(event(&b, &[0b100, 0, 0, 0]), Some(0b100));
    }
}
