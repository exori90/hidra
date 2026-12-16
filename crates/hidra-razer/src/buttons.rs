//! Mouse buttons that report to us. The mouse can't just tell us, so a bound
//! button sends a media key that doesn't exist: Windows ignores those, and we
//! see them in the reports for media keys. Nothing of that is stored.

use hidra_core::model::Group;

use crate::proto::{command, Fail, Link, LIVE};

/// The number the mouse knows a button by, and its name.
const BUTTONS: [(u8, &str); 11] = [
    (0x01, "Left"),
    (0x02, "Right"),
    (0x03, "Middle"),
    (0x04, "Back"),
    (0x05, "Forward"),
    (0x0F, "Sniper"),
    (0x34, "Wheel left"),
    (0x35, "Wheel right"),
    (0x60, "DPI"),
    (0x6A, "Wheel mode"),
    (0x0E, "Profile"),
];
const LEFT: u8 = 0x01;

/// What a button can do.
const MOUSE: u8 = 0x01;
const DPI: u8 = 0x06;
const MEDIA_KEY: u8 = 0x0A;

/// The first of 11 usages the Consumer Page reserves.
const OURS: u16 = 0x07;

/// Kind, length and data of what a button does.
type Function = [u8; 7];

pub struct Buttons {
    ids: Vec<u8>,
    /// What each does by itself.
    own: Vec<Function>,
    pub names: Vec<String>,
    /// Can't be bound, so that nobody loses their left button.
    pub protected: Vec<u8>,
    pub dpi: Option<u8>,
    /// A crash left some of them reporting to us.
    pub left_over: bool,
}

fn function(link: &Link, id: u8, profile: u8, button: u8) -> Result<Function, Fail> {
    let r = link.call(id, command::BUTTON, 10, &[profile, button, 0])?;
    if r[..3] != [profile, button, 0] || r[4] > 5 {
        return Err(Fail::Refused);
    }
    r[3..10].try_into().map_err(|_| Fail::Refused)
}

/// The function that reports button `i` to us.
fn ours(i: usize) -> Function {
    let [hi, lo] = (OURS + i as u16).to_be_bytes();
    [MEDIA_KEY, 2, hi, lo, 0, 0, 0]
}

fn is_ours(f: &Function) -> bool {
    (0..BUTTONS.len()).any(|i| *f == ours(i))
}

impl Buttons {
    /// `None` if the mouse doesn't have these commands, or means something else
    /// by them.
    pub fn read(link: &Link, id: u8) -> Result<Option<Self>, Fail> {
        let mut b = Self { ids: Vec::new(), own: Vec::new(), names: Vec::new(), protected: vec![0], dpi: None, left_over: false };
        for (button, name) in BUTTONS {
            let mut f = match function(link, id, LIVE, button) {
                Err(Fail::Refused) if button == LEFT => return Ok(None),
                Err(Fail::Refused) => continue,
                f => f?,
            };
            if button == LEFT && f[..3] != [MOUSE, 1, 1] {
                return Ok(None);
            }
            if is_ours(&f) {
                b.left_over = true;
                f = match function(link, id, 1, button) {
                    Err(Fail::Refused) => [0; 7],
                    f => f?,
                };
            }
            if f[0] == DPI && b.dpi.is_none() {
                b.dpi = Some(b.ids.len() as u8);
            }
            b.ids.push(button);
            b.own.push(f);
            b.names.push(name.into());
        }
        Ok(Some(b))
    }

    pub fn groups(&self) -> Vec<Group> {
        vec![Group { name: "Buttons".into(), columns: 2, buttons: (1..self.ids.len() as u8).collect() }]
    }

    /// 1 = the button works as usual, 0 = it only reports to us.
    pub fn set(&self, link: &Link, id: u8, before: &[u8], map: &[u8]) -> Result<(), Fail> {
        let bound = |map: &[u8], i: usize| map.get(i) == Some(&0) && !self.protected.contains(&(i as u8));
        for (i, button) in self.ids.iter().enumerate().filter(|&(i, _)| bound(before, i) != bound(map, i)) {
            let f = if bound(map, i) { ours(i) } else { self.own[i] };
            link.call(id, command::SET_BUTTON, 10, &[&[LIVE, *button, 0], &f[..]].concat())?;
        }
        Ok(())
    }

