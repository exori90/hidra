//! One driver per protocol family. Milestone 2: battery via GET only.

use corsair_proto::bragi::{self, Property, Status};
use corsair_proto::{headset_legacy, nxp, ultralight};

use hidra_core::settings::{Control, Owner, Setting, Settings, Values};
use hidra_core::{Battery, ChargeState, Driver, SharedTransport, TransportError};

// ---------------------------------------------------------------------------
// Bragi
// ---------------------------------------------------------------------------

pub struct BragiDriver {
    transport: SharedTransport,
    target: u8,
    /// A mouse with a cable, whose own settings we offer.
    mouse: bool,
}

/// A device paired to a Bragi receiver.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PairedDevice {
    pub target: u8,
    pub pid: u16,
}

impl BragiDriver {
    pub fn new(transport: SharedTransport, target: u8) -> Self {
        Self { transport, target, mouse: false }
    }

    pub fn for_mouse(self) -> Self {
        Self { mouse: true, ..self }
    }

    pub fn target(&self) -> u8 {
        self.target
    }

    /// GET a property. `Ok(None)` on timeout; the reply's status is returned
    /// as is.
    fn get(&self, prop: Property) -> Result<Option<(Status, Vec<u8>)>, TransportError> {
        let req = bragi::get_request(self.target, prop);
        let reply = self
            .transport
            .lock()
            .map_err(|_| TransportError("transport lock poisoned".into()))?
            .request(&req, &|p| p.get(1) == Some(&bragi::CMD_GET))?;
        Ok(reply.as_deref().and_then(bragi::parse_reply).map(|r| (r.status, r.value.to_vec())))
    }

    fn get_u16(&self, prop: Property) -> Result<Option<u16>, TransportError> {
        Ok(match self.get(prop)? {
            Some((Status::Ok, v)) if v.len() >= 2 => Some(u16::from_le_bytes([v[0], v[1]])),
            _ => None,
        })
    }

    /// Paired devices behind a receiver, from the sub-device bitfield
    /// (property 0x36): bit n set means target 0x08 + n is connected.
    /// The bit-to-target mapping is unverified (docs/plan.md, open questions).
    pub fn paired(&self) -> Result<Vec<PairedDevice>, TransportError> {
        let Some(bits) = self.get_u16(Property::SUBDEVICE_BITFIELD)? else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for bit in 1..8u8 {
            if bits & (1 << bit) == 0 {
                continue;
            }
            let child = BragiDriver::new(self.transport.clone(), bragi::TARGET_SELF + bit);
            if let Some(pid) = child.get_u16(Property::PID)? {
                out.push(PairedDevice { target: child.target, pid });
            }
        }
        Ok(out)
    }
}

impl Driver for BragiDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        // A receiver may answer a battery GET with something other than a
        // level (hsc): retry a few times when the value is out of range.
        let mut level = None;
        for _ in 0..3 {
            match self.get(Property::BATTERY_LEVEL)? {
                None => return Ok(None),
                Some((Status::Ok, v)) if v.len() >= 2 => {
                    let raw = u16::from_le_bytes([v[0], v[1]]);
                    if let Some(p) = bragi::battery_percent(raw) {
                        level = Some(p);
                        break;
                    }
                }
                // Not supported: a wired device without battery.
                Some((Status::NotSupported, _)) => return Ok(None),
                Some(_) => {}
            }
        }
        let state = self.get_u16(Property::BATTERY_STATUS)?.map(bragi::charge_state);
        Ok(match (level, state) {
            (None, None) => None,
            (percent, state) => Some(Battery { percent, state: state.unwrap_or(ChargeState::Unknown(0)) }),
        })
    }

    fn always_on(&self) -> bool {
        self.mouse
    }

    fn settings(&mut self) -> Option<Box<dyn Settings + '_>> {
        if !self.mouse {
            return None;
        }
        let now: Vec<(Property, u16)> = KEPT.iter().filter_map(|p| Some((*p, self.get_u16(*p).ok()??))).filter(|(p, v)| bragi::set_kept_request(self.target, *p, *v).is_some()).collect();
        let fastest = self.get_u16(Property::MAX_POLL_RATE).ok().flatten().filter(|v| (1..=4).contains(v)).unwrap_or(4);
        (!now.is_empty()).then(|| Box::new(Kept { driver: self, now, fastest }) as _)
    }
}

