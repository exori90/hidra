//! The lights of a device: zones that play an effect, or a light per key.

use hidra_core::lighting::Effect;
use hidra_core::model::{KeyLight, KEY_PLACES};

use crate::hidpp::{be16, feature, Fail, Link};

/// Numbers of the effects a zone can play.
const OFF: u16 = 0;
const FIXED: u16 = 1;
const CYCLE: u16 = 3;
const BREATHING: u16 = 10;

/// As long as ours take (`hidra_core::lighting`), in milliseconds.
const CYCLE_MS: u16 = 10_000;
const BREATH_MS: u16 = 4_000;

/// Keys in one message: 4 with their own colours, 13 with the same.
const KEYS_EACH: usize = 4;
const KEYS_SAME: usize = 13;
/// Keys in one very long message of the older keyboards.
const KEYS_OLD: usize = 14;
/// The group of ordinary keys there, numbered by HID usage.
const OLD_GROUP: u8 = 1;

struct Zone {
    index: u8,
    name: &'static str,
    /// Effect numbers in the order the zone lists them.
    effects: Vec<u16>,
}

enum Kind {
    /// `feature::ZONES` or `feature::ZONES_2`.
    Zones,
    /// `feature::KEYS_2`
    Keys,
    /// `feature::KEYS`
    OldKeys,
}

pub struct Lights {
    kind: Kind,
    zones: Vec<Zone>,
    zone_feature: u16,
    /// The number of each key with a light.
    keys: Vec<u8>,
}

/// What we have shown, so that only changes are sent.
#[derive(Default)]
pub struct Shown {
    claimed: bool,
    /// Frames sent since the lights are ours.
    frames: u32,
    frame: Vec<[u8; 3]>,
    /// The last effect the device plays by itself.
    effect: Option<(Effect, Vec<[u8; 3]>, u8)>,
}

/// HID usages from 0x04 on.
const USAGES: [&str; 98] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z", "1", "2", "3", "4", "5", "6", "7", "8", "9", "0",
    "Enter", "Esc", "Backspace", "Tab", "Space", "-", "=", "[", "]", "\\", "#", ";", "'", "`", ",", ".", "/", "Caps Lock", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10",
    "F11", "F12", "PrtSc", "ScrLk", "Pause", "Ins", "Home", "PgUp", "Del", "End", "PgDn", "Right", "Left", "Down", "Up", "Num Lock", "Num /", "Num *", "Num -", "Num +", "Num Enter",
    "Num 1", "Num 2", "Num 3", "Num 4", "Num 5", "Num 6", "Num 7", "Num 8", "Num 9", "Num 0", "Num .", "< >", "Menu",
];
/// HID usages from 0xE0 on.
const MODIFIERS: [&str; 8] = ["Left Ctrl", "Left Shift", "Left Alt", "Left Win", "Right Ctrl", "Right Shift", "Right Alt", "Right Win"];
const G_KEYS: [&str; 5] = ["G1", "G2", "G3", "G4", "G5"];

/// What a key is called; "" if we don't know.
fn key_name(kind: &Kind, key: u8) -> &'static str {
    let from = |names: &[&'static str], first: u8| key.checked_sub(first).and_then(|i| names.get(usize::from(i)).copied());
    let name = match kind {
        Kind::Zones => None,
        Kind::Keys => from(&USAGES, 1).or_else(|| from(&MODIFIERS, 104)).or_else(|| from(&G_KEYS, 180)),
        Kind::OldKeys => from(&USAGES, 4).or_else(|| from(&MODIFIERS, 0xE0)),
    };
    name.unwrap_or("")
}

fn zone_name(location: u16) -> &'static str {
    match location {
        1 => "Main",
        2 => "Logo",
        3 => "Left",
        4 => "Right",
        5 => "All",
        6 => "Main 1",
        7 => "Main 2",
        8 => "Main 3",
        9 => "Main 4",
        10 => "Main 5",
        11 => "Main 6",
        _ => "Light",
    }
}

