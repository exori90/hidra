//! Mice: lights and battery. Nothing here stores anything in them.
//! Sources: docs/protocol/asus.md.

use hidra_core::model::{Description, Kind};
use hidra_core::panel::Panel;
use hidra_core::{Battery, ChargeState, ModelInfo, TransportError};
use hidra_hid::raw::Wire;

/// Where the battery level is, and how exact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Power {
    No,
    Percent,
    /// In steps of 25 percent.
    Quarters,
    /// The same at another place.
    Carry,
}

/// How a mouse says what its lights are set to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reads {
    /// Everything in one answer. These mice also have fewer brightness levels.
    AtOnce,
    /// One answer per zone, with fewer levels.
    EachDim,
    /// One answer per zone.
    Each,
}
use Power::{Carry, No, Percent, Quarters};
use Reads::{AtOnce, Each, EachDim};

/// Logo, wheel and underglow: the numbers of the zones.
const L: &[u8] = &[0];
const W: &[u8] = &[1];
const LW: &[u8] = &[0, 1];
const LWU: &[u8] = &[0, 1, 2];
const NONE: &[u8] = &[];
const ZONES: [&str; 3] = ["Logo", "Wheel", "Underglow"];

#[derive(Debug)]
pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    pub interface: i32,
    power: Power,
    reads: Reads,
    zones: &'static [u8],
    /// Lights that can be set one by one: names, and the number of each.
    single: &'static [(&'static str, u8)],
}

const fn m(pid: u16, name: &'static str, interface: i32, power: Power, reads: Reads, zones: &'static [u8]) -> Model {
    Model { pid, name, interface, power, reads, zones, single: &[] }
}

