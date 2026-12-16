//! How the keyboards take colours. Nothing here stores anything in them.
//! Sources: docs/protocol/wooting.md.

use std::time::Duration;

use hidra_core::model::{spread, Description, KeyLight, Kind};
use hidra_core::panel::Panel;
use hidra_core::{ModelInfo, TransportError};
use hidra_hid::raw::Wire;

const ROWS: usize = 6;
const COLUMNS: usize = 21;

const COLORS: u8 = 11;
const RESET: u8 = 32;
const START: u8 = 33;

/// The lights are in 6 rows of 21. Here `~` is a place without one, `*` a light
/// that is no key of ours, and `_` a space.
type Rows = [&'static str; ROWS];

#[rustfmt::skip]
static FULL: Rows = [
    "Esc ~ F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 PrtSc Pause ScrLk * * * *",
    "` 1 2 3 4 5 6 7 8 9 0 - = Backspace Ins Home PgUp Num_Lock Num_/ Num_* Num_-",
    r"Tab Q W E R T Y U I O P [ ] \ Del End PgDn Num_7 Num_8 Num_9 Num_+",
    "Caps_Lock A S D F G H J K L ; ' # Enter ~ ~ ~ Num_4 Num_5 Num_6 ~",
    "Left_Shift <_> Z X C V B N M , . / ~ Right_Shift ~ Up ~ Num_1 Num_2 Num_3 Num_Enter",
    "Left_Ctrl Left_Win Left_Alt ~ ~ ~ Space ~ ~ ~ Right_Alt Right_Win Menu Right_Ctrl Left Down Right ~ Num_0 Num_. ~",
];

#[rustfmt::skip]
static TKL: Rows = [
    "Esc ~ F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 PrtSc Pause *",
    "` 1 2 3 4 5 6 7 8 9 0 - = Backspace Ins Home PgUp",
    r"Tab Q W E R T Y U I O P [ ] \ Del End PgDn",
    "Caps_Lock A S D F G H J K L ; ' # Enter",
    "Left_Shift <_> Z X C V B N M , . / ~ Right_Shift ~ Up",
    "Left_Ctrl Left_Win Left_Alt ~ ~ ~ Space ~ ~ ~ Right_Alt Right_Win Menu Right_Ctrl Left Down Right",
];

#[rustfmt::skip]
static EIGHTY: Rows = [
    "Esc F1 F2 F3 F4 F5 F6 F7 F8 ~ F9 F10 F11 F12 * PrtSc Pause",
    "` 1 2 3 4 5 6 7 8 9 0 - = * Backspace Ins Home",
    r"Tab Q W E R T Y U I O P [ ] ~ \ Del End",
    "Caps_Lock A S D F G H J K L ; ' # ~ Enter",
    "Left_Shift <_> Z X C V B N M , . / ~ * Right_Shift Up",
    "Left_Ctrl Left_Win Left_Alt * Space Space Space Space Space * Right_Alt Right_Win Menu ~ Left Down Right",
];

#[rustfmt::skip]
static SIXTY: Rows = [
    "",
    "Esc 1 2 3 4 5 6 7 8 9 0 - = Backspace",
    r"Tab Q W E R T Y U I O P [ ] \",
    "Caps_Lock A S D F G H J K L ; ' # Enter",
    "Left_Shift <_> Z X C V B N M , . / ~ Right_Shift",
    "Left_Ctrl Left_Win Left_Alt ~ Space Space Space Space Space ~ Right_Alt Menu Right_Ctrl *",
];

/// Three keys, with a bar of lights around them.
#[rustfmt::skip]
static THREE: Rows = [
    "Zone_17 ~ Zone_16 ~ Zone_15 ~ Zone_14",
    "Zone_4 ~ ~ ~ ~ ~ Zone_13",
    "Zone_5 Zone_1 ~ Zone_2 ~ Zone_3 Zone_12",
    "Zone_6 ~ ~ ~ ~ ~ Zone_11",
    "~ Zone_7 Zone_8 ~ Zone_9 Zone_10",
    "",
];

/// The number of each light in the first firmware; 255 = none.
const __: u8 = 255;
#[rustfmt::skip]
const NUMBERS: [[u8; COLUMNS]; ROWS] = [
    [ 0, __, 11, 12, 23, 24, 36, 47, 85, 84, 49, 48, 59, 61, 73, 81, 80, 113, 114, 115, 116],
    [ 2,  1, 14, 13, 26, 25, 35, 38, 37, 87, 86, 95, 51, 63, 75, 72, 74,  96,  97,  98,  99],
    [ 3,  4, 15, 16, 27, 28, 39, 42, 40, 88, 89, 52, 53, 71, 76, 83, 77, 102, 103, 104, 100],
    [ 5,  6, 17, 18, 29, 30, 41, 46, 44, 90, 93, 54, 57, 65, __, __, __, 105, 106, 107,  __],
    [ 9,  8, 19, 20, 31, 34, 32, 45, 43, 91, 92, 55, __, 66, __, 78, __, 108, 109, 110, 101],
    [10, 22, 21, __, __, __, 33, __, __, __, 94, 58, 67, 68, 70, 79, 82,  __, 111, 112,  __],
];
/// European keyboards have Enter and the left Shift on other numbers.
const TWINS: [(u8, u8); 2] = [(65, 62), (9, 7)];

#[derive(Debug)]
pub struct Model {
    old: bool,
    /// The last digit says which game controller it pretends to be.
    pid: u16,
    pub name: &'static str,
    rows: &'static Rows,
}

const fn model(pid: u16, name: &'static str, rows: &'static Rows) -> Model {
    Model { old: pid >= 0xFF00, pid, name, rows }
}

pub static MODELS: &[Model] = &[
    model(0xFF01, "Wooting One", &TKL),
    model(0xFF02, "Wooting Two", &FULL),
    model(0x1100, "Wooting One", &TKL),
    model(0x1200, "Wooting Two", &FULL),
    model(0x1210, "Wooting Two Lekker Edition", &FULL),
    model(0x1220, "Wooting Two HE", &FULL),
    model(0x1230, "Wooting Two HE", &FULL),
    model(0x1300, "Wooting 60HE", &SIXTY),
    model(0x1310, "Wooting 60HE", &SIXTY),
    model(0x1320, "Wooting 60HE+", &SIXTY),
    model(0x1340, "Wooting 60HE v2", &SIXTY),
    model(0x1400, "Wooting 80HE", &EIGHTY),
    model(0x1510, "Wooting UwU RGB", &THREE),
];

pub fn find(old: bool, pid: u16) -> Option<&'static Model> {
    let pid = if old { pid } else { pid & 0xFFF0 };
    MODELS.iter().find(|m| (m.old, m.pid) == (old, pid))
}

