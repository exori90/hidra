//! The base station of the Arctis Pro Wireless.
//!
//! Its replies don't say which question they answer, and Windows gives every
//! program all of them, so the answers to SteelSeries' own program (a burst of
//! three every 5 s) look like ours. An answer therefore counts only if it is
//! the only report around; otherwise we ask again a little later.

use std::time::Duration;

use hidra_core::settings::{self, Control, Owner, Setting, Settings, Values};
use hidra_core::{Battery, ChargeState, Driver, TransportError};

use crate::Wire;

const ASK_BATTERY: u8 = 0x40;
const ASK_STATUS: u8 = 0x41;
const ASK_SETTINGS: u8 = 0x12;
/// Keep the settings when the base station is switched off.
const SAVE: u8 = 0x90;
/// Second byte of every command.
const COMMAND: u8 = 0xAA;

const STATUS_OFF: u8 = 0x02;
const STATUS_ON: u8 = 0x04;
/// The battery level goes from 0 to this.
const BATTERY_FULL: u8 = 4;

/// One setting: its command, where the answer to [`ASK_SETTINGS`] has it, and how many of
/// our units one of its units is.
struct Place {
    id: &'static str,
    command: u8,
    at: usize,
    unit: u16,
}

const PLACES: [Place; 7] = [
    Place { id: settings::SIDETONE, command: 0x39, at: 0, unit: 1 },
    Place { id: settings::EQUALIZER, command: 0x2E, at: 3, unit: 1 },
    Place { id: "mic_light", command: 0x3E, at: 4, unit: 1 },
    Place { id: settings::AUTO_OFF, command: 0x3C, at: 2, unit: 10 },
    Place { id: "screen_brightness", command: 0x85, at: 6, unit: 1 },
    Place { id: "screen_idle", command: 0x89, at: 12, unit: 1 },
    Place { id: "screen_idle_seconds", command: 0x60, at: 11, unit: 10 },
];

/// The answer has this many bytes that mean something.
const SETTINGS_LEN: usize = 20;
/// The base station misses commands that come closer together.
const BETWEEN_COMMANDS: Duration = Duration::from_millis(40);

/// How long the base station may take to answer.
const REPLY_MS: i32 = 200;
/// No other report may arrive this long after the answer. Reports within a
/// burst of SteelSeries' program are about 40 ms apart.
const QUIET_MS: i32 = 80;
const TRIES: u32 = 4;
const BETWEEN_TRIES: Duration = Duration::from_millis(150);

pub struct ArctisPro<W> {
    wire: W,
}

impl<W: Wire> ArctisPro<W> {
    pub fn new(wire: W) -> Self {
        Self { wire }
    }

    /// The answer, or `None` if there was no clear one.
    fn ask(&mut self, question: u8) -> Result<Option<Vec<u8>>, TransportError> {
        for attempt in 0..TRIES {
            if attempt > 0 {
                std::thread::sleep(BETWEEN_TRIES);
            }
            // Old reports. The system keeps a limited number of them.
            while !self.wire.read(0)?.is_empty() {}
            self.wire.write(&[question, COMMAND])?;
            let answer = self.wire.read(REPLY_MS)?;
            if !answer.is_empty() && self.wire.read(QUIET_MS)?.is_empty() {
                return Ok(Some(answer));
            }
        }
        Ok(None)
    }

    fn command(&mut self, command: &[u8]) -> Result<(), TransportError> {
        self.wire.write(command)?;
        std::thread::sleep(BETWEEN_COMMANDS);
        Ok(())
    }
}

fn choice(names: &[&str]) -> Control {
    Control::Choice((0..).zip(names.iter().map(|n| n.to_string())).collect())
}

impl<W: Wire> Settings for ArctisPro<W> {
    fn owner(&self) -> Owner {
        Owner::Headset
    }

    fn list(&self) -> Vec<Setting> {
        let presets = choice(&["Balanced", "Immersion", "Performance", "Entertainment", "Music", "Voice", "Profile 1 (your own)"]);
        let idle = (30..=600).step_by(30).map(|s| {
            let text = match (s / 60, s % 60) {
                (0, s) => format!("{s} seconds"),
                (1, 0) => "1 minute".into(),
                (m, 0) => format!("{m} minutes"),
                (m, _) => format!("{m}½ minutes"),
            };
            (s, text)
        });
        vec![
            settings::sidetone(9),
            Setting::new(settings::EQUALIZER, "equalizer", "The presets in the base station.", 0, presets).quick(),
            Setting::new("mic_light", "microphone light", "How bright it shows that the microphone is muted.", 10, Control::Level(10)),
            settings::auto_off(&[0, 10, 20, 30, 40, 50, 60, 70, 80, 90]),
            Setting::new("screen_brightness", "screen brightness", "Of the base station.", 10, Control::Level(10)),
            Setting::new("screen_idle", "idle screen", "What the base station shows when you leave it alone.", 0, choice(&["The same, but dim", "Nothing", "A screen saver"])),
            Setting::new("screen_idle_seconds", "idle time", "How long the screen waits for that.", 90, Control::Choice(idle.collect())),
        ]
    }

    fn read(&mut self) -> Result<Values, TransportError> {
        // The idle time is never 0, but is in the answers to the other questions.
        let Some(a) = self.ask(ASK_SETTINGS)?.filter(|a| a.len() >= SETTINGS_LEN && a[11] != 0) else { return Ok(Values::new()) };
        let list = self.list();
        let values = PLACES.iter().map(|p| (p.id, u16::from(a[p.at]) * p.unit));
        Ok(values.filter(|(id, v)| list.iter().any(|s| s.id == *id && s.has(*v))).map(|(id, v)| (id.into(), v)).collect())
    }

