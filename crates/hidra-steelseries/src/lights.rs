//! Apex keyboards and QcK mousepads: only their lights, and nothing here
//! stores anything in them. Sources: docs/protocol/steelseries.md.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hidra_core::lighting::Effect;
use hidra_core::model::{Description, KeyLight, Kind, KEY_PLACES};
use hidra_core::panel::NoButtons;
use hidra_core::{Battery, Driver, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};

use crate::Wire;

const REPLY_TIME: Duration = Duration::from_millis(200);

/// Which keys a keyboard has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Keys {
    Full,
    Tkl,
    Mini,
}

/// Which keyboards have the newer way to start and stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Newer {
    No,
    Yes,
    /// From this firmware on.
    From((u32, u32, u32)),
}

#[derive(Debug, Clone, Copy)]
enum Speaks {
    /// A colour per key. `direct`: the command for colours.
    Keys { keys: Keys, direct: u8, newer: Newer },
    /// Apex 3 TKL: eight zones.
    Eight,
    /// Apex 3: ten zones.
    Ten,
    Mousepad,
}

#[derive(Debug)]
pub struct LightModel {
    pub pid: u16,
    pub name: &'static str,
    pub interface: i32,
    pub usage_page: Option<u16>,
    speaks: Speaks,
}

/// The command for colours of newer keyboards with a cable.
const NEW_DIRECT: u8 = 0x40;
const PRISM: Newer = Newer::From((1, 19, 7));

const fn per_key(pid: u16, name: &'static str, keys: Keys, direct: u8, newer: Newer) -> LightModel {
    LightModel { pid, name, interface: 1, usage_page: None, speaks: Speaks::Keys { keys, direct, newer } }
}

/// The commands are the same on the cable and through the receiver.
const fn wireless(pid: u16, name: &'static str) -> LightModel {
    LightModel { pid, name, interface: 3, usage_page: Some(0xFFC0), speaks: Speaks::Keys { keys: Keys::Tkl, direct: 0x61, newer: Newer::Yes } }
}

const fn mousepad(pid: u16, name: &'static str) -> LightModel {
    LightModel { pid, name, interface: 0, usage_page: None, speaks: Speaks::Mousepad }
}

/// Special editions have the name of the device they are.
pub static LIGHTS: &[LightModel] = &[
    per_key(0x161C, "Apex 5", Keys::Full, 0x3A, Newer::No),
    per_key(0x1612, "Apex 7", Keys::Full, 0x3A, Newer::No),
    per_key(0x1618, "Apex 7 TKL", Keys::Tkl, 0x3A, Newer::No),
    per_key(0x1610, "Apex Pro", Keys::Full, 0x3A, Newer::No),
    per_key(0x1614, "Apex Pro TKL", Keys::Tkl, 0x3A, PRISM),
    per_key(0x1634, "Apex 9 TKL", Keys::Tkl, NEW_DIRECT, PRISM),
    per_key(0x1620, "Apex 9 Mini", Keys::Mini, NEW_DIRECT, PRISM),
    per_key(0x1628, "Apex Pro TKL (2023)", Keys::Tkl, NEW_DIRECT, Newer::No),
    per_key(0x1642, "Apex Pro TKL Gen 3", Keys::Tkl, NEW_DIRECT, Newer::Yes),
    wireless(0x1630, "Apex Pro TKL Wireless (2023)"),
    wireless(0x1632, "Apex Pro TKL Wireless (2023)"),
    wireless(0x1644, "Apex Pro TKL Wireless Gen 3"),
    wireless(0x1646, "Apex Pro TKL Wireless Gen 3"),
    LightModel { pid: 0x161A, name: "Apex 3", interface: 3, usage_page: None, speaks: Speaks::Ten },
    LightModel { pid: 0x1622, name: "Apex 3 TKL", interface: 1, usage_page: Some(0xFFC0), speaks: Speaks::Eight },
    mousepad(0x150A, "QcK Prism Cloth M"),
    mousepad(0x150D, "QcK Prism Cloth XL"),
    mousepad(0x1514, "QcK Prism Cloth XL"),
    mousepad(0x151C, "QcK Prism Cloth XL"),
    mousepad(0x151E, "QcK Prism Cloth XL"),
    mousepad(0x1520, "QcK Prism Cloth XL"),
    mousepad(0x1516, "QcK Prism Cloth 3XL"),
    mousepad(0x1518, "QcK Prism Cloth 4XL"),
    mousepad(0x151A, "QcK Prism Cloth 5XL"),
];