/// Settings the mouse keeps. The polling rate is last: with a new one the mouse
/// disconnects for a moment (omp).
const KEPT: [Property; 3] = [Property::LIFT_OFF, Property::ANGLE_SNAP, Property::POLL_RATE];

struct Kept<'a> {
    driver: &'a BragiDriver,
    /// Those the mouse has and their values.
    now: Vec<(Property, u16)>,
    fastest: u16,
}

/// 1 to 4 stand for 125 to 1000 times a second.
fn hertz(rate: u16) -> u16 {
    1000 >> (4 - rate)
}

fn id(prop: Property) -> &'static str {
    match prop {
        Property::LIFT_OFF => "lift_off",
        Property::ANGLE_SNAP => "angle_snapping",
        _ => "polling_rate",
    }
}

impl Settings for Kept<'_> {
    fn owner(&self) -> Owner {
        Owner::Mouse
    }

    fn list(&self) -> Vec<Setting> {
        let setting = |prop| match prop {
            Property::LIFT_OFF => {
                let heights = [(2, "Low"), (3, "Medium"), (4, "High")].map(|(v, n)| (v, n.to_string()));
                Setting::new(id(prop), "lift-off distance", "How high you can lift the mouse before the pointer stops.", 2, Control::Choice(heights.into()))
            }
            Property::ANGLE_SNAP => Setting::new(id(prop), "angle snapping", "Straightens your movements. Most people leave this off for games.", 0, Control::Choice(vec![(0, "Off".into()), (1, "On".into())])),
            _ => {
                let rates = (1..=self.fastest).map(hertz).map(|hz| (hz, format!("{hz} times a second")));
                Setting::new(id(prop), "polling rate", "How often the mouse reports. It disconnects for a moment when you change this.", 1000, Control::Choice(rates.collect()))
            }
        };
        self.now.iter().map(|(p, _)| setting(*p)).collect()
    }

    fn read(&mut self) -> Result<Values, TransportError> {
        Ok(self.now.iter().map(|&(p, v)| (id(p).into(), if p == Property::POLL_RATE { hertz(v) } else { v })).collect())
    }

    fn set(&mut self, what: &str, value: u16) -> Result<(), TransportError> {
        let (prop, _) = *self.now.iter().find(|(p, _)| id(*p) == what).ok_or_else(|| TransportError(format!("no setting {what}")))?;
        let value = if prop == Property::POLL_RATE { (1..=self.fastest).find(|r| hertz(*r) == value).unwrap_or(0) } else { value };
        let request = bragi::set_kept_request(self.driver.target, prop, value).ok_or_else(|| TransportError(format!("{what} can't be {value}")))?;
        let mut t = self.driver.transport.lock().map_err(|_| TransportError("transport lock poisoned".into()))?;
        let reply = t.request(&request, &|p| p.get(1) == Some(&bragi::CMD_SET))?;
        match reply.as_deref().and_then(bragi::parse_reply).map(|r| r.status) {
            Some(Status::Ok) => Ok(()),
            s => Err(TransportError(format!("the mouse answered {s:?}"))),
        }
    }
}

// ---------------------------------------------------------------------------
// NXP
// ---------------------------------------------------------------------------

pub struct NxpDriver {
    transport: SharedTransport,
}

impl NxpDriver {
    pub fn new(transport: SharedTransport) -> Self {
        Self { transport }
    }
}

impl Driver for NxpDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        let reply = self
            .transport
            .lock()
            .map_err(|_| TransportError("transport lock poisoned".into()))?
            .request(&nxp::get_request(nxp::FIELD_BATTERY), &|p| nxp::is_reply_to(p, nxp::FIELD_BATTERY))?;
        Ok(reply
            .as_deref()
            .and_then(nxp::parse_battery)
            .map(|(pct, state)| Battery { percent: Some(pct), state }))
    }
}

