//! NXP protocol (docs/protocol/nxp.md). Writes are limited to the functions
//! below; nothing here can build a reset or firmware command.

use hidra_core::ChargeState;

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

const CMD_SET: u8 = 0x07;
const FIELD_SPECIAL: u8 = 0x04;
const FIELD_MOUSE: u8 = 0x13;
const FIELD_COLOR: u8 = 0x22;
const FIELD_KEY_INPUT: u8 = 0x40;
const FIELD_LIGHTING: u8 = 0x05;
const FIELD_COLOR_ZONES: u8 = 0x25;
const FIELD_COLOR_9: u8 = 0x27;
const FIELD_COLOR_24: u8 = 0x28;
const CMD_BULK: u8 = 0x7F;
const MOUSE_STAGE: u8 = 0x02;
const MOUSE_DPI: u8 = 0xD0;
/// Highest DPI stage; 0 is the sniper stage.
const LAST_STAGE: u8 = 5;

/// True: buttons report events and the DPI buttons do nothing by themselves.
pub fn set_software_mode(on: bool) -> [u8; 3] {
    [CMD_SET, FIELD_SPECIAL, if on { 2 } else { 1 }]
}

/// For each button whether it works normally (1) or only reports an event (0).
/// `None` if the lengths differ or it doesn't fit in a packet.
pub fn set_key_input(ids: &[u8], map: &[u8]) -> Option<Vec<u8>> {
    if ids.len() != map.len() || 4 + ids.len() * 2 > 64 {
        return None;
    }
    let mut p = vec![CMD_SET, FIELD_KEY_INPUT, ids.len() as u8, 0];
    for (&id, &normal) in ids.iter().zip(map) {
        p.extend([id, if normal == 0 { 0x40 } else { 0x80 }]);
    }
    Some(p)
}

/// Show these colours, one per light.
pub fn set_colors(ids: &[u8], colors: &[[u8; 3]]) -> Option<Vec<u8>> {
    if ids.len() != colors.len() || 4 + ids.len() * 4 > 64 {
        return None;
    }
    let mut p = vec![CMD_SET, FIELD_COLOR, ids.len() as u8, 1];
    for (&id, &[r, g, b]) in ids.iter().zip(colors) {
        p.extend([id, r, g, b]);
    }
    Some(p)
}

/// Colours of a mousepad or headset stand: no light numbers, always all of them.
pub fn pad_colors(leds: &[[u8; 3]]) -> Vec<u8> {
    // olh sends 20 as the count for any number of lights, ckb 15.
    [CMD_SET, FIELD_COLOR, 20, 0].into_iter().chain(leds.iter().take(20).flatten().copied()).collect()
}

/// How a key of a keyboard behaves in software mode.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyMode {
    /// It only reports to us.
    Event = 0x40,
    /// It types.
    Normal = 0x80,
    /// The keyboard itself changes its brightness.
    Light = 0x01,
    /// The keyboard itself locks the Windows key.
    Lock = 0x08,
}

/// Keyboards: set how keys behave, then make it count.
pub fn set_keys(keys: &[(u8, KeyMode)]) -> Vec<Vec<u8>> {
    let mut packets: Vec<Vec<u8>> = keys
        .chunks(30)
        .map(|c| {
            let pairs = c.iter().flat_map(|&(id, mode)| [id, mode as u8]);
            [CMD_SET, FIELD_KEY_INPUT, c.len() as u8, 0].into_iter().chain(pairs).collect()
        })
        .collect();
    packets.push(vec![CMD_SET, FIELD_LIGHTING, 2, 0, 3, 0]);
    packets
}

/// Bulk packets of up to 60 bytes, numbered from 1.
fn bulk(data: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    data.chunks(60).zip(1..).map(|(c, n)| [&[CMD_BULK, n, c.len() as u8, 0], c].concat())
}

/// Colours with 8 bits each: red, green and blue one after the other.
pub fn key_colors_24(leds: &[[u8; 3]]) -> Vec<Vec<u8>> {
    (0..3u8)
        .flat_map(|c| {
            let plane: Vec<u8> = leds.iter().map(|l| l[usize::from(c)]).collect();
            let last = 1 + u8::from(c == 2);
            bulk(&plane).chain([vec![CMD_SET, FIELD_COLOR_24, c + 1, 3, last]]).collect::<Vec<_>>()
        })
        .collect()
}

/// Colours with 3 bits each, two lights in a byte, 7 = dark.
pub fn key_colors_9(leds: &[[u8; 3]]) -> Vec<Vec<u8>> {
    let dark = |v: u8| 7 - (v >> 5);
    let packed: Vec<u8> = (0..3).flat_map(|c| leds.chunks(2).map(move |p| dark(p.get(1).map_or(0, |l| l[c])) << 4 | dark(p[0][c]))).collect();
    bulk(&packed).chain([vec![CMD_SET, FIELD_COLOR_9, 0, 0, 0xD8]]).collect()
}

/// The three zones of the K55 RGB.
pub fn zone_colors(zones: &[[u8; 3]]) -> Vec<Vec<u8>> {
    vec![[CMD_SET, FIELD_COLOR_ZONES, 0, 0].into_iter().chain(zones.iter().take(3).flatten().copied()).collect()]
}

/// Whether a key is down, from event report 3 of a keyboard. The bit is the key
/// ID itself, not one less as on mice.
pub fn key_down(report: &[u8], key: u8) -> bool {
    report.get(1 + usize::from(key / 8)).is_some_and(|b| b >> (key % 8) & 1 != 0)
}

/// Ask which DPI stage is in use. The last byte picks working memory over the
/// stored profile, here and below.
pub const GET_STAGE: [u8; 4] = [CMD_GET, FIELD_MOUSE, MOUSE_STAGE, 0];