/// The keys' numbers are those of the USB standard, from 4 on.
#[rustfmt::skip]
const NAMES: [&str; 97] = [
    "A", "B", "C", "D", "E", "F", "G", "H", "I", "J", "K", "L", "M", "N", "O", "P", "Q", "R", "S", "T", "U", "V", "W", "X", "Y", "Z",
    "1", "2", "3", "4", "5", "6", "7", "8", "9", "0", "Enter", "Esc", "Backspace", "Tab", "Space", "-", "=", "[", "]", "\\", "#", ";", "'", "`", ",", ".", "/",
    "Caps Lock", "F1", "F2", "F3", "F4", "F5", "F6", "F7", "F8", "F9", "F10", "F11", "F12", "PrtSc", "ScrLk", "Pause", "Ins", "Home", "PgUp", "Del", "End", "PgDn",
    "Right", "Left", "Down", "Up", "Num Lock", "Num /", "Num *", "Num -", "Num +", "Num Enter", "Num 1", "Num 2", "Num 3", "Num 4", "Num 5", "Num 6", "Num 7",
    "Num 8", "Num 9", "Num 0", "Num .", "< >",
];
/// From 0xE0 on.
const SIDES: [&str; 8] = ["Left Ctrl", "Left Shift", "Left Alt", "Left Win", "Right Ctrl", "Right Shift", "Right Alt", "Right Win"];

/// Every key with a light on any of them; a keyboard ignores the others. 0x87
/// to 0x8B are on Japanese ones, 0xF0 is Fn and 0xFB the media key.
fn codes() -> impl Iterator<Item = u8> {
    (0x04..=0x64).chain(0x87..=0x8B).chain(0xE0..=0xE7).chain([0xF0, 0xFB])
}

/// "" for keys it doesn't have, or that have no place in our picture.
fn key_name(keys: Keys, code: u8) -> &'static str {
    let there = match (keys, code) {
        (Keys::Full, _) => true,
        (_, 0x46..=0x48 | 0x53..=0x63) => false,
        (Keys::Mini, 0x35 | 0x3A..=0x45 | 0x49..=0x52) => false,
        _ => true,
    };
    match code {
        _ if !there => "",
        0x04..=0x64 => NAMES[usize::from(code) - 4],
        0xE0..=0xE7 => SIDES[usize::from(code) - 0xE0],
        0xF0 => "Menu", // Fn is where others have that
        _ => "",
    }
}

impl LightModel {
    pub fn find(pid: u16) -> Option<&'static Self> {
        LIGHTS.iter().find(|m| m.pid == pid)
    }

    pub fn kind(&self) -> Kind {
        if matches!(self.speaks, Speaks::Mousepad) { Kind::Mousepad } else { Kind::Keyboard }
    }

    pub fn model(&self) -> &'static ModelInfo {
        let zones = |n: u8| (0..n).map(|i| KeyLight { name: format!("Zone {}", i + 1), along: (u16::from(i) * 255 / u16::from(n - 1)) as u8 }).collect();
        let place = |name: &str| KEY_PLACES.iter().find(|p| p.name == name).map_or(0, |p| p.along);
        let keys = match self.speaks {
            Speaks::Keys { keys, .. } => codes().map(|c| key_name(keys, c)).map(|n| KeyLight { name: n.into(), along: place(n) }).collect(),
            Speaks::Eight => zones(8),
            Speaks::Ten => zones(10),
            Speaks::Mousepad => Vec::new(),
        };
        let leds: &[&str] = if keys.is_empty() { &["Bottom", "Top"] } else { &["Keys"] };
        Description {
            name: self.name.into(),
            kind: self.kind(),
            buttons: Vec::new(),
            protected: Vec::new(),
            dpi_button: None,
            dpi_back_button: None,
            dpi_range: None,
            dpi_steps: None,
            leds: leds.iter().map(|l| l.to_string()).collect(),
            keys,
            groups: Vec::new(),
        }
        .model()
    }
}