// ---------------------------------------------------------------------------
// SABRE V2 PRO
// ---------------------------------------------------------------------------

/// Expects a transport framed on report 8 both ways.
pub struct UltralightDriver {
    transport: SharedTransport,
    receiver: bool,
}

impl UltralightDriver {
    pub fn new(transport: SharedTransport, receiver: bool) -> Self {
        Self { transport, receiver }
    }

    fn ask(&self, request: [u8; 16]) -> Result<Option<Vec<u8>>, TransportError> {
        let mut t = self.transport.lock().map_err(|_| TransportError("transport lock poisoned".into()))?;
        t.request(&request, &|r| ultralight::is_reply_to(r, &request))
    }
}

impl Driver for UltralightDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        if self.receiver {
            let online = self.ask(ultralight::online_request())?.as_deref().and_then(ultralight::parse_online);
            if online == Some(false) {
                return Ok(Some(Battery { percent: None, state: ChargeState::Disconnected }));
            }
        }
        let reply = self.ask(ultralight::battery_request())?;
        Ok(reply.as_deref().and_then(ultralight::parse_battery).map(|(p, state)| Battery { percent: Some(p), state }))
    }
}

// ---------------------------------------------------------------------------
// Headset legacy (VOID family)
// ---------------------------------------------------------------------------

/// Expects a transport framed on output report 0xC9 / input report 0x64, so
/// the payload is `[0x64]` and the reply payload has the 0x64 stripped.
pub struct HeadsetLegacyDriver {
    transport: SharedTransport,
}

impl HeadsetLegacyDriver {
    pub fn new(transport: SharedTransport) -> Self {
        Self { transport }
    }
}