impl Model {
    /// The name in each place of the 6 rows, and how many columns there are.
    fn places(&self) -> ([&'static str; ROWS * COLUMNS], usize) {
        let mut places = ["~"; ROWS * COLUMNS];
        let mut columns = 0;
        for (row, names) in self.rows.iter().enumerate() {
            for (column, name) in names.split_whitespace().enumerate() {
                places[row * COLUMNS + column] = name;
                columns = columns.max(column + 1);
            }
        }
        (places, columns)
    }

    /// One light for each place, also for those without one.
    pub fn model(&self) -> &'static ModelInfo {
        let (places, columns) = self.places();
        let keys = places.iter().enumerate().map(|(i, name)| {
            let along = spread((i % COLUMNS).min(columns - 1) as u8, columns as u8);
            KeyLight::new(&if matches!(*name, "~" | "*") { String::new() } else { name.replace('_', " ") }, along)
        });
        Description::lights(self.name, Kind::Keyboard, Vec::new(), keys.collect()).model()
    }
}

/// Generations of firmware.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Speaks {
    /// A report for every 24 lights, with a checksum.
    First,
    /// One report for all lights, sometimes cut in pieces.
    Second,
    /// Longer reports with numbers.
    Third,
}

pub struct Keyboard<W> {
    about: &'static Model,
    speaks: Speaks,
    /// The report for colours.
    id: u8,
    wire: W,
    /// It was told that we set the colours.
    started: bool,
}

/// CRC-16 with the polynomial 1021, starting from 0.
fn checksum(data: &[u8]) -> u16 {
    data.iter().fold(0, |crc, b| (0..8).fold(crc ^ u16::from(*b) << 8, |c, _| if c & 0x8000 == 0 { c << 1 } else { c << 1 ^ 0x1021 }))
}

