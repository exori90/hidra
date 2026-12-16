//! The Arctis headsets whose replies name their question. They differ in where
//! things are in the reply and in a few command bytes, so each family is a
//! [`Protocol`]. Offsets count from the start of the report, with the report ID
//! if there is one. Sources: docs/protocol/steelseries.md.

use std::time::{Duration, Instant};

use hidra_core::{Battery, ChargeState, Driver, Headset, HeadsetInfo, TransportError};

use crate::Wire;

const REPLY_TIME: Duration = Duration::from_millis(500);

/// A place in the reply and the values there that mean something.
type Flag = (usize, &'static [u8]);

#[derive(Debug)]
pub enum Level {
    /// Goes from 0 to `full`.
    One { at: usize, full: u8, off: Option<Flag>, charging: Option<Flag> },
    /// Earbuds in percent. Only those out of the case (`active`) count.
    Buds { at: [usize; 2], state: [usize; 2], active: u8 },
}

#[derive(Debug)]
pub enum Sidetone {
    None,
    /// `[command, level]`
    Plain(u8, u8),
    /// `35 01 00 level`, or just `35` for off.
    Arctis7(u8),
    /// `38 on level`
    Omni(u8),
}

#[derive(Debug)]
pub enum AutoOff {
    None,
    /// `[command, minutes]`
    Minutes(u8, &'static [u16]),
    /// `[command, place in the list]`
    Index(u8, &'static [u16]),
}

#[derive(Debug)]
pub struct Protocol {
    /// Report ID of commands and replies; 0 = none.
    pub report: u8,
    pub ask: u8,
    pub level: Level,
    pub sidetone: Sidetone,
    pub auto_off: AutoOff,
    /// Sent after a setting so the headset keeps it; empty if none is known.
    pub save: &'static [&'static [u8]],
}

const TENS: &[u16] = &[0, 10, 20, 30, 40, 50, 60, 70, 80, 90];
const SAVE: &[&[u8]] = &[&[0x09]];

/// Arctis 1 Wireless, 7X, 7P.
pub const ARCTIS_1: Protocol = Protocol {
    report: 0x06,
    ask: 0x12,
    level: Level::One { at: 3, full: 100, off: Some((2, &[1])), charging: None },
    sidetone: Sidetone::Arctis7(0x12),
    auto_off: AutoOff::Minutes(0x53, TENS),
    save: SAVE,
};

/// Arctis 7 and the Arctis Pro with the same transmitter.
pub const ARCTIS_7: Protocol = Protocol {
    ask: 0x18,
    level: Level::One { at: 2, full: 100, off: None, charging: None },
    auto_off: AutoOff::Minutes(0x51, TENS),
    ..ARCTIS_1
};

pub const ARCTIS_7_PLUS: Protocol = Protocol {
    report: 0,
    ask: 0xB0,
    level: Level::One { at: 2, full: 4, off: Some((1, &[1])), charging: Some((3, &[1])) },
    sidetone: Sidetone::Plain(0x39, 3),
    auto_off: AutoOff::Minutes(0xA3, TENS),
    save: SAVE,
};

pub const NOVA_3P: Protocol = Protocol {
    level: Level::One { at: 3, full: 100, off: Some((1, &[2])), charging: Some((4, &[1])) },
    sidetone: Sidetone::Plain(0x39, 10),
    auto_off: AutoOff::Minutes(0xA3, &[0, 1, 5, 10, 15, 30, 45, 60, 75, 90]),
    ..ARCTIS_7_PLUS
};

pub const NOVA_5: Protocol = Protocol { auto_off: AutoOff::Minutes(0xA3, TENS), save: &[&[0x09], &[0x35, 0x01]], ..NOVA_3P };

const fn nova_7(full: u8, save: &'static [&'static [u8]]) -> Protocol {
    Protocol { level: Level::One { at: 2, full, off: Some((3, &[0])), charging: Some((3, &[1, 2])) }, save, ..ARCTIS_7_PLUS }
}

/// The first Nova 7 models know five battery levels, later ones percent.
pub const NOVA_7: Protocol = nova_7(4, &[]);
pub const NOVA_7_PERCENT: Protocol = nova_7(100, &[]);
pub const NOVA_7_GEN_2: Protocol = nova_7(100, SAVE);
/// Takes the sidetone command but does nothing with it.
pub const NOVA_7P: Protocol = Protocol { sidetone: Sidetone::None, ..NOVA_7 };
pub const NOVA_7P_PERCENT: Protocol = Protocol { sidetone: Sidetone::None, ..NOVA_7_PERCENT };

pub const NOVA_PRO_WIRELESS: Protocol = Protocol {
    report: 0x06,
    level: Level::One { at: 6, full: 8, off: Some((15, &[1])), charging: Some((15, &[2])) },
    auto_off: AutoOff::Index(0xC1, &[0, 1, 5, 10, 15, 30, 60]),
    ..ARCTIS_7_PLUS
};

pub const NOVA_PRO_OMNI: Protocol = Protocol {
    report: 0x01,
    level: Level::One { at: 6, full: 100, off: Some((15, &[1])), charging: Some((15, &[2])) },
    sidetone: Sidetone::Omni(10),
    auto_off: AutoOff::None,
    save: &[],
    ..ARCTIS_7_PLUS
};

pub const GAMEBUDS: Protocol = Protocol {
    level: Level::Buds { at: [5, 6], state: [3, 4], active: 3 },
    sidetone: Sidetone::None,
    auto_off: AutoOff::None,
    save: &[],
    ..ARCTIS_7_PLUS
};

impl Protocol {
    fn info(&self) -> HeadsetInfo {
        let sidetone_max = match self.sidetone {
            Sidetone::None => 0,
            Sidetone::Plain(_, max) | Sidetone::Arctis7(max) | Sidetone::Omni(max) => max,
        };
        let auto_off = match self.auto_off {
            AutoOff::None => &[],
            AutoOff::Minutes(_, choices) | AutoOff::Index(_, choices) => choices,
        };
        HeadsetInfo { sidetone_max, auto_off: auto_off.to_vec() }
    }

    pub fn features(&self) -> Vec<&'static str> {
        let info = self.info();
        let mut f = vec!["battery"];
        f.extend((info.sidetone_max > 0).then_some("sidetone"));
        f.extend((!info.auto_off.is_empty()).then_some("automatic switch-off"));
        f
    }

    /// `None` if the reply is too short or makes no sense.
    fn battery(&self, reply: &[u8]) -> Option<Battery> {
        let is = |flag: &Option<Flag>| -> Option<bool> {
            flag.map_or(Some(false), |(at, values)| reply.get(at).map(|v| values.contains(v)))
        };
        let gone = Some(Battery { percent: None, state: ChargeState::Disconnected });
        match &self.level {
            Level::One { at, full, off, charging } => {
                if is(off)? {
                    return gone;
                }
                let level = *reply.get(*at)?;
                // A headset that is on isn't empty, so without a better sign
                // this one is off.
                if off.is_none() && level == 0 {
                    return gone;
                }
                let percent = (level <= *full).then(|| (u16::from(level) * 100 / u16::from(*full)) as u8)?;
                let state = if is(charging)? { ChargeState::Charging } else { ChargeState::Discharging };
                Some(Battery { percent: Some(percent), state })
            }
            Level::Buds { at, state, active } => {
                let mut lowest = None;
                for (at, state) in at.iter().zip(state) {
                    if reply.get(*state)? == active {
                        let level = *reply.get(*at).filter(|l| **l <= 100)?;
                        lowest = Some(lowest.map_or(level, |l: u8| l.min(level)));
                    }
                }
                lowest.map_or(gone, |l| Some(Battery { percent: Some(l), state: ChargeState::Discharging }))
            }
        }
    }
}