fn read_zones(link: &Link, id: u16) -> Result<Vec<Zone>, Fail> {
    let newer = id == feature::ZONES_2;
    let count = if newer { link.call(id, 0, &[0xFF, 0xFF, 0])?[2] } else { link.call(id, 0, &[])?[0] };
    let mut zones = Vec::new();
    for index in 0..count.min(16) {
        let (location, effects) = if newer {
            let r = link.call(id, 0, &[index, 0xFF, 0])?;
            (be16(&r[2..]), r[4])
        } else {
            let r = link.call(id, 1, &[index, 0xFF, 0])?;
            (be16(&r[1..]), r[3])
        };
        let effects = (0..effects.min(32)).map(|e| Ok(be16(&link.call(id, if newer { 0 } else { 2 }, &[index, e, 0])?[2..])));
        zones.push(Zone { index, name: zone_name(location), effects: effects.collect::<Result<_, Fail>>()? });
    }
    Ok(zones)
}

impl Lights {
    pub fn read(link: &Link) -> Result<Option<Self>, Fail> {
        let mut zone_feature = feature::ZONES;
        let mut zones = Vec::new();
        for id in [feature::ZONES_2, feature::ZONES] {
            if link.has(id)? {
                zone_feature = id;
                // Without its zones a keyboard still has its keys.
                zones = match read_zones(link, id) {
                    Err(Fail::Refused(_)) => Vec::new(),
                    z => z?,
                };
                break;
            }
        }
        let (kind, keys) = if link.has(feature::KEYS_2)? {
            let mut keys = Vec::new();
            for page in 0..3u8 {
                // 14 bytes of bits, one per key.
                let r = link.call(feature::KEYS_2, 0, &[0, 0, page])?;
                let first = usize::from(page) * 14 * 8;
                keys.extend((0..14 * 8).filter(|b| r[2 + b / 8] >> (b % 8) & 1 == 1).filter_map(|b| u8::try_from(first + b).ok()).filter(|k| !matches!(k, 0 | 255)));
            }
            (Kind::Keys, keys)
        } else if link.has(feature::KEYS)? && link.hub.very_long {
            (Kind::OldKeys, (0x04..=0x65).chain(0xE0..=0xE7).collect())
        } else {
            zones.retain(|z| z.effects.contains(&FIXED));
            (Kind::Zones, Vec::new())
        };
        let nothing = if matches!(kind, Kind::Zones) { zones.is_empty() } else { keys.is_empty() };
        Ok((!nothing).then_some(Self { kind, zones, zone_feature, keys }))
    }

    fn per_key(&self) -> bool {
        !matches!(self.kind, Kind::Zones)
    }

    /// Names for the settings window; a name that is there twice gets a number.
    pub fn zone_names(&self) -> Vec<String> {
        if self.per_key() {
            return vec!["Keys".into()];
        }
        numbered(self.zones.iter().map(|z| z.name.to_string()).collect())
    }

    pub fn keys(&self) -> Vec<KeyLight> {
        let mut seen = Vec::new();
        let light = |&k: &u8| {
            let name = Some(key_name(&self.kind, k)).filter(|n| !seen.contains(n)).unwrap_or("");
            seen.push(name);
            let along = KEY_PLACES.iter().find(|p| p.name == name).map_or(0, |p| p.along);
            KeyLight { name: name.into(), along }
        };
        self.keys.iter().map(light).collect()
    }

    /// How many colours a frame has.
    fn len(&self) -> usize {
        if self.per_key() { self.keys.len() } else { self.zones.len() }
    }

    fn claim(&self, link: &Link, shown: &mut Shown) -> Result<(), Fail> {
        if shown.claimed {
            return Ok(());
        }
        if !self.zones.is_empty() {
            match self.zone_feature {
                feature::ZONES_2 => link.call(feature::ZONES_2, 5, &[1, 3, 5])?,
                id => link.call(id, 8, &[1, 1])?,
            };
        }
        *shown = Shown { claimed: true, ..Shown::default() };
        Ok(())
    }

    /// Give the lights back to the device.
    pub fn release(&self, link: &Link, shown: &mut Shown) -> Result<(), Fail> {
        if !std::mem::take(&mut shown.claimed) || self.zones.is_empty() {
            return Ok(());
        }
        match self.zone_feature {
            feature::ZONES_2 => link.call(feature::ZONES_2, 5, &[1, 0, 0])?,
            id => link.call(id, 8, &[0, 0])?,
        };
        Ok(())
    }

