//! Keyboards, mousepads and headset stands: their lights. Nothing here stores
//! anything in them. Sources: docs/protocol/asus.md.

use hidra_core::model::{Description, KeyLight, Kind};
use hidra_core::panel::Panel;
use hidra_core::{ModelInfo, TransportError};
use hidra_hid::raw::Wire;

use crate::keys::{self, Keys};

#[derive(Debug, Clone, Copy)]
pub enum Lights {
    Keys(Keys),
    /// For American and European keyboards: Enter and its neighbour differ.
    TwoLayouts(Keys, Keys),
    /// Five zones from left to right.
    Zones,
    /// This many lights around the edge.
    Mat(u8),
    /// This many lights below, and the logo.
    Stand(u8),
}
use Lights::{Mat, Stand, TwoLayouts, Zones};

#[derive(Debug)]
pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    pub interface: Option<i32>,
    pub page: Option<u16>,
    lights: Lights,
}

const fn keys(pid: u16, name: &'static str, keys: Keys) -> Model {
    Model { pid, name, interface: Some(1), page: Some(0xFF00), lights: Lights::Keys(keys) }
}

const fn other(pid: u16, name: &'static str, interface: Option<i32>, page: Option<u16>, lights: Lights) -> Model {
    Model { pid, name, interface, page, lights }
}

pub static MODELS: &[Model] = &[
    other(0x1A83, "ROG Azoth", Some(1), Some(0xFF00), TwoLayouts(keys::AZOTH, keys::AZOTH_ISO)),
    other(0x1A85, "ROG Azoth", Some(1), Some(0xFF00), TwoLayouts(keys::AZOTH, keys::AZOTH_ISO)),
    keys(0x193C, "ROG Falchion", keys::FALCHION),
    keys(0x193E, "ROG Falchion", keys::FALCHION),
    keys(0x1875, "ROG Strix Flare", keys::FLARE),
    keys(0x18CF, "ROG Strix Flare PNK LTD", keys::FLARE),
    keys(0x18AF, "ROG Strix Flare COD", keys::FLARE),
    keys(0x19FE, "ROG Strix Flare II", keys::FLARE_2),
    keys(0x19FC, "ROG Strix Flare II Animate", keys::FLARE_2_ANIMATE),
    keys(0x18F8, "ROG Strix Scope", keys::SCOPE),
    keys(0x1951, "ROG Strix Scope RX", keys::SCOPE),
    keys(0x1B12, "ROG Strix Scope RX EVA-02", keys::SCOPE),
    keys(0x19F6, "ROG Strix Scope NX Wireless Deluxe", keys::SCOPE),
    keys(0x19F8, "ROG Strix Scope NX Wireless Deluxe", keys::SCOPE),
    keys(0x190C, "ROG Strix Scope TKL", keys::SCOPE_TKL),
    keys(0x1954, "ROG Strix Scope TKL PNK LTD", keys::SCOPE_TKL),
    keys(0x19D0, "ROG Strix Scope NX TKL Moonlight White", keys::SCOPE_TKL),
    keys(0x1A05, "ROG Strix Scope RX TKL Wireless Deluxe", keys::SCOPE_TKL),
    keys(0x1AB3, "ROG Strix Scope II", keys::SCOPE_2),
    keys(0x1AB5, "ROG Strix Scope II RX", keys::SCOPE_2),
    keys(0x1AAE, "ROG Strix Scope II 96 Wireless", keys::SCOPE_2_96),
    keys(0x1B78, "ROG Strix Scope II 96 RX Wireless", keys::SCOPE_2_96_RX),
    keys(0x194B, "TUF Gaming K3", keys::TUF_K7),
    keys(0x1B30, "TUF Gaming K3 Gen II", keys::TUF_K3_2),
    keys(0x1C5E, "TUF Gaming K3 Gen II Miku Edition", keys::TUF_K3_2),
    keys(0x18AA, "TUF Gaming K7", keys::TUF_K7),
    other(0x1945, "TUF Gaming K1", Some(2), Some(0xFF00), Zones),
    other(0x1899, "TUF Gaming K5", Some(2), Some(0xFF00), Zones),
    other(0x1891, "ROG Balteus", None, Some(0xFF06), Mat(15)),
    other(0x1890, "ROG Balteus Qi", None, Some(0xFF06), Mat(15)),
    other(0x18D9, "ROG Throne", Some(0), None, Stand(17)),
    other(0x18C5, "ROG Throne Qi", Some(0), None, Stand(17)),
    other(0x1994, "ROG Throne Qi Gundam", Some(0), None, Stand(17)),
];

impl Model {
    pub fn kind(&self) -> Kind {
        match self.lights {
            Mat(_) => Kind::Mousepad,
            Stand(_) => Kind::Stand,
            _ => Kind::Keyboard,
        }
    }

    /// The number of the report for colours.
    pub fn report(&self) -> u8 {
        if matches!(self.lights, Mat(_)) {
            0xEE
        } else {
            0
        }
    }
}

pub struct Lit<W> {
    about: &'static Model,
    wire: W,
    keys: Keys,
}

impl<W: Wire> Lit<W> {
    pub fn new(about: &'static Model, wire: W) -> Result<Self, TransportError> {
        let mut lit = Self { about, wire, keys: &[] };
        lit.keys = match about.lights {
            Lights::Keys(k) => k,
            TwoLayouts(american, european) => {
                // The hundreds say which shape it has.
                let layout = lit.ask(&[0x12, 0x12], 300)?;
                if layout.starts_with(&[0x12, 0x12]) && layout.get(3) == Some(&2) {
                    european
                } else {
                    american
                }
            }
            _ => &[],
        };
        Ok(lit)
    }

