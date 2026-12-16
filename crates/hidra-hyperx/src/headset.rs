//! HyperX headsets. Reports are written here with their ID, which is often
//! what tells the question. Sources: docs/protocol/hyperx.md.

use std::time::{Duration, Instant};

use hidra_core::{Battery, ChargeState, Driver, Headset, HeadsetInfo, TransportError};
use hidra_hid::raw::Wire;

const REPLY_TIME: Duration = Duration::from_millis(1000);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaks {
    /// Cloud II Wireless, the one HP sells.
    Cloud2,
    /// Cloud III with a cable: only sidetone.
    Cloud3,
    Cloud3S,
    CloudAlpha,
    CloudAlpha2,
    /// Tells its voltage, not a level.
    CloudFlight,
}

const TIMES: &[u16] = &[0, 5, 10, 15, 20, 30, 45, 60, 90];

/// What 3S takes for never.
const NEVER: u16 = 0x7AC0;

/// Millivolts above this only happen while charging.
const CHARGING: u16 = 0x100B;

/// Roughly how full a lithium cell is at some millivolts.
const CURVE: &[(u16, u8)] = &[(3600, 0), (3700, 15), (3750, 35), (3800, 55), (3850, 70), (3900, 80), (3975, 100)];

/// In steps of 5 %, since it is an estimate.
fn percent(millivolts: u16) -> u8 {
    let exact = match CURVE.iter().position(|(mv, _)| millivolts < *mv) {
        Some(0) => 0,
        None => 100,
        Some(i) => {
            let ((v0, p0), (v1, p1)) = (CURVE[i - 1], CURVE[i]);
            u32::from(p0) + u32::from(p1 - p0) * u32::from(millivolts - v0) / u32::from(v1 - v0)
        }
    };
    ((exact + 2) / 5 * 5) as u8
}

impl Speaks {
    /// The report a collection must have to take the commands.
    pub fn report(self) -> u8 {
        match self {
            Self::Cloud2 => 0x06,
            Self::Cloud3 => 0x20,
            Self::Cloud3S => 0x0C,
            Self::CloudAlpha | Self::CloudFlight => 0x21,
            Self::CloudAlpha2 => 0x52,
        }
    }

    fn info(self) -> HeadsetInfo {
        let (sidetone_max, auto_off) = match self {
            Self::Cloud2 => (0, TIMES),
            Self::Cloud3 => (1, &[][..]),
            Self::Cloud3S => (1, TIMES),
            Self::CloudAlpha => (128, TIMES),
            Self::CloudAlpha2 => (20, &[][..]),
            Self::CloudFlight => (0, &[][..]),
        };
        HeadsetInfo { sidetone_max, auto_off: auto_off.to_vec() }
    }

    pub fn features(self) -> Vec<&'static str> {
        let info = self.info();
        let mut f = Vec::new();
        f.extend((self != Self::Cloud3).then_some("battery"));
        f.extend((info.sidetone_max > 0).then_some("sidetone"));
        f.extend((!info.auto_off.is_empty()).then_some("automatic switch-off"));
        f
    }
}

pub struct Cloud<W> {
    speaks: Speaks,
    wire: W,
}

fn some(percent: u8, charging: bool) -> Option<Battery> {
    let state = if charging { ChargeState::Charging } else { ChargeState::Discharging };
    (percent <= 100).then_some(Battery { percent: Some(percent), state })
}

const OFF: Option<Battery> = Some(Battery { percent: None, state: ChargeState::Disconnected });
/// Charging, and it doesn't say how full it is.
const FILLING: Option<Battery> = Some(Battery { percent: None, state: ChargeState::Charging });

impl<W: Wire> Cloud<W> {
    pub fn new(speaks: Speaks, wire: W) -> Self {
        Self { speaks, wire }
    }

    /// Send a question and wait for the report that answers it.
    fn ask(&mut self, question: &[u8], is_reply: impl Fn(&[u8]) -> bool) -> Result<Option<Vec<u8>>, TransportError> {
        while !self.wire.read(0)?.is_empty() {} // old reports
        self.wire.write(question)?;
        let end = Instant::now() + REPLY_TIME;
        loop {
            let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
            if left == 0 {
                return Ok(None);
            }
            let report = self.wire.read(left)?;
            if is_reply(&report) {
                return Ok(Some(report));
            }
        }
    }