    fn set(&mut self, id: &str, value: u16) -> Result<(), TransportError> {
        let setting = self.list().into_iter().find(|s| s.id == id);
        let (Some(s), Some(p)) = (setting, PLACES.iter().find(|p| p.id == id)) else { return Err(TransportError(format!("no setting {id}"))) };
        self.command(&[p.command, COMMAND, (s.fit(value) / p.unit) as u8])
    }

    fn keep(&mut self) -> Result<(), TransportError> {
        self.command(&[SAVE, COMMAND])
    }

    /// The base station has them, not the headset.
    fn anytime(&self) -> bool {
        true
    }

    /// The other half of the base station.
    fn microphone(&self) -> Option<(u16, u16)> {
        Some((0x1038, 0x1294))
    }
}

impl<W: Wire> Driver for ArctisPro<W> {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        Ok(match self.ask(ASK_STATUS)?.map(|a| a[0]) {
            None => None,
            Some(STATUS_OFF) => Some(Battery { percent: None, state: ChargeState::Disconnected }),
            Some(STATUS_ON) => self.ask(ASK_BATTERY)?.map(|a| a[0]).filter(|l| *l <= BATTERY_FULL).map(|l| Battery {
                percent: Some(l * (100 / BATTERY_FULL)),
                // The battery is charged outside the headset.
                state: ChargeState::Discharging,
            }),
            Some(other) => Some(Battery { percent: None, state: ChargeState::Unknown(other) }),
        })
    }

    fn battery_step(&self) -> u8 {
        100 / BATTERY_FULL
    }

    fn settings(&mut self) -> Option<Box<dyn Settings + '_>> {
        Some(Box::new(self))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Answers like the real base station; `strays` are added after the
    /// answers to the first questions.
    struct Fake {
        on: bool,
        level: u8,
        strays: u32,
        set: Vec<Vec<u8>>,
        queue: VecDeque<Vec<u8>>,
    }

    fn report(start: &[u8]) -> Vec<u8> {
        let mut r = start.to_vec();
        r.resize(32, 0);
        r
    }

    impl Wire for Fake {
        fn write(&mut self, p: &[u8]) -> Result<(), TransportError> {
            if !matches!(p, [0x40 | 0x41 | 0x12, ..]) {
                self.set.push(p.to_vec());
                return Ok(());
            }
            let answer = match p {
                [0x41, 0xAA] if self.on => report(&[4, 2]),
                [0x41, 0xAA] => report(&[2]),
                [0x40, 0xAA] => report(&[self.level]),
                // Seen on a real one.
                [0x12, 0xAA] => report(&[0, 1, 0, 0, 10, 1, 10, 0, 0, 0, 0, 9, 0, 0, 0, 6, 6, 6, 6, 6]),
                other => panic!("unexpected command {other:02X?}"),
            };
            if self.strays > 0 {
                self.strays -= 1;
                self.queue.push_back(report(&[4, 0]));
            }
            self.queue.push_back(answer);
            Ok(())
        }

        fn read(&mut self, _: i32) -> Result<Vec<u8>, TransportError> {
            Ok(self.queue.pop_front().unwrap_or_default())
        }
    }

    fn battery(on: bool, level: u8, strays: u32) -> Option<Battery> {
        let queue = VecDeque::from([report(&[1]), report(&[2])]); // old reports
        ArctisPro::new(Fake { on, level, strays, set: Vec::new(), queue }).battery().unwrap()
    }

    #[test]
    fn levels() {
        assert_eq!(battery(true, 2, 0), Some(Battery { percent: Some(50), state: ChargeState::Discharging }));
        assert_eq!(battery(true, 4, 0).unwrap().percent, Some(100));
        assert_eq!(battery(true, 9, 0), None);
    }

    fn pro(strays: u32) -> ArctisPro<Fake> {
        ArctisPro::new(Fake { on: true, level: 4, strays, set: Vec::new(), queue: VecDeque::new() })
    }

    #[test]
    fn settings_are_limited() {
        let mut h = pro(0);
        for (id, value) in [("sidetone", 200), ("auto_off_minutes", 35), ("equalizer", 6), ("mic_light", 4), ("screen_brightness", 99), ("screen_idle", 1), ("screen_idle_seconds", 600)] {
            h.set(id, value).unwrap();
        }
        h.keep().unwrap();
        assert!(h.set("volume", 1).is_err());
        let set = [[0x39, 9], [0x3C, 3], [0x2E, 6], [0x3E, 4], [0x85, 10], [0x89, 1], [0x60, 60]];
        assert_eq!(h.wire.set[..7], set.map(|[c, v]| vec![c, 0xAA, v]));
        assert_eq!(h.wire.set[7..], [[0x90, 0xAA]]);
    }

    #[test]
    fn it_says_how_it_is_set() {
        let want = [("sidetone", 0), ("auto_off_minutes", 0), ("equalizer", 0), ("mic_light", 10), ("screen_brightness", 10), ("screen_idle", 0), ("screen_idle_seconds", 90)];
        let want: Values = want.map(|(id, v)| (id.to_string(), v)).into();
        assert_eq!(pro(0).read().unwrap(), want);
        assert_eq!(pro(2).read().unwrap(), want);
        assert_eq!(pro(99).read().unwrap(), Values::new());
    }

    #[test]
    fn switched_off() {
        assert_eq!(battery(false, 2, 0), Some(Battery { percent: None, state: ChargeState::Disconnected }));
    }

    #[test]
    fn answers_for_another_program_are_not_taken_for_ours() {
        assert_eq!(battery(false, 2, 2), Some(Battery { percent: None, state: ChargeState::Disconnected }));
        assert_eq!(battery(true, 1, 3).unwrap().percent, Some(25));
        assert_eq!(battery(true, 1, 99), None);
    }
}
