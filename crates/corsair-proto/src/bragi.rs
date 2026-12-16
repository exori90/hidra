//! Bragi protocol: GET requests and reply parsing (docs/protocol/bragi.md).
//!
//! Writes are limited to what the app needs, and only through typed builders:
//! the mode, live DPI and brightness properties, the heartbeat, and the key
//! enable map and live lighting resources. Only the brightness is stored in
//! the device. There is no generic SET, and no way to build firmware, reset or pairing writes. Onboard profile resources can be opened for
//! reading only ([`ProfileResource`]); there is no builder that writes them.

use hidra_core::ChargeState;

/// Target byte for the device the handle belongs to (a receiver itself when
/// talking to a receiver).
pub const TARGET_SELF: u8 = 0x08;

/// Target byte for paired device `slot` (0-based) behind a receiver.
pub const fn target_paired(slot: u8) -> u8 {
    TARGET_SELF + 1 + slot
}

pub const CMD_SET: u8 = 0x01;
pub const CMD_GET: u8 = 0x02;
pub const CMD_CLOSE_HANDLE: u8 = 0x05;
pub const CMD_WRITE_DATA: u8 = 0x06;
pub const CMD_READ_DATA: u8 = 0x08;
pub const CMD_PROBE_HANDLE: u8 = 0x09;
pub const CMD_OPEN_HANDLE: u8 = 0x0D;
pub const CMD_HEARTBEAT: u8 = 0x12;

/// Device modes we switch between. Newer keyboards use 6 for software mode;
/// that value is added with the first keyboard (per-model overlay).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Hardware = 1,
    Software = 2,
    /// Wireless devices: switch off until touched.
    Sleep = 4,
}

/// SET mode: `[target, 0x01, 0x03, 0x00, mode]`.
pub fn set_mode_request(target: u8, mode: Mode) -> [u8; 5] {
    [target, CMD_SET, 0x03, 0x00, mode as u8]
}

/// Keep-alive while in software mode: `[target, 0x12]`.
pub fn heartbeat_request(target: u8) -> [u8; 2] {
    [target, CMD_HEARTBEAT]
}

/// Resources we may open for writing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resource {
    /// Live LED colours: all reds, then all greens, then all blues.
    Lighting = 0x01,
    KeyEnableMap = 0x02,
}

/// Open `handle` on `resource`: `[target, 0x0D, handle, res_lo, res_hi]`.
pub fn open_handle_request(target: u8, handle: u8, resource: Resource) -> [u8; 5] {
    [target, CMD_OPEN_HANDLE, handle, resource as u8, 0x00]
}

/// A resource that belongs to the onboard profiles. The constructor only
/// accepts the known profile ranges, so pairing (0x05) and encryption key
/// (0x06) resources can't be opened through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct ProfileResource(u16);

impl ProfileResource {
    /// Lists the profile headers.
    pub const LIST: Self = Self(0x000F);

    pub fn new(id: u16) -> Option<Self> {
        matches!(id, 0x0007..=0x0009 | 0x000F | 0x6D60..=0x6DFF).then_some(Self(id))
    }

    pub fn id(self) -> u16 {
        self.0
    }
}

/// Open `handle` on an onboard profile resource, for reading.
pub fn open_profile_request(target: u8, handle: u8, resource: ProfileResource) -> [u8; 5] {
    let [lo, hi] = resource.0.to_le_bytes();
    [target, CMD_OPEN_HANDLE, handle, lo, hi]
}

/// Ask for the size of the resource behind `handle`.
pub fn probe_handle_request(target: u8, handle: u8) -> [u8; 3] {
    [target, CMD_PROBE_HANDLE, handle]
}

/// Size from a probe reply's value (u32 LE after two bytes of unknown
/// meaning).
pub fn probed_size(value: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(value.get(2..6)?.try_into().ok()?))
}

/// Read the next chunk from `handle`. The reply's value is the data.
pub fn read_handle_request(target: u8, handle: u8) -> [u8; 3] {
    [target, CMD_READ_DATA, handle]
}

/// Close `handle`: `[target, 0x05, 0x01, handle]`.
pub fn close_handle_request(target: u8, handle: u8) -> [u8; 4] {
    [target, CMD_CLOSE_HANDLE, 0x01, handle]
}

/// Write a key enable map in one packet:
/// `[target, 0x06, handle, len_lo, len_hi, 0, 0, data...]`, one byte per
/// button, 1 = normal HID behaviour, 0 = disabled (reported as an event).
/// `None` if it doesn't fit in one packet or a byte isn't 0/1.
pub fn write_key_map_request(target: u8, handle: u8, map: &[u8], packet_size: usize) -> Option<Vec<u8>> {
    if map.iter().any(|&b| b > 1) {
        return None;
    }
    write_data(target, handle, map, packet_size)
}

fn write_data(target: u8, handle: u8, data: &[u8], packet_size: usize) -> Option<Vec<u8>> {
    if 7 + data.len() > packet_size {
        return None;
    }
    let [lo, hi] = (data.len() as u16).to_le_bytes();
    let mut v = vec![target, CMD_WRITE_DATA, handle, lo, hi, 0, 0];
    v.extend_from_slice(data);
    Some(v)
}

/// Write live LED colours to a handle opened on [`Resource::Lighting`].
/// `None` if they don't fit in one packet.
pub fn write_lighting_request(target: u8, handle: u8, leds: &[[u8; 3]], packet_size: usize) -> Option<Vec<u8>> {
    let planes: Vec<u8> = (0..3).flat_map(|c| leds.iter().map(move |l| l[c])).collect();
    write_data(target, handle, &planes, packet_size)
}

