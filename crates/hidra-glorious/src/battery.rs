//! How the mice say how full they are. Sources: docs/protocol/glorious.md.

use std::time::{Duration, Instant};

use hidra_core::descriptor::ReportKind;
use hidra_core::{Battery, ChargeState, Driver, TransportError};
use hidra_hid::raw::Wire;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaks {
    /// Answers with a feature report without a number.
    First,
    /// Says it by itself, about every minute while it is used.
    Pushes,
    /// The same mouse with a cable, where it has to be asked.
    Cable,
    /// The Model O 3.
    Third,
}
use Speaks::{Cable, First, Pushes, Third};

impl Speaks {
    /// The report that its collection must have: kind, number, shortest length.
    pub fn report(self) -> (ReportKind, u8, usize) {
        match self {
            First => (ReportKind::Feature, 0, 64),
            Pushes => (ReportKind::Input, 6, 3),
            Cable | Third => (ReportKind::Feature, 3, 63),
        }
    }
}

#[derive(Debug)]
pub struct Model {
    pub vid: u16,
    pub pid: u16,
    pub name: &'static str,
    pub speaks: Speaks,
}

const fn first(pid: u16, name: &'static str) -> Model {
    Model { vid: 0x258A, pid, name, speaks: First }
}

/// Each with its cable and its receiver, sorted by vendor.
pub const MODELS: &[Model] = &[
    first(0x2011, "Model O Wireless"),
    first(0x2022, "Model O Wireless"),
    first(0x2013, "Model O- Wireless"),
    first(0x2024, "Model O- Wireless"),
    first(0x2012, "Model D Wireless"),
    first(0x2023, "Model D Wireless"),
    first(0x2014, "Model D- Wireless"),
    first(0x2025, "Model D- Wireless"),
    first(0x2015, "Model O Pro"),
    first(0x2027, "Model O Pro"),
    first(0x2018, "Series One Pro"),
    first(0x2031, "Series One Pro"),
    first(0x201D, "Series 2 Pro"),
    first(0x2039, "Series 2 Pro"),
    first(0x2019, "Model O 2 Pro"),
    first(0x2033, "Model O 2 Pro"),
    first(0x201B, "Model O 2 Pro 4K/8K"),
    first(0x2035, "Model O 2 Pro 4K/8K"),
    first(0x201A, "Model D 2 Pro"),
    first(0x2034, "Model D 2 Pro"),
    first(0x201C, "Model D 2 Pro 4K/8K"),
    first(0x2036, "Model D 2 Pro 4K/8K"),
    Model { vid: 0x093A, pid: 0x822A, name: "Model O 2 Wireless", speaks: Cable },
    Model { vid: 0x093A, pid: 0x822D, name: "Model O 2 Wireless", speaks: Pushes },
    Model { vid: 0x093A, pid: 0x821D, name: "Model I 2 Wireless", speaks: Pushes },
    Model { vid: 0x3794, pid: 0xA300, name: "Model O 3 Wireless", speaks: Third },
    Model { vid: 0x3794, pid: 0xA312, name: "Model O 3 Wireless", speaks: Third },
];

/// Silent for this long means asleep or off, unless it charges: then it says
/// nothing until it is done.
const SILENT: Duration = Duration::from_secs(10 * 60);

pub struct Mouse<W> {
    speaks: Speaks,
    wire: W,
    /// The last level of a mouse that says it by itself.
    last: Option<(Battery, Instant)>,
}

const ASLEEP: Battery = Battery { percent: None, state: ChargeState::Disconnected };

fn level(percent: u8, charging: bool) -> Battery {
    // A nearly empty one can say 0.
    Battery { percent: Some(percent.clamp(1, 100)), state: if charging { ChargeState::Charging } else { ChargeState::Discharging } }
}

impl<W: Wire> Mouse<W> {
    pub fn new(speaks: Speaks, wire: W) -> Self {
        Self { speaks, wire, last: None }
    }

