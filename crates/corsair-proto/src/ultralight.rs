//! The SABRE V2 PRO family (docs/protocol/ultralight.md). Only the two reads are
//! here: every write changes what the mouse has stored.

use hidra_core::ChargeState;

/// The report both ways. A packet is 16 bytes after it, the last a checksum.
pub const REPORT: u8 = 0x08;
const GET_ONLINE: u8 = 0x03;
const GET_BATTERY: u8 = 0x04;

/// All bytes together, the report number included, make 0x55.
fn request(command: u8) -> [u8; 16] {
    let mut p = [0; 16];
    p[0] = command;
    p[15] = 0x55u8.wrapping_sub(REPORT).wrapping_sub(command);
    p
}

/// Asks the receiver whether the mouse is there.
pub fn online_request() -> [u8; 16] {
    request(GET_ONLINE)
}

pub fn battery_request() -> [u8; 16] {
    request(GET_BATTERY)
}

pub fn is_reply_to(reply: &[u8], request: &[u8]) -> bool {
    !reply.is_empty() && reply.first() == request.first()
}

/// `None` if the reply says neither yes nor no.
pub fn parse_online(reply: &[u8]) -> Option<bool> {
    match (reply.first()?, reply.get(5)?) {
        (&GET_ONLINE, 0) => Some(false),
        (&GET_ONLINE, 1) => Some(true),
        _ => None,
    }
}

/// Percent. Whether it is charging is not known; where the reply would say it
/// either.
pub fn parse_battery(reply: &[u8]) -> Option<(u8, ChargeState)> {
    let percent = *reply.get(5).filter(|p| reply[0] == GET_BATTERY && **p <= 100)?;
    Some((percent, ChargeState::Discharging))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packets() {
        assert_eq!((battery_request()[0], battery_request()[15]), (0x04, 0x49));
        assert_eq!((online_request()[0], online_request()[15]), (0x03, 0x4A));
        assert_eq!(parse_battery(&[4, 0, 0, 0, 0, 87]), Some((87, ChargeState::Discharging)));
        assert_eq!(parse_battery(&[4, 0, 0, 0, 0, 200]), None);
        assert_eq!(parse_battery(&[3, 0, 0, 0, 0, 1]), None);
        assert_eq!(parse_battery(&[]), None);
        assert_eq!(parse_online(&[3, 0, 0, 0, 0, 1]), Some(true));
    }
}