    /// Start an effect in a zone, without storing it in the device.
    fn play(&self, link: &Link, zone: &Zone, effect: u16, color: [u8; 3], level: u8) -> Result<(), Fail> {
        let Some(place) = zone.effects.iter().position(|e| *e == effect) else { return Ok(()) };
        let [r, g, b] = color;
        let mut m = [0u8; 13];
        m[0] = zone.index;
        m[1] = place as u8;
        let p = &mut m[2..12];
        match effect {
            // The 2 stands for a colour that doesn't fade in.
            FIXED => p[..4].copy_from_slice(&[r, g, b, 2]),
            CYCLE => {
                p[5..7].copy_from_slice(&CYCLE_MS.to_be_bytes());
                p[7] = level;
            }
            BREATHING => {
                p[..3].copy_from_slice(&[r, g, b]);
                p[3..5].copy_from_slice(&BREATH_MS.to_be_bytes());
                p[6] = level;
            }
            _ => {}
        }
        // Last byte: keep it only until the device is switched off.
        let function = if self.zone_feature == feature::ZONES_2 {
            m[12] = 1;
            1
        } else {
            3
        };
        link.call(self.zone_feature, function, &m).map(|_| ())
    }

    /// Let the device play the effect. `false`: it needs frames.
    pub fn show_effect(&self, link: &Link, shown: &mut Shown, wireless: bool, effect: Effect, colors: &[[u8; 3]], level: u8) -> Result<bool, Fail> {
        let same = colors.windows(2).all(|w| w[0] == w[1]);
        let wanted = match effect {
            Effect::Own => return Ok(true),
            // One frame does it.
            Effect::Off | Effect::Static => return Ok(false),
            Effect::Breathing if self.per_key() && !same => return Ok(false),
            Effect::Breathing => BREATHING,
            Effect::Cycle => CYCLE,
            // Twenty messages a second would empty a battery.
            Effect::Rainbow if wireless || self.len() < 2 => CYCLE,
            Effect::Rainbow => return Ok(false),
            // Only the app knows the sound and the screen.
            Effect::Music | Effect::Screen => return Ok(false),
        };
        if self.zones.is_empty() || !self.zones.iter().all(|z| z.effects.contains(&wanted)) {
            return Ok(false);
        }
        let now = (effect, colors.to_vec(), level);
        if shown.claimed && shown.effect.as_ref() == Some(&now) {
            return Ok(true);
        }
        self.claim(link, shown)?;
        for (i, z) in self.zones.iter().enumerate() {
            let color = colors.get(if self.per_key() { 0 } else { i }).copied().unwrap_or([255; 3]);
            self.play(link, z, wanted, color, level.min(100))?;
        }
        (shown.frame, shown.frames, shown.effect) = (Vec::new(), 0, Some(now));
        Ok(true)
    }

    /// Show one colour per zone or key.
    pub fn show(&self, link: &Link, shown: &mut Shown, frame: &[[u8; 3]]) -> Result<(), Fail> {
        let frame = &frame[..frame.len().min(self.len())];
        // The first frame for keys can come too early for the device, so it is
        // sent twice.
        let settled = !self.per_key() || shown.frames > 1;
        if shown.claimed && shown.frame == frame && settled {
            return Ok(());
        }
        self.claim(link, shown)?;
        if self.per_key() && shown.frames == 0 {
            // Single keys only show over a still zone.
            for z in &self.zones {
                self.play(link, z, FIXED, [0; 3], 100)?;
            }
        }
        let before = if settled { std::mem::take(&mut shown.frame) } else { Vec::new() };
        let changed: Vec<usize> = (0..frame.len()).filter(|&i| before.get(i) != Some(&frame[i])).collect();
        match self.kind {
            Kind::Zones => {
                for i in changed {
                    let effect = if frame[i] == [0; 3] && self.zones[i].effects.contains(&OFF) { OFF } else { FIXED };
                    self.play(link, &self.zones[i], effect, frame[i], 100)?;
                }
            }
            Kind::Keys => {
                for m in key_messages(changed.iter().map(|&i| (self.keys[i], frame[i])).collect()) {
                    link.call(feature::KEYS_2, m.0, &m.1)?;
                }
                link.call(feature::KEYS_2, 7, &[])?;
            }
            Kind::OldKeys => {
                for part in changed.chunks(KEYS_OLD) {
                    let mut m = vec![0, OLD_GROUP, 0, part.len() as u8];
                    m.extend(part.iter().flat_map(|&i| [self.keys[i], frame[i][0], frame[i][1], frame[i][2]]));
                    // Always a very long message.
                    m.resize(60, 0);
                    link.call(feature::KEYS, 3, &m)?;
                }
                link.call(feature::KEYS, 5, &[])?;
            }
        }
        (shown.frame, shown.effect) = (frame.to_vec(), None);
        shown.frames = shown.frames.saturating_add(1);
        Ok(())
    }
}