const fn single(pid: u16, name: &'static str, single: &'static [(&'static str, u8)]) -> Model {
    Model { single, ..m(pid, name, 0, Percent, Each, LWU) }
}

const SPATHA: &[(&str, u8)] = &[("Logo", 0), ("Wheel", 1), ("Underglow 1", 2), ("Underglow 2", 3), ("Underglow 3", 4)];
const CHAKRAM: &[(&str, u8)] = &[("Logo", 7), ("Wheel", 8), ("Underglow 1", 0), ("Underglow 2", 1), ("Underglow 3", 2), ("Underglow 4", 3), ("Underglow 5", 4), ("Underglow 6", 5), ("Underglow 7", 6)];

/// With a cable or their own receiver.
pub static MICE: &[Model] = &[
    m(0x18DD, "ROG Gladius II Core", 0, No, AtOnce, LW),
    m(0x1845, "ROG Gladius II", 2, No, AtOnce, LWU),
    m(0x1877, "ROG Gladius II Origin", 2, No, AtOnce, LWU),
    m(0x18B1, "ROG Gladius II Origin COD", 2, No, AtOnce, LWU),
    m(0x18A0, "ROG Gladius II Wireless", 2, Quarters, AtOnce, LW),
    m(0x197B, "ROG Gladius III", 0, No, Each, LWU),
    m(0x1C8D, "ROG Gladius III Core", 0, No, Each, LW),
    m(0x197D, "ROG Gladius III Wireless", 0, Percent, Each, LWU),
    m(0x197F, "ROG Gladius III Wireless", 0, Percent, Each, LWU),
    m(0x1A70, "ROG Gladius III Wireless AimPoint", 0, Percent, Each, L),
    m(0x1A72, "ROG Gladius III Wireless AimPoint", 0, Percent, Each, L),
    m(0x1B0A, "ROG Gladius III Wireless AimPoint EVA-02", 0, Percent, Each, L),
    m(0x1B0C, "ROG Gladius III Wireless AimPoint EVA-02", 0, Percent, Each, L),
    m(0x18E3, "ROG Chakram", 0, Quarters, AtOnce, LWU),
    m(0x18E5, "ROG Chakram", 0, Quarters, AtOnce, LWU),
    m(0x1958, "ROG Chakram Core", 0, No, AtOnce, LW),
    single(0x1A18, "ROG Chakram X", CHAKRAM),
    single(0x1A1A, "ROG Chakram X", CHAKRAM),
    single(0x1977, "ROG Spatha X", SPATHA),
    single(0x1979, "ROG Spatha X", SPATHA),
    m(0x1846, "ROG Pugio", 2, No, AtOnce, LWU),
    m(0x1906, "ROG Pugio II", 0, Quarters, AtOnce, LWU),
    m(0x1908, "ROG Pugio II", 0, Quarters, AtOnce, LWU),
    m(0x185B, "ROG Strix Evolve", 0, No, EachDim, L),
    m(0x18B4, "ROG Strix Carry", 1, Carry, Each, NONE),
    m(0x1847, "ROG Strix Impact", 2, No, AtOnce, L),
    m(0x18E1, "ROG Strix Impact II", 0, No, AtOnce, LWU),
    m(0x189E, "ROG Strix Impact II Gundam", 0, No, AtOnce, LWU),
    m(0x1956, "ROG Strix Impact II Electro Punk", 0, No, AtOnce, LWU),
    m(0x19D2, "ROG Strix Impact II Moonlight White", 0, No, AtOnce, LWU),
    m(0x1947, "ROG Strix Impact II Wireless", 0, Quarters, AtOnce, LW),
    m(0x1949, "ROG Strix Impact II Wireless", 0, Quarters, AtOnce, LW),
    m(0x1A88, "ROG Strix Impact III", 0, No, Each, LW),
    m(0x195C, "ROG Keris", 0, No, EachDim, LW),
    m(0x195E, "ROG Keris Wireless", 0, Quarters, EachDim, LW),
    m(0x1960, "ROG Keris Wireless", 0, Quarters, EachDim, LW),
    m(0x1A57, "ROG Keris Wireless EVA", 0, Quarters, EachDim, LW),
    m(0x1A59, "ROG Keris Wireless EVA", 0, Quarters, EachDim, LW),
    m(0x1A66, "ROG Keris Wireless AimPoint", 0, Percent, Each, L),
    m(0x1A68, "ROG Keris Wireless AimPoint", 0, Percent, Each, L),
    m(0x1B16, "ROG Keris II Ace", 0, Percent, Each, L),
    m(0x1C0C, "ROG Keris II Origin", 0, Percent, Each, LWU),
    m(0x1D4C, "ROG Keris II Origin KJP", 0, Percent, Each, LWU),
    m(0x1A92, "ROG Harpe Ace Aim Lab Edition", 0, Percent, Each, W),
    m(0x1A94, "ROG Harpe Ace Aim Lab Edition", 0, Percent, Each, W),
    m(0x1B67, "ROG Harpe Ace Extreme", 0, Percent, Each, W),
    m(0x1B63, "ROG Harpe Ace Mini", 0, Percent, Each, W),
    m(0x1C8F, "ROG Harpe Mini Core", 0, No, Each, W),
    m(0x1C69, "ROG Harpe II Ace", 0, Percent, Each, W),
    m(0x1910, "TUF Gaming M3", 1, No, EachDim, L),
    m(0x1A9B, "TUF Gaming M3 Gen II", 2, No, Each, L),
    m(0x19F4, "TUF Gaming M4 Wireless", 0, Percent, Each, NONE),
    m(0x1A8D, "TX Gaming Mouse", 0, Percent, Each, NONE),
    m(0x1AF3, "TX Gaming Mouse Mini", 0, Percent, Each, NONE),
    m(0x1AF5, "TX Gaming Mouse Mini", 0, Percent, Each, NONE),
    m(0x1898, "TUF Gaming M5", 2, No, EachDim, L),
    m(0x1CD3, "ProArt Mouse MD301", 3, Percent, Each, NONE),
    m(0x1CD5, "ProArt Mouse MD301", 3, Percent, Each, NONE),
];

/// The receiver that several devices can share, and the one of the Harpe II Ace.
pub const OMNI: u16 = 0x1ACE;
pub const HARPE_2: u16 = 0x1AD0;
/// Interface of these receivers, and the report number of a mouse.
pub const OMNI_INTERFACE: i32 = 2;
pub const OMNI_MOUSE: u8 = 3;

/// What a receiver calls the mice, and which mouse that is above.
const PAIRED: &[(u16, u16)] = &[
    (0x1A68, 0x1A68),
    (0x1A6A, 0x1A68),
    (0x1A72, 0x1A72),
    (0x1A94, 0x1A94),
    (0x1B18, 0x1B16),
    (0x1B1A, 0x1B16),
    (0x1B65, 0x1B63),
    (0x1B68, 0x1B67),
    (0x1B69, 0x1B67),
    (0x1C0E, 0x1C0C),
    (0x1D4E, 0x1D4C),
    (HARPE_2, 0x1C69),
];
/// Only exists with the shared receiver.
static IMPACT_3_WIRELESS: Model = m(0x1AD7, "ROG Strix Impact III Wireless", OMNI_INTERFACE, Percent, Each, W);

pub fn all() -> impl Iterator<Item = &'static Model> {
    MICE.iter().chain([&IMPACT_3_WIRELESS])
}

/// The mouse a receiver calls `pid`.
pub fn paired(pid: u16) -> Option<&'static Model> {
    if pid == IMPACT_3_WIRELESS.pid {
        return Some(&IMPACT_3_WIRELESS);
    }
    let (_, same) = PAIRED.iter().find(|(p, _)| *p == pid)?;
    MICE.iter().find(|m| m.pid == *same)
}

