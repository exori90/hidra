//! What each SteelSeries mouse takes: its commands as bytes. Nothing here
//! stores anything in the mouse. Sources: docs/protocol/steelseries.md.

use hidra_core::model::{Description, Kind};
use hidra_core::{Battery, ChargeState, ModelInfo};

/// How a DPI is written.
#[derive(Debug, Clone, Copy)]
pub enum Code {
    /// DPI / `step` - `minus`.
    Divide { step: u16, minus: u16 },
    /// One value for each 100 DPI, from the first DPI on.
    Table(u16, &'static [u8]),
    /// Only these.
    List(&'static [(u16, u8)]),
}

impl Code {
    /// The value for the nearest DPI there is.
    fn of(self, dpi: u16) -> u16 {
        match self {
            Code::Divide { step, minus } => ((dpi + step / 2) / step).max(1) - minus,
            Code::Table(first, values) => {
                let n = usize::from((dpi.max(first) - first + 50) / 100);
                values[n.min(values.len() - 1)].into()
            }
            Code::List(all) => all.iter().min_by_key(|(d, _)| d.abs_diff(dpi)).map_or(0, |(_, v)| (*v).into()),
        }
    }
}

/// Which values a list of steps has for each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Axes {
    One,
    /// x and y of the first step, then of the second, ...
    Pairs,
    /// x of all five steps, then y of all five.
    XThenY,
}

#[derive(Debug, Clone, Copy)]
pub enum Dpi {
    /// One command: how many steps, the one in use, the steps.
    Steps { command: &'static [u8], first: u8, count_as_bits: bool, bytes: usize, axes: Axes, code: Code },
    /// A command for each of the two steps.
    Two { command: &'static [u8], end: &'static [u8], code: Code },
}

impl Dpi {
    fn most(self) -> usize {
        match self {
            Dpi::Steps { .. } => 5,
            Dpi::Two { .. } => 2,
        }
    }

    fn commands(self, steps: &[u16], at: usize) -> Vec<Vec<u8>> {
        let steps = &steps[..steps.len().min(self.most())];
        if steps.is_empty() {
            return Vec::new();
        }
        match self {
            Dpi::Two { command, end, code } => steps.iter().zip(1..).map(|(&s, n)| [command, &[n, code.of(s) as u8], end].concat()).collect(),
            Dpi::Steps { command, first, count_as_bits, bytes, axes, code } => {
                let value = |s: &u16| code.of(*s).to_le_bytes()[..bytes].to_vec();
                let values: Vec<u8> = match axes {
                    Axes::One => steps.iter().flat_map(value).collect(),
                    Axes::Pairs => steps.iter().flat_map(|s| value(s).repeat(2)).collect(),
                    Axes::XThenY => {
                        let mut x: Vec<u8> = steps.iter().flat_map(value).collect();
                        x.resize(self.most() * bytes, 0);
                        x.repeat(2)
                    }
                };
                let n = steps.len();
                let count = if count_as_bits { (1 << n) - 1 } else { n as u8 };
                vec![[command, &[count, first + at.min(n - 1) as u8], &values].concat()]
            }
        }
    }
}

/// One light: the bytes before and after its colour.
type Light = (&'static str, &'static [u8], &'static [u8]);

#[derive(Debug)]
pub struct Lights {
    /// Sent once: show our colours instead of an effect.
    pub steady: &'static [&'static [u8]],
    /// Brightness at its highest.
    pub bright: Option<&'static [u8]>,
    each: &'static [Light],
}

#[derive(Debug, Clone, Copy)]
pub enum Ask {
    /// `92`: steps of 5 % and a bit for charging.
    Steps,
    /// `AA 01`: percent, ?, charging.
    Percent,
}

impl Ask {
    pub fn command(self) -> &'static [u8] {
        match self {
            Ask::Steps => &[0x92],
            Ask::Percent => &[0xAA, 0x01],
        }
    }

