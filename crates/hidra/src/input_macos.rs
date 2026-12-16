//! Perform bind actions with events of our own (CGEvent). macOS allows that once the
//! user has ticked Hidra under Privacy & Security, Accessibility.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::{Mutex, Once};
use std::time::Duration;

use hidra_core::binds::{Action, MouseButton, Vk};
use objc2_app_kit::{NSEvent, NSEventModifierFlags, NSEventType};
use objc2_core_graphics::{
    CGEvent, CGEventField, CGEventFlags, CGEventSource, CGEventSourceStateID, CGEventTapLocation, CGEventType, CGMouseButton, CGPreflightPostEventAccess, CGRequestPostEventAccess,
};
use objc2_foundation::NSPoint;

/// Between the parts of a text; a program that is slow would miss some.
const PACE: Duration = Duration::from_millis(5);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    /// The number of a key, which is a place on the keyboard.
    Plain(u16),
    /// Volume and music keys have numbers of their own (IOKit's ev_keymap.h).
    Media(isize),
    Button(u32),
}

/// The key with this Windows code, on an American keyboard (Carbon's Events.h).
fn key(vk: Vk) -> Option<Key> {
    const LETTERS: [u16; 26] = [0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6];
    const DIGITS: [u16; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];
    const PAD: [u16; 10] = [82, 83, 84, 85, 86, 87, 88, 89, 91, 92];
    const F: [u16; 20] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111, 105, 107, 113, 106, 64, 79, 80, 90];
    Some(Key::Plain(match vk {
        0x41..=0x5A => LETTERS[usize::from(vk - 0x41)],
        0x30..=0x39 => DIGITS[usize::from(vk - 0x30)],
        0x60..=0x69 => PAD[usize::from(vk - 0x60)],
        // There are no keys after F20 here.
        0x70..=0x83 => F[usize::from(vk - 0x70)],
        0x08 => 51,
        0x09 => 48,
        0x0D => 36,
        0x10 => 56,
        0x11 => 59,
        0x12 => 58,
        0x14 => 57,
        0x1B => 53,
        0x20 => 49,
        0x21 => 116,
        0x22 => 121,
        0x23 => 119,
        0x24 => 115,
        0x25 => 123,
        0x26 => 126,
        0x27 => 124,
        0x28 => 125,
        // Insert is where Help is on a Mac keyboard.
        0x2D => 114,
        0x2E => 117,
        0x5B => 55,
        0xBB => 24,
        0xBC => 43,
        0xBD => 27,
        0xBE => 47,
        0xAD => return Some(Key::Media(7)),
        0xAE => return Some(Key::Media(1)),
        0xAF => return Some(Key::Media(0)),
        0xB0 => return Some(Key::Media(17)),
        0xB1 => return Some(Key::Media(18)),
        0xB3 => return Some(Key::Media(16)),
        _ => return None,
    }))
}

/// The same on the user's own: Cmd+Z is wherever their Z is.
fn key_on(vk: Vk, layout: &BTreeMap<char, u16>) -> Option<Key> {
    let c = match vk {
        0x30..=0x39 | 0x41..=0x5A => char::from(vk as u8).to_ascii_lowercase(),
        0xBB => '=',
        0xBC => ',',
        0xBD => '-',
        0xBE => '.',
        _ => return key(vk),
    };
    layout.get(&c).map(|k| Key::Plain(*k)).or_else(|| key(vk))
}

fn modifier(key: Key) -> CGEventFlags {
    match key {
        Key::Plain(56) => CGEventFlags::MaskShift,
        Key::Plain(59) => CGEventFlags::MaskControl,
        Key::Plain(58) => CGEventFlags::MaskAlternate,
        Key::Plain(55) => CGEventFlags::MaskCommand,
        _ => CGEventFlags::empty(),
    }
}

static LAYOUT: Mutex<BTreeMap<char, u16>> = Mutex::new(BTreeMap::new());