pub struct Arctis<W> {
    protocol: &'static Protocol,
    wire: W,
}

impl<W: Wire> Arctis<W> {
    pub fn new(protocol: &'static Protocol, wire: W) -> Self {
        Self { protocol, wire }
    }

    /// The reply to the battery question. It names its question, so it doesn't
    /// matter if SteelSeries' program asked the same.
    fn ask(&mut self) -> Result<Option<Vec<u8>>, TransportError> {
        let p = self.protocol;
        let start: &[u8] = if p.report == 0 { &[p.ask] } else { &[p.report, p.ask] };
        while !self.wire.read(0)?.is_empty() {} // old reports
        self.wire.write(&[p.ask])?;
        let end = Instant::now() + REPLY_TIME;
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
            if left == 0 {
                return Ok(None);
            }
            let report = self.wire.read(left)?;
            if report.starts_with(start) {
                return Ok(Some(report));
            }
        }
    }

    fn set(&mut self, command: &[u8]) -> Result<(), TransportError> {
        self.wire.write(command)?;
        self.protocol.save.iter().try_for_each(|s| self.wire.write(s))
    }
}

impl<W: Wire> Headset for Arctis<W> {
    fn info(&self) -> HeadsetInfo {
        self.protocol.info()
    }

    fn set_sidetone(&mut self, level: u8) -> Result<(), TransportError> {
        match self.protocol.sidetone {
            Sidetone::None => Err(TransportError("no sidetone".into())),
            Sidetone::Plain(command, max) => self.set(&[command, level.min(max)]),
            Sidetone::Arctis7(_) if level == 0 => self.set(&[0x35]),
            Sidetone::Arctis7(max) => self.set(&[0x35, 0x01, 0x00, level.min(max)]),
            Sidetone::Omni(max) => self.set(&[0x38, u8::from(level > 0), level.min(max)]),
        }
    }