    /// `None`: this isn't the answer.
    pub fn read(self, report: &[u8]) -> Option<Battery> {
        let (percent, charging) = match (self, report) {
            (Ask::Steps, [command, level, ..]) if command & !WITHOUT_CABLE == 0x92 => ((level & 0x7F).checked_sub(1)?.checked_mul(5)?, level & 0x80 != 0),
            (Ask::Percent, [percent, _, charging @ (0 | 1), ..]) => (*percent, *charging == 1),
            _ => return None,
        };
        let state = match (charging, percent) {
            (_, 101..) => return None,
            (true, 100) => ChargeState::Full,
            (true, _) => ChargeState::Charging,
            (false, _) => ChargeState::Discharging,
        };
        Some(Battery { percent: Some(percent), state })
    }
}

/// Mice that take the same commands.
#[derive(Debug)]
pub struct Family {
    pub interface: i32,
    pub usage_page: Option<u16>,
    pub dpi: Dpi,
    pub dpi_range: (u16, u16),
    pub lights: Option<Lights>,
    pub battery: Option<Ask>,
    /// The time it needs after a command.
    pub wait_ms: u64,
}

#[derive(Debug)]
pub struct MouseModel {
    pub pid: u16,
    pub name: &'static str,
    pub family: &'static Family,
    /// Reached through a receiver that wants [`WITHOUT_CABLE`] and answers
    /// every command.
    pub flagged: bool,
}

/// Added to the first byte of a command.
pub const WITHOUT_CABLE: u8 = 0x40;

impl MouseModel {
    pub fn find(pid: u16) -> Option<&'static Self> {
        MICE.iter().find(|m| m.pid == pid)
    }

    pub fn model(&self) -> &'static ModelInfo {
        let f = self.family;
        Description {
            name: self.name.into(),
            kind: Kind::Mouse,
            buttons: Vec::new(),
            protected: Vec::new(),
            dpi_button: None,
            dpi_back_button: None,
            dpi_range: Some(f.dpi_range),
            dpi_steps: Some(f.dpi.most() as u8),
            leds: f.lights.iter().flat_map(|l| l.each).map(|(name, ..)| name.to_string()).collect(),
            keys: Vec::new(),
            groups: Vec::new(),
        }
        .model()
    }

    pub fn features(&self) -> Vec<&'static str> {
        let f = self.family;
        [(true, "DPI"), (f.lights.is_some(), "lighting"), (f.battery.is_some(), "battery")].into_iter().filter_map(|(has, what)| has.then_some(what)).collect()
    }

    pub fn dpi_commands(&self, steps: &[u16], at: usize) -> Vec<Vec<u8>> {
        self.family.dpi.commands(steps, at)
    }

    pub fn light_commands(&self, colors: &[[u8; 3]]) -> Vec<Vec<u8>> {
        let each = self.family.lights.iter().flat_map(|l| l.each);
        each.zip(colors).map(|((_, before, after), color)| [before, &color[..], after].concat()).collect()
    }
}

/// TrueMove Core and PMW3326, from 200 DPI.
const CORE: &[u8] = &[
    0x04, 0x06, 0x08, 0x0B, 0x0D, 0x0F, 0x12, 0x14, 0x16, 0x19, 0x1B, 0x1D, 0x20, 0x22, 0x24, 0x27, 0x29, 0x2B, 0x2E, 0x30, 0x32, 0x34, 0x37, 0x39, 0x3B, 0x3E, 0x40, 0x42, 0x45, 0x47, 0x49, 0x4C,
    0x4E, 0x50, 0x53, 0x55, 0x57, 0x5A, 0x5C, 0x5E, 0x61, 0x63, 0x65, 0x68, 0x6A, 0x6C, 0x6F, 0x71, 0x73, 0x76, 0x78, 0x7A, 0x7D, 0x7F, 0x81, 0x84, 0x86, 0x88, 0x8B, 0x8D, 0x8F, 0x92, 0x94, 0x96,
    0x99, 0x9B, 0x9D, 0xA0, 0xA2, 0xA4, 0xA7, 0xA9, 0xAB, 0xAD, 0xB0, 0xB2, 0xB4, 0xB7, 0xB9, 0xBC, 0xBE, 0xC0, 0xC3, 0xC5,
];

