//! VOID-family headset protocol (docs/protocol/headset-legacy.md).
//! The first byte of a request is the HID report ID and also the command.

use crate::battery::ChargeState;

/// Battery request: report ID 0xC9, then 0x64.
pub const BATTERY_REQUEST: [u8; 2] = [0xC9, 0x64];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    pub percent: Option<u8>,
    pub state: ChargeState,
    pub mic_up: bool,
}

/// Parse the 5-byte battery reply `[0x64, 0x00, level|mic, 0xB1, status]`.
pub fn parse_battery(reply: &[u8]) -> Option<Battery> {
    let r = reply.get(..5)?;
    if r[0] != 0x64 {
        return None;
    }
    let mic_up = r[2] & 0x80 != 0;
    let level = r[2] & 0x7F;
    let state = match r[4] {
        0 => ChargeState::Disconnected,
        1 | 2 => ChargeState::Discharging,
        4 | 5 => ChargeState::Charging,
        o => ChargeState::Unknown(o),
    };
    let percent = (state != ChargeState::Disconnected && level <= 100).then_some(level);
    Some(Battery { percent, state, mic_up })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery() {
        let b = parse_battery(&[0x64, 0x00, 0x80 | 55, 0xB1, 1]).unwrap();
        assert_eq!(b, Battery { percent: Some(55), state: ChargeState::Discharging, mic_up: true });
        let b = parse_battery(&[0x64, 0x00, 30, 0xB1, 0]).unwrap();
        assert_eq!(b.percent, None);
        assert_eq!(b.state, ChargeState::Disconnected);
    }
}