    fn set_auto_off(&mut self, minutes: u16) -> Result<(), TransportError> {
        match self.protocol.auto_off {
            AutoOff::None => Err(TransportError("no switch-off time".into())),
            AutoOff::Minutes(command, _) => self.set(&[command, self.info().nearest_auto_off(minutes).1 as u8]),
            AutoOff::Index(command, _) => self.set(&[command, self.info().nearest_auto_off(minutes).0 as u8]),
        }
    }
}

impl<W: Wire> Driver for Arctis<W> {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        Ok(self.ask()?.and_then(|r| self.protocol.battery(&r)))
    }

    fn battery_step(&self) -> u8 {
        match self.protocol.level {
            Level::One { full, .. } => (100 / full).max(1),
            Level::Buds { .. } => 1,
        }
    }

    fn headset(&mut self) -> Option<&mut dyn Headset> {
        let info = self.info();
        (info.sidetone_max > 0 || !info.auto_off.is_empty()).then_some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct Fake {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
        queue: VecDeque<Vec<u8>>,
    }

    impl Wire for Fake {
        fn write(&mut self, p: &[u8]) -> Result<(), TransportError> {
            self.sent.push(p.to_vec());
            self.queue.append(&mut self.replies);
            Ok(())
        }

        fn read(&mut self, timeout: i32) -> Result<Vec<u8>, TransportError> {
            let r = self.queue.pop_front();
            if r.is_none() {
                std::thread::sleep(Duration::from_millis(timeout as u64));
            }
            Ok(r.unwrap_or_default())
        }
    }

    fn battery(p: &'static Protocol, reply: &[u8]) -> Option<Battery> {
        let mut reply = reply.to_vec();
        reply.resize(64, 0);
        let wire = Fake { replies: VecDeque::from([vec![0x07, 0x45], reply]), ..Fake::default() };
        let mut a = Arctis::new(p, wire);
        let b = a.battery().unwrap();
        assert_eq!(a.wire.sent, [[p.ask]]);
        b
    }

    fn on(percent: u8) -> Option<Battery> {
        Some(Battery { percent: Some(percent), state: ChargeState::Discharging })
    }

    fn charging(percent: u8) -> Option<Battery> {
        Some(Battery { percent: Some(percent), state: ChargeState::Charging })
    }

    const OFF: Option<Battery> = Some(Battery { percent: None, state: ChargeState::Disconnected });

    #[test]
    fn batteries() {
        assert_eq!(battery(&ARCTIS_1, &[0x06, 0x12, 3, 80]), on(80));
        assert_eq!(battery(&ARCTIS_1, &[0x06, 0x12, 1, 80]), OFF);
        assert_eq!(battery(&ARCTIS_7, &[0x06, 0x18, 55]), on(55));
        assert_eq!(battery(&ARCTIS_7, &[0x06, 0x18, 0]), OFF);
        assert_eq!(battery(&ARCTIS_7_PLUS, &[0xB0, 3, 2, 0]), on(50));
        assert_eq!(battery(&ARCTIS_7_PLUS, &[0xB0, 3, 2, 1]), charging(50));
        assert_eq!(battery(&ARCTIS_7_PLUS, &[0xB0, 1, 2, 0]), OFF);
        assert_eq!(battery(&NOVA_5, &[0xB0, 3, 3, 99, 0]), on(99));
        assert_eq!(battery(&NOVA_3P, &[0xB0, 2, 3, 99, 1]), OFF);
        assert_eq!(battery(&NOVA_7, &[0xB0, 0, 3, 3]), on(75));
        assert_eq!(battery(&NOVA_7_PERCENT, &[0xB0, 0, 100, 1]), charging(100));
        assert_eq!(battery(&NOVA_7, &[0xB0, 0, 4, 0]), OFF);
        // More than full: not a reply we understand.
        assert_eq!(battery(&NOVA_7, &[0xB0, 0, 80, 3]), None);
        assert_eq!(battery(&NOVA_PRO_WIRELESS, &[0x06, 0xB0, 0, 0, 0, 0, 4, 0, 0, 0, 0, 0, 0, 0, 0, 8]), on(50));
        // As seen on a real one (hsc).
        let omni = [0x01, 0xB0, 0x00, 0x00, 0x04, 0x01, 0x30, 0x3C, 0x08, 0x01, 0x00, 0x0A, 0x05, 0x00, 0x08, 0x08, 0x03];
        assert_eq!(battery(&NOVA_PRO_OMNI, &omni), on(48));
        assert_eq!(battery(&GAMEBUDS, &[0xB0, 0, 0, 3, 3, 70, 60]), on(60));
        assert_eq!(battery(&GAMEBUDS, &[0xB0, 0, 0, 3, 2, 70, 60]), on(70));
        assert_eq!(battery(&GAMEBUDS, &[0xB0, 0, 0, 2, 2, 70, 60]), OFF);
    }

    #[test]
    fn no_reply() {
        assert_eq!(Arctis::new(&NOVA_5, Fake::default()).battery().unwrap(), None);
    }

    #[test]
    fn settings() {
        let sent = |p, sidetone: u8, minutes: u16| {
            let mut a = Arctis::new(p, Fake::default());
            a.set_sidetone(sidetone).unwrap();
            a.set_auto_off(minutes).unwrap();
            a.wire.sent
        };
        assert_eq!(sent(&ARCTIS_1, 99, 30), [vec![0x35, 1, 0, 0x12], vec![9], vec![0x53, 30], vec![9]]);
        assert_eq!(sent(&ARCTIS_7, 0, 200), [vec![0x35], vec![9], vec![0x51, 90], vec![9]]);
        assert_eq!(sent(&NOVA_7, 9, 0), [vec![0x39, 3], vec![0xA3, 0]]);
        assert_eq!(sent(&NOVA_3P, 4, 20), [vec![0x39, 4], vec![9], vec![0xA3, 15], vec![9]]);
        // 20 minutes isn't possible; 15 is the fifth choice.
        assert_eq!(sent(&NOVA_PRO_WIRELESS, 2, 20), [vec![0x39, 2], vec![9], vec![0xC1, 4], vec![9]]);
    }

    #[test]
    fn only_what_the_headset_has() {
        assert!(Arctis::new(&GAMEBUDS, Fake::default()).headset().is_none());
        let mut omni = Arctis::new(&NOVA_PRO_OMNI, Fake::default());
        assert!(omni.headset().unwrap().set_auto_off(10).is_err());
        assert_eq!(NOVA_7P.features(), ["battery", "automatic switch-off"]);
    }
}
