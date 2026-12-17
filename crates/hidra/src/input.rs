//! Perform bind actions with SendInput. Injected input carries the
//! "injected" flag (LLKHF_INJECTED); some games ignore such input.
//!
//! Keys carry both the virtual key and the scan code: remote desktop clients
//! and many games look only at the scan code.
//!
//! Windows silently drops injected input while a program that runs as
//! administrator is in front, unless we have uiAccess (see `win.rs`). SendInput
//! reports success even then.

use std::collections::BTreeMap;
use std::sync::Mutex;

use hidra_core::binds::{Action, MouseButton};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
};

/// Marks our own events, so a hook can tell them apart.
const MARK: usize = 0xC0B5;

const XBUTTON1: i32 = 1;
const XBUTTON2: i32 = 2;

/// Keys that need the extended-key flag (navigation cluster, right-hand
/// modifiers, media keys).
fn extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xAD..=0xB3 | 0x2C)
}

fn scan_code(vk: u16) -> u16 {
    match vk {
        0x2C => 0x37, // Print Screen; Windows answers with the Alt+PrtSc code
        // SAFETY: no pointers involved.
        _ => unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC) as u16 },
    }
}

/// Modifiers our held binds have pressed, and how many binds hold each.
static MODIFIERS: Mutex<BTreeMap<u16, usize>> = Mutex::new(BTreeMap::new());

fn is_modifier(vk: u16) -> bool {
    matches!(vk, 0x10..=0x12 | 0x5B)
}

/// The key events for one half of a bind, as (key, up). A modifier the user
/// already holds on the keyboard is left alone: pressing it again does
/// nothing, but releasing it would end the user's own press.
fn key_events(keys: &[u16], down: bool, ours: &mut BTreeMap<u16, usize>, is_down: impl Fn(u16) -> bool) -> Vec<(u16, bool)> {
    let mut out = Vec::new();
    if down {
        for &k in keys {
            if is_modifier(k) {
                let held = ours.get(&k).copied().unwrap_or(0);
                if held == 0 && is_down(k) {
                    continue;
                }
                ours.insert(k, held + 1);
                if held > 0 {
                    continue;
                }
            }
            out.push((k, false));
        }
    } else {
        for &k in keys.iter().rev() {
            if is_modifier(k) {
                match ours.get_mut(&k) {
                    None => continue,
                    Some(n) if *n > 1 => {
                        *n -= 1;
                        continue;
                    }
                    Some(_) => drop(ours.remove(&k)),
                }
            }
            out.push((k, true));
        }
    }
    out
}

fn key(vk: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan_code(vk), dwFlags: flags, time: 0, dwExtraInfo: MARK } },
    }
}

/// A character that needs no key. Enter is a key, or editors miss it.
fn characters(text: &str) -> Vec<INPUT> {
    let unit = |u: u16, up: bool| {
        let flags = KEYEVENTF_UNICODE | if up { KEYEVENTF_KEYUP } else { 0 };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: u, dwFlags: flags, time: 0, dwExtraInfo: MARK } } }
    };
    text.encode_utf16()
        .filter(|u| *u != u16::from(b'\r'))
        .flat_map(|u| if u == u16::from(b'\n') { [key(0x0D, false), key(0x0D, true)] } else { [unit(u, false), unit(u, true)] })
        .collect()
}

fn mouse(flags: u32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: data as _, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    // SAFETY: a valid slice of initialised INPUT structs.
    let n = unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    if n as usize != inputs.len() {
        tracing::warn!("SendInput sent {n} of {} events (blocked by UIPI?)", inputs.len());
    }
}

