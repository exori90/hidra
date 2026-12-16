//! Perform bind actions with SendInput. Injected input carries the
//! "injected" flag (LLKHF_INJECTED); some games ignore such input.

use corsair_core::binds::{Action, MouseButton};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP, MOUSEEVENTF_RIGHTDOWN,
    MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_XDOWN, MOUSEEVENTF_XUP, MOUSEINPUT,
};

const XBUTTON1: i32 = 1;
const XBUTTON2: i32 = 2;

/// Keys that need the extended-key flag (navigation cluster, right-hand
/// modifiers, media keys).
fn extended(vk: u16) -> bool {
    matches!(vk, 0x21..=0x28 | 0x2D | 0x2E | 0x5B | 0x5C | 0xAD..=0xB3 | 0x2C)
}

fn key(vk: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { 0 };
    if extended(vk) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } },
    }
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
            let inputs: Vec<INPUT> = if down {
                keys.iter().map(|&k| key(k, false)).collect()
            } else {
                keys.iter().rev().map(|&k| key(k, true)).collect()
            };
            send(&inputs);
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
            if let Err(e) = std::process::Command::new(path).spawn() {
                tracing::warn!("launch {path}: {e}");
            }
        }
        // The worker handles DPI; it needs the device.
        Action::Dpi(_) | Action::Launch(_) | Action::Disabled => {}
    }
}
