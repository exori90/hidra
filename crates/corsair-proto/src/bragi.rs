//! Bragi protocol: GET requests and reply parsing (docs/protocol/bragi.md).
//!
//! Only GET is implemented. SET, handle and data commands are added in the
//! milestone that needs them, behind the software-mode guard.

use crate::battery::ChargeState;

/// Target byte for the device the handle belongs to (a receiver itself when
/// talking to a receiver).
pub const TARGET_SELF: u8 = 0x08;

/// Target byte for paired device `slot` (0-based) behind a receiver.
pub const fn target_paired(slot: u8) -> u8 {
    TARGET_SELF + 1 + slot
}

pub const CMD_GET: u8 = 0x02;

/// A Bragi property number (16-bit, little endian on the wire).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Property(pub u16);

impl Property {
    pub const POLL_RATE: Self = Self(0x01);
    pub const BRIGHTNESS: Self = Self(0x02);
    pub const MODE: Self = Self(0x03);
    pub const ANGLE_SNAP: Self = Self(0x07);
    pub const SLEEP_ENABLE: Self = Self(0x0D);
    pub const SLEEP_TIMEOUT: Self = Self(0x0E);
    pub const BATTERY_LEVEL: Self = Self(0x0F);
    pub const BATTERY_STATUS: Self = Self(0x10);
    pub const VID: Self = Self(0x11);
    pub const PID: Self = Self(0x12);
    pub const APP_FIRMWARE: Self = Self(0x13);
    pub const BOOTLOADER_FIRMWARE: Self = Self(0x14);
    pub const RADIO_APP_FIRMWARE: Self = Self(0x15);
    pub const RADIO_BOOTLOADER_FIRMWARE: Self = Self(0x16);
    pub const DPI_INDEX: Self = Self(0x1E);
    pub const DPI_MASK: Self = Self(0x1F);
    pub const DPI_X: Self = Self(0x21);
    pub const DPI_Y: Self = Self(0x22);
    pub const SUBDEVICE_BITFIELD: Self = Self(0x36);
    pub const HW_LAYOUT: Self = Self(0x41);

    pub fn name(self) -> &'static str {
        match self.0 {
            0x01 => "poll rate",
            0x02 => "brightness",
            0x03 => "mode",
            0x07 => "angle snap",
            0x0D => "sleep enable",
            0x0E => "sleep timeout",
            0x0F => "battery level",
            0x10 => "battery status",
            0x11 => "VID",
            0x12 => "PID",
            0x13 => "app firmware",
            0x14 => "bootloader firmware",
            0x15 => "radio app firmware",
            0x16 => "radio bootloader firmware",
            0x1E => "DPI index",
            0x1F => "DPI mask",
            0x21 => "DPI X",
            0x22 => "DPI Y",
            0x36 => "sub-device bitfield",
            0x41 => "hardware layout",
            _ => "unknown",
        }
    }
}

/// Payload of a GET request: `[target, 0x02, prop_lo, prop_hi]`.
pub fn get_request(target: u8, prop: Property) -> [u8; 4] {
    let [lo, hi] = prop.0.to_le_bytes();
    [target, CMD_GET, lo, hi]
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    Ok,
    NotSupported,
    WriteRefused,
    Other(u8),
}

impl From<u8> for Status {
    fn from(b: u8) -> Self {
        match b {
            0x00 => Self::Ok,
            0x05 => Self::NotSupported,
            0x09 => Self::WriteRefused,
            o => Self::Other(o),
        }
    }
}

/// A parsed reply. `first` is byte 0 (target echo, or relay flag on
/// report-02/01 devices; its exact meaning is still open, see plan.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Reply<'a> {
    pub first: u8,
    pub command: u8,
    pub status: Status,
    pub value: &'a [u8],
}

impl Reply<'_> {
    pub fn u16(&self) -> Option<u16> {
        Some(u16::from_le_bytes(self.value.get(..2)?.try_into().ok()?))
    }

    pub fn u32(&self) -> Option<u32> {
        Some(u32::from_le_bytes(self.value.get(..4)?.try_into().ok()?))
    }
}

/// Parse a reply payload (report ID already removed).
pub fn parse_reply(payload: &[u8]) -> Option<Reply<'_>> {
    let (&first, rest) = payload.split_first()?;
    let (&command, rest) = rest.split_first()?;
    let (&status, value) = rest.split_first()?;
    Some(Reply { first, command, status: status.into(), value })
}

/// Battery level property value (0..=1000) to percent.
pub fn battery_percent(raw: u16) -> Option<u8> {
    (raw <= 1000).then_some((raw / 10) as u8)
}

/// Battery status property value.
pub fn charge_state(raw: u16) -> ChargeState {
    match raw {
        1 => ChargeState::Charging,
        2 => ChargeState::Discharging,
        3 => ChargeState::Full,
        o => ChargeState::Unknown(o as u8),
    }
}

/// Mode property value.
pub fn mode_name(raw: u16) -> &'static str {
    match raw {
        1 => "hardware",
        2 | 6 => "software",
        _ => "unknown",
    }
}

/// Firmware version from properties 0x13..0x16: four bytes, rendered the way
/// the reply carries them (major.minor.patch-build is still to be confirmed).
pub fn firmware_string(value: &[u8]) -> String {
    match value.get(..4) {
        Some(v) => format!("{}.{}.{}.{}", v[0], v[1], v[2], v[3]),
        None => "?".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn get_request_bytes() {
        assert_eq!(get_request(TARGET_SELF, Property::BATTERY_LEVEL), [0x08, 0x02, 0x0F, 0x00]);
        assert_eq!(get_request(target_paired(0), Property::VID), [0x09, 0x02, 0x11, 0x00]);
    }

    #[test]
    fn parse_vid_reply() {
        let r = parse_reply(&[0x00, 0x02, 0x00, 0x1C, 0x1B, 0, 0]).unwrap();
        assert_eq!(r.command, CMD_GET);
        assert_eq!(r.status, Status::Ok);
        assert_eq!(r.u16(), Some(0x1B1C));
    }

    #[test]
    fn not_supported() {
        let r = parse_reply(&[0x00, 0x02, 0x05, 0, 0]).unwrap();
        assert_eq!(r.status, Status::NotSupported);
    }

    #[test]
    fn battery_conversions() {
        assert_eq!(battery_percent(735), Some(73));
        assert_eq!(battery_percent(1001), None);
        assert_eq!(charge_state(1), ChargeState::Charging);
        assert_eq!(charge_state(2), ChargeState::Discharging);
        assert_eq!(charge_state(3), ChargeState::Full);
    }
}