/// The fewest messages for these keys: function and parameters.
fn key_messages(keys: Vec<(u8, [u8; 3])>) -> Vec<(u8, Vec<u8>)> {
    let mut by_color: std::collections::BTreeMap<[u8; 3], Vec<u8>> = Default::default();
    for (k, c) in keys {
        by_color.entry(c).or_default().push(k);
    }
    let (mut out, mut single) = (Vec::new(), Vec::new());
    for (c, keys) in by_color {
        for part in keys.chunks(KEYS_SAME) {
            if part.len() >= KEYS_EACH {
                out.push((6, [&c[..], part].concat()));
            } else {
                single.extend(part.iter().map(|k| [*k, c[0], c[1], c[2]]));
            }
        }
    }
    for part in single.chunks(KEYS_EACH) {
        let mut m = part.concat();
        // Key 0xFF is none.
        m.resize(KEYS_EACH * 4, 0xFF);
        out.push((1, m));
    }
    out
}

/// Put a number behind names that are there more than once.
pub fn numbered(names: Vec<String>) -> Vec<String> {
    let name = |(i, n): (usize, &String)| {
        let nth = names[..i].iter().filter(|o| *o == n).count() + 1;
        if names.iter().filter(|o| *o == n).count() > 1 { format!("{n} {nth}") } else { n.clone() }
    };
    names.iter().enumerate().map(name).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;
    use std::sync::Arc;

    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];

    /// Two zones, each: off, fixed, cycle, breathing.
    fn zones(id: u16) -> Fake {
        let newer = id == feature::ZONES_2;
        let mut f = if newer { Fake::default().on(id, 0, &[0xFF, 0xFF], &[0xFF, 0xFF, 2]).takes(id, &[1, 5]) } else { Fake::default().on(id, 0, &[], &[2]).takes(id, &[3, 8]) };
        for z in 0..2u8 {
            f = if newer { f.on(id, 0, &[z, 0xFF], &[z, 0xFF, 0, z + 1, 4]) } else { f.on(id, 1, &[z], &[z, 0, z + 1, 4]) };
            for (i, e) in [0u8, 1, 3, 10].into_iter().enumerate() {
                f = f.on(id, if newer { 0 } else { 2 }, &[z, i as u8], &[z, i as u8, 0, e]);
            }
        }
        f
    }

    #[test]
    fn zones_show_colours_and_effects() {
        for (id, set, claim, free, stored) in [(feature::ZONES, 3, (8, [1, 1, 0]), (8, [0, 0, 0]), 0), (feature::ZONES_2, 1, (5, [1, 3, 5]), (5, [1, 0, 0]), 1)] {
            let fake = zones(id);
            let log = Arc::clone(&fake.log);
            let link = fake.link();
            let l = Lights::read(&link).unwrap().unwrap();
            assert_eq!(l.zone_names(), ["Main", "Logo"]);
            log.lock().unwrap().clear();
            let mut s = Shown::default();
            assert_eq!(l.show_effect(&link, &mut s, true, Effect::Static, &[RED, BLUE], 100), Ok(false));
            l.show(&link, &mut s, &[RED, BLUE]).unwrap();
            l.show(&link, &mut s, &[RED, BLUE]).unwrap();
            l.show(&link, &mut s, &[RED, [0; 3]]).unwrap();
            assert_eq!(l.show_effect(&link, &mut s, true, Effect::Rainbow, &[RED, BLUE], 50), Ok(true));
            assert_eq!(l.show_effect(&link, &mut s, true, Effect::Rainbow, &[RED, BLUE], 50), Ok(true));
            l.release(&link, &mut s).unwrap();
            let sent: Vec<_> = log.lock().unwrap().iter().map(|(_, f, p)| (*f, p[..13].to_vec())).collect();
            let padded = |(f, p): (u8, [u8; 3])| (f, [&p[..], &[0; 10]].concat());
            let cycle = |z: u8| (set, vec![z, 2, 0, 0, 0, 0, 0, 0x27, 0x10, 50, 0, 0, stored]);
            let expected = [
                padded(claim),
                (set, vec![0, 1, 255, 0, 0, 2, 0, 0, 0, 0, 0, 0, stored]),
                (set, vec![1, 1, 0, 0, 255, 2, 0, 0, 0, 0, 0, 0, stored]),
                (set, vec![1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, stored]),
                cycle(0),
                cycle(1),
                padded(free),
            ];
            assert_eq!(sent, expected);
        }
    }

    #[test]
    fn keys_have_names_and_get_few_messages() {
        // A to D, Left Ctrl and G1.
        let mut pages = [[0u8; 16]; 3];
        for k in [1usize, 2, 3, 4, 104, 180] {
            pages[k / 112][2 + k % 112 / 8] |= 1 << (k % 8);
        }
        let mut fake = Fake::default().takes(feature::KEYS_2, &[1, 6, 7]);
        for (i, p) in pages.iter().enumerate() {
            fake = fake.on(feature::KEYS_2, 0, &[0, 0, i as u8], p);
        }
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        let l = Lights::read(&link).unwrap().unwrap();
        assert_eq!(l.keys().iter().map(|k| k.name.as_str()).collect::<Vec<_>>(), ["A", "B", "C", "D", "Left Ctrl", "G1"]);
        log.lock().unwrap().clear();
        let mut s = Shown::default();
        let mut frame = [RED; 6];
        frame[5] = BLUE;
        l.show(&link, &mut s, &frame).unwrap();
        l.show(&link, &mut s, &frame).unwrap(); // once more
        l.show(&link, &mut s, &frame).unwrap(); // nothing new
        frame[0] = BLUE;
        l.show(&link, &mut s, &frame).unwrap();
        let sent: Vec<_> = log.lock().unwrap().iter().map(|(_, f, p)| (*f, p[..8].to_vec())).collect();
        let all = [(1, vec![180, 0, 0, 255, 255, 255, 255, 255]), (6, vec![255, 0, 0, 1, 2, 3, 4, 104]), (7, vec![0; 8])];
        let sorted = |v: &[(u8, Vec<u8>)]| {
            let mut v = v.to_vec();
            v.sort();
            v
        };
        assert_eq!(sorted(&sent[..3]), all);
        assert_eq!(sorted(&sent[3..6]), all);
        assert_eq!(sent[6..], [(1, vec![1, 0, 0, 255, 255, 255, 255, 255]), (7, vec![0; 8])]);
    }

    #[test]
    fn older_keyboards() {
        let fake = Fake::default().takes(feature::KEYS, &[3, 5]);
        let log = Arc::clone(&fake.log);
        let link = fake.link();
        let l = Lights::read(&link).unwrap().unwrap();
        let names = l.keys();
        assert_eq!((names.len(), names[0].name.as_str(), names[105].name.as_str()), (106, "A", "Right Win"));
        assert!(names.iter().all(|k| KEY_PLACES.iter().any(|p| p.name == k.name)));
        l.show(&link, &mut Shown::default(), &[RED; 106]).unwrap();
        let log = log.lock().unwrap();
        assert_eq!(log.len(), 106usize.div_ceil(14) + 1);
        assert_eq!((log[0].2.len(), &log[0].2[..8]), (60, &[0, 1, 0, 14, 4, 255, 0, 0][..]));
        assert_eq!(log.last().unwrap().1, 5);
    }
}