/// Perform the press (`down = true`) or release half of an action.
pub fn perform(action: &Action, down: bool) {
    match action {
        Action::Keys(keys) => {
            // SAFETY: no pointers involved. The top bit means "down now".
            let is_down = |k: u16| unsafe { GetAsyncKeyState(i32::from(k)) < 0 };
            let events = key_events(keys, down, &mut MODIFIERS.lock().unwrap(), is_down);
            send(&events.into_iter().map(|(k, up)| key(k, up)).collect::<Vec<_>>());
        }
        Action::Mouse(b) => {
            let (d, u, data) = match b {
                MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, 0),
                MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, 0),
                MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, 0),
                MouseButton::Back => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON1),
                MouseButton::Forward => (MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, XBUTTON2),
            };
            send(&[mouse(if down { d } else { u }, data)]);
        }
        Action::Launch(path) if down => {
            if let Err(e) = crate::win::start_program(path.as_ref(), None) {
                tracing::warn!("launch {path}: {e}");
            }
        }
        Action::Text(text) if down => send(&characters(text)),
        // The worker handles these; they need the device or a thread.
        Action::Dpi(_) | Action::Macro(_) | Action::Text(_) | Action::Keyboard(_) | Action::Switch(_) | Action::Launch(_) | Action::Disabled => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_F1;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, PeekMessageW, SetWindowsHookExW, UnhookWindowsHookEx, KBDLLHOOKSTRUCT, MSG, PM_REMOVE, WH_KEYBOARD_LL,
    };

    const CTRL: u16 = 0x11;
    const Z: u16 = 0x5A;

    #[test]
    fn a_modifier_the_user_holds_is_left_alone() {
        let mut ours = BTreeMap::new();
        // Plain key while Ctrl is held: only the key, so programs see Ctrl+F1.
        assert_eq!(key_events(&[VK_F1], true, &mut ours, |_| true), [(VK_F1, false)]);
        assert_eq!(key_events(&[VK_F1], false, &mut ours, |_| true), [(VK_F1, true)]);
        // Ctrl+Z while Ctrl is held: our Ctrl must not release theirs.
        assert_eq!(key_events(&[CTRL, Z], true, &mut ours, |k| k == CTRL), [(Z, false)]);
        assert_eq!(key_events(&[CTRL, Z], false, &mut ours, |k| k == CTRL), [(Z, true)]);
        // Ctrl+Z on its own.
        assert_eq!(key_events(&[CTRL, Z], true, &mut ours, |_| false), [(CTRL, false), (Z, false)]);
        // A second bind with Ctrl joins in; Ctrl goes up with the last one.
        assert_eq!(key_events(&[CTRL], true, &mut ours, |_| true), []);
        assert_eq!(key_events(&[CTRL, Z], false, &mut ours, |_| true), [(Z, true)]);
        assert_eq!(key_events(&[CTRL], false, &mut ours, |_| true), [(CTRL, true)]);
    }

    static SEEN: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());

    unsafe extern "system" fn swallow(code: i32, w: usize, l: isize) -> isize {
        // SAFETY: for code 0 Windows passes a valid KBDLLHOOKSTRUCT.
        unsafe {
            if code == 0 {
                let k = &*(l as *const KBDLLHOOKSTRUCT);
                if k.dwExtraInfo == MARK {
                    SEEN.lock().unwrap().push((k.vkCode, k.scanCode));
                    return 1;
                }
            }
            CallNextHookEx(std::ptr::null_mut(), code, w, l)
        }
    }

    /// F1, F12, Ctrl, Print Screen.
    #[test]
    fn scan_codes() {
        assert_eq!([0x70, 0x7B, 0x11, 0x2C].map(scan_code), [0x3B, 0x58, 0x1D, 0x37]);
    }

    /// Sends real events and catches them before any program sees them. Fails
    /// while a program that runs as administrator is in front: Windows drops
    /// the events then.
    #[test]
    #[ignore = "depends on the program in front"]
    fn keys_arrive_with_scan_codes() {
        // SAFETY: the hook lives on this thread, which pumps messages, and is
        // removed at the end.
        unsafe {
            let hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(swallow), std::ptr::null_mut(), 0);
            assert!(!hook.is_null());
            let t = std::thread::spawn(|| {
                for f in [0x7C, 0x87] {
                    perform(&Action::Keys(vec![f]), true);
                    perform(&Action::Keys(vec![f]), false);
                }
                // A character without any width.
                perform(&Action::Text("\u{200B}".into()), true);
            });
            let start = std::time::Instant::now();
            while start.elapsed().as_millis() < 500 {
                let mut m: MSG = std::mem::zeroed();
                PeekMessageW(&mut m, std::ptr::null_mut(), 0, 0, PM_REMOVE);
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            t.join().unwrap();
            UnhookWindowsHookEx(hook);
        }
        // F13 and F24: harmless if they ever slipped through.
        assert_eq!(*SEEN.lock().unwrap(), [(0x7C, 0x64), (0x7C, 0x64), (0x87, 0x76), (0x87, 0x76), (0xE7, 0x200B), (0xE7, 0x200B)]);
    }
}