/// TrueMove Air, from 100 DPI.
const AIR: &[u8] = &[
    0x00, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x10, 0x11, 0x12, 0x13, 0x14, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x1D, 0x1E, 0x1F, 0x20, 0x21, 0x23, 0x25, 0x26,
    0x27, 0x28, 0x29, 0x2A, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x32, 0x33, 0x34, 0x35, 0x36, 0x38, 0x39, 0x3A, 0x3B, 0x3C, 0x3E, 0x3F, 0x40, 0x41, 0x42, 0x44, 0x45, 0x46, 0x47, 0x48, 0x4A, 0x4B, 0x4C,
    0x4D, 0x4E, 0x50, 0x51, 0x52, 0x53, 0x54, 0x56, 0x57, 0x58, 0x59, 0x5A, 0x5C, 0x5D, 0x5E, 0x5F, 0x60, 0x62, 0x63, 0x64, 0x65, 0x66, 0x68, 0x69, 0x6A, 0x6B, 0x6C, 0x6E, 0x6F, 0x70, 0x71, 0x72,
    0x74, 0x75, 0x76, 0x77, 0x78, 0x7A, 0x7B, 0x7C, 0x7D, 0x7E, 0x80, 0x81, 0x82, 0x83, 0x84, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8C, 0x8D, 0x8E, 0x8F, 0x90, 0x92, 0x93, 0x94, 0x95, 0x96, 0x98, 0x99,
    0x9A, 0x9B, 0x9C, 0x9E, 0x9F, 0xA0, 0xA1, 0xA2, 0xA4, 0xA5, 0xA6, 0xA7, 0xA8, 0xAA, 0xAB, 0xAC, 0xAD, 0xAE, 0xB0, 0xB1, 0xB2, 0xB3, 0xB4, 0xB5, 0xB6, 0xB7, 0xB8, 0xB9, 0xBA, 0xBB, 0xBC, 0xBD,
    0xBF, 0xC0, 0xC2, 0xC3, 0xC4, 0xC5, 0xC6, 0xC7, 0xC9, 0xCA, 0xCB, 0xCC, 0xCD, 0xCF, 0xD0, 0xD1, 0xD2, 0xD3, 0xD5, 0xD6,
];

const CORE_CODE: Code = Code::Table(200, CORE);
const AIR_CODE: Code = Code::Table(100, AIR);
const BY_50: Code = Code::Divide { step: 50, minus: 0 };
const TO_12000: Code = Code::Divide { step: 100, minus: 1 };

const fn steps(command: &'static [u8], first: u8, bytes: usize, code: Code) -> Dpi {
    Dpi::Steps { command, first, count_as_bits: false, bytes, axes: Axes::One, code }
}

const fn two(command: &'static [u8], end: &'static [u8], code: Code) -> Dpi {
    Dpi::Two { command, end, code }
}

const fn old(dpi: Dpi, dpi_range: (u16, u16), lights: Option<Lights>, battery: Option<Ask>) -> Family {
    Family { interface: 0, usage_page: None, dpi, dpi_range, lights, battery, wait_ms: 50 }
}

const fn new(dpi: Dpi, dpi_range: (u16, u16), lights: Option<Lights>, battery: Option<Ask>) -> Family {
    Family { interface: 3, usage_page: Some(0xFFC0), dpi, dpi_range, lights, battery, wait_ms: 10 }
}

/// Each light has its own place for the colour.
const THREE_PLACES: Lights =
    Lights { steady: &[], bright: Some(&[0x23, 0x64]), each: &[("Top", &[0x21, 0x01], &[]), ("Middle", &[0x21, 0x02, 0, 0, 0], &[]), ("Bottom", &[0x21, 0x04, 0, 0, 0, 0, 0, 0], &[])] };

