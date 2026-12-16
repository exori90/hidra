//! Turn a key press in the window into an action string ("ctrl+z").

use eframe::egui::{Event, Key, Modifiers, Ui};

/// Take the key presses of this frame, so no widget sees them.
pub fn take(ui: &Ui) -> Vec<String> {
    ui.input_mut(|i| {
        let keys = recorded(&i.events).collect();
        i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_) | Event::Copy | Event::Cut | Event::Paste(_)));
        keys
    })
}

/// What copies and pastes together with C and V. The Command key is the Windows key
/// of a Mac, also in the settings file.
const COMMAND: &str = if cfg!(target_os = "macos") { "win" } else { "ctrl" };

/// The usable key presses among `events`. egui turns Ctrl+C, Ctrl+X and
/// Ctrl+V into clipboard events, so those are mapped back.
pub fn recorded(events: &[Event]) -> impl Iterator<Item = String> + '_ {
    events.iter().filter_map(|e| match e {
        Event::Key { key, pressed: true, repeat: false, modifiers, .. } => combo(*key, *modifiers),
        Event::Copy => Some(format!("{COMMAND}+c")),
        Event::Cut => Some(format!("{COMMAND}+x")),
        Event::Paste(_) => Some(format!("{COMMAND}+v")),
        _ => None,
    })
}

fn combo(key: Key, m: Modifiers) -> Option<String> {
    let name = key_name(key)?;
    let mut s = String::new();
    for (on, prefix) in [(m.mac_cmd, "win+"), (m.ctrl, "ctrl+"), (m.alt, "alt+"), (m.shift, "shift+")] {
        if on {
            s.push_str(prefix);
        }
    }
    s.push_str(&name);
    Some(s)
}

/// egui's key name in the spelling `binds::parse_action` reads. `None` for
/// keys it doesn't know, checked against the parser itself.
fn key_name(key: Key) -> Option<String> {
    let n = match key {
        Key::ArrowUp => "up".into(),
        Key::ArrowDown => "down".into(),
        Key::ArrowLeft => "left".into(),
        Key::ArrowRight => "right".into(),
        k => {
            let n = k.name();
            if n.len() > 1 && n.starts_with('F') && n[1..].bytes().all(|b| b.is_ascii_digit()) {
                n.to_string()
            } else {
                n.to_ascii_lowercase()
            }
        }
    };
    hidra_core::binds::parse_action(&n).is_ok().then_some(n)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(key: Key, modifiers: Modifiers) -> Event {
        Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }
    }

    #[test]
    fn records_combos() {
        let ctrl_shift = Modifiers { ctrl: true, shift: true, ..Modifiers::NONE };
        assert_eq!(recorded(&[press(Key::S, ctrl_shift)]).next().as_deref(), Some("ctrl+shift+s"));
        assert_eq!(recorded(&[press(Key::F13, Modifiers::NONE)]).next().as_deref(), Some("F13"));
        assert_eq!(recorded(&[press(Key::ArrowUp, Modifiers::NONE)]).next().as_deref(), Some("up"));
        assert_eq!(recorded(&[Event::Paste("x".into())]).next().unwrap(), format!("{COMMAND}+v"));
        assert_eq!(combo(Key::Z, Modifiers::MAC_CMD).as_deref(), Some("win+z"));
        assert_eq!(recorded(&[Event::Text("s".into())]).next(), None);
    }

    #[test]
    fn everything_recorded_parses() {
        for &k in Key::ALL {
            if let Some(s) = combo(k, Modifiers::CTRL) {
                assert!(hidra_core::binds::parse_action(&s).is_ok(), "{s}");
            }
        }
        for k in [Key::Enter, Key::Escape, Key::Tab, Key::Space, Key::Delete, Key::Home, Key::PageUp, Key::Num1, Key::A] {
            assert!(key_name(k).is_some(), "{k:?}");
        }
    }
}
