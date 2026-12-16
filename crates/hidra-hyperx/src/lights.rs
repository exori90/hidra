//! The lights of HyperX mice, keyboards and mousepads. Nothing here stores
//! anything in them. Sources: docs/protocol/hyperx.md.

use std::time::Duration;

use hidra_core::descriptor::ReportKind::{self, Feature, Output};
use hidra_core::model::{Description, KeyLight, Kind, KEY_PLACES};
use hidra_core::panel::Panel;
use hidra_core::{ModelInfo, TransportError};

use crate::keys;
use crate::Wire;

/// They show their own lighting again a moment after the last colours; how long
/// exactly nobody says.
const REPEAT: Duration = Duration::from_millis(250);

/// The lights in the order the device wants them.
#[derive(Debug, Clone, Copy)]
enum Lights {
    /// The key of each light.
    Keys(&'static [&'static str]),
    /// Keys, then lights in a strip from left to right, then keys again.
    KeysAndStrip(&'static [&'static str], u8, &'static [&'static str]),
    Zones(u8),
    Named(&'static [&'static str]),
    /// This many below, then this many in a strip.
    Mat(u8, u8),
    /// A strip of this many, then the logo.
    Strip(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Speaks {
    /// Feature reports without an ID: an announcement of how many follow, then 16
    /// lights in each.
    Blocks(u8),
    /// The same for a single light, with other numbers.
    Haste,
    /// Output reports `44` with 20 lights in each.
    Twenty(u8),
    /// One buffer for all lights, in pieces of 60 bytes.
    Core,
    /// A feature report `07` per colour, with a place for each key.
    ByColor,
    /// `ByColor`, and one more report for the lights after the keys.
    ByColorAndMore,
    Surge,
    /// All lights in one short feature report `07`.
    Few,
    Dart,
}

#[derive(Debug)]
pub struct LightModel {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub kind: Kind,
    pub interface: i32,
    pub usage_page: Option<u16>,
    lights: Lights,
    speaks: Speaks,
}

const KINGSTON: u16 = 0x0951;
const HP: u16 = 0x03F0;

const fn keyboard(vid: u16, pid: u16, name: &'static str, interface: i32, lights: Lights, speaks: Speaks) -> LightModel {
    LightModel { vid, pid, name, kind: Kind::Keyboard, interface, usage_page: None, lights, speaks }
}

const fn mouse(vid: u16, pid: u16, name: &'static str, (interface, usage_page): (i32, u16), lights: Lights, speaks: Speaks) -> LightModel {
    LightModel { vid, pid, name, kind: Kind::Mouse, interface, usage_page: Some(usage_page), lights, speaks }
}

const fn mat(vid: u16, pid: u16, name: &'static str, interface: i32, usage_page: Option<u16>, lights: Lights) -> LightModel {
    LightModel { vid, pid, name, kind: Kind::Mousepad, interface, usage_page, lights, speaks: Speaks::Blocks(2) }
}

const LOGO: Lights = Lights::Named(&["Logo"]);
const WHEEL_LOGO: Lights = Lights::Named(&["Scroll wheel", "Logo"]);
const LOGO_WHEEL: Lights = Lights::Named(&["Logo", "Scroll wheel"]);
const ELITE_2: Lights = Lights::KeysAndStrip(keys::ELITE_2, 18, &[]);
const ELITE: Lights = Lights::KeysAndStrip(keys::FPS, 18, &["Prev", "Play", "Next", "Mute"]);

pub static LIGHTS: &[LightModel] = &[
    keyboard(KINGSTON, 0x16E5, "Alloy Origins", 3, Lights::Keys(keys::ORIGINS), Speaks::Blocks(9)),
    keyboard(HP, 0x0591, "Alloy Origins", 3, Lights::Keys(keys::ORIGINS), Speaks::Blocks(9)),
    keyboard(KINGSTON, 0x16E6, "Alloy Origins Core", 2, Lights::Keys(keys::ORIGINS_CORE), Speaks::Core),
    keyboard(HP, 0x098F, "Alloy Origins Core", 2, Lights::Keys(keys::ORIGINS_CORE), Speaks::Core),
    keyboard(KINGSTON, 0x1734, "Alloy Origins 60", 3, Lights::Keys(keys::ORIGINS_60), Speaks::Blocks(5)),
    keyboard(HP, 0x0C8E, "Alloy Origins 60", 3, Lights::Keys(keys::ORIGINS_60), Speaks::Blocks(5)),
    keyboard(HP, 0x038F, "Alloy Origins 65", 3, Lights::Keys(keys::ORIGINS_65), Speaks::Blocks(5)),
    keyboard(HP, 0x0CC2, "Origins 2 65", 3, Lights::Keys(keys::ORIGINS_2_65), Speaks::Twenty(4)),
    keyboard(HP, 0x08C2, "Eve 1800", 2, Lights::Zones(10), Speaks::Twenty(1)),
    keyboard(KINGSTON, 0x1711, "Alloy Elite 2", 3, ELITE_2, Speaks::Blocks(9)),
    keyboard(HP, 0x058F, "Alloy Elite 2", 3, ELITE_2, Speaks::Blocks(9)),
    keyboard(KINGSTON, 0x16BE, "Alloy Elite RGB", 2, ELITE, Speaks::ByColorAndMore),
    keyboard(KINGSTON, 0x16DC, "Alloy FPS RGB", 2, Lights::Keys(keys::FPS), Speaks::ByColor),
    mouse(KINGSTON, 0x16D3, "Pulsefire Surge", (1, 0xFF01), Lights::Strip(32), Speaks::Surge),
    mouse(HP, 0x0490, "Pulsefire Surge", (1, 0xFF01), Lights::Strip(32), Speaks::Surge),
    mouse(KINGSTON, 0x16D7, "Pulsefire FPS Pro", (1, 0xFF01), LOGO, Speaks::Few),
    mouse(KINGSTON, 0x16DE, "Pulsefire Core", (1, 0xFF01), LOGO, Speaks::Few),
    mouse(HP, 0x0D8F, "Pulsefire Core", (1, 0xFF01), LOGO, Speaks::Few),
    mouse(KINGSTON, 0x16E4, "Pulsefire Raid", (1, 0xFF01), WHEEL_LOGO, Speaks::Few),
    mouse(KINGSTON, 0x1727, "Pulsefire Haste", (3, 0xFF90), LOGO, Speaks::Haste),
    mouse(HP, 0x0F8F, "Pulsefire Haste", (3, 0xFF90), LOGO, Speaks::Haste),
    // Through its receiver and on the cable.
    mouse(KINGSTON, 0x16E1, "Pulsefire Dart", (2, 0xFF00), LOGO_WHEEL, Speaks::Dart),
    mouse(HP, 0x068E, "Pulsefire Dart", (2, 0xFF00), LOGO_WHEEL, Speaks::Dart),
    mouse(KINGSTON, 0x16E2, "Pulsefire Dart", (1, 0xFF13), LOGO_WHEEL, Speaks::Dart),
    mouse(HP, 0x088E, "Pulsefire Dart", (1, 0xFF13), LOGO_WHEEL, Speaks::Dart),
    mat(KINGSTON, 0x1705, "Fury Ultra", 0, None, Lights::Mat(15, 5)),
    mat(HP, 0x0F8D, "Pulsefire Mat", 1, Some(0xFF90), Lights::Mat(15, 5)),
    mat(KINGSTON, 0x1741, "Pulsefire Mat XL", 1, Some(0xFF90), Lights::Mat(2, 0)),
];

/// Where the Alloy Elite has red, green and blue of the lights after its keys.
#[rustfmt::skip]
const MORE: [[u8; 22]; 3] = [
    [0x08, 0x48, 0x88, 0x09, 0x89, 0x0A, 0x8A, 0x0B, 0x8B, 0x0C, 0x8C, 0x0D, 0x8D, 0x0E, 0x8F, 0x8E, 0x0F, 0x4F, 0x92, 0x13, 0x93, 0x12],
    [0x29, 0x28, 0x78, 0x19, 0x79, 0x1A, 0x7A, 0x1B, 0x7B, 0x1C, 0x7C, 0x1D, 0x7D, 0x1E, 0x6E, 0x7E, 0x1F, 0x6F, 0x82, 0x23, 0x83, 0x22],
    [0x39, 0x38, 0x68, 0x3A, 0x69, 0x2A, 0x6A, 0x2B, 0x6B, 0x2C, 0x6C, 0x2D, 0x6D, 0x2E, 0x5E, 0x5D, 0x2F, 0x5F, 0x72, 0x33, 0x73, 0x32],
];

/// How far along the light `i` of `n` is.
fn spread(i: u8, n: u8) -> u8 {
    (u16::from(i) * 255 / u16::from(n - 1)) as u8
}

impl LightModel {
    pub fn find(vid: u16, pid: u16) -> Option<&'static Self> {
        LIGHTS.iter().find(|m| (m.vid, m.pid) == (vid, pid))
    }

    /// The report a collection must have to take the colours, and how long it is
    /// at least. Keyboards also have a report for Caps Lock, of one byte.
    pub fn report(&self) -> (ReportKind, u8, usize) {
        match self.speaks {
            Speaks::Blocks(_) | Speaks::Haste => (Feature, 0, 64),
            Speaks::ByColor | Speaks::ByColorAndMore | Speaks::Surge | Speaks::Few => (Feature, 7, 8),
            Speaks::Twenty(_) => (Output, 0x44, 63),
            Speaks::Core => (Output, 0, 64),
            Speaks::Dart => (Output, 0, 12),
        }
    }

    pub fn model(&self) -> &'static ModelInfo {
        let key = |name: &&str| KeyLight { name: name.to_string(), along: KEY_PLACES.iter().find(|p| p.name == *name).map_or(0, |p| p.along) };
        let keys = match self.lights {
            Lights::Keys(names) => names.iter().map(key).collect(),
            Lights::KeysAndStrip(names, n, more) => {
                let strip = (0..n).map(|i| KeyLight { name: String::new(), along: spread(i, n) });
                names.iter().map(key).chain(strip).chain(more.iter().map(key)).collect()
            }
            Lights::Zones(n) => (0..n).map(|i| KeyLight { name: format!("Zone {}", i + 1), along: spread(i, n) }).collect(),
            _ => Vec::new(),
        };
        let row = |name: &str, n: u8| (1..=n).map(|i| format!("{name} {i}")).collect::<Vec<_>>();
        let leds = match self.lights {
            Lights::Named(names) => names.iter().map(|n| n.to_string()).collect(),
            Lights::Mat(below, strip) => [row("Edge", below), row("Strip", strip)].concat(),
            Lights::Strip(n) => [row("Strip", n), vec!["Logo".into()]].concat(),
            _ => vec!["Keys".into()],
        };
        Description {
            name: self.name.into(),
            kind: self.kind,
            buttons: Vec::new(),
            protected: Vec::new(),
            dpi_button: None,
            dpi_back_button: None,
            dpi_range: None,
            dpi_steps: None,
            leds,
            keys,
            groups: Vec::new(),
        }
        .model()
    }
}