/// Ask the shared receiver which devices it has. `wire` is its own collection.
pub fn ask_receiver(wire: &mut impl Wire) -> Result<Vec<u16>, TransportError> {
    while !wire.read(0)?.is_empty() {}
    wire.write(&[1, 0xA0, 0, 0])?;
    for _ in 0..5 {
        let r = wire.read(500)?;
        if r.starts_with(&[1, 0xA0]) {
            let slots = r.get(5..).unwrap_or_default().as_chunks::<4>().0.iter();
            return Ok(slots.map(|s| u16::from_le_bytes([s[0], s[1]])).take_while(|p| *p != 0).collect());
        }
    }
    Err(TransportError("the receiver doesn't say which mouse it has".into()))
}

impl Model {
    pub fn features(&self) -> Vec<&'static str> {
        let battery = (self.power != No).then_some("battery");
        battery.into_iter().chain(self.has_lights().then_some("lighting")).collect()
    }

    pub fn has_lights(&self) -> bool {
        !self.zones.is_empty()
    }

    pub fn model(&self) -> &'static ModelInfo {
        let zones = self.zones.iter().map(|z| ZONES[usize::from(*z)].to_string());
        let leds = if self.single.is_empty() { zones.collect() } else { self.single.iter().map(|(n, _)| n.to_string()).collect() };
        Description::lights(self.name, Kind::Mouse, leds, Vec::new()).model()
    }

    fn brightest(&self) -> u8 {
        if self.reads == Each {
            100
        } else {
            4
        }
    }
}

/// What a zone is set to: mode, brightness, red, green, blue, direction, random
/// colours, speed. The same when reading and setting.
type Setting = [u8; 8];

#[derive(Debug, Clone, PartialEq, Eq)]
enum Answer {
    Data(Vec<u8>),
    /// The receiver answers, the mouse doesn't.
    Asleep,
    Nothing,
}

pub struct Mouse<W> {
    about: &'static Model,
    wire: W,
    /// Report number: 0, or the one behind a shared receiver.
    id: u8,
    /// Each zone as we found it, as far as the mouse says.
    own: Option<Vec<Option<Setting>>>,
    /// What the zones show of ours.
    shown: Vec<Option<[u8; 3]>>,
}

impl<W: Wire> Mouse<W> {
    pub fn new(about: &'static Model, wire: W, id: u8) -> Self {
        Self { about, wire, id, own: None, shown: vec![None; about.zones.len()] }
    }

    /// Send a command and wait for its answer, which starts with the same two
    /// bytes. Both are without the report number.
    fn ask(&mut self, command: &[u8], timeout_ms: i32) -> Result<Answer, TransportError> {
        while !self.wire.read(0)?.is_empty() {}
        self.wire.write(&[&[self.id], command].concat())?;
        // Something else can come in between.
        for _ in 0..5 {
            let mut r = self.wire.read(timeout_ms)?;
            if r.is_empty() {
                break;
            }
            if self.id != 0 && r.remove(0) != self.id {
                continue;
            }
            if r.starts_with(&command[..2]) {
                return Ok(Answer::Data(r));
            }
            if r.starts_with(&[0, 0, 0]) {
                return Ok(Answer::Asleep);
            }
            if r.starts_with(&[0xFF, 0xAA]) {
                break;
            }
        }
        Ok(Answer::Nothing)
    }

    /// What its zones are set to. `None` if the mouse is asleep.
    fn read_own(&mut self) -> Result<Option<Vec<Option<Setting>>>, TransportError> {
        let at_once = self.about.reads == AtOnce;
        let mut own = Vec::new();
        for (i, zone) in self.about.zones.iter().enumerate() {
            let r = match self.ask(&[0x12, 3, if at_once { 0 } else { i as u8 }], 300)? {
                Answer::Data(r) => r,
                Answer::Asleep => return Ok(None),
                Answer::Nothing => Vec::new(),
            };
            let setting = if at_once {
                let start = 4 + 5 * usize::from(*zone);
                // It doesn't say how fast its waves and comets are.
                r.get(start..start + 5).map(|s| [s[0], s[1], s[2], s[3], s[4], 0, 0, if matches!(s[0], 3 | 5) { 7 } else { 0 }])
            } else {
                r.get(4..12).and_then(|s| s.try_into().ok())
            };
            // What we don't know is not sent back later.
            let known = |s: &Setting| matches!(s[0], 0..=6 | 0xF0 | 0xFF) && s[1] <= self.about.brightest();
            own.push(setting.filter(known));
        }
        Ok(Some(own))
    }