const THREE_NUMBERED: Lights = Lights { steady: &[], bright: None, each: &[("Top", &[0x21, 0x01, 0], &[]), ("Middle", &[0x21, 0x01, 1], &[]), ("Bottom", &[0x21, 0x01, 2], &[])] };

const ONE_LIGHT: Lights = Lights { steady: &[&[0x07, 0, 0x01]], bright: None, each: &[("Light", &[0x05, 0], &[])] };

const LOGO_AND_WHEEL: Lights = Lights { steady: &[&[0x07, 1, 0x01], &[0x07, 2, 0x01]], bright: None, each: &[("Logo", &[0x08, 1], &[]), ("Scroll Wheel", &[0x08, 2], &[])] };

const WHEEL: Lights = Lights { steady: &[], bright: Some(&[0x5F, 0x00, 0x01]), each: &[("Scroll Wheel", &[0x62, 0x01], &[0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0xFF])] };

const STRIP_AND_LOGO: Lights = Lights {
    steady: &[&[0x06, 0, 0x04]],
    bright: None,
    each: &[("Top", &[0x05, 0, 1], &[0x64]), ("Middle", &[0x05, 0, 2], &[0x64]), ("Bottom", &[0x05, 0, 3], &[0x64]), ("Logo", &[0x05, 0, 4], &[0x64])],
};

const EIGHT: Code = Code::List(&[(250, 8), (500, 7), (1000, 6), (1250, 5), (1500, 4), (1750, 3), (2000, 2), (4000, 1)]);
const KANA: Code = Code::List(&[(400, 8), (800, 7), (1200, 6), (1600, 5), (2000, 4), (2400, 3), (3200, 2), (4000, 1)]);
const KINZU: Code = Code::List(&[(400, 4), (800, 3), (1600, 2), (3200, 1)]);

static RIVAL_100: Family = old(two(&[0x03], &[], EIGHT), (250, 4000), Some(ONE_LIGHT), None);
static RIVAL_95: Family = old(two(&[0x03], &[], EIGHT), (250, 4000), None, None);
static RIVAL_110: Family = old(two(&[0x03], &[], CORE_CODE), (200, 7200), Some(ONE_LIGHT), None);
static RIVAL_300: Family = old(two(&[0x03], &[], BY_50), (50, 6500), Some(LOGO_AND_WHEEL), None);
static RIVAL_310: Family = old(two(&[0x53, 0], &[0, 0x42], TO_12000), (100, 12000), None, None);
static RIVAL_600: Family = old(two(&[0x03, 0], &[0, 0x42], TO_12000), (100, 12000), None, None);
static RIVAL_650: Family = old(two(&[0x15], &[], TO_12000), (100, 12000), None, Some(Ask::Percent));
static SENSEI_TEN: Family = old(Dpi::Steps { command: &[0x55, 0], first: 1, count_as_bits: true, bytes: 2, axes: Axes::One, code: BY_50 }, (50, 18000), None, None);
static SENSEI_RAW: Family = old(two(&[0x03], &[], Code::Divide { step: 90, minus: 0 }), (90, 5670), None, None);
static KANA_V2: Family = old(two(&[0x03], &[], KANA), (400, 4000), None, None);
static KINZU_V2: Family = old(two(&[0x03], &[], KINZU), (400, 3200), None, None);
static PRIME: Family = old(steps(&[0x61], 0, 2, BY_50), (50, 18000), Some(WHEEL), None);