/// The firmware version in an answer to `90`: text, sometimes with zeros in
/// between.
fn version(report: &[u8]) -> Option<(u32, u32, u32)> {
    let text: String = report.strip_prefix(&[0x90])?.iter().filter(|b| **b != 0).map(|b| char::from(*b)).collect();
    text.split(|c: char| !c.is_ascii_digit() && c != '.').find_map(|t| {
        let mut n = t.split('.').map(|n| n.parse().ok());
        Some((n.next()??, n.next()??, n.next()??))
    })
}

pub struct Link {
    about: &'static LightModel,
    wire: Mutex<Box<dyn Wire>>,
    gone: AtomicBool,
}

impl Link {
    pub fn new(about: &'static LightModel, wire: impl Wire + 'static) -> Arc<Self> {
        Arc::new(Self { about, wire: Mutex::new(Box::new(wire)), gone: AtomicBool::new(false) })
    }

    /// Use the wire; any failure means the device is gone.
    fn with<T>(&self, f: impl FnOnce(&mut dyn Wire) -> Result<T, TransportError>) -> Result<T, TransportError> {
        let mut wire = self.wire.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut **wire).inspect_err(|_| self.gone.store(true, Ordering::SeqCst))
    }

    fn still_there(&self) -> Result<(), TransportError> {
        if self.gone.load(Ordering::SeqCst) { Err(TransportError("unplugged".into())) } else { Ok(()) }
    }

    /// Whether it starts and stops in the newer way.
    fn is_newer(&self, newer: Newer) -> Result<bool, TransportError> {
        let Newer::From(first) = newer else { return Ok(newer == Newer::Yes) };
        self.with(|w| {
            while !w.read(0)?.is_empty() {} // old reports
            w.write(&[0x90])?;
            let end = Instant::now() + REPLY_TIME;
            loop {
                let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
                if left == 0 {
                    return Ok(false);
                }
                if let Some(v) = version(&w.read(left)?) {
                    return Ok(v >= first);
                }
            }
        })
    }

    fn show(&self, newer: bool, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        let all = colors.as_flattened();
        self.with(|w| match self.about.speaks {
            Speaks::Keys { direct, .. } => {
                let command = if newer && direct == 0x3A { NEW_DIRECT } else { direct };
                let n = colors.len().min(w.feature_len().saturating_sub(2) / 4);
                let keys = codes().zip(colors).take(n).flat_map(|(key, [r, g, b])| [key, *r, *g, *b]);
                w.feature(&[command, n as u8].into_iter().chain(keys).collect::<Vec<_>>())
            }
            Speaks::Eight => w.write(&[&[0x21, 0xFF], all].concat()),
            Speaks::Ten => w.write(&[&[0x0B, 0], all].concat()),
            Speaks::Mousepad => {
                let &[[r, g, b], [r2, g2, b2]] = colors else { return Ok(()) };
                let first = [0x0E, 0, 2, 0, r, g, b, 0xFF, 0x32, 0xC8, 0, 0, 0, 1, 0, 0];
                let second = [r2, g2, b2, 0xFF, 0x32, 0xC8, 0, 0, 1, 1, 0, 1];
                w.feature(&[&first[..], &second].concat())?;
                w.write(&[0x0D])
            }
        })
    }

    /// Brightness at its highest, where it would dim our colours.
    fn bright(&self) -> Result<(), TransportError> {
        match self.about.speaks {
            Speaks::Eight => self.with(|w| w.write(&[0x23, 0x10])),
            Speaks::Ten => self.with(|w| w.write(&[0x0A, 0, 0x64])),
            Speaks::Keys { .. } | Speaks::Mousepad => Ok(()),
        }
    }
}

pub struct LightDriver(pub Arc<Link>);

impl Driver for LightDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        self.0.still_there().map(|()| None)
    }

    fn always_on(&self) -> bool {
        true
    }
}

pub struct Lit {
    pub model: &'static ModelInfo,
    pub link: Arc<Link>,
}

/// A device we hold.
struct Held {
    link: Arc<Link>,
    newer: bool,
    /// It shows our colours.
    ours: AtomicBool,
}

/// Everything we hold, for [`restore_all`].
static HELD: Mutex<Vec<Arc<Held>>> = Mutex::new(Vec::new());

pub fn restore_all() {
    let all = HELD.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default();
    all.iter().for_each(|h| h.release());
}

