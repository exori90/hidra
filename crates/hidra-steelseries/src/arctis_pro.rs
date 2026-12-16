//! The base station of the Arctis Pro Wireless.
//!
//! Its replies don't say which question they answer, and Windows gives every
//! program all of them, so the answers to SteelSeries' own program (a burst of
//! three every 5 s) look like ours. An answer therefore counts only if it is
//! the only report around; otherwise we ask again a little later.

use std::time::Duration;

use hidra_core::framing::Framing;
use hidra_core::{Battery, ChargeState, Driver, Headset, HeadsetInfo, TransportError};
use hidra_hid::Handle;

const ASK_BATTERY: u8 = 0x40;
const ASK_STATUS: u8 = 0x41;
const SET_SIDETONE: u8 = 0x39;
const SET_AUTO_OFF: u8 = 0x3C;
/// Keep the settings when the headset is switched off.
const SAVE: u8 = 0x90;
/// Second byte of every command.
const COMMAND: u8 = 0xAA;

const STATUS_OFF: u8 = 0x02;
const STATUS_ON: u8 = 0x04;
/// The battery level goes from 0 to this.
const BATTERY_FULL: u8 = 4;

const SIDETONE_MAX: u8 = 9;
/// The switch-off time counts in units of 10 minutes.
const AUTO_OFF_STEP: u16 = 10;
const AUTO_OFF_MAX: u16 = 90;

/// How long the base station may take to answer.
const REPLY_MS: i32 = 200;
/// No other report may arrive this long after the answer. Reports within a
/// burst of SteelSeries' program are about 40 ms apart.
const QUIET_MS: i32 = 80;
const TRIES: u32 = 4;
const BETWEEN_TRIES: Duration = Duration::from_millis(150);

/// Raw access to the base station.
pub trait Wire: Send {
    fn write(&mut self, payload: &[u8]) -> Result<(), TransportError>;
    /// One report, or an empty vector after `timeout_ms`.
    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError>;
}

pub struct Link {
    handle: Handle,
    framing: Framing,
}

impl Link {
    pub fn new(handle: Handle, framing: Framing) -> Self {
        Self { handle, framing }
    }
}

impl Wire for Link {
    fn write(&mut self, payload: &[u8]) -> Result<(), TransportError> {
        let report = self.framing.frame(payload).ok_or_else(|| TransportError("command too long".into()))?;
        self.handle.write(&report).map_err(|e| TransportError(e.to_string()))
    }

    fn read(&mut self, timeout_ms: i32) -> Result<Vec<u8>, TransportError> {
        self.handle.read_timeout(64, timeout_ms).map_err(|e| TransportError(e.to_string()))
    }
}

pub struct ArctisPro<W> {
    wire: W,
}

impl<W: Wire> ArctisPro<W> {
    pub fn new(wire: W) -> Self {
        Self { wire }
    }

    /// First byte of the answer, or `None` if there was no clear answer.
    fn ask(&mut self, question: u8) -> Result<Option<u8>, TransportError> {
        for attempt in 0..TRIES {
            if attempt > 0 {
                std::thread::sleep(BETWEEN_TRIES);
            }
            // Old reports. The system keeps a limited number of them.
            while !self.wire.read(0)?.is_empty() {}
            self.wire.write(&[question, COMMAND])?;
            let answer = self.wire.read(REPLY_MS)?;
            if !answer.is_empty() && self.wire.read(QUIET_MS)?.is_empty() {
                return Ok(Some(answer[0]));
            }
        }
        Ok(None)
    }

    fn set(&mut self, what: u8, value: u8) -> Result<(), TransportError> {
        self.wire.write(&[what, COMMAND, value])?;
        self.wire.write(&[SAVE, COMMAND])
    }
}

impl<W: Wire> Headset for ArctisPro<W> {
    fn info(&self) -> HeadsetInfo {
        HeadsetInfo { sidetone_max: SIDETONE_MAX, auto_off_max: AUTO_OFF_MAX, auto_off_step: AUTO_OFF_STEP }
    }

    fn set_sidetone(&mut self, level: u8) -> Result<(), TransportError> {
        self.set(SET_SIDETONE, level.min(SIDETONE_MAX))
    }

    fn set_auto_off(&mut self, minutes: u16) -> Result<(), TransportError> {
        self.set(SET_AUTO_OFF, (minutes.min(AUTO_OFF_MAX) / AUTO_OFF_STEP) as u8)
    }
}

impl<W: Wire> Driver for ArctisPro<W> {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        Ok(match self.ask(ASK_STATUS)? {
            None => None,
            Some(STATUS_OFF) => Some(Battery { percent: None, state: ChargeState::Disconnected }),
            Some(STATUS_ON) => self.ask(ASK_BATTERY)?.filter(|l| *l <= BATTERY_FULL).map(|l| Battery {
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

    fn headset(&mut self) -> Option<&mut dyn Headset> {
        Some(self)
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
            if !matches!(p, [0x40 | 0x41, ..]) {
                self.set.push(p.to_vec());
                return Ok(());
            }
            let answer = match p {
                [0x41, 0xAA] if self.on => report(&[4, 2]),
                [0x41, 0xAA] => report(&[2]),
                [0x40, 0xAA] => report(&[self.level]),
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

    #[test]
    fn settings_are_limited_and_saved() {
        let mut h = ArctisPro::new(Fake { on: true, level: 4, strays: 0, set: Vec::new(), queue: VecDeque::new() });
        h.set_sidetone(200).unwrap();
        h.set_auto_off(30).unwrap();
        assert_eq!(h.wire.set, [vec![0x39, 0xAA, 9], vec![0x90, 0xAA], vec![0x3C, 0xAA, 3], vec![0x90, 0xAA]]);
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