    /// Send a command and take whatever the device says to it.
    fn ask(&mut self, command: &[u8], timeout_ms: i32) -> Result<Vec<u8>, TransportError> {
        while !self.wire.read(0)?.is_empty() {}
        self.wire.write(&[&[self.about.report()], command].concat())?;
        self.wire.read(timeout_ms)
    }

    pub fn model(&self) -> &'static ModelInfo {
        let row = |name: &str, n: u8| (1..=n).map(|i| format!("{name} {i}")).collect::<Vec<_>>();
        let (leds, lights) = match self.about.lights {
            Zones => (Vec::new(), KeyLight::zones(5)),
            Mat(n) => (row("Edge", n), Vec::new()),
            Stand(n) => ([row("Underglow", n), vec!["Logo".into()]].concat(), Vec::new()),
            _ => (Vec::new(), self.keys.iter().map(|(_, name, along)| KeyLight::new(name, *along)).collect()),
        };
        Description::lights(self.about.name, self.about.kind(), leds, lights).model()
    }
}

impl<W: Wire> Panel for Lit<W> {
    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        for (part, some) in colors.chunks(15).enumerate() {
            let keyboard = self.about.kind() == Kind::Keyboard;
            // Keyboards want to know how many, the others which part it is.
            let mut command = vec![0xC0, 0x81, if keyboard { some.len() } else { part } as u8, 0];
            for (i, [r, g, b]) in some.iter().enumerate() {
                let number = self.keys.get(part * 15 + i).map_or(0, |k| k.0);
                command.extend([number, *r, *g, *b]);
            }
            // Only keyboards answer.
            self.ask(&command, if keyboard { 20 } else { 0 })?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::model::KEY_PLACES;

    struct Fake {
        layout: u8,
        sent: Vec<Vec<u8>>,
        asked: bool,
    }

    impl Wire for Fake {
        fn write(&mut self, r: &[u8]) -> Result<(), TransportError> {
            assert!(r.len() <= 65);
            self.asked = r.starts_with(&[0, 0x12, 0x12]);
            self.sent.push(r.to_vec());
            Ok(())
        }

        fn feature(&mut self, _: &[u8]) -> Result<(), TransportError> {
            unreachable!()
        }

        fn read(&mut self, _: i32) -> Result<Vec<u8>, TransportError> {
            Ok(if std::mem::take(&mut self.asked) { vec![0x12, 0x12, 0, self.layout, 4, 0] } else { Vec::new() })
        }
    }

    fn lit(pid: u16, layout: u8) -> Lit<Fake> {
        Lit::new(MODELS.iter().find(|m| m.pid == pid).unwrap(), Fake { layout, sent: Vec::new(), asked: false }).unwrap()
    }

    #[test]
    fn keys_by_number() {
        let mut k = lit(0x18F8, 1);
        let mut colors = vec![[0; 3]; k.keys.len()];
        (colors[0], colors[15]) = ([1, 2, 3], [4, 5, 6]);
        k.show(&colors).unwrap();
        let s = &k.wire.sent;
        assert_eq!((s.len(), &s[0][..9], s[0].len()), (8, &[0, 0xC0, 0x81, 15, 0, 0, 1, 2, 3][..], 65));
        assert_eq!((&s[1][5..9], s[7][3]), (&[k.keys[15].0, 4, 5, 6][..], 3));
    }

    #[test]
    fn layouts_of_the_azoth() {
        let name = |k: &Lit<Fake>, n| k.keys.iter().find(|k| k.0 == n).unwrap().1;
        let (us, uk) = (lit(0x1A83, 1), lit(0x1A83, 2));
        assert_eq!((name(&us, 0x6A), name(&us, 0x6B)), ("\\", "Enter"));
        assert_eq!((name(&uk, 0x6A), name(&uk, 0x6B)), ("Enter", "#"));
    }

    #[test]
    fn zones_mats_and_stands() {
        let show = |pid, n| {
            let mut l = lit(pid, 1);
            assert_eq!(l.model().keyboard.map_or(l.model().leds.len(), |k| k.light_names.len()), n);
            l.show(&vec![[7, 8, 9]; n]).unwrap();
            l.wire.sent
        };
        assert_eq!(show(0x1945, 5)[0][..9], [0, 0xC0, 0x81, 5, 0, 0, 7, 8, 9]);
        assert_eq!(show(0x1891, 15)[0][..9], [0xEE, 0xC0, 0x81, 0, 0, 0, 7, 8, 9]);
        let stand = show(0x18D9, 18);
        assert_eq!((&stand[0][..5], &stand[1][..9], stand[1].len()), (&[0, 0xC0, 0x81, 0, 0][..], &[0, 0xC0, 0x81, 1, 0, 0, 7, 8, 9][..], 17));
    }

    #[test]
    fn every_key_has_a_place() {
        for m in MODELS {
            for layout in [1, 2] {
                let l = lit(m.pid, layout);
                let named: Vec<_> = l.keys.iter().map(|k| k.1).filter(|n| !n.is_empty()).collect();
                for n in &named {
                    assert!(KEY_PLACES.iter().any(|p| p.name == *n), "{}: {n}", m.name);
                    assert!(*n == "Space" || named.iter().filter(|o| *o == n).count() == 1, "{}: {n} twice", m.name);
                }
                assert!(l.keys.windows(2).all(|w| w[0].0 < w[1].0), "{}", m.name);
            }
        }
    }
}