pub struct Lit<W> {
    pub about: &'static LightModel,
    pub wire: W,
}

/// Reports of 64 bytes with 16 lights in each, the ID 0 first.
fn blocks(colors: &[[u8; 3]], count: u8) -> Vec<Vec<u8>> {
    let mut all: Vec<u8> = colors.iter().flat_map(|[r, g, b]| [0x81, *r, *g, *b]).collect();
    all.resize(usize::from(count) * 64, 0);
    all.chunks(64).map(|c| [&[0], c].concat()).collect()
}

impl<W: Wire> Lit<W> {
    /// The keys of each colour in a report of its own.
    fn by_color(&mut self, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        for (n, channel) in (0..3).zip(1u8..) {
            // Lights with the numbers below 8 don't exist.
            let keys = colors.iter().skip(8).map(|c| c[n]);
            self.wire.feature(&[7, 0x16, channel, 0xA0, 0, 0, 0, 0].into_iter().chain(keys).collect::<Vec<_>>())?;
            self.wire.pause(Duration::from_millis(10));
        }
        Ok(())
    }
}

impl<W: Wire> Panel for Lit<W> {
    fn repeat(&self) -> Option<Duration> {
        (self.about.speaks != Speaks::Dart).then_some(REPEAT)
    }

    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        let all = colors.as_flattened();
        match self.about.speaks {
            Speaks::Blocks(count) => {
                self.wire.feature(&[0, 0x04, 0xF2, 0, 0, 0, 0, 0, 0, count])?;
                blocks(colors, count).iter().try_for_each(|b| self.wire.feature(b))
            }
            Speaks::Haste => {
                let [r, g, b] = colors[0];
                self.wire.feature(&[0, 0x04, 0xF2, 0, 0, 0, 0, 0, 2])?;
                self.wire.feature(&[0, 0x81, r, g, b, 0, 0, 0, 2])
            }
            Speaks::Twenty(count) => {
                self.wire.write(&[0x44, 1, 4, 0])?;
                let mut lights = all.chunks(60);
                (0..count).try_for_each(|i| self.wire.write(&[&[0x44, 2, i, 0], lights.next().unwrap_or_default()].concat()))
            }
            Speaks::Core => {
                let mut buf = [0; 380];
                for (i, [r, g, b]) in colors.iter().enumerate() {
                    let at = i / 12 * 48 + i / 6 % 2 * 8 + i % 6;
                    (buf[at], buf[at + 16], buf[at + 32]) = (*g, *r, *b);
                }
                let mut pieces = buf.chunks(60).zip(0u8..);
                pieces.try_for_each(|(p, n)| self.wire.write(&[&[0, 0xA2, n, 0, p.len() as u8], p].concat()))
            }
            Speaks::ByColor => self.by_color(colors),
            Speaks::ByColorAndMore => {
                let (keys, more) = colors.split_at(colors.len().min(keys::FPS.len()));
                self.by_color(keys)?;
                let mut report = [0; 0x94];
                report[..4].copy_from_slice(&[7, 0x16, 4, 0xA0]);
                for (i, color) in more.iter().enumerate() {
                    for (places, value) in MORE.iter().zip(color) {
                        report[usize::from(places[i])] = *value;
                    }
                }
                self.wire.feature(&report)
            }
            Speaks::Surge => {
                let mut report = [0; 0x6F];
                report[..4].copy_from_slice(&[7, 0x14, 0, 0xA0]);
                let (logo, strip) = colors.split_last().expect("a logo");
                for (i, [r, g, b]) in strip.iter().enumerate() {
                    (report[0x08 + i], report[0x28 + i], report[0x48 + i]) = (*r, *g, *b);
                }
                report[0x6C..].copy_from_slice(logo);
                self.wire.feature(&report)
            }
            Speaks::Few => {
                let mut report = [7, 0x0A, 0, 0, 0, 0, 0, 0, 0xA0];
                report[2..2 + all.len()].copy_from_slice(all);
                self.wire.feature(&report)
            }
            Speaks::Dart => [0x00, 0x10].iter().zip(colors).try_for_each(|(light, [r, g, b])| {
                // Not followed by the command that stores it.
                self.wire.write(&[0, 0xD2, *light, 0, 8, *r, *g, *b, *r, *g, *b, 100, 0])?;
                self.wire.pause(Duration::from_millis(2));
                Ok(())
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    /// Whether it was a feature report, and the report with its ID.
    #[derive(Default)]
    struct Fake(Vec<(bool, Vec<u8>)>);

    impl Wire for Fake {
        fn write(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.0.push((false, r.to_vec()));
            Ok(())
        }

        fn feature(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.0.push((true, r.to_vec()));
            Ok(())
        }

        fn read(&mut self, _: i32) -> Result<Vec<u8>, TransportError> {
            unreachable!("nothing here asks")
        }

        fn pause(&mut self, _: Duration) {}
    }

    fn count(m: &LightModel) -> usize {
        let m = m.model();
        m.keyboard.map_or(m.leds.len(), |k| k.light_names.len())
    }

    /// What is sent when every light gets its number as red, 7 green and 9 blue.
    fn sent(pid: u16) -> Vec<(bool, Vec<u8>)> {
        let about = LIGHTS.iter().find(|m| m.pid == pid).unwrap();
        let mut lit = Lit { about, wire: Fake::default() };
        lit.show(&(0..count(about)).map(|i| [i as u8, 7, 9]).collect::<Vec<_>>()).unwrap();
        lit.wire.0
    }

    #[test]
    fn blocks_of_16() {
        let s = sent(0x1711);
        assert_eq!((s.len(), &s[0].1[..]), (10, &[0, 4, 0xF2, 0, 0, 0, 0, 0, 0, 9][..]));
        assert_eq!(s[1].1[..9], [0, 0x81, 0, 7, 9, 0x81, 1, 7, 9]);
        assert_eq!(s[9].1[61..], [0x81, 143, 7, 9], "the last light of the strip");
        assert!(s.iter().all(|(feature, _)| *feature));
        assert!(s[1..].iter().all(|(_, r)| r.len() == 65));
        assert_eq!((sent(0x16E5).len(), sent(0x1734).len(), sent(0x038F).len()), (10, 6, 6));
        let mat = sent(0x1741);
        assert_eq!((mat.len(), mat[0].1[9], &mat[1].1[5..10]), (3, 2, &[0x81, 1, 7, 9, 0][..]));
    }

    #[test]
    fn haste() {
        assert_eq!(sent(0x1727), [(true, vec![0, 4, 0xF2, 0, 0, 0, 0, 0, 2]), (true, vec![0, 0x81, 0, 7, 9, 0, 0, 0, 2])]);
    }

    #[test]
    fn twenty_lights() {
        let s = sent(0x0CC2);
        assert_eq!((s.len(), &s[0]), (5, &(false, vec![0x44, 1, 4, 0])));
        assert_eq!((&s[4].1[..7], s[4].1.len()), (&[0x44, 2, 3, 0, 60, 7, 9][..], 4 + 14 * 3));
        assert_eq!((sent(0x08C2).len(), sent(0x08C2)[1].1.len()), (2, 34));
    }

    #[test]
    fn core() {
        let s = sent(0x16E6);
        assert_eq!((s.len(), &s[0].1[..6]), (7, &[0, 0xA2, 0, 0, 60, 7][..]));
        assert_eq!((s[6].1[2], s[6].1[4], s[6].1.len()), (6, 20, 25));
        let buf: Vec<u8> = s.iter().flat_map(|(_, r)| r[5..].to_vec()).collect();
        // Light 92 is the Right arrow: 7 * 48 + 8 + 2.
        assert_eq!((buf[346], buf[346 + 16], buf[346 + 32]), (7, 92, 9));
    }

    #[test]
    fn a_report_per_colour() {
        let s = sent(0x16DC);
        assert_eq!(s.len(), 3);
        assert_eq!((&s[0].1[..10], s[0].1.len()), (&[7, 0x16, 1, 0xA0, 0, 0, 0, 0, 8, 9][..], 0x96));
        assert_eq!((s[1].1[2], s[1].1[8], s[2].1[2], s[2].1[8]), (2, 7, 3, 9));
        let s = sent(0x16BE);
        assert_eq!((s.len(), &s[3].1[..4]), (4, &[7, 0x16, 4, 0xA0][..]));
        // The last one is Mute.
        assert_eq!((s[3].1[0x12], s[3].1[0x22], s[3].1[0x32]), (150 + 21, 7, 9));
        let places: BTreeSet<_> = MORE.as_flattened().iter().collect();
        assert_eq!(places.len(), 66);
    }

    #[test]
    fn mice() {
        let s = &sent(0x16D3)[0].1;
        assert_eq!((&s[..4], s[0x27], s[0x47], s[0x67], &s[0x6C..]), (&[7, 0x14, 0, 0xA0][..], 31, 7, 9, &[32, 7, 9][..]));
        assert_eq!(sent(0x16D7), [(true, vec![7, 0x0A, 0, 7, 9, 0, 0, 0, 0xA0])]);
        assert_eq!(sent(0x16E4), [(true, vec![7, 0x0A, 0, 7, 9, 1, 7, 9, 0xA0])]);
        let dart = sent(0x16E1);
        assert_eq!((dart.len(), &dart[1]), (2, &(false, vec![0, 0xD2, 0x10, 0, 8, 1, 7, 9, 1, 7, 9, 100, 0])));
    }

    #[test]
    fn the_table_makes_sense() {
        let ids: BTreeSet<_> = LIGHTS.iter().map(|m| (m.vid, m.pid)).collect();
        assert_eq!(ids.len(), LIGHTS.len());
        for m in LIGHTS {
            let most = match m.speaks {
                Speaks::Blocks(n) => usize::from(n) * 16,
                Speaks::Twenty(n) => usize::from(n) * 20,
                Speaks::Core => 93,
                Speaks::ByColor => 0x96,
                Speaks::ByColorAndMore => 0x96 + 22,
                Speaks::Surge => 33,
                Speaks::Few | Speaks::Dart => 2,
                Speaks::Haste => 1,
            };
            assert!((1..=most).contains(&count(m)), "{}", m.name);
            let Some(k) = m.model().keyboard else { continue };
            let mut seen = BTreeSet::new();
            for n in k.light_names.iter().filter(|n| !n.is_empty()) {
                assert!(n.starts_with("Zone ") || KEY_PLACES.iter().any(|p| p.name == *n), "{}: {n}", m.name);
                // Enter has a light for each shape of the key.
                assert!(seen.insert(*n) || *n == "Enter", "{}: {n} twice", m.name);
            }
            assert!(k.light_names.iter().any(|n| *n == "Esc" || n.starts_with("Zone ")), "{}", m.name);
        }
    }
}