#[link(name = "Carbon", kind = "framework")]
extern "C" {
    static kTISPropertyUnicodeKeyLayoutData: *const c_void;
    fn TISCopyCurrentASCIICapableKeyboardLayoutInputSource() -> *const c_void;
    fn TISGetInputSourceProperty(source: *const c_void, key: *const c_void) -> *const c_void;
    fn LMGetKbdType() -> u8;
    fn UCKeyTranslate(layout: *const c_void, key: u16, action: u16, modifiers: u32, keyboard: u32, options: u32, dead: *mut u32, max: usize, len: *mut usize, text: *mut u16) -> i32;
}

#[link(name = "CoreFoundation", kind = "framework")]
extern "C" {
    fn CFDataGetBytePtr(data: *const c_void) -> *const c_void;
    fn CFRelease(object: *const c_void);
}

/// Which key gives which character now. macOS answers this on the main thread only.
pub fn look_at_layout() {
    let mut keys = BTreeMap::new();
    // SAFETY: on the main thread, as these ask for. What was copied is released, and
    // the layout is only used before that. The buffer is as long as it says.
    unsafe {
        let source = TISCopyCurrentASCIICapableKeyboardLayoutInputSource();
        if source.is_null() {
            return;
        }
        let data = TISGetInputSourceProperty(source, kTISPropertyUnicodeKeyLayoutData);
        if !data.is_null() {
            let layout = CFDataGetBytePtr(data);
            // The number pad is after these.
            for key in 0..=50u16 {
                let (mut dead, mut len, mut text) = (0, 0, [0u16; 4]);
                const DISPLAY: u16 = 3;
                const NO_DEAD_KEYS: u32 = 1;
                let r = UCKeyTranslate(layout, key, DISPLAY, 0, LMGetKbdType().into(), NO_DEAD_KEYS, &mut dead, text.len(), &mut len, text.as_mut_ptr());
                if let (0, 1, Some(c)) = (r, len, char::from_u32(text[0].into())) {
                    keys.entry(c).or_insert(key);
                }
            }
        }
        CFRelease(source);
    }
    *LAYOUT.lock().unwrap() = keys;
}

/// What our binds hold.
struct Held {
    /// How many of them hold each key. With two on Ctrl, it goes up with the last one.
    count: BTreeMap<Key, usize>,
    /// What we pressed for a bind, as the layout may be another when it goes up.
    pressed: BTreeMap<Vec<Vk>, Vec<Key>>,
}

static HELD: Mutex<Held> = Mutex::new(Held { count: BTreeMap::new(), pressed: BTreeMap::new() });

impl Held {
    fn set(&mut self, key: Key, down: bool) {
        let n = self.count.entry(key).or_default();
        let before = *n;
        *n = if down { before + 1 } else { before.saturating_sub(1) };
        if (before == 0) != (*n == 0) {
            self.send(key, down);
        }
    }

    /// The modifiers for an event: those that are down on a keyboard or by us.
    fn flags(&self, key: Key, down: bool) -> CGEventFlags {
        let ours = self.count.iter().filter(|(_, n)| **n > 0).fold(CGEventFlags::empty(), |f, (k, _)| f | modifier(*k));
        let real = CGEventSource::flags_state(CGEventSourceStateID::HIDSystemState);
        if down { real | ours } else { real.difference(modifier(key)) | ours }
    }

    fn send(&self, key: Key, down: bool) {
        let flags = self.flags(key, down);
        let event = match key {
            Key::Plain(k) => CGEvent::new_keyboard_event(None, k, down).inspect(|e| {
                // Arrows and such come with flags of their own.
                CGEvent::set_flags(Some(e), CGEvent::flags(Some(e)).difference(modifier(key)) | flags);
            }),
            Key::Media(k) => media(k, down),
            Key::Button(b) => {
                let at = CGEvent::location(CGEvent::new(None).as_deref());
                let kind = match (b, down) {
                    (0, true) => CGEventType::LeftMouseDown,
                    (0, false) => CGEventType::LeftMouseUp,
                    (1, true) => CGEventType::RightMouseDown,
                    (1, false) => CGEventType::RightMouseUp,
                    (_, true) => CGEventType::OtherMouseDown,
                    (_, false) => CGEventType::OtherMouseUp,
                };
                CGEvent::new_mouse_event(None, kind, at, CGMouseButton(b)).inspect(|e| {
                    CGEvent::set_flags(Some(e), flags);
                    CGEvent::set_integer_value_field(Some(e), CGEventField::MouseEventClickState, 1);
                })
            }
        };
        CGEvent::post(CGEventTapLocation::HIDEventTap, event.as_deref());
    }
}