    /// The byte at `at` of the answer that starts like the question.
    fn echoed(&mut self, question: &[u8], at: usize) -> Result<Option<u8>, TransportError> {
        let r = self.ask(question, |r| r.starts_with(question) && r.len() > at)?;
        Ok(r.map(|r| r[at]))
    }

    /// Cloud III S: read one value.
    fn value(&mut self, what: u8) -> Result<Option<u8>, TransportError> {
        let r = self.ask(&[0x0C, 2, 3, 1, 0, what], |r| r.len() > 6 && (r[0], r[3], r[5]) == (0x0C, 1, what))?;
        Ok(r.map(|r| r[6]))
    }

    /// Alpha 2: the sound settings, which can only be set all at once.
    fn sound(&mut self) -> Result<Option<[u8; 12]>, TransportError> {
        let r = self.ask(&[0x60, 2], |r| r.starts_with(&[0x61, 2]) && r.len() >= 16)?;
        // Never send back something we don't understand.
        let known = |s: &[u8; 12]| s[4] <= 1 && s[5] <= 20 && (1..=3).contains(&s[11]);
        Ok(r.and_then(|r| r[4..16].try_into().ok()).filter(known))
    }

    fn no(&self) -> Result<(), TransportError> {
        Err(TransportError("the headset doesn't have that setting".into()))
    }
}

impl<W: Wire> Headset for Cloud<W> {
    fn info(&self) -> HeadsetInfo {
        self.speaks.info()
    }

    fn set_sidetone(&mut self, level: u8) -> Result<(), TransportError> {
        let level = level.min(self.info().sidetone_max);
        let on = u8::from(level > 0);
        match self.speaks {
            Speaks::Cloud2 | Speaks::CloudFlight => self.no(),
            Speaks::Cloud3 => self.wire.feature(&[0x20, 0x86, on]),
            Speaks::Cloud3S => self.wire.write(&[0x0C, 2, 3, 0, 0, 0x0D, on]),
            Speaks::CloudAlpha => {
                self.wire.write(&[0x21, 0xBB, 0x10, on])?;
                if level > 0 { self.wire.write(&[0x21, 0xBB, 0x11, level]) } else { Ok(()) }
            }
            Speaks::CloudAlpha2 => {
                let mut sound = self.sound()?.ok_or_else(|| TransportError("the headset's sound settings are unknown".into()))?;
                sound[4] = on;
                if level > 0 {
                    sound[5] = level;
                }
                self.wire.write(&[&[0x60, 1], &sound[..]].concat())
            }
        }
    }

    fn set_auto_off(&mut self, minutes: u16) -> Result<(), TransportError> {
        let minutes = self.info().nearest_auto_off(minutes).1;
        match self.speaks {
            Speaks::Cloud2 => self.wire.write(&[0x06, 0xFF, 0xBB, 0x22, minutes as u8]),
            Speaks::CloudAlpha => self.wire.write(&[0x21, 0xBB, 0x12, minutes as u8]),
            Speaks::Cloud3S => {
                let [high, low] = if minutes == 0 { NEVER } else { minutes * 60 }.to_be_bytes();
                self.wire.write(&[0x0C, 2, 3, 0, 0, 0x4A, high, low])
            }
            Speaks::Cloud3 | Speaks::CloudAlpha2 | Speaks::CloudFlight => self.no(),
        }
    }
}

