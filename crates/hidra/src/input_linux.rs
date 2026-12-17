//! Perform bind actions with a keyboard and a mouse made by software (uinput).
//! Programs can't tell them from real ones, on X11 and on Wayland.
//!
//! They only have keys, no characters. Which key gives which character depends
//! on the user's layout; X11 knows it, and Wayland desktops pass it on to their X11
//! part.

use std::collections::BTreeMap;
use std::sync::{Mutex, Once};
use std::time::Duration;

use evdev::uinput::VirtualDevice;
use evdev::{AttributeSet, EventType, InputEvent, KeyCode, RelativeAxisCode};
use hidra_core::binds::{Action, MouseButton, Vk};
use x11rb::connection::Connection;
use x11rb::protocol::xkb::ConnectionExt as _;
use x11rb::protocol::xproto::ConnectionExt as _;
use xkeysym::Keysym;

/// Between the keys of a text; a program that is slow would miss some.
const PACE: Duration = Duration::from_millis(3);

/// The key with this Windows code, on an American keyboard.
fn key(vk: Vk) -> Option<KeyCode> {
    const LETTERS: [KeyCode; 26] = [
        KeyCode::KEY_A, KeyCode::KEY_B, KeyCode::KEY_C, KeyCode::KEY_D, KeyCode::KEY_E, KeyCode::KEY_F, KeyCode::KEY_G, KeyCode::KEY_H, KeyCode::KEY_I,
        KeyCode::KEY_J, KeyCode::KEY_K, KeyCode::KEY_L, KeyCode::KEY_M, KeyCode::KEY_N, KeyCode::KEY_O, KeyCode::KEY_P, KeyCode::KEY_Q, KeyCode::KEY_R,
        KeyCode::KEY_S, KeyCode::KEY_T, KeyCode::KEY_U, KeyCode::KEY_V, KeyCode::KEY_W, KeyCode::KEY_X, KeyCode::KEY_Y, KeyCode::KEY_Z,
    ];
    const PAD: [KeyCode; 10] = [
        KeyCode::KEY_KP0, KeyCode::KEY_KP1, KeyCode::KEY_KP2, KeyCode::KEY_KP3, KeyCode::KEY_KP4, KeyCode::KEY_KP5, KeyCode::KEY_KP6, KeyCode::KEY_KP7,
        KeyCode::KEY_KP8, KeyCode::KEY_KP9,
    ];
    let after = |first: KeyCode, n: u16| KeyCode::new(first.code() + n);
    Some(match vk {
        0x41..=0x5A => LETTERS[usize::from(vk - 0x41)],
        0x30 => KeyCode::KEY_0,
        0x31..=0x39 => after(KeyCode::KEY_1, vk - 0x31),
        0x60..=0x69 => PAD[usize::from(vk - 0x60)],
        0x70..=0x79 => after(KeyCode::KEY_F1, vk - 0x70),
        0x7A => KeyCode::KEY_F11,
        0x7B => KeyCode::KEY_F12,
        0x7C..=0x87 => after(KeyCode::KEY_F13, vk - 0x7C),
        0x08 => KeyCode::KEY_BACKSPACE,
        0x09 => KeyCode::KEY_TAB,
        0x0D => KeyCode::KEY_ENTER,
        0x10 => KeyCode::KEY_LEFTSHIFT,
        0x11 => KeyCode::KEY_LEFTCTRL,
        0x12 => KeyCode::KEY_LEFTALT,
        0x14 => KeyCode::KEY_CAPSLOCK,
        0x1B => KeyCode::KEY_ESC,
        0x20 => KeyCode::KEY_SPACE,
        0x21 => KeyCode::KEY_PAGEUP,
        0x22 => KeyCode::KEY_PAGEDOWN,
        0x23 => KeyCode::KEY_END,
        0x24 => KeyCode::KEY_HOME,
        0x25 => KeyCode::KEY_LEFT,
        0x26 => KeyCode::KEY_UP,
        0x27 => KeyCode::KEY_RIGHT,
        0x28 => KeyCode::KEY_DOWN,
        0x2C => KeyCode::KEY_SYSRQ,
        0x2D => KeyCode::KEY_INSERT,
        0x2E => KeyCode::KEY_DELETE,
        0x5B => KeyCode::KEY_LEFTMETA,
        0xAD => KeyCode::KEY_MUTE,
        0xAE => KeyCode::KEY_VOLUMEDOWN,
        0xAF => KeyCode::KEY_VOLUMEUP,
        0xB0 => KeyCode::KEY_NEXTSONG,
        0xB1 => KeyCode::KEY_PREVIOUSSONG,
        0xB2 => KeyCode::KEY_STOPCD,
        0xB3 => KeyCode::KEY_PLAYPAUSE,
        0xBB => KeyCode::KEY_EQUAL,
        0xBC => KeyCode::KEY_COMMA,
        0xBD => KeyCode::KEY_MINUS,
        0xBE => KeyCode::KEY_DOT,
        _ => return None,
    })
}