/// The reports of the first firmware, without zeros at the end. `last` is the
/// last light the keyboard has.
fn first_reports(colors: &[[u8; 3]], last: u8) -> Vec<Vec<u8>> {
    let mut lights = [[0; 3]; 120];
    for (number, color) in NUMBERS.as_flattened().iter().zip(colors).filter(|(n, _)| **n <= last) {
        lights[usize::from(*number)] = *color;
    }
    for (from, to) in TWINS {
        lights[usize::from(to)] = lights[usize::from(from)];
    }
    let parts = lights.chunks(24).zip([[0, 0], [0, 96], [1, 0], [1, 96], [2, 0]]);
    let parts = parts.take(usize::from(last) / 24 + 1);
    parts
        .map(|(lights, [chip, start])| {
            let mut r = [0; 129];
            r[1..6].copy_from_slice(&[0xD0, 0xDA, COLORS, chip, start]);
            for (i, color) in lights.iter().enumerate() {
                // Two groups of 6 in every 48 bytes, each colour 16 further.
                let at = 6 + i / 12 * 48 + i / 6 % 2 * 8 + i % 6;
                (r[at], r[at + 16], r[at + 32]) = (color[0], color[1], color[2]);
            }
            let sum = checksum(&r[..127]);
            r[127..].copy_from_slice(&sum.to_le_bytes());
            r.to_vec()
        })
        .collect()
}

impl<W: Wire> Keyboard<W> {
    /// `None` if it has no report for colours.
    pub fn new(about: &'static Model, speaks: Speaks, wire: W) -> Option<Self> {
        // Wooting itself uses number 5; others have seen 4 work.
        let ids: &[u8] = if speaks == Speaks::Third { &[5, 4] } else { &[0] };
        let shortest = [128, 64, 4 + 252 - 1][speaks as usize];
        let id = *ids.iter().find(|id| wire.output_len(**id).is_some_and(|l| l >= shortest))?;
        Some(Self { about, speaks, id, wire, started: false })
    }

    /// Send a command without parameters. The answer says nothing we need, but
    /// has to be taken before the next one.
    fn command(&mut self, command: u8) -> Result<(), TransportError> {
        let start = if self.speaks == Speaks::Third { [1, 0xD1] } else { [0, 0xD0] };
        self.wire.feature(&[start[0], start[1], 0xDA, command, 0, 0, 0, 0])?;
        let mut wait = 500;
        while !self.wire.read(wait)?.is_empty() {
            wait = 20;
        }
        Ok(())
    }
}