impl Driver for HeadsetLegacyDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        let reply = self
            .transport
            .lock()
            .map_err(|_| TransportError("transport lock poisoned".into()))?
            .request(&headset_legacy::BATTERY_REQUEST[1..], &|_| true)?;
        let Some(body) = reply else { return Ok(None) };
        let mut full = vec![0x64];
        full.extend_from_slice(&body);
        Ok(headset_legacy::parse_battery(&full).map(|b| Battery { percent: b.percent, state: b.state }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;

    // Replies as observed on the Scimitar RGB Elite (docs/protocol/bragi.md).
    const NOT_SUPPORTED: &[u8] = &[0x00, 0x02, 0x05, 0x00];

    #[test]
    fn wired_bragi_mouse_has_no_battery() {
        let t = FakeTransport::new()
            .on(&[0x08, 0x02, 0x0F], Some(NOT_SUPPORTED))
            .on(&[0x08, 0x02, 0x10], Some(NOT_SUPPORTED));
        let mut d = BragiDriver::new(share(t), bragi::TARGET_SELF);
        assert_eq!(d.battery().unwrap(), None);
    }

    #[test]
    fn settings_the_mouse_keeps() {
        // As our Scimitar answers, but at 500 Hz.
        let t = FakeTransport::new()
            .on(&[0x08, 0x01], Some(&[0x00, 0x01, 0x00]))
            .on(&[0x08, 0x02, 0x01], Some(&[0x00, 0x02, 0x00, 0x03, 0x00]))
            .on(&[0x08, 0x02, 0x96], Some(&[0x00, 0x02, 0x00, 0x04, 0x00]))
            .on(&[0x08, 0x02, 0x06], Some(&[0x00, 0x02, 0x00, 0x02, 0x00]))
            .on(&[0x08, 0x02, 0x07], Some(NOT_SUPPORTED));
        let sent = t.sent.clone();
        let mut d = BragiDriver::new(share(t), bragi::TARGET_SELF);
        assert!(d.settings().is_none());
        let mut d = d.for_mouse();
        let mut s = d.settings().unwrap();
        assert_eq!(s.read().unwrap(), Values::from([("lift_off".into(), 2), ("polling_rate".into(), 500)]));
        assert_eq!(s.list().len(), 2);
        sent.lock().unwrap().clear();
        s.set("polling_rate", 1000).unwrap();
        s.set("lift_off", 4).unwrap();
        assert!(s.set("lift_off", 9).is_err() && s.set("polling_rate", 700).is_err() && s.set("angle_snapping", 1).is_err());
        assert_eq!(*sent.lock().unwrap(), [[0x08, 0x01, 0x01, 0x00, 4, 0], [0x08, 0x01, 0x06, 0x00, 4, 0]]);
    }

    #[test]
    fn wireless_bragi_mouse_discharging() {
        let t = FakeTransport::new()
            .on(&[0x08, 0x02, 0x0F], Some(&[0x00, 0x02, 0x00, 0xDF, 0x02])) // 735
            .on(&[0x08, 0x02, 0x10], Some(&[0x00, 0x02, 0x00, 0x02, 0x00]));
        let mut d = BragiDriver::new(share(t), bragi::TARGET_SELF);
        assert_eq!(d.battery().unwrap(), Some(Battery { percent: Some(73), state: ChargeState::Discharging }));
    }

    #[test]
    fn receiver_out_of_range_level_is_retried() {
        // First answer is a paired-device ID (out of range), so the driver
        // asks again; the fake keeps answering the same, so no level results.
        let t = FakeTransport::new()
            .on(&[0x09, 0x02, 0x0F], Some(&[0x01, 0x02, 0x00, 0x34, 0x12]))
            .on(&[0x09, 0x02, 0x10], Some(&[0x01, 0x02, 0x00, 0x01, 0x00]));
        let shared = share(t);
        let mut d = BragiDriver::new(shared.clone(), 0x09);
        assert_eq!(d.battery().unwrap(), Some(Battery { percent: None, state: ChargeState::Charging }));
    }

    #[test]
    fn device_that_does_not_answer() {
        let t = FakeTransport::new().on(&[0x08, 0x02], None);
        let mut d = BragiDriver::new(share(t), bragi::TARGET_SELF);
        assert_eq!(d.battery().unwrap(), None);
    }

    #[test]
    fn receiver_lists_paired_devices() {
        let t = FakeTransport::new()
            .on(&[0x08, 0x02, 0x36], Some(&[0x00, 0x02, 0x00, 0b0000_0010, 0x00]))
            .on(&[0x09, 0x02, 0x12], Some(&[0x00, 0x02, 0x00, 0xDB, 0x1B]));
        let d = BragiDriver::new(share(t), bragi::TARGET_SELF);
        assert_eq!(d.paired().unwrap(), vec![PairedDevice { target: 0x09, pid: 0x1BDB }]);
    }

    #[test]
    fn nxp_battery() {
        let t = FakeTransport::new().on(&[0x0E, 0x50], Some(&[0x0E, 0x50, 0, 0, 2, 2]));
        let mut d = NxpDriver::new(share(t));
        assert_eq!(d.battery().unwrap(), Some(Battery { percent: Some(30), state: ChargeState::Charging }));
    }

    #[test]
    fn sabre_v2_battery() {
        let t = || FakeTransport::new().on(&[0x04], Some(&[4, 0, 0, 0, 0, 64]));
        let mut d = UltralightDriver::new(share(t().on(&[0x03], Some(&[3, 0, 0, 0, 0, 1]))), true);
        assert_eq!(d.battery().unwrap(), Some(Battery { percent: Some(64), state: ChargeState::Discharging }));
        let mut d = UltralightDriver::new(share(t().on(&[0x03], Some(&[3, 0, 0, 0, 0, 0]))), true);
        assert_eq!(d.battery().unwrap().unwrap().state, ChargeState::Disconnected);
        let mut d = UltralightDriver::new(share(t()), false);
        assert_eq!(d.battery().unwrap().unwrap().percent, Some(64));
    }

    #[test]
    fn void_battery() {
        let t = FakeTransport::new().on(&[0x64], Some(&[0x00, 0x80 | 42, 0xB1, 0x01]));
        let mut d = HeadsetLegacyDriver::new(share(t));
        assert_eq!(d.battery().unwrap(), Some(Battery { percent: Some(42), state: ChargeState::Discharging }));
    }
}