fn button(b: &MouseButton) -> KeyCode {
    match b {
        MouseButton::Left => KeyCode::BTN_LEFT,
        MouseButton::Right => KeyCode::BTN_RIGHT,
        MouseButton::Middle => KeyCode::BTN_MIDDLE,
        MouseButton::Back => KeyCode::BTN_SIDE,
        MouseButton::Forward => KeyCode::BTN_EXTRA,
    }
}

/// The same on the user's own: Ctrl+Z is wherever their Z is.
fn key_on(vk: Vk, layout: &BTreeMap<char, Stroke>) -> Option<KeyCode> {
    let c = match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_ascii_lowercase(),
        0xBB => '=',
        0xBC => ',',
        0xBD => '-',
        0xBE => '.',
        _ => return key(vk),
    };
    layout.get(&c).map(|s| KeyCode::new(s.key)).or_else(|| key(vk))
}

struct Devices {
    keyboard: VirtualDevice,
    mouse: VirtualDevice,
    /// How many binds hold each key or button. With two of them on Ctrl, it goes
    /// up with the last one.
    held: BTreeMap<u16, usize>,
    /// What we pressed for a bind, as the layout may be another when it goes up.
    pressed: BTreeMap<Vec<Vk>, Vec<KeyCode>>,
}

impl Devices {
    fn new() -> std::io::Result<Self> {
        // Every key that a text may need is among the first ones.
        let keys: AttributeSet<KeyCode> = (1..=KeyCode::KEY_MICMUTE.code()).map(KeyCode::new).collect();
        let keyboard = VirtualDevice::builder()?.name("Hidra keyboard").with_keys(&keys)?.build()?;
        let buttons: AttributeSet<KeyCode> = [KeyCode::BTN_LEFT, KeyCode::BTN_RIGHT, KeyCode::BTN_MIDDLE, KeyCode::BTN_SIDE, KeyCode::BTN_EXTRA].into_iter().collect();
        // Without these nothing takes it for a mouse.
        let axes: AttributeSet<RelativeAxisCode> = [RelativeAxisCode::REL_X, RelativeAxisCode::REL_Y].into_iter().collect();
        let mouse = VirtualDevice::builder()?.name("Hidra mouse").with_keys(&buttons)?.with_relative_axes(&axes)?.build()?;
        Ok(Self { keyboard, mouse, held: BTreeMap::new(), pressed: BTreeMap::new() })
    }

    fn set(&mut self, k: KeyCode, down: bool) {
        let n = self.held.entry(k.code()).or_default();
        let before = *n;
        *n = if down { before + 1 } else { before.saturating_sub(1) };
        if (before == 0) == (*n == 0) {
            return;
        }
        let device = if (0x110..0x120).contains(&k.code()) { &mut self.mouse } else { &mut self.keyboard };
        if let Err(e) = device.emit(&[InputEvent::new(EventType::KEY.0, k.code(), i32::from(down))]) {
            tracing::warn!("cannot press a key: {e}");
        }
    }
}

/// Made as early as we may and kept: a desktop needs a moment to notice them.
fn devices() -> Option<&'static Mutex<Devices>> {
    static ALL: Mutex<Option<&Mutex<Devices>>> = Mutex::new(None);
    static FAILED: Once = Once::new();
    let mut all = ALL.lock().unwrap();
    if all.is_none() {
        match Devices::new() {
            Ok(d) => *all = Some(Box::leak(Box::new(Mutex::new(d)))),
            // Once: someone may allow it while we run, so this is tried again.
            Err(e) => FAILED.call_once(|| tracing::error!("no virtual keyboard, so binds do nothing: {e}")),
        }
    }
    *all
}

/// Make them, if that isn't done yet. False if this user may not.
pub fn init() -> bool {
    devices().is_some()
}

/// A key with what to hold for one character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Stroke {
    key: u16,
    shift: bool,
    alt_gr: bool,
}

/// What the keys give: for each key from `first` on, `per_key` symbols. Each
/// group (a layout the user can switch to) has two of them, plain and with
/// Shift; after the first two groups come those with AltGr.
fn strokes(first: u8, per_key: usize, symbols: &[u32], group: usize, caps: bool) -> BTreeMap<char, Stroke> {
    let mut all = BTreeMap::new();
    // Plain first: the simplest way to a character wins.
    for (level, at) in [(0, 0), (1, 1), (2, 4), (3, 5)] {
        for (i, key) in symbols.chunks(per_key.max(1)).enumerate() {
            let code = u16::from(first) + i as u16;
            let Some(c) = key.get(at + 2 * group).and_then(|s| Keysym::new(*s).key_char()) else { continue };
            // X11 counts keys from 8.
            let Some(key) = code.checked_sub(8).filter(|k| *k > 0) else { continue };
            let shift = (level % 2 == 1) != (caps && c.is_alphabetic());
            all.entry(c).or_insert(Stroke { key, shift, alt_gr: level > 1 });
        }
    }
    all
}