static RIVAL_3: Family = Family { interface: 3, usage_page: None, dpi: steps(&[0x0B, 0], 1, 1, CORE_CODE), dpi_range: (200, 8500), lights: Some(STRIP_AND_LOGO), battery: None, wait_ms: 10 };
static RIVAL_3_GEN_2: Family = new(Dpi::Steps { command: &[0x34], first: 0, count_as_bits: false, bytes: 1, axes: Axes::Pairs, code: CORE_CODE }, (200, 8500), Some(THREE_PLACES), None);
static RIVAL_3_WIRELESS: Family = new(steps(&[0x20], 1, 2, AIR_CODE), (100, 18000), None, Some(Ask::Percent));
static RIVAL_3_WIRELESS_GEN_2: Family = new(Dpi::Steps { command: &[0x2C], first: 1, count_as_bits: false, bytes: 1, axes: Axes::XThenY, code: AIR_CODE }, (100, 18000), None, Some(Ask::Percent));
static AEROX_3: Family = new(steps(&[0x2D], 1, 1, CORE_CODE), (200, 8500), Some(THREE_PLACES), None);
static AEROX_5: Family = new(steps(&[0x2D], 0, 1, AIR_CODE), (100, 18000), Some(THREE_PLACES), None);
static AEROX_WIRELESS: Family = new(steps(&[0x2D], 0, 1, AIR_CODE), (100, 18000), Some(THREE_NUMBERED), Some(Ask::Steps));
static PRIME_MINI: Family = new(steps(&[0x2D], 0, 2, BY_50), (50, 18000), Some(Lights { steady: &[], bright: None, each: &[("Light", &[0x21, 0x00], &[])] }), None);
static PRIME_WIRELESS: Family = new(steps(&[0x2D], 0, 1, AIR_CODE), (100, 18000), Some(Lights { steady: &[], bright: None, each: &[("Light", &[0x21, 0x01, 0], &[])] }), Some(Ask::Steps));

const fn mouse(pid: u16, name: &'static str, family: &'static Family) -> MouseModel {
    MouseModel { pid, name, family, flagged: false }
}

const fn receiver(pid: u16, name: &'static str, family: &'static Family) -> MouseModel {
    MouseModel { pid, name, family, flagged: true }
}

