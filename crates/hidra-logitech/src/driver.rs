//! Batteries, and what can be set on a headset.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use hidra_core::{Battery, ChargeState, Driver, Headset, HeadsetInfo, TransportError};
use hidra_hid::{Change, Notify};

use crate::control::Parts;
use crate::hidpp::{be16, feature, Fail, Link};

/// Cell voltage in millivolts and the charge it stands for.
const CHARGE: [(u16, u8); 13] =
    [(4186, 100), (4067, 90), (3989, 80), (3922, 70), (3859, 60), (3811, 50), (3778, 40), (3751, 30), (3717, 20), (3671, 10), (3646, 5), (3579, 2), (3500, 0)];

const SIDETONE_MAX: u8 = 100;
/// Minutes until a headset switches itself off.
const AUTO_OFF: [u16; 10] = [0, 1, 2, 5, 10, 15, 30, 45, 60, 90];

fn percent(mv: u16) -> u8 {
    let Some(i) = CHARGE.iter().position(|(v, _)| mv >= *v) else { return 0 };
    if i == 0 {
        return 100;
    }
    let ((high, more), (low, less)) = (CHARGE[i - 1], CHARGE[i]);
    less + (u32::from(mv - low) * u32::from(more - less) / u32::from(high - low)) as u8
}

const OFF: Battery = Battery { percent: None, state: ChargeState::Disconnected };

fn read(link: &Link) -> Result<Option<Battery>, Fail> {
    if link.has(feature::UNIFIED_BATTERY)? {
        let r = link.call(feature::UNIFIED_BATTERY, 1, &[])?;
        // Some devices only know four levels.
        let level = match r[1] {
            l if l & 8 != 0 => 100,
            l if l & 4 != 0 => 50,
            l if l & 2 != 0 => 20,
            _ => 5,
        };
        let state = match r[2] {
            0 => ChargeState::Discharging,
            1 | 2 | 4 => ChargeState::Charging,
            3 => ChargeState::Full,
            s => ChargeState::Unknown(s),
        };
        return Ok(Some(Battery { percent: Some(if r[0] == 0 { level } else { r[0].min(100) }), state }));
    }
    if link.has(feature::BATTERY)? {
        let r = link.call(feature::BATTERY, 0, &[])?;
        let state = match r[2] {
            0 => ChargeState::Discharging,
            1 | 2 | 4 => ChargeState::Charging,
            3 => ChargeState::Full,
            s => ChargeState::Unknown(s),
        };
        // While it charges many don't know the level and say 0.
        return Ok(Some(Battery { percent: Some(r[0]).filter(|p| (1..=100).contains(p)), state }));
    }
    if link.has(feature::VOLTAGE)? {
        let r = link.call(feature::VOLTAGE, 0, &[])?;
        let state = if r[2] & 0x80 == 0 { ChargeState::Discharging } else { ChargeState::Charging };
        return Ok(Some(Battery { percent: Some(percent(be16(&r))), state }));
    }
    if link.has(feature::HEADSET_BATTERY)? {
        let r = match link.call(feature::HEADSET_BATTERY, 0, &[]) {
            Err(Fail::Refused(_)) => return Ok(Some(OFF)),
            r => r?,
        };
        if r[2] & 1 == 0 {
            return Ok(Some(OFF));
        }
        let state = if r[2] & 2 == 0 { ChargeState::Discharging } else { ChargeState::Charging };
        return Ok(Some(Battery { percent: Some(percent(be16(&r))), state }));
    }
    Ok(None)
}

pub struct HidppDriver {
    parts: Arc<Parts>,
    notify: Notify,
    headset: Option<HeadsetInfo>,
    has_battery: bool,
    was_off: bool,
}

impl HidppDriver {
    pub fn new(parts: Arc<Parts>, headset: bool, notify: Notify) -> Result<Self, Fail> {
        let link = &parts.link;
        let switches_off = link.has(feature::HEADSET_BATTERY)?;
        let info = HeadsetInfo { sidetone_max: if link.has(feature::SIDETONE)? { SIDETONE_MAX } else { 0 }, auto_off: if switches_off { AUTO_OFF.to_vec() } else { Vec::new() } };
        let has_battery = switches_off || link.has(feature::UNIFIED_BATTERY)? || link.has(feature::BATTERY)? || link.has(feature::VOLTAGE)?;
        let headset = Some(info).filter(|i| headset && *i != HeadsetInfo { sidetone_max: 0, auto_off: Vec::new() });
        Ok(Self { parts, notify, headset, has_battery, was_off: false })
    }
}