/// The user's layout as it is now.
fn layout() -> Result<BTreeMap<char, Stroke>, Box<dyn std::error::Error>> {
    let (x, _) = x11rb::connect(None)?;
    let (first, last) = (x.setup().min_keycode, x.setup().max_keycode);
    x.xkb_use_extension(1, 0)?.reply()?;
    let state = x.xkb_get_state(x11rb::protocol::xkb::ID::USE_CORE_KBD.into())?.reply()?;
    let map = x.get_keyboard_mapping(first, last - first + 1)?.reply()?;
    let caps = u16::from(state.locked_mods) & u16::from(x11rb::protocol::xproto::KeyButMask::LOCK) != 0;
    let group = usize::from(u8::from(state.group)).min(1);
    Ok(strokes(first, usize::from(map.keysyms_per_keycode), &map.keysyms, group, caps))
}

/// An American keyboard, for when there is nobody to ask.
fn american() -> BTreeMap<char, Stroke> {
    const ROWS: [(u16, &str, &str); 4] = [(2, "1234567890-=", "!@#$%^&*()_+"), (16, "qwertyuiop[]", "QWERTYUIOP{}"), (30, "asdfghjkl;'`", "ASDFGHJKL:\"~"), (43, "\\zxcvbnm,./", "|ZXCVBNM<>?")];
    let mut all = BTreeMap::from([(' ', Stroke { key: 57, shift: false, alt_gr: false })]);
    for (first, plain, shifted) in ROWS {
        for (row, shift) in [(plain, false), (shifted, true)] {
            all.extend(row.chars().zip(first..).map(|(c, key)| (c, Stroke { key, shift, alt_gr: false })));
        }
    }
    all
}

fn type_text(text: &str, devices: &Mutex<Devices>) {
    let layout = layout().unwrap_or_else(|e| {
        tracing::warn!("typing as on an American keyboard: {e}");
        american()
    });
    let mut missing = String::new();
    for c in text.chars().filter(|c| *c != '\r') {
        let stroke = match c {
            '\n' => Some(Stroke { key: KeyCode::KEY_ENTER.code(), shift: false, alt_gr: false }),
            '\t' => Some(Stroke { key: KeyCode::KEY_TAB.code(), shift: false, alt_gr: false }),
            c => layout.get(&c).copied(),
        };
        let Some(s) = stroke else {
            missing.push(c);
            continue;
        };
        let mut d = devices.lock().unwrap();
        let hold = [(s.shift, KeyCode::KEY_LEFTSHIFT), (s.alt_gr, KeyCode::KEY_RIGHTALT)];
        let keys: Vec<_> = hold.into_iter().filter(|(on, _)| *on).map(|(_, k)| k).chain([KeyCode::new(s.key)]).collect();
        keys.iter().for_each(|k| d.set(*k, true));
        keys.iter().rev().for_each(|k| d.set(*k, false));
        drop(d);
        std::thread::sleep(PACE);
    }
    if !missing.is_empty() {
        tracing::warn!("no key of this layout gives {missing:?}");
    }
}