/// Special editions have the name of the mouse they are.
pub static MICE: &[MouseModel] = &[
    mouse(0x1702, "Rival 100", &RIVAL_100),
    mouse(0x170A, "Rival 100", &RIVAL_100),
    mouse(0x170B, "Rival 100", &RIVAL_100),
    mouse(0x170C, "Rival 100", &RIVAL_100),
    mouse(0x1814, "Rival 105", &RIVAL_100),
    mouse(0x1704, "Rival 95", &RIVAL_95),
    mouse(0x1706, "Rival 95", &RIVAL_95),
    mouse(0x1707, "Rival 95", &RIVAL_95),
    mouse(0x1708, "Rival 100 PC Bang", &RIVAL_95),
    mouse(0x1729, "Rival 110", &RIVAL_110),
    mouse(0x1816, "Rival 106", &RIVAL_110),
    mouse(0x1810, "Rival 300S", &RIVAL_110),
    mouse(0x1384, "Rival", &RIVAL_300),
    mouse(0x1392, "Rival", &RIVAL_300),
    mouse(0x1394, "Rival 300", &RIVAL_300),
    mouse(0x1710, "Rival 300", &RIVAL_300),
    mouse(0x1712, "Rival 300", &RIVAL_300),
    mouse(0x1714, "Rival 300", &RIVAL_300),
    mouse(0x1716, "Rival 300", &RIVAL_300),
    mouse(0x1718, "Rival 300", &RIVAL_300),
    mouse(0x171A, "Rival 300", &RIVAL_300),
    mouse(0x171C, "Rival 300", &RIVAL_300),
    mouse(0x171E, "Rival 310", &RIVAL_310),
    mouse(0x1720, "Rival 310", &RIVAL_310),
    mouse(0x1736, "Rival 310", &RIVAL_310),
    mouse(0x1722, "Sensei 310", &RIVAL_310),
    mouse(0x170E, "Rival 500", &RIVAL_600),
    mouse(0x1724, "Rival 600", &RIVAL_600),
    mouse(0x172E, "Rival 600", &RIVAL_600),
    mouse(0x1700, "Rival 700", &RIVAL_600),
    mouse(0x1730, "Rival 710", &RIVAL_600),
    mouse(0x172B, "Rival 650 Wireless", &RIVAL_650),
    mouse(0x1726, "Rival 650 Wireless", &RIVAL_650),
    mouse(0x1832, "Sensei TEN", &SENSEI_TEN),
    mouse(0x1834, "Sensei TEN", &SENSEI_TEN),
    mouse(0x1362, "Sensei RAW", &SENSEI_RAW),
    mouse(0x1369, "Sensei RAW", &SENSEI_RAW),
    mouse(0x136D, "Sensei RAW", &SENSEI_RAW),
    mouse(0x136F, "Sensei RAW", &SENSEI_RAW),
    mouse(0x1380, "Sensei RAW", &SENSEI_RAW),
    mouse(0x1390, "Sensei RAW", &SENSEI_RAW),
    mouse(0x137A, "Kana v2", &KANA_V2),
    mouse(0x1366, "Kinzu v2", &KINZU_V2),
    mouse(0x1378, "Kinzu v2", &KINZU_V2),
    mouse(0x182A, "Prime", &PRIME),
    mouse(0x182E, "Prime", &PRIME),
    mouse(0x1856, "Prime", &PRIME),
    mouse(0x182C, "Prime+", &PRIME),
    mouse(0x184D, "Prime Mini", &PRIME_MINI),
    mouse(0x1842, "Prime Wireless", &PRIME_WIRELESS),
    receiver(0x1840, "Prime Wireless", &PRIME_WIRELESS),
    mouse(0x184A, "Prime Mini Wireless", &PRIME_WIRELESS),
    receiver(0x1848, "Prime Mini Wireless", &PRIME_WIRELESS),
    mouse(0x1824, "Rival 3", &RIVAL_3),
    mouse(0x184C, "Rival 3", &RIVAL_3),
    mouse(0x1870, "Rival 3 Gen 2", &RIVAL_3_GEN_2),
    mouse(0x1830, "Rival 3 Wireless", &RIVAL_3_WIRELESS),
    mouse(0x1872, "Rival 3 Wireless Gen 2", &RIVAL_3_WIRELESS_GEN_2),
    mouse(0x1836, "Aerox 3", &AEROX_3),
    mouse(0x1850, "Aerox 5", &AEROX_5),
    mouse(0x183A, "Aerox 3 Wireless", &AEROX_WIRELESS),
    mouse(0x187A, "Aerox 3 Wireless", &AEROX_WIRELESS),
    receiver(0x1838, "Aerox 3 Wireless", &AEROX_WIRELESS),
    receiver(0x1878, "Aerox 3 Wireless", &AEROX_WIRELESS),
    mouse(0x1854, "Aerox 5 Wireless", &AEROX_WIRELESS),
    mouse(0x185E, "Aerox 5 Wireless", &AEROX_WIRELESS),
    mouse(0x1862, "Aerox 5 Wireless", &AEROX_WIRELESS),
    receiver(0x1852, "Aerox 5 Wireless", &AEROX_WIRELESS),
    receiver(0x185C, "Aerox 5 Wireless", &AEROX_WIRELESS),
    receiver(0x1860, "Aerox 5 Wireless", &AEROX_WIRELESS),
    mouse(0x185A, "Aerox 9 Wireless", &AEROX_WIRELESS),
    mouse(0x1876, "Aerox 9 Wireless", &AEROX_WIRELESS),
    receiver(0x1858, "Aerox 9 Wireless", &AEROX_WIRELESS),
    receiver(0x1874, "Aerox 9 Wireless", &AEROX_WIRELESS),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn dpi(pid: u16, steps: &[u16], at: usize) -> Vec<Vec<u8>> {
        MouseModel::find(pid).unwrap().dpi_commands(steps, at)
    }

    #[test]
    fn the_table_makes_sense() {
        assert_eq!((CORE.len(), AIR.len()), (84, 180));
        assert!(CORE.is_sorted() && AIR.is_sorted());
        let pids: std::collections::BTreeSet<_> = MICE.iter().map(|m| m.pid).collect();
        assert_eq!(pids.len(), MICE.len());
        for m in MICE {
            let (low, high) = m.family.dpi_range;
            for c in m.dpi_commands(&[low, high], 1).iter().chain(&m.light_commands(&[[1, 2, 3]; 4])) {
                // Those that store something.
                assert!(![0x09, 0x11, 0x59].contains(&c[0]), "{}", m.name);
                assert!(c.len() <= 32, "{}", m.name);
            }
        }
    }

    #[test]
    fn dpi_steps() {
        assert_eq!(dpi(0x1824, &[800, 1600], 1), [[0x0B, 0, 2, 2, 0x12, 0x24]]);
        assert_eq!(dpi(0x183A, &[100, 800, 18000], 0), [[0x2D, 3, 0, 0x00, 0x09, 0xD6]]);
        assert_eq!(dpi(0x1830, &[800], 0), [[0x20, 1, 1, 0x09, 0]]);
        assert_eq!(dpi(0x182E, &[400, 18000], 1), [[0x61, 2, 1, 8, 0, 0x68, 1]]);
        assert_eq!(dpi(0x1832, &[400, 800, 1200], 2), [[0x55, 0, 0b111, 3, 8, 0, 16, 0, 24, 0]]);
        assert_eq!(dpi(0x1870, &[800, 1600], 0), [[0x34, 2, 0, 0x12, 0x12, 0x24, 0x24]]);
        assert_eq!(dpi(0x1872, &[800, 1600], 0), [[0x2C, 2, 1, 0x09, 0x12, 0, 0, 0, 0x09, 0x12, 0, 0, 0]]);
    }

    #[test]
    fn two_steps() {
        assert_eq!(dpi(0x1710, &[800, 6500, 100], 2), [[3, 1, 16], [3, 2, 0x82]]);
        assert_eq!(dpi(0x1702, &[900, 4000], 0), [[3, 1, 6], [3, 2, 1]]);
        assert_eq!(dpi(0x1720, &[100, 12000], 0), [[0x53, 0, 1, 0, 0, 0x42], [0x53, 0, 2, 0x77, 0, 0x42]]);
        assert_eq!(dpi(0x1369, &[90, 5670], 0), [[3, 1, 1], [3, 2, 0x3F]]);
    }

    #[test]
    fn more_steps_than_it_takes() {
        assert_eq!(dpi(0x1824, &[200; 8], 7), [[0x0B, 0, 5, 5, 4, 4, 4, 4, 4]]);
        assert!(dpi(0x1824, &[], 0).is_empty());
    }

    #[test]
    fn lights() {
        let show = |pid| MouseModel::find(pid).unwrap().light_commands(&[[1, 2, 3], [4, 5, 6], [7, 8, 9], [10, 11, 12]]);
        assert_eq!(show(0x1824)[3], [5, 0, 4, 10, 11, 12, 0x64]);
        assert_eq!(show(0x1836), [vec![0x21, 1, 1, 2, 3], vec![0x21, 2, 0, 0, 0, 4, 5, 6], vec![0x21, 4, 0, 0, 0, 0, 0, 0, 7, 8, 9]]);
        assert_eq!(show(0x183A)[2], [0x21, 1, 2, 7, 8, 9]);
        assert_eq!(show(0x1710), [[8, 1, 1, 2, 3], [8, 2, 4, 5, 6]]);
        assert!(show(0x1724).is_empty());
    }

    #[test]
    fn batteries() {
        let b = |a: Ask, r: &[u8]| a.read(r).map(|b| (b.percent.unwrap(), b.state));
        assert_eq!(b(Ask::Steps, &[0x92, 21]), Some((100, ChargeState::Discharging)));
        assert_eq!(b(Ask::Steps, &[0xD2, 0x80 | 11]), Some((50, ChargeState::Charging)));
        assert_eq!(b(Ask::Steps, &[0xD2, 0]), None);
        assert_eq!(b(Ask::Steps, &[0x61, 11]), None);
        assert_eq!(b(Ask::Steps, &[0x92, 0x7F]), None);
        assert_eq!(b(Ask::Percent, &[100, 0, 1]), Some((100, ChargeState::Full)));
        assert_eq!(b(Ask::Percent, &[101, 0, 0]), None);
    }
}