impl Held {
    /// Back to the keyboard's own lighting, once. The others can't do that.
    fn release(&self) {
        if self.ours.swap(false, Ordering::SeqCst) && matches!(self.link.about.speaks, Speaks::Keys { .. }) {
            let _ = self.link.with(|w| w.write(&[if self.newer { 0x41 } else { 0x3B }]));
        }
    }
}

impl Mouse for Lit {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let newer = match self.link.about.speaks {
            Speaks::Keys { newer, .. } => self.link.is_newer(newer)?,
            _ => false,
        };
        let held = Arc::new(Held { link: Arc::clone(&self.link), newer, ours: AtomicBool::new(false) });
        if let Ok(mut all) = HELD.lock() {
            all.push(Arc::clone(&held));
        }
        Ok((Arc::new(Control(held)), Box::new(NoButtons)))
    }

    /// We can't see whether it shows colours of ours.
    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        Ok(false)
    }
}

/// Gives the device back when the app lets go of it.
struct Control(Arc<Held>);

impl Drop for Control {
    fn drop(&mut self) {
        if let Ok(mut all) = HELD.lock() {
            all.retain(|h| !Arc::ptr_eq(h, &self.0));
        }
        self.0.release();
    }
}

impl MouseControl for Control {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        self.0.link.still_there().map(|()| true)
    }

    fn set_key_map(&self, _: &[u8]) -> Result<(), TransportError> {
        Ok(())
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        if leds.is_empty() {
            return Ok(());
        }
        let h = &self.0;
        if !h.ours.swap(true, Ordering::SeqCst) && h.newer {
            h.link.with(|w| w.feature(&[0x4B]))?;
        }
        h.link.show(h.newer, leds)
    }

    /// Plays nothing by itself, but can go back to its own lighting.
    fn show_effect(&self, effect: Effect, _: &[[u8; 3]], _: u8) -> Result<bool, TransportError> {
        if effect == Effect::Own {
            self.0.release();
        }
        Ok(effect == Effect::Own)
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        self.0.link.bright().map(|()| false)
    }

    fn set_dpi(&self, _: u16) -> Result<(), TransportError> {
        Ok(())
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whether it was a feature report, and the command.
    type Log = Arc<Mutex<Vec<(bool, Vec<u8>)>>>;

    struct Fake {
        log: Log,
        version: Vec<u8>,
        answer: Vec<u8>,
        feature_len: usize,
    }

    impl Wire for Fake {
        fn write(&mut self, p: &[u8]) -> Result<(), TransportError> {
            if p == [0x90] {
                self.answer = self.version.clone();
            }
            self.log.lock().unwrap().push((false, p.to_vec()));
            Ok(())
        }

        fn read(&mut self, timeout: i32) -> Result<Vec<u8>, TransportError> {
            if self.answer.is_empty() {
                std::thread::sleep(Duration::from_millis(timeout as u64));
            }
            Ok(std::mem::take(&mut self.answer))
        }

        fn feature_len(&self) -> usize {
            self.feature_len
        }

        fn feature(&mut self, p: &[u8]) -> Result<(), TransportError> {
            assert!(p.len() <= self.feature_len);
            self.log.lock().unwrap().push((true, p.to_vec()));
            Ok(())
        }
    }

    /// Serialises the tests, since [`restore_all`] is for all devices.
    static ONE: Mutex<()> = Mutex::new(());

    /// What is sent when every light gets its number as red, and then when the
    /// device is given back.
    fn sent(pid: u16, version: &str, feature_len: usize) -> Vec<(bool, Vec<u8>)> {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let log = Log::default();
        let about = LightModel::find(pid).unwrap();
        let version = [&[0x90], version.as_bytes()].concat();
        let link = Link::new(about, Fake { log: Arc::clone(&log), version, answer: Vec::new(), feature_len });
        let mut lit = Lit { model: about.model(), link };
        let n = lit.model.keyboard.map_or(lit.model.leds.len(), |k| k.light_names.len());
        let (c, _) = lit.take_over().unwrap();
        c.ensure_full_brightness().unwrap();
        c.set_lighting(&(0..n).map(|i| [i as u8, 0, 9]).collect::<Vec<_>>()).unwrap();
        assert!(!c.show_effect(Effect::Static, &[], 100).unwrap());
        assert!(c.show_effect(Effect::Own, &[], 100).unwrap());
        restore_all();
        drop(c);
        let sent = log.lock().unwrap().clone();
        sent
    }

    #[test]
    fn older_keyboards() {
        let s = sent(0x1612, "", 642);
        assert_eq!(s.len(), 2);
        assert_eq!((s[0].0, &s[0].1[..10], s[0].1.len()), (true, &[0x3A, 112, 4, 0, 0, 9, 5, 1, 0, 9][..], 2 + 112 * 4));
        assert_eq!(s[1], (false, vec![0x3B]), "back to its own lighting, once");
    }

    #[test]
    fn newer_keyboards() {
        for (pid, version, direct, newer) in [
            (0x1614, "1.19.7", 0x40, true),
            (0x1614, "1.19.6", 0x3A, false),
            (0x1634, "2.0.0", 0x40, true),
            (0x1620, "?", 0x40, false),
        ] {
            let s = sent(pid, version, 512);
            assert_eq!(s[0], (false, vec![0x90]));
            assert_eq!(s.iter().any(|s| *s == (true, vec![0x4B])), newer, "{version}");
            assert_eq!(s[s.len() - 2].1[0], direct, "{version}");
            assert_eq!(s.last().unwrap().1, [if newer { 0x41 } else { 0x3B }]);
        }
        assert_eq!(sent(0x1646, "", 642)[1].1[0], 0x61);
        assert_eq!(sent(0x1628, "", 642)[0].1[0], 0x40);
    }

    #[test]
    fn a_short_report() {
        let s = sent(0x1612, "", 64);
        assert_eq!((s[0].1[1], s[0].1.len()), (15, 62));
    }

    #[test]
    fn versions() {
        assert_eq!(version(&[&[0x90][..], b"1.19.7\0\0"].concat()), Some((1, 19, 7)));
        assert_eq!(version(&[0x90, b'K', b' ', b'1', 0, b'.', 0, b'2', 0, b'.', 0, b'3', 0]), Some((1, 2, 3)));
        assert_eq!((version(b"1.2.3"), version(&[0x90, 1, 2]), version(&[])), (None, None, None));
    }

    #[test]
    fn zones() {
        let s = sent(0x1622, "", 0);
        assert_eq!((&s[0].1[..], &s[1].1[..8], s[1].1.len()), (&[0x23, 0x10][..], &[0x21, 0xFF, 0, 0, 9, 1, 0, 9][..], 26));
        let s = sent(0x161A, "", 0);
        assert_eq!((&s[0].1[..], &s[1].1[..5], s[1].1.len(), s.len()), (&[0x0A, 0, 0x64][..], &[0x0B, 0, 0, 0, 9][..], 32, 2));
    }

    #[test]
    fn a_mousepad() {
        let s = sent(0x150D, "", 524);
        let colors = [0x0E, 0, 2, 0, 0, 0, 9, 0xFF, 0x32, 0xC8, 0, 0, 0, 1, 0, 0, 1, 0, 9, 0xFF, 0x32, 0xC8, 0, 0, 1, 1, 0, 1];
        assert_eq!(s, [(true, colors.to_vec()), (false, vec![0x0D])]);
    }

    #[test]
    fn the_table_makes_sense() {
        assert_eq!((codes().count(), NAMES[0x31 - 4], NAMES[0x63 - 4], NAMES[0x64 - 4]), (112, "\\", "Num .", "< >"));
        let pids: std::collections::BTreeSet<_> = LIGHTS.iter().map(|m| m.pid).collect();
        assert_eq!(pids.len(), LIGHTS.len());
        for m in LIGHTS {
            let Some(k) = m.model().keyboard else { continue };
            let mut seen = std::collections::BTreeSet::new();
            for n in k.light_names.iter().filter(|n| !n.is_empty()) {
                assert!(seen.insert(*n), "{}: {n} twice", m.name);
                assert!(n.starts_with("Zone ") || KEY_PLACES.iter().any(|p| p.name == *n), "{}: {n}", m.name);
            }
        }
        let has = |pid, key: &str| LightModel::find(pid).unwrap().model().keyboard.unwrap().light_names.contains(&key);
        assert_eq!([has(0x1612, "Num 5"), has(0x1618, "Num 5"), has(0x1618, "Up"), has(0x1620, "Up"), has(0x1620, "Esc")], [true, false, true, false, true]);
    }
}