pub fn parse_stage(reply: &[u8]) -> Option<u8> {
    reply.strip_prefix(&GET_STAGE)?.first().copied().filter(|&n| n <= LAST_STAGE)
}

/// One DPI stage with everything the mouse says about it, so that writing it
/// back changes nothing else: `[number, 0, separate axes, x, y, r, g, b]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DpiStage([u8; 10]);

impl DpiStage {
    pub fn with_dpi(mut self, dpi: u16) -> Self {
        let [lo, hi] = dpi.to_le_bytes();
        self.0[2..7].copy_from_slice(&[0, lo, hi, lo, hi]);
        self
    }

    pub fn dpi(&self) -> (u16, u16) {
        let at = |i| u16::from_le_bytes([self.0[i], self.0[i + 1]]);
        (at(3), at(5))
    }
}

pub fn get_dpi(stage: u8) -> [u8; 4] {
    [CMD_GET, FIELD_MOUSE, MOUSE_DPI | stage.min(LAST_STAGE), 0]
}

pub fn parse_dpi(reply: &[u8]) -> Option<DpiStage> {
    let body: [u8; 10] = reply.strip_prefix(&[CMD_GET, FIELD_MOUSE])?.get(..10)?.try_into().ok()?;
    let known = (MOUSE_DPI..=MOUSE_DPI + LAST_STAGE).contains(&body[0]) && body[1] == 0;
    Some(DpiStage(body)).filter(|s| known && s.dpi().0 != 0)
}

pub fn set_dpi(stage: &DpiStage) -> [u8; 12] {
    let mut p = [CMD_SET, FIELD_MOUSE, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    p[2..].copy_from_slice(&stage.0);
    p
}

/// Event report 3: a bit per button, bit = button ID - 1. Returns bit n for
/// the nth button of the model.
pub fn parse_buttons(report: &[u8], ids: &[u8]) -> Option<u32> {
    let bits = u32::from_le_bytes(report.strip_prefix(&[3])?.get(..4)?.try_into().ok()?);
    Some(ids.iter().enumerate().filter(|(_, id)| bits >> (*id - 1) & 1 != 0).map(|(n, _)| 1 << n).sum())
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
    fn buttons_by_id() {
        // Scimitar: the profile switch is ID 6, side 1 is ID 9.
        let ids = [1, 2, 3, 7, 6, 9];
        assert_eq!(parse_buttons(&[3, 0x20, 0x01, 0, 0, 0], &ids), Some(0b11_0000));
        assert_eq!(parse_buttons(&[1, 0x20, 0x01, 0, 0, 0], &ids), None);
        assert_eq!(parse_buttons(&[3, 0x20], &ids), None);
    }

    #[test]
    fn keyboard_packets() {
        let keys: Vec<_> = (0..40).map(|k| (k, if k == 1 { KeyMode::Event } else { KeyMode::Normal })).collect();
        let p = set_keys(&keys);
        assert_eq!(p[0][..8], [0x07, 0x40, 30, 0, 0, 0x80, 1, 0x40]);
        assert_eq!(p[1][..6], [0x07, 0x40, 10, 0, 30, 0x80]);
        assert_eq!(p[2..], [[0x07, 0x05, 2, 0, 3, 0]]);
        assert!(key_down(&[3, 0, 0x02], 9) && !key_down(&[3, 0, 0x02], 8));
    }

    #[test]
    fn keyboard_colors() {
        let p = key_colors_24(&[[1, 2, 3]; 168]);
        assert_eq!(p.len(), 12);
        assert_eq!(p[2][..5], [0x7F, 3, 48, 0, 1]);
        assert_eq!(p[3], [0x07, 0x28, 1, 3, 1]);
        assert_eq!(p[11], [0x07, 0x28, 3, 3, 2]);
        // 144 lights: 3 x 72 bytes.
        let p = key_colors_9(&[[255, 0, 64]; 144]);
        assert_eq!(p.iter().map(Vec::len).collect::<Vec<_>>(), [64, 64, 64, 40, 5]);
        assert_eq!((p[0][4], p[1][4], p[1][16], p[2][4 + 24]), (0, 0, 0x77, 0x55));
        assert_eq!(zone_colors(&[[1, 2, 3]; 3]), [[0x07, 0x25, 0, 0, 1, 2, 3, 1, 2, 3, 1, 2, 3]]);
    }

    #[test]
    fn dpi_stage() {
        // From the corsair-protocol notes, with the working memory byte.
        let r = [0x0E, 0x13, 0xD2, 0, 0, 0xDC, 0x05, 0xDC, 0x05, 255, 254, 253];
        let s = parse_dpi(&r).unwrap();
        assert_eq!(s.dpi(), (1500, 1500));
        assert_eq!(set_dpi(&s)[1..], r[1..]);
        assert_eq!(s.with_dpi(800).dpi(), (800, 800));
        assert_eq!(parse_dpi(&[0x0E, 0x13, 0xD2, 0, 0, 0, 0, 0, 0, 0, 0, 0]), None);
        assert_eq!(parse_stage(&[0x0E, 0x13, 0x02, 0, 9]), None);
    }

    #[test]
    fn battery() {
        assert_eq!(parse_battery(&[0x0E, 0x50, 0, 0, 3, 1]), Some((50, ChargeState::Discharging)));
        assert_eq!(parse_battery(&[0x0E, 0x50, 0, 0, 4, 2]), Some((100, ChargeState::Charging)));
        assert_eq!(parse_battery(&[0x0E, 0x50, 0, 0, 9, 2]), None);
        assert_eq!(parse_battery(&[0x0E, 0x01, 0, 0, 1, 2]), None);
    }
}