    /// Whether the mouse still has what we set. It forgets it when it is
    /// switched off.
    pub fn still_set(&self, link: &Link, id: u8, map: &[u8]) -> Result<bool, Fail> {
        match map.iter().position(|b| *b == 0).filter(|i| *i < self.ids.len()) {
            Some(i) => Ok(function(link, id, LIVE, self.ids[i])? == ours(i)),
            None => link.call(id, command::FIRMWARE, 2, &[]).map(|_| true),
        }
    }

    /// The buttons that are down, as bits, from a report for media keys.
    pub fn pressed(&self, report: &[u8]) -> u32 {
        let usages = report.get(1..).unwrap_or_default().as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b));
        usages.filter_map(|u| u.checked_sub(OURS)).filter(|i| usize::from(*i) < self.ids.len()).fold(0, |bits, i| bits | 1 << i)
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::fake::{sent, Fake};

    /// A mouse with five buttons and one for DPI.
    pub fn mouse() -> Fake {
        let plain = |f: Fake, b: u8| f.on(command::BUTTON, &[0, b, 0], &[MOUSE, 1, b]).on(command::BUTTON, &[1, b, 0], &[MOUSE, 1, b]);
        (1..=5).fold(Fake::default(), plain).on(command::BUTTON, &[0, 0x60, 0], &[DPI, 1, 6]).on(command::FIRMWARE, &[], &[1, 2]).takes(command::SET_BUTTON, 3)
    }

    #[test]
    fn binding() {
        let fake = mouse();
        let log = fake.log.clone();
        let link = fake.link();
        let b = Buttons::read(&link, 0x1F).unwrap().unwrap();
        assert_eq!((b.names.len(), b.names[5].as_str(), b.dpi, b.left_over), (6, "DPI", Some(5), false));
        let map = [0, 1, 1, 0, 1, 0];
        b.set(&link, 0x1F, &[1; 6], &map).unwrap();
        assert_eq!(sent(&log), [(command::SET_BUTTON, vec![0, 4, 0, 10, 2, 0, 10]), (command::SET_BUTTON, vec![0, 0x60, 0, 10, 2, 0, 12])], "never the left one");
        assert!(b.still_set(&link, 0x1F, &[1, 1, 1, 0, 1, 0]).unwrap());
        b.set(&link, 0x1F, &map, &[1; 6]).unwrap();
        assert_eq!(sent(&log), [(command::SET_BUTTON, vec![0, 4, 0, 1, 1, 4]), (command::SET_BUTTON, vec![0, 0x60, 0, 6, 1, 6])]);
        assert!(!b.still_set(&link, 0x1F, &[1, 1, 1, 0, 1, 0]).unwrap());
    }

    #[test]
    fn after_a_crash() {
        let link = mouse().on(command::BUTTON, &[0, 4, 0], &[MEDIA_KEY, 2, 0, 10]).link();
        let b = Buttons::read(&link, 0x1F).unwrap().unwrap();
        assert!(b.left_over);
        assert_eq!(b.own[3][..3], [MOUSE, 1, 4], "from what is stored");
    }

    #[test]
    fn another_mouse() {
        assert!(Buttons::read(&Fake::default().link(), 0x1F).unwrap().is_none());
        let odd = Fake::default().on(command::BUTTON, &[0, 1, 0], &[7, 7, 7]);
        assert!(Buttons::read(&odd.link(), 0x1F).unwrap().is_none());
    }

    #[test]
    fn presses() {
        let b = Buttons::read(&mouse().link(), 0x1F).unwrap().unwrap();
        assert_eq!(b.pressed(&[2, 0x0A, 0, 0, 0]), 0b1000);
        assert_eq!(b.pressed(&[2, 0x0A, 0, 0x0C, 0]), 0b101000);
        assert_eq!(b.pressed(&[2, 0xE9, 0, 0, 0]), 0, "a real media key");
        assert_eq!(b.pressed(&[2, 0, 0, 0, 0]), 0);
        assert_eq!(b.pressed(&[]), 0);
    }
}