impl<W: Wire> Panel for Keyboard<W> {
    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        if !self.started {
            self.command(START)?;
            self.started = true;
            self.wire.pause(Duration::from_millis(50));
        }
        if self.speaks == Speaks::First {
            // The smaller one has fewer lights.
            let last = if std::ptr::eq(self.about.rows, &TKL) { 95 } else { 116 };
            return first_reports(colors, last).iter().try_for_each(|r| self.wire.write(r));
        }
        let magic = if self.speaks == Speaks::Third { 0xD1 } else { 0xD0 };
        let mut report = vec![self.id, magic, 0xDA, COLORS];
        for [r, g, b] in colors.iter().take(ROWS * COLUMNS) {
            let all = u16::from(r & 0xF8) << 8 | u16::from(g & 0xFC) << 3 | u16::from(b >> 3);
            report.extend(all.to_le_bytes());
        }
        if self.wire.output_len(self.id).is_some_and(|l| l < report.len() - 1) {
            report.resize(1 + 256, 0);
            return report[1..].chunks(64).try_for_each(|c| self.wire.write(&[&[0], c].concat()));
        }
        self.wire.write(&report)
    }

    fn release(&mut self) -> Result<(), TransportError> {
        self.started = false;
        self.command(RESET)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::model::KEY_PLACES;

    /// The output reports it has, and whether a feature report was sent, with
    /// the report.
    struct Fake(Vec<(u8, usize)>, Vec<(bool, Vec<u8>)>);

    impl Wire for Fake {
        fn write(&mut self, r: &[u8]) -> Result<(), TransportError> {
            assert!(r.len() - 1 <= self.output_len(r[0]).unwrap());
            self.1.push((false, r.to_vec()));
            Ok(())
        }

        fn feature(&mut self, r: &[u8]) -> Result<(), TransportError> {
            self.1.push((true, r.to_vec()));
            Ok(())
        }

        fn read(&mut self, _: i32) -> Result<Vec<u8>, TransportError> {
            Ok(Vec::new())
        }

        fn output_len(&self, id: u8) -> Option<usize> {
            self.0.iter().find(|(i, _)| *i == id).map(|(_, l)| *l)
        }

        fn pause(&mut self, _: Duration) {}
    }

    /// What is sent for two frames with Esc red, Tab green and the last place
    /// blue, and to give the keyboard back.
    fn sent(old: bool, pid: u16, speaks: Speaks, reports: &[(u8, usize)]) -> Vec<(bool, Vec<u8>)> {
        let about = find(old, pid).unwrap();
        let mut k = Keyboard::new(about, speaks, Fake(reports.to_vec(), Vec::new())).unwrap();
        let mut colors = [[0; 3]; 126];
        (colors[0], colors[42], colors[125]) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
        k.show(&colors).unwrap();
        k.release().unwrap();
        k.wire.1
    }

    #[test]
    fn second_firmware() {
        let s = sent(false, 0x1102, Speaks::Second, &[(0, 256)]);
        assert_eq!((s.len(), &s[0], &s[2]), (3, &(true, vec![0, 0xD0, 0xDA, 33, 0, 0, 0, 0]), &(true, vec![0, 0xD0, 0xDA, 32, 0, 0, 0, 0])));
        let r = &s[1].1;
        assert_eq!((&r[..6], &r[88..90], &r[254..], r.len()), (&[0, 0xD0, 0xDA, 11, 0, 0xF8][..], &[0xE0, 0x07][..], &[0x1F, 0][..], 256));
        let small = sent(false, 0x1310, Speaks::Second, &[(0, 64)]);
        assert_eq!(small.len(), 6);
        let joined: Vec<u8> = small[1..5].iter().flat_map(|(_, r)| r[1..].to_vec()).collect();
        assert_eq!((joined.len(), &joined[..255]), (256, &r[1..]));
    }

    #[test]
    fn third_firmware() {
        let s = sent(false, 0x1400, Speaks::Third, &[(2, 62), (4, 1022), (5, 2046)]);
        assert_eq!((&s[0].1[..4], &s[1].1[..6], &s[2].1[..4]), (&[1, 0xD1, 0xDA, 33][..], &[5, 0xD1, 0xDA, 11, 0, 0xF8][..], &[1, 0xD1, 0xDA, 32][..]));
        assert_eq!(sent(false, 0x1400, Speaks::Third, &[(4, 2045)])[1].1[0], 4);
        assert!(Keyboard::new(find(false, 0x1400).unwrap(), Speaks::Third, Fake(vec![(5, 62)], Vec::new())).is_none());
    }

    #[test]
    fn first_firmware() {
        let s = sent(true, 0xFF02, Speaks::First, &[(0, 128)]);
        assert_eq!(s.len(), 7);
        let r = &s[1].1;
        assert_eq!((&r[..7], r[6 + 3 + 16], r.len()), (&[0, 0xD0, 0xDA, 11, 0, 0, 255][..], 255, 129), "Esc is light 0, Tab light 3");
        assert_eq!(u16::from_le_bytes([r[127], r[128]]), checksum(&r[..127]));
        assert_eq!(s[1..6].iter().map(|(_, r)| [r[4], r[5]]).collect::<Vec<_>>(), [[0, 0], [0, 96], [1, 0], [1, 96], [2, 0]]);
        assert_eq!(sent(true, 0xFF01, Speaks::First, &[(0, 128)]).len(), 6);
        // The usual check value.
        assert_eq!(checksum(b"123456789"), 0x31C3);
    }

    #[test]
    fn the_layouts_make_sense() {
        for m in MODELS {
            let k = m.model().keyboard.unwrap();
            assert_eq!(k.light_names.len(), 126);
            for n in k.light_names.iter().filter(|n| !n.is_empty()) {
                assert!(n.starts_with("Zone ") || KEY_PLACES.iter().any(|p| p.name == *n), "{}: {n}", m.name);
                let twice = k.light_names.iter().filter(|o| *o == n).count() > 1;
                assert!(!twice || *n == "Space", "{}: {n} twice", m.name);
            }
        }
        let at = |pid, i: usize| find(false, pid).unwrap().model().keyboard.unwrap().light_names[i];
        // Places as the source numbers them.
        assert_eq!((at(0x1200, 123), at(0x1200, 104), at(0x1100, 121)), ("Num 0", "Num Enter", "Right"));
        assert_eq!((at(0x1400, 98), at(0x1400, 121), at(0x1300, 111), at(0x1300, 117)), ("Right Shift", "Right", "Space", "Right Ctrl"));
        assert_eq!((at(0x1510, 43), at(0x1510, 47), at(0x1510, 89)), ("Zone 1", "Zone 3", "Zone 10"));
        // No light of the first firmware has two places.
        let mut numbers: Vec<_> = NUMBERS.as_flattened().iter().filter(|n| **n != 255).collect();
        numbers.sort();
        assert!(numbers.windows(2).all(|w| w[0] < w[1]));
    }
}
