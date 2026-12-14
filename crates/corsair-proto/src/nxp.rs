//! NXP protocol: GET field requests (docs/protocol/nxp.md). GET only.

use crate::battery::ChargeState;

pub const CMD_GET: u8 = 0x0E;
pub const FIELD_IDENT: u8 = 0x01;
pub const FIELD_BATTERY: u8 = 0x50;

/// Payload of a GET field request.
pub fn get_request(field: u8) -> [u8; 2] {
    [CMD_GET, field]
}

/// Does `reply` answer a GET of `field`?
pub fn is_reply_to(reply: &[u8], field: u8) -> bool {
    reply.get(..2) == Some(&[CMD_GET, field][..])
}

const LEVELS: [u8; 5] = [0, 15, 30, 50, 100];

/// Parse a battery reply: byte 4 = level index, byte 5 = status
/// (1 discharging, 2 charging, 3 full: 1 and 2 swapped compared with Bragi).
pub fn parse_battery(reply: &[u8]) -> Option<(u8, ChargeState)> {
    if !is_reply_to(reply, FIELD_BATTERY) {
        return None;
    }
    let level = *LEVELS.get(*reply.get(4)? as usize)?;
    let state = match *reply.get(5)? {
        1 => ChargeState::Discharging,
        2 => ChargeState::Charging,
        3 => ChargeState::Full,
        o => ChargeState::Unknown(o),
    };
    Some((level, state))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery() {
        assert_eq!(parse_battery(&[0x0E, 0x50, 0, 0, 3, 1]), Some((50, ChargeState::Discharging)));
        assert_eq!(parse_battery(&[0x0E, 0x50, 0, 0, 4, 2]), Some((100, ChargeState::Charging)));
        assert_eq!(parse_battery(&[0x0E, 0x50, 0, 0, 9, 2]), None);
        assert_eq!(parse_battery(&[0x0E, 0x01, 0, 0, 1, 2]), None);
    }
}