/// Such a key is an event that only the system makes, by type and number.
fn media(key: isize, down: bool) -> Option<objc2_core_foundation::CFRetained<CGEvent>> {
    const MEDIA_KEYS: i16 = 8;
    let state = if down { 0xA } else { 0xB };
    let flags = NSEventModifierFlags(state << 8);
    let data = (key << 16) | ((state as isize) << 8);
    let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::SystemDefined, NSPoint::new(0.0, 0.0), flags, 0.0, 0, None, MEDIA_KEYS, data, -1);
    event?.CGEvent().map(Into::into)
}

/// Whether we may press keys. The first time, macOS asks the user.
pub fn init() -> bool {
    static ASK: Once = Once::new();
    let mut may = CGPreflightPostEventAccess();
    ASK.call_once(|| {
        if !may {
            tracing::warn!("not allowed to press keys yet, so binds do nothing");
            may = CGRequestPostEventAccess();
        }
    });
    may
}

/// An event can bring its own text, so the layout doesn't matter.
fn type_text(text: &str) {
    let mut lines = text.split('\n').map(|l| l.trim_end_matches('\r')).peekable();
    while let Some(line) = lines.next() {
        for c in line.chars() {
            if c == '\t' {
                press(48);
                continue;
            }
            let mut units = [0; 2];
            let units = c.encode_utf16(&mut units);
            for down in [true, false] {
                let event = CGEvent::new_keyboard_event(None, 0, down);
                // SAFETY: the length is that of the text.
                unsafe { CGEvent::keyboard_set_unicode_string(event.as_deref(), units.len() as _, units.as_ptr()) };
                CGEvent::set_flags(event.as_deref(), CGEventFlags::empty());
                CGEvent::post(CGEventTapLocation::HIDEventTap, event.as_deref());
            }
            std::thread::sleep(PACE);
        }
        if lines.peek().is_some() {
            press(36);
        }
    }
}

fn press(key: u16) {
    let mut held = HELD.lock().unwrap();
    held.set(Key::Plain(key), true);
    held.set(Key::Plain(key), false);
    drop(held);
    std::thread::sleep(PACE);
}

/// Perform the press (`down = true`) or release half of an action.
pub fn perform(action: &Action, down: bool) {
    match action {
        Action::Launch(path) if down => {
            if let Err(e) = crate::sys::start_program(path.as_ref(), None) {
                tracing::warn!("launch {path}: {e}");
            }
        }
        Action::Keys(keys) => {
            let layout = LAYOUT.lock().unwrap().clone();
            let mut held = HELD.lock().unwrap();
            if down {
                let codes: Vec<Key> = keys.iter().filter_map(|k| key_on(*k, &layout)).collect();
                codes.iter().for_each(|k| held.set(*k, true));
                held.pressed.insert(keys.clone(), codes);
            } else {
                let codes = held.pressed.get(keys).cloned().unwrap_or_default();
                codes.iter().rev().for_each(|k| held.set(*k, false));
            }
        }
        Action::Mouse(b) => {
            let button = match b {
                MouseButton::Left => 0,
                MouseButton::Right => 1,
                MouseButton::Middle => 2,
                MouseButton::Back => 3,
                MouseButton::Forward => 4,
            };
            HELD.lock().unwrap().set(Key::Button(button), down);
        }
        Action::Text(text) if down => type_text(text),
        // The worker handles the others; they need the device or a thread.
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binds_follow_the_layout() {
        let french = BTreeMap::from([('z', 13), ('a', 12)]);
        assert_eq!([0x5A, 0x41, 0x31, 0x70].map(|v| key_on(v, &french).unwrap()), [13, 12, 18, 122].map(Key::Plain));
    }

    #[test]
    fn no_two_on_the_same_key() {
        let mut all: Vec<Key> = (0..=0xFF).filter_map(key).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
    }

    #[test]
    fn media_keys_are_events() {
        assert!(media(16, true).is_some());
    }
}