    /// Ask, and give the mouse time to answer. `good` says whether the answer
    /// is one to this question.
    fn ask(&mut self, question: &[u8], wait_ms: u64, good: impl Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>, TransportError> {
        for _ in 0..3 {
            self.wire.feature(question)?;
            self.wire.pause(Duration::from_millis(wait_ms));
            let r = self.wire.get_feature(question[0])?;
            if good(&r) {
                return Ok(Some(r));
            }
        }
        Ok(None)
    }

    fn pushed(&mut self, now: Instant) -> Result<Option<Battery>, TransportError> {
        loop {
            let r = self.wire.read(0)?;
            match r[..] {
                [] => break,
                [6, 0xFB, percent @ 0..=100, charging, ..] => self.last = Some((level(percent, charging > 0), now)),
                _ => {}
            }
        }
        Ok(self.last.map(|(b, at)| if b.state != ChargeState::Charging && now.duration_since(at) > SILENT { ASLEEP } else { b }))
    }
}

impl<W: Wire> Driver for Mouse<W> {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        Ok(match self.speaks {
            First => {
                // A1 = there, A4 = asleep; others come while it wakes up.
                let r = self.ask(&[0, 0, 0, 2, 2, 0, 0x83], 50, |r| r.len() > 8 && r[6] == 0x83 && matches!(r[1], 0xA1 | 0xA4))?;
                r.map(|r| if r[1] == 0xA1 { level(r[8], r[7] == 1) } else { ASLEEP })
            }
            Pushes => self.pushed(Instant::now())?,
            Cable => {
                let r = self.ask(&[3, 8, 0xFA, 0x14], 50, |r| r.len() > 4 && r[1..3] == [8, 0x14])?;
                r.map(|r| level(r[3], r[4] > 0))
            }
            Third => {
                let Some(r) = self.ask(&[3, 0xBB, 0x82], 110, |r| r.len() > 12 && r[1..3] == [0xBB, 0x82])? else { return Ok(Some(ASLEEP)) };
                // The battery that can be swapped, and the small one inside.
                let there = r[4..12].chunks(4).find(|b| b[0] != 0);
                there.map(|b| Battery { state: if b[0] == 3 { ChargeState::Full } else { level(b[1], b[0] == 1).state }, ..level(b[1], false) })
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Answers each question with the next of these, and says these by itself.
    #[derive(Default)]
    struct Fake {
        answers: Vec<Vec<u8>>,
        pushes: Vec<Vec<u8>>,
        asked: Vec<Vec<u8>>,
    }

    impl Wire for Fake {
        fn write(&mut self, _: &[u8]) -> Result<(), TransportError> {
            unreachable!()
        }

        fn feature(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.asked.push(r.to_vec());
            Ok(())
        }

        fn read(&mut self, _: i32) -> Result<Vec<u8>, TransportError> {
            Ok(if self.pushes.is_empty() { Vec::new() } else { self.pushes.remove(0) })
        }

        fn get_feature(&mut self, id: u8) -> Result<Vec<u8>, TransportError> {
            let mut r = if self.answers.is_empty() { vec![id] } else { self.answers.remove(0) };
            r.resize(65, 0);
            Ok(r)
        }

        fn pause(&mut self, _: Duration) {}
    }

    fn ask(speaks: Speaks, answers: &[&[u8]]) -> Option<(Option<u8>, ChargeState)> {
        let mut m = Mouse::new(speaks, Fake { answers: answers.iter().map(|a| a.to_vec()).collect(), ..Fake::default() });
        m.battery().unwrap().map(|b| (b.percent, b.state))
    }

    const OFF: Option<(Option<u8>, ChargeState)> = Some((None, ChargeState::Disconnected));

    #[test]
    fn first_generation() {
        assert_eq!(ask(First, &[&[0, 0xA1, 0, 2, 2, 0, 0x83, 0, 72]]), Some((Some(72), ChargeState::Discharging)));
        assert_eq!(ask(First, &[&[0, 0xA0], &[0, 0xA1, 0, 2, 2, 0, 0x83, 1, 0]]), Some((Some(1), ChargeState::Charging)));
        assert_eq!(ask(First, &[&[0, 0xA4, 0, 2, 2, 0, 0x83]]), OFF);
        assert_eq!(ask(First, &[]), None);
    }

    #[test]
    fn asked_with_a_cable() {
        assert_eq!(ask(Cable, &[&[3, 8, 0x14, 64, 1]]), Some((Some(64), ChargeState::Charging)));
        assert_eq!(ask(Third, &[&[3, 0xBB, 0x82, 8, 2, 55, 15, 0, 3, 100, 16, 0]]), Some((Some(55), ChargeState::Discharging)));
        assert_eq!(ask(Third, &[&[3, 0xBB, 0x82, 8, 0, 0, 0, 0, 3, 100, 16, 0]]), Some((Some(100), ChargeState::Full)), "swapped out");
        assert_eq!(ask(Third, &[]), OFF);
    }

    #[test]
    fn says_it_by_itself() {
        let mut m = Mouse::new(Pushes, Fake::default());
        let start = Instant::now();
        let later = |minutes: u64| start + Duration::from_secs(minutes * 60);
        assert_eq!(m.pushed(start).unwrap(), None);
        m.wire.pushes = vec![vec![6, 0xFB, 48, 0, 0], vec![6, 0xF6, 1], vec![6, 0xFB, 47, 0, 0]];
        assert_eq!(m.pushed(start).unwrap(), Some(level(47, false)));
        assert_eq!(m.pushed(later(5)).unwrap(), Some(level(47, false)));
        assert_eq!(m.pushed(later(11)).unwrap(), Some(ASLEEP));
        m.wire.pushes = vec![vec![6, 0xFB, 60, 1]];
        assert_eq!(m.pushed(later(12)).unwrap(), Some(level(60, true)));
        assert_eq!(m.pushed(later(100)).unwrap(), Some(level(60, true)), "silent while it charges");
    }

    #[test]
    fn one_entry_per_device() {
        let mut ids: Vec<_> = MODELS.iter().map(|m| (m.vid, m.pid)).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), MODELS.len());
    }
}