impl Driver for HidppDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        if !self.has_battery {
            return match self.parts.link.hub.is_gone() {
                true => Err(TransportError("unplugged".into())),
                false => Ok(None),
            };
        }
        let b = match read(&self.parts.link) {
            Ok(b) => b,
            Err(Fail::Away | Fail::Unpaired) => Some(OFF),
            // It may not have looked yet, such as right after it woke up.
            Err(Fail::Refused(_)) => None,
            Err(e) => return Err(e.into()),
        };
        // A headset that was switched on again has forgotten its lights.
        let off = b == Some(OFF);
        if std::mem::replace(&mut self.was_off, off) && !off {
            self.parts.lost.store(true, Ordering::SeqCst);
            (self.notify)(Change::Woke);
        }
        Ok(b)
    }

    fn always_on(&self) -> bool {
        !self.has_battery
    }

    fn headset(&mut self) -> Option<&mut dyn Headset> {
        match self.headset {
            Some(_) => Some(self),
            None => None,
        }
    }
}

impl Headset for HidppDriver {
    fn info(&self) -> HeadsetInfo {
        self.headset.clone().unwrap_or(HeadsetInfo { sidetone_max: 0, auto_off: Vec::new() })
    }

    fn set_sidetone(&mut self, level: u8) -> Result<(), TransportError> {
        self.parts.link.call(feature::SIDETONE, 1, &[level.min(SIDETONE_MAX)])?;
        Ok(())
    }

    fn set_auto_off(&mut self, minutes: u16) -> Result<(), TransportError> {
        let minutes = self.info().nearest_auto_off(minutes).1;
        self.parts.link.call(feature::HEADSET_BATTERY, 2, &[minutes as u8])?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;
    use hidra_core::model::Kind;
    use std::sync::Mutex;

    fn battery(id: u16, function: u8, answer: &[u8]) -> Option<(Option<u8>, ChargeState)> {
        read(&Fake::default().on(id, function, &[], answer).link()).unwrap().map(|b| (b.percent, b.state))
    }

    #[test]
    fn every_kind_of_battery() {
        use ChargeState::*;
        assert_eq!(battery(feature::UNIFIED_BATTERY, 1, &[63, 4, 0]), Some((Some(63), Discharging)));
        assert_eq!(battery(feature::UNIFIED_BATTERY, 1, &[0, 2, 1]), Some((Some(20), Charging)));
        assert_eq!(battery(feature::BATTERY, 0, &[70, 50, 0]), Some((Some(70), Discharging)));
        assert_eq!(battery(feature::BATTERY, 0, &[0, 0, 1]), Some((None, Charging)));
        assert_eq!(battery(feature::VOLTAGE, 0, &[0x0E, 0xE3, 0x80]), Some((Some(50), Charging)));
        assert_eq!(battery(feature::HEADSET_BATTERY, 0, &[0x0F, 0x52, 1]), Some((Some(70), Discharging)));
        assert_eq!(battery(feature::HEADSET_BATTERY, 0, &[0, 0, 0]), Some((None, Disconnected)));
        assert_eq!(battery(feature::HEADSET_BATTERY, 5, &[]), Some((None, Disconnected)));
        assert_eq!(battery(feature::DPI, 5, &[]), None);
        assert_eq!((percent(5000), percent(4126), percent(3000)), (100, 94, 0));
    }

    #[test]
    fn headset_settings_and_switching_on() {
        let fake = Fake::default().on(feature::HEADSET_BATTERY, 0, &[], &[0x0F, 0x52, 1]).takes(feature::HEADSET_BATTERY, &[2]).takes(feature::SIDETONE, &[1]);
        let (log, asleep) = (Arc::clone(&fake.log), Arc::clone(&fake.asleep));
        let parts = Arc::new(Parts::read(fake.link(), Kind::Headset).unwrap());
        let woke = Arc::new(Mutex::new(0));
        let w = Arc::clone(&woke);
        let mut d = HidppDriver::new(parts, true, Arc::new(move |_| *w.lock().unwrap() += 1)).unwrap();
        let h = d.headset().unwrap();
        h.set_sidetone(200).unwrap();
        h.set_auto_off(40).unwrap();
        assert_eq!(log.lock().unwrap().iter().map(|l| (l.1, l.2[0])).collect::<Vec<_>>(), [(1, 100), (2, 30)]);
        assert!(!d.always_on());
        d.battery().unwrap();
        asleep.store(true, Ordering::SeqCst);
        assert_eq!(d.battery().unwrap(), Some(OFF));
        assert_eq!(*woke.lock().unwrap(), 0);
        asleep.store(false, Ordering::SeqCst);
        assert_eq!(d.battery().unwrap().unwrap().percent, Some(70));
        assert_eq!(*woke.lock().unwrap(), 1);
    }
}