impl<W: Wire> Driver for Cloud<W> {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        Ok(match self.speaks {
            Speaks::Cloud3 => None,
            Speaks::Cloud2 => {
                let Some(level) = self.echoed(&[0x06, 0xFF, 0xBB, 2], 7)? else { return Ok(None) };
                let charging = self.echoed(&[0x06, 0xFF, 0xBB, 3], 4)? == Some(1);
                some(level, charging)
            }
            Speaks::Cloud3S => {
                let Some(link) = self.value(0x02)? else { return Ok(None) };
                if link != 2 {
                    return Ok(OFF);
                }
                let Some(level) = self.value(0x06)? else { return Ok(None) };
                if level > 100 {
                    return Ok(OFF);
                }
                let charging = self.value(0x48)? == Some(1);
                some(level, charging)
            }
            Speaks::CloudAlpha => {
                let Some(off) = self.echoed(&[0x21, 0xBB, 3], 3)? else { return Ok(None) };
                if off == 1 {
                    return Ok(OFF);
                }
                if self.echoed(&[0x21, 0xBB, 0x0C], 3)? == Some(1) {
                    return Ok(FILLING);
                }
                self.echoed(&[0x21, 0xBB, 0x0B], 3)?.and_then(|level| some(level, false))
            }
            Speaks::CloudAlpha2 => {
                let Some(link) = self.ask(&[0x52, 1], |r| r.starts_with(&[0x53, 1]) && r.len() > 2)? else { return Ok(None) };
                if link[2] == 0 {
                    return Ok(OFF);
                }
                let r = self.ask(&[0x50, 2], |r| r.starts_with(&[0x51, 2]) && r.len() > 3)?;
                r.and_then(|r| some(r[2], r[3] == 1))
            }
            Speaks::CloudFlight => {
                let r = self.ask(&[0x21, 0xFF, 5], |r| r.starts_with(&[0x21, 0xFF, 5]) && r.len() > 4)?;
                match r.map(|r| u16::from_be_bytes([r[3], r[4]])) {
                    Some(mv) if mv > CHARGING => FILLING,
                    // Less than a cell can have while it works.
                    Some(mv) if mv >= 3000 => some(percent(mv), false),
                    _ => None,
                }
            }
        })
    }

    fn battery_step(&self) -> u8 {
        if self.speaks == Speaks::CloudFlight { 5 } else { 1 }
    }

    fn always_on(&self) -> bool {
        self.speaks == Speaks::Cloud3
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

    /// Answers each question it knows with one report, after an unrelated one.
    #[derive(Default)]
    struct Fake {
        sent: Vec<Vec<u8>>,
        answers: Vec<(Vec<u8>, Vec<u8>)>,
        queue: VecDeque<Vec<u8>>,
    }

    impl Wire for Fake {
        fn write(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.sent.push(r.to_vec());
            if let Some((_, a)) = self.answers.iter().find(|(q, _)| q == r) {
                let mut a = a.clone();
                a.resize(64, 0);
                self.queue.extend([vec![0xFF, 1, 2], a]);
            }
            Ok(())
        }

        fn feature(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.sent.push([&[0xFE], r].concat());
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

    fn cloud(speaks: Speaks, answers: &[(&[u8], &[u8])]) -> Cloud<Fake> {
        let answers = answers.iter().map(|(q, a)| (q.to_vec(), a.to_vec())).collect();
        Cloud::new(speaks, Fake { answers, ..Fake::default() })
    }

    fn battery(speaks: Speaks, answers: &[(&[u8], &[u8])]) -> Option<Battery> {
        cloud(speaks, answers).battery().unwrap()
    }

    #[test]
    fn cloud_2() {
        let level: (&[u8], &[u8]) = (&[6, 0xFF, 0xBB, 2], &[6, 0xFF, 0xBB, 2, 0, 0x0F, 0x10, 80]);
        let charging = |on| (&[6, 0xFF, 0xBB, 3][..], [6, 0xFF, 0xBB, 3, on]);
        assert_eq!(battery(Speaks::Cloud2, &[level, (charging(0).0, &charging(0).1)]), some(80, false));
        assert_eq!(battery(Speaks::Cloud2, &[level, (charging(1).0, &charging(1).1)]), some(80, true));
        assert_eq!(battery(Speaks::Cloud2, &[]), None);
    }

    #[test]
    fn cloud_3s() {
        let q = |what| vec![0x0C, 2, 3, 1, 0, what];
        let a = |what, v| vec![0x0C, 2, 3, 1, 0, what, v];
        let run = |link, level, charging| {
            let all = [(q(2), a(2, link)), (q(6), a(6, level)), (q(0x48), a(0x48, charging))];
            battery(Speaks::Cloud3S, &all.iter().map(|(q, a)| (&q[..], &a[..])).collect::<Vec<_>>())
        };
        assert_eq!((run(2, 70, 0), run(2, 70, 1), run(1, 70, 0), run(2, 255, 0)), (some(70, false), some(70, true), OFF, OFF));
    }

    #[test]
    fn cloud_alpha() {
        let run = |off, charging, level| {
            let all: [(&[u8], &[u8]); 3] = [
                (&[0x21, 0xBB, 3], &[0x21, 0xBB, 3, off]),
                (&[0x21, 0xBB, 0x0C], &[0x21, 0xBB, 0x0C, charging]),
                (&[0x21, 0xBB, 0x0B], &[0x21, 0xBB, 0x0B, level]),
            ];
            battery(Speaks::CloudAlpha, &all)
        };
        assert_eq!((run(2, 0, 64), run(1, 0, 64), run(2, 1, 64), run(2, 0, 200)), (some(64, false), OFF, FILLING, None));
    }

    #[test]
    fn cloud_alpha_2() {
        let run = |link, charging| battery(Speaks::CloudAlpha2, &[(&[0x52, 1], &[0x53, 1, link]), (&[0x50, 2], &[0x51, 2, 42, charging])]);
        assert_eq!((run(1, 0), run(1, 1), run(0, 0)), (some(42, false), some(42, true), OFF));
    }

    #[test]
    fn cloud_flight() {
        let run = |mv: u16| battery(Speaks::CloudFlight, &[(&[0x21, 0xFF, 5], &[0x21, 0xFF, 5, (mv >> 8) as u8, mv as u8])]);
        assert_eq!((run(3800), run(4200), run(4000), run(3300), run(0)), (some(55, false), FILLING, some(100, false), some(0, false), None));
        assert!((3000..4200).map(percent).collect::<Vec<_>>().is_sorted());
    }

    #[test]
    fn settings() {
        let sent = |speaks, sidetone: u8, minutes: u16| {
            let mut c = cloud(speaks, &[]);
            let _ = c.set_sidetone(sidetone);
            let _ = c.set_auto_off(minutes);
            c.wire.sent
        };
        assert_eq!(sent(Speaks::Cloud2, 1, 25), [[6, 0xFF, 0xBB, 0x22, 20]]);
        assert_eq!(sent(Speaks::Cloud3, 9, 25), [[0xFE, 0x20, 0x86, 1]]);
        assert_eq!(sent(Speaks::Cloud3S, 0, 0), [vec![0x0C, 2, 3, 0, 0, 0x0D, 0], vec![0x0C, 2, 3, 0, 0, 0x4A, 0x7A, 0xC0]]);
        assert_eq!(sent(Speaks::Cloud3S, 1, 30)[1][5..], [0x4A, 0x07, 0x08]);
        assert_eq!(sent(Speaks::CloudAlpha, 50, 5), [[0x21, 0xBB, 0x10, 1], [0x21, 0xBB, 0x11, 50], [0x21, 0xBB, 0x12, 5]]);
        assert_eq!(sent(Speaks::CloudAlpha, 0, 0), [[0x21, 0xBB, 0x10, 0], [0x21, 0xBB, 0x12, 0]]);
        assert!(sent(Speaks::CloudFlight, 1, 1).is_empty());
    }

    #[test]
    fn alpha_2_changes_only_the_sidetone() {
        let sound = [9, 8, 7, 6, 0, 3, 5, 4, 0x80, 2, 1, 3];
        let run = |sound: &[u8], level| {
            let answer = [&[0x61, 2, 0, 0], sound].concat();
            let mut c = cloud(Speaks::CloudAlpha2, &[(&[0x60, 2], &answer)]);
            c.set_sidetone(level).map(|()| c.wire.sent.pop().unwrap())
        };
        assert_eq!(run(&sound, 99).unwrap(), [0x60, 1, 9, 8, 7, 6, 1, 20, 5, 4, 0x80, 2, 1, 3]);
        assert_eq!(run(&sound, 0).unwrap(), [0x60, 1, 9, 8, 7, 6, 0, 3, 5, 4, 0x80, 2, 1, 3]);
        assert!(run(&[0; 12], 5).is_err(), "unknown settings are not sent back");
    }

    #[test]
    fn only_what_the_headset_has() {
        assert!(cloud(Speaks::CloudFlight, &[]).headset().is_none());
        assert!(cloud(Speaks::Cloud3, &[]).always_on());
        assert_eq!(Speaks::Cloud3.features(), ["sidetone"]);
        assert_eq!(Speaks::CloudAlpha2.features(), ["battery", "sidetone"]);
    }
}