    fn set(&mut self, zone: u8, setting: Setting) -> Result<(), TransportError> {
        self.ask(&[&[0x51, 0x28, zone, 0], &setting[..]].concat(), 30).map(|_| ())
    }
}

impl<W: Wire> Panel for Mouse<W> {
    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        if self.own.is_none() {
            self.own = self.read_own()?;
        }
        let lights = self.about.single;
        if !lights.is_empty() {
            let mut all = vec![[0; 3]; lights.len()];
            for ((_, number), color) in lights.iter().zip(colors) {
                all[usize::from(*number)] = *color;
            }
            for (i, some) in all.chunks(5).enumerate() {
                let start = [0x51, 0x29, some.len() as u8, 0, i as u8 * 5];
                self.ask(&[&start, some.as_flattened()].concat(), 30)?;
            }
            return Ok(());
        }
        for (i, zone) in self.about.zones.iter().enumerate() {
            let color = colors.get(i).copied().unwrap_or_default();
            if self.shown[i] != Some(color) {
                let [r, g, b] = color;
                self.set(*zone, [0, self.about.brightest(), r, g, b, 0, 0, 0])?;
                self.shown[i] = Some(color);
            }
        }
        Ok(())
    }

    fn release(&mut self) -> Result<(), TransportError> {
        self.shown.fill(None);
        for (zone, own) in self.about.zones.iter().zip(self.own.take().unwrap_or_default()) {
            if let Some(own) = own {
                self.set(*zone, own)?;
            }
        }
        Ok(())
    }

    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        let (at, step) = match self.about.power {
            No => return Ok(None),
            Percent => (4, 1),
            Quarters => (4, 25),
            Carry => (6, 25),
        };
        let (percent, charging) = match self.ask(&[0x12, 7], 300)? {
            Answer::Data(r) if r.len() > 9 => (r[at].saturating_mul(step).min(100), r[9] > 0),
            Answer::Data(_) | Answer::Nothing => return Ok(None),
            Answer::Asleep => (0, false),
        };
        if percent == 0 && !charging {
            // It shows its own lights when it wakes up.
            self.shown.fill(None);
            return Ok(Some(Battery { percent: None, state: ChargeState::Disconnected }));
        }
        let state = if charging { ChargeState::Charging } else { ChargeState::Discharging };
        Ok(Some(Battery { percent: Some(percent), state }))
    }

    fn battery_step(&self) -> u8 {
        if matches!(self.about.power, Quarters | Carry) {
            25
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers by the start of the question, and everything sent.
    struct Fake {
        answers: Vec<(Vec<u8>, Vec<u8>)>,
        sent: Vec<Vec<u8>>,
        next: Vec<Vec<u8>>,
    }

    impl Wire for Fake {
        fn write(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.next = self.answers.iter().filter(|(q, _)| r.starts_with(q)).map(|(_, a)| a.clone()).collect();
            self.sent.push(r.to_vec());
            Ok(())
        }

        fn feature(&mut self, _: &[u8]) -> Result<(), TransportError> {
            unreachable!()
        }

        fn read(&mut self, _: i32) -> Result<Vec<u8>, TransportError> {
            Ok(if self.next.is_empty() { Vec::new() } else { self.next.remove(0) })
        }
    }

    fn wire(answers: &[(&[u8], &[u8])]) -> Fake {
        let answers = answers.iter().map(|(q, a)| (q.to_vec(), [a, &[0; 64][..]].concat())).collect();
        Fake { answers, sent: Vec::new(), next: Vec::new() }
    }

    fn mouse(pid: u16, answers: &[(&[u8], &[u8])]) -> Mouse<Fake> {
        Mouse::new(MICE.iter().find(|m| m.pid == pid).unwrap(), wire(answers), 0)
    }

    const RED: [u8; 3] = [255, 0, 0];
    const BLUE: [u8; 3] = [0, 0, 255];

    #[test]
    fn battery_levels() {
        let ask = |pid, answer: &[u8]| mouse(pid, &[(&[0, 0x12, 7], answer)]).battery().unwrap().map(|b| (b.percent, b.state));
        assert_eq!(ask(0x1A72, &[0x12, 7, 0, 0, 83]), Some((Some(83), ChargeState::Discharging)));
        assert_eq!(ask(0x1A72, &[0x12, 7, 0, 0, 83, 0, 0, 0, 0, 1]), Some((Some(83), ChargeState::Charging)));
        assert_eq!(ask(0x1960, &[0x12, 7, 0, 0, 3]), Some((Some(75), ChargeState::Discharging)));
        assert_eq!(ask(0x18B4, &[0x12, 7, 0, 0, 9, 0, 2]), Some((Some(50), ChargeState::Discharging)));
        assert_eq!(ask(0x1A72, &[0, 0, 0]), Some((None, ChargeState::Disconnected)), "asleep");
        assert_eq!(ask(0x1A72, &[0xFF, 0xAA]), None);
        assert_eq!(ask(0x1845, &[0x12, 7, 0, 0, 83]), None, "has none");
    }

    #[test]
    fn zones_go_back_to_what_they_were() {
        let mut m = mouse(0x1949, &[(&[0, 0x12, 3, 0], &[0x12, 3, 0, 0, 3, 4, 255, 0, 128, 9, 4, 0, 255, 255])]);
        m.show(&[RED, BLUE]).unwrap();
        m.show(&[RED, RED]).unwrap();
        m.release().unwrap();
        let sets: Vec<_> = m.wire.sent.iter().filter(|r| r[1] == 0x51).collect();
        assert_eq!(*sets[0], [0, 0x51, 0x28, 0, 0, 0, 4, 255, 0, 0, 0, 0, 0]);
        assert_eq!(*sets[1], [0, 0x51, 0x28, 1, 0, 0, 4, 0, 0, 255, 0, 0, 0]);
        assert_eq!(*sets[2], [0, 0x51, 0x28, 1, 0, 0, 4, 255, 0, 0, 0, 0, 0], "only what changed");
        assert_eq!(*sets[3], [0, 0x51, 0x28, 0, 0, 3, 4, 255, 0, 128, 0, 0, 7]);
        assert_eq!(sets.len(), 4, "the wheel was set to something we don't know");
    }

    #[test]
    fn a_zone_at_a_time() {
        let mut m = mouse(0x1B63, &[(&[0, 0x12, 3, 0], &[0x12, 3, 0, 0, 5, 80, 1, 2, 3, 1, 0, 9])]);
        m.show(&[RED]).unwrap();
        m.release().unwrap();
        assert_eq!(m.wire.sent[1], [0, 0x51, 0x28, 1, 0, 0, 100, 255, 0, 0, 0, 0, 0]);
        assert_eq!(m.wire.sent[2], [0, 0x51, 0x28, 1, 0, 5, 80, 1, 2, 3, 1, 0, 9]);
    }

    #[test]
    fn single_lights() {
        let mut m = mouse(0x1A18, &[]);
        let mut colors = [[0; 3]; 9];
        (colors[0], colors[2]) = (RED, BLUE);
        m.show(&colors).unwrap();
        let sent = &m.wire.sent[3..];
        assert_eq!((&sent[0][..9], &sent[1][..6]), (&[0, 0x51, 0x29, 5, 0, 0, 0, 0, 255][..], &[0, 0x51, 0x29, 4, 0, 5][..]));
        assert_eq!((sent[1][6 + 2 * 3], sent[1].len(), sent.len()), (255, 6 + 4 * 3, 2), "the logo is light 7");
    }

    #[test]
    fn behind_a_shared_receiver() {
        let mut w = wire(&[(&[1, 0xA0], &[1, 0xA0, 0, 0, 0, 0x85, 0x1A, 0, 0, 0x65, 0x1B, 0, 0])]);
        assert_eq!(ask_receiver(&mut w).unwrap(), [0x1A85, 0x1B65]);
        let w = wire(&[(&[3, 0x12, 7], &[2, 1]), (&[3, 0x12, 7], &[3, 0x12, 7, 0, 0, 40])]);
        let mut m = Mouse::new(paired(0x1B65).unwrap(), w, OMNI_MOUSE);
        assert_eq!(m.battery().unwrap().unwrap().percent, Some(40));
        assert_eq!((paired(0x1AD7).unwrap().name, paired(0x1A85).is_none()), ("ROG Strix Impact III Wireless", true));
        assert!(PAIRED.iter().all(|(pid, _)| paired(*pid).is_some()));
    }
}