/// Full value of the brightness property.
pub const BRIGHTNESS_MAX: u16 = 1000;

/// SET the brightness to full. It scales live colours too, so at 0 every LED
/// stays dark. The device keeps it without power.
pub fn set_full_brightness_request(target: u8) -> [u8; 6] {
    let ([p0, p1], [v0, v1]) = (Property::BRIGHTNESS.0.to_le_bytes(), BRIGHTNESS_MAX.to_le_bytes());
    [target, CMD_SET, p0, p1, v0, v1]
}

/// SET one of the live DPI properties. The device forgets it when it loses power.
pub fn set_dpi_request(target: u8, prop: Property, dpi: u16) -> [u8; 6] {
    let ([p0, p1], [v0, v1]) = (prop.0.to_le_bytes(), dpi.to_le_bytes());
    [target, CMD_SET, p0, p1, v0, v1]
}

/// Unsolicited input on the event collection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    /// Bitfield of pressed buttons that are disabled in the key map.
    Buttons(u32),
    Notification { id: u8, value: u8 },
    Other(u8),
}

pub fn parse_event(payload: &[u8]) -> Option<Event> {
    match *payload.get(1)? {
        0x02 => Some(Event::Buttons(u32::from_le_bytes(payload.get(2..6)?.try_into().ok()?))),
        0x01 => Some(Event::Notification { id: *payload.get(2)?, value: *payload.get(3)? }),
        k => Some(Event::Other(k)),
    }
}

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
    /// Both axes in one, on mice without `DPI_X` and `DPI_Y`.
    pub const DPI: Self = Self(0x20);
    pub const DPI_X: Self = Self(0x21);
    pub const DPI_Y: Self = Self(0x22);
    pub const SUBDEVICE_BITFIELD: Self = Self(0x36);
    /// Seconds since a wireless device was last used.
    pub const IDLE: Self = Self(0x40);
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
            0x20 => "DPI",
            0x21 => "DPI X",
            0x22 => "DPI Y",
            0x36 => "sub-device bitfield",
            0x40 => "idle time",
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
    fn write_builders() {
        assert_eq!(set_mode_request(TARGET_SELF, Mode::Software), [0x08, 0x01, 0x03, 0x00, 0x02]);
        assert_eq!(set_mode_request(TARGET_SELF, Mode::Hardware), [0x08, 0x01, 0x03, 0x00, 0x01]);
        assert_eq!(open_handle_request(TARGET_SELF, 1, Resource::KeyEnableMap), [0x08, 0x0D, 0x01, 0x02, 0x00]);
        assert_eq!(close_handle_request(TARGET_SELF, 1), [0x08, 0x05, 0x01, 0x01]);
        let w = write_key_map_request(TARGET_SELF, 1, &[1, 1, 0], 128).unwrap();
        assert_eq!(w, vec![0x08, 0x06, 0x01, 0x03, 0x00, 0x00, 0x00, 1, 1, 0]);
        assert!(write_key_map_request(TARGET_SELF, 1, &[2], 128).is_none());
        assert!(write_key_map_request(TARGET_SELF, 1, &[1; 60], 64).is_none());
    }

    #[test]
    fn lighting_and_dpi() {
        // Same frame layout as the `omp` test vector: planes, not triples.
        let w = write_lighting_request(TARGET_SELF, 0, &[[255, 0, 0], [0, 128, 1]], 128).unwrap();
        assert_eq!(w, vec![0x08, 0x06, 0x00, 0x06, 0x00, 0x00, 0x00, 255, 0, 0, 128, 0, 1]);
        assert!(write_lighting_request(TARGET_SELF, 0, &[[0; 3]; 20], 64).is_none());
        assert_eq!(set_full_brightness_request(TARGET_SELF), [0x08, 0x01, 0x02, 0x00, 0xE8, 0x03]);
        assert_eq!(set_dpi_request(TARGET_SELF, Property::DPI_X, 1500), [0x08, 0x01, 0x21, 0x00, 0xDC, 0x05]);
        assert_eq!(set_dpi_request(TARGET_SELF, Property::DPI_Y, 800), [0x08, 0x01, 0x22, 0x00, 0x20, 0x03]);
    }

    #[test]
    fn profile_reads() {
        assert_eq!(ProfileResource::new(0x05), None);
        assert_eq!(ProfileResource::new(0x06), None);
        assert_eq!(ProfileResource::new(0x02), None);
        let r = ProfileResource::new(0x6D70).unwrap();
        assert_eq!(open_profile_request(TARGET_SELF, 1, r), [0x08, 0x0D, 0x01, 0x70, 0x6D]);
        assert_eq!(probe_handle_request(TARGET_SELF, 1), [0x08, 0x09, 0x01]);
        assert_eq!(read_handle_request(TARGET_SELF, 1), [0x08, 0x08, 0x01]);
        assert_eq!(probed_size(&[0x08, 0x0E, 0x38, 0, 0, 0]), Some(0x38));
        assert_eq!(probed_size(&[0x08, 0x0E]), None);
    }

    #[test]
    fn events() {
        assert_eq!(parse_event(&[0x00, 0x02, 0x20, 0x00, 0x00, 0x00]), Some(Event::Buttons(0x20)));
        assert_eq!(parse_event(&[0x00, 0x01, 0x36, 0x01]), Some(Event::Notification { id: 0x36, value: 1 }));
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