/// Perform the press (`down = true`) or release half of an action.
pub fn perform(action: &Action, down: bool) {
    match action {
        Action::Launch(path) if down => {
            if let Err(e) = crate::sys::start_program(path.as_ref(), None) {
                tracing::warn!("launch {path}: {e}");
            }
            return;
        }
        Action::Keys(_) | Action::Mouse(_) | Action::Text(_) => {}
        // The worker handles these; they need the device or a thread.
        Action::Dpi(_) | Action::Macro(_) | Action::Keyboard(_) | Action::Switch(_) | Action::Launch(_) | Action::Disabled => return,
    }
    let Some(devices) = devices() else { return };
    match action {
        Action::Keys(keys) => {
            if down {
                let layout = layout().unwrap_or_default();
                let codes: Vec<KeyCode> = keys.iter().filter_map(|k| key_on(*k, &layout)).collect();
                let mut d = devices.lock().unwrap();
                codes.iter().for_each(|k| d.set(*k, true));
                d.pressed.insert(keys.clone(), codes);
            } else {
                let mut d = devices.lock().unwrap();
                let codes = d.pressed.get(keys).cloned().unwrap_or_default();
                codes.iter().rev().for_each(|k| d.set(*k, false));
            }
        }
        Action::Mouse(b) => devices.lock().unwrap().set(button(b), down),
        Action::Text(text) if down => type_text(text, devices),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::binds::parse_action;

    #[test]
    fn every_key_of_a_bind_exists() {
        let names = ["a", "Z", "0", "9", "f1", "f10", "f11", "f12", "f13", "f24", "num0", "num9", "ctrl", "shift", "alt", "win", "enter", "esc", "tab", "space", "backspace", "delete"];
        let more = ["insert", "home", "end", "pageup", "pagedown", "up", "down", "left", "right", "printscreen", "capslock", "minus", "equals", "comma", "period"];
        let media = ["media:play_pause", "media:next", "media:prev", "media:stop", "media:volume_up", "media:volume_down", "media:mute"];
        let mut seen = Vec::new();
        for n in names.iter().chain(&more).chain(&media) {
            let Ok(Action::Keys(k)) = parse_action(n) else { panic!("{n}") };
            seen.push(key(k[0]).unwrap_or_else(|| panic!("{n}")).code());
        }
        let n = seen.len();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), n, "no two on the same key");
        assert_eq!([0x70, 0x79, 0x7A, 0x87].map(|v| key(v).unwrap()), [KeyCode::KEY_F1, KeyCode::KEY_F10, KeyCode::KEY_F11, KeyCode::KEY_F24]);
    }

    #[test]
    fn characters_of_a_layout() {
        // Keys 24 and 25 of a German keyboard, with a Russian one as second group.
        let symbols = [0x71, 0x51, 0x6CA, 0x6EA, 0x40, 0x7D9, 0x77, 0x57, 0x6C3, 0x6E3, 0x1B3, 0x1A3];
        let s = strokes(24, 6, &symbols, 0, false);
        assert_eq!(s[&'q'], Stroke { key: 16, shift: false, alt_gr: false });
        assert_eq!(s[&'W'], Stroke { key: 17, shift: true, alt_gr: false });
        assert_eq!(s[&'@'], Stroke { key: 16, shift: false, alt_gr: true });
        let russian = strokes(24, 6, &symbols, 1, false);
        assert_eq!(russian[&'й'], Stroke { key: 16, shift: false, alt_gr: false });
        assert!(strokes(24, 6, &symbols, 0, true)[&'q'].shift, "Caps Lock is on");
    }

    #[test]
    fn binds_follow_the_layout() {
        let french = BTreeMap::from([('z', Stroke { key: 17, shift: false, alt_gr: false }), ('1', Stroke { key: 2, shift: true, alt_gr: false })]);
        assert_eq!([0x5A, 0x31, 0x70, 0x41].map(|v| key_on(v, &french).unwrap()), [KeyCode::KEY_W, KeyCode::KEY_1, KeyCode::KEY_F1, KeyCode::KEY_A]);
    }

    #[test]
    fn american_keys() {
        let a = american();
        for (c, key, shift) in [('a', 30, false), ('Z', 44, true), ('?', 53, true), ('\\', 43, false), ('=', 13, false), ('`', 41, false)] {
            assert_eq!(a[&c], Stroke { key, shift, alt_gr: false }, "{c}");
        }
    }

    /// Reads back what the virtual devices do.
    #[test]
    #[ignore = "needs /dev/uinput and /dev/input"]
    fn real_devices() {
        let d = devices().expect("may not make a keyboard");
        let nodes = |v: &mut VirtualDevice| v.enumerate_dev_nodes_blocking().unwrap().next().unwrap().unwrap();
        let mut keyboard = evdev::Device::open(nodes(&mut d.lock().unwrap().keyboard)).unwrap();
        for (a, down) in [("ctrl+z", true), ("ctrl", true), ("ctrl+z", false), ("ctrl", false)] {
            perform(&parse_action(a).unwrap(), down);
        }
        perform(&Action::Text("aB\n".into()), true);
        let mut seen = Vec::new();
        while seen.len() < 12 {
            seen.extend(keyboard.fetch_events().unwrap().filter(|e| e.event_type() == EventType::KEY).map(|e| (KeyCode::new(e.code()), e.value())));
        }
        use KeyCode as K;
        let expected = [(K::KEY_LEFTCTRL, 1), (K::KEY_Z, 1), (K::KEY_Z, 0), (K::KEY_LEFTCTRL, 0), (K::KEY_A, 1), (K::KEY_A, 0)];
        assert_eq!(seen[..6], expected);
        assert_eq!(seen[6..], [(K::KEY_LEFTSHIFT, 1), (K::KEY_B, 1), (K::KEY_B, 0), (K::KEY_LEFTSHIFT, 0), (K::KEY_ENTER, 1), (K::KEY_ENTER, 0)]);
    }
}
