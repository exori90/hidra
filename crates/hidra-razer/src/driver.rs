//! Batteries.

use std::sync::atomic::Ordering;
use std::sync::Arc;

use hidra_core::{Battery, ChargeState, Driver, TransportError};
use hidra_hid::{Change, Notify};

use crate::control::Parts;
use crate::proto::{command, Fail};

const OFF: Battery = Battery { percent: None, state: ChargeState::Disconnected };

fn read(p: &Parts) -> Result<Battery, Fail> {
    let m = p.about;
    let level = p.link.call(m.id, command::BATTERY, 2, &[])?[1];
    // Some receivers answer for a mouse that is off.
    if level == 0 && m.wireless {
        return Ok(OFF);
    }
    let percent = (u16::from(level) * 100).div_ceil(255) as u8;
    let charging = m.charging && p.link.call(m.id, command::CHARGING, 2, &[])?[1] == 1;
    let state = match (charging, percent) {
        (true, 100) => ChargeState::Full,
        (true, _) => ChargeState::Charging,
        _ => ChargeState::Discharging,
    };
    Ok(Battery { percent: Some(percent), state })
}

pub struct RazerDriver {
    pub parts: Arc<Parts>,
    pub notify: Notify,
    pub was_off: bool,
}

impl Driver for RazerDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        let p = &self.parts;
        if !p.about.battery {
            return if p.link.is_gone() { Err(TransportError("unplugged".into())) } else { Ok(None) };
        }
        let b = match read(p) {
            Ok(b) => b,
            Err(Fail::Away) => OFF,
            Err(Fail::Refused) => return Ok(None),
            Err(e) => return Err(e.into()),
        };
        // One that was switched on again has forgotten what we set.
        let off = b == OFF;
        if std::mem::replace(&mut self.was_off, off) && !off {
            p.lost.store(true, Ordering::SeqCst);
            (self.notify)(Change::Woke);
        }
        Ok(Some(b))
    }

    fn always_on(&self) -> bool {
        !self.parts.about.battery
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::Fake;
    use crate::models::Model;
    use std::sync::Mutex;

    fn battery(pid: u16, level: u8, charging: u8) -> (Option<u8>, ChargeState) {
        let fake = Fake::default().on(command::BATTERY, &[], &[0, level]).on(command::CHARGING, &[], &[0, charging]);
        let b = read(&Parts::read(fake.link(), Model::find(pid).unwrap(), false).unwrap()).unwrap();
        (b.percent, b.state)
    }

    #[test]
    fn levels() {
        use ChargeState::*;
        assert_eq!(battery(0x00AB, 128, 0), (Some(51), Discharging));
        assert_eq!(battery(0x00AB, 1, 0), (Some(1), Discharging));
        assert_eq!(battery(0x00AA, 200, 1), (Some(79), Charging));
        assert_eq!(battery(0x00AA, 255, 1), (Some(100), Full));
        assert_eq!(battery(0x00AB, 0, 0), (None, Disconnected));
        // Batteries you change: never asked whether it charges.
        assert_eq!(battery(0x0083, 255, 1), (Some(100), Discharging));
    }

    #[test]
    fn switching_on_again() {
        let fake = Fake::default().on(command::BATTERY, &[], &[0, 128]);
        let asleep = Arc::clone(&fake.asleep);
        let parts = Arc::new(Parts::read(fake.link(), Model::find(0x0083).unwrap(), false).unwrap());
        let woke = Arc::new(Mutex::new(0));
        let w = Arc::clone(&woke);
        let mut d = RazerDriver { parts: Arc::clone(&parts), notify: Arc::new(move |_| *w.lock().unwrap() += 1), was_off: false };
        asleep.store(true, Ordering::SeqCst);
        assert_eq!(d.battery().unwrap(), Some(OFF));
        asleep.store(false, Ordering::SeqCst);
        assert_eq!(d.battery().unwrap().unwrap().percent, Some(51));
        assert_eq!((*woke.lock().unwrap(), parts.lost.load(Ordering::SeqCst)), (1, true));
    }
}
