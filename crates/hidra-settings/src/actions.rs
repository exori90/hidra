//! Action strings from the config in words people use.

pub use hidra_config::program_name;
use hidra_core::binds::{parse_action, Action, KeyboardAction, Pick, Switch};

/// The choices in the editor. Every action string belongs to one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Normal,
    Key,
    Media,
    Mouse,
    Dpi,
    Switch,
    Text,
    Macro,
    Program,
    Nothing,
}

pub const KINDS: &[(Kind, &str)] = &[
    (Kind::Normal, "Normal function"),
    (Kind::Key, "Key or shortcut"),
    (Kind::Media, "Media and volume"),
    (Kind::Mouse, "Mouse click"),
    (Kind::Dpi, "Change DPI"),
    (Kind::Switch, "Switch profile or sound"),
    (Kind::Text, "Type a text"),
    (Kind::Macro, "Macro"),
    (Kind::Program, "Open a program"),
    (Kind::Nothing, "Do nothing"),
];

pub const MEDIA: &[(&str, &str)] = &[
    ("Play / pause", "media:play_pause"),
    ("Next track", "media:next"),
    ("Previous track", "media:prev"),
    ("Stop", "media:stop"),
    ("Volume up", "media:volume_up"),
    ("Volume down", "media:volume_down"),
    ("Mute", "media:mute"),
];

pub const MOUSE: &[(&str, &str)] = &[
    ("Back", "mouse:back"),
    ("Forward", "mouse:forward"),
    ("Middle click", "mouse:middle"),
    ("Left click", "mouse:left"),
    ("Right click", "mouse:right"),
];

pub const DPI: &[(&str, &str)] = &[("Next step", "dpi:next"), ("Previous step", "dpi:prev"), ("Sniper while held", "dpi:sniper")];

pub const PROFILES: &[(&str, &str)] = &[("Next", "profile:next"), ("Previous", "profile:prev")];
pub const EQUALIZERS: &[(&str, &str)] = &[("Next", "equalizer:next"), ("Previous", "equalizer:prev")];

/// Keys that can't be recorded in the window.
pub const OTHER_KEYS: &[&str] = &[
    "ctrl", "shift", "alt", "win", "printscreen", "capslock", "F13", "F14", "F15", "F16", "F17", "F18", "F19", "F20", "F21", "F22", "F23", "F24",
];

pub fn kind(action: &str) -> Kind {
    let a = action.trim().to_ascii_lowercase();
    match a.as_str() {
        "" => Kind::Normal,
        "disabled" => Kind::Nothing,
        _ if a.starts_with("media:") => Kind::Media,
        _ if a.starts_with("mouse:") => Kind::Mouse,
        _ if a.starts_with("dpi:") => Kind::Dpi,
        _ if a.starts_with("profile:") || a.starts_with("equalizer:") => Kind::Switch,
        _ if a.starts_with("text:") => Kind::Text,
        _ if a.starts_with("macro:") => Kind::Macro,
        _ if a.starts_with("launch:") => Kind::Program,
        _ => Kind::Key,
    }
}

/// Short text for a button's tile: "Ctrl + Z", "Next track", "Open notepad".
pub fn describe(action: &str) -> String {
    let a = action.trim();
    if a.is_empty() {
        return "Normal".into();
    }
    match parse_action(a) {
        Err(_) => format!("Unknown: {a}"),
        Ok(Action::Disabled) => "Nothing".into(),
        Ok(Action::Text(text)) => format!("Type \"{}\"", text.lines().next().unwrap_or_default()),
        Ok(Action::Macro(m)) => format!("Macro: {}", m.name),
        Ok(Action::Launch(path)) => format!("Open {}", program_name(&path)),
        Ok(Action::Switch(s)) => match s {
            Switch::Profile(p) => format!("Profile: {}", pick(&p)),
            Switch::Equalizer(p) => format!("Equalizer: {}", pick(&p)),
        },
        Ok(Action::Keyboard(k)) => match k {
            KeyboardAction::Lock => "Windows lock",
            KeyboardAction::Brightness => "Next brightness",
            KeyboardAction::Brighter => "Brighter keys",
            KeyboardAction::Dimmer => "Dimmer keys",
        }
        .into(),
        Ok(Action::Dpi(_)) => match find(DPI, a) {
            Some(t) if t.starts_with("Sniper") => t.into(),
            Some(t) => format!("DPI: {}", t.to_lowercase()),
            None => a.into(),
        },
        Ok(Action::Mouse(_)) => find(MOUSE, a).unwrap_or(a).into(),
        Ok(Action::Keys(_)) if kind(a) == Kind::Media => find(MEDIA, a).unwrap_or(a).into(),
        Ok(Action::Keys(_)) => a.split('+').map(|k| key_label(k.trim())).collect::<Vec<_>>().join(" + "),
    }
}

fn pick(p: &Pick) -> &str {
    match p {
        Pick::Next => "next",
        Pick::Prev => "previous",
        // What we call the first one, which the window shows like this.
        Pick::Name(n) if n.eq_ignore_ascii_case("default") => "All programs",
        Pick::Name(n) => n,
        Pick::At(_) => "another",
    }
}

fn find(list: &[(&'static str, &str)], action: &str) -> Option<&'static str> {
    list.iter().find(|(_, v)| v.eq_ignore_ascii_case(action)).map(|(t, _)| *t)
}

pub fn key_label(key: &str) -> String {
    match key.to_ascii_lowercase().as_str() {
        "pageup" | "pgup" => "Page Up".into(),
        "pagedown" | "pgdn" => "Page Down".into(),
        "printscreen" | "prtsc" => "Print Screen".into(),
        "capslock" => "Caps Lock".into(),
        "win" if cfg!(target_os = "macos") => "Cmd".into(),
        "alt" if cfg!(target_os = "macos") => "Option".into(),
        "minus" => "-".into(),
        "equals" => "=".into(),
        "comma" => ",".into(),
        "period" => ".".into(),
        k => k[..1].to_ascii_uppercase() + &k[1..],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descriptions() {
        for (action, text) in [
            ("", "Normal"),
            ("ctrl+shift+s", "Ctrl + Shift + S"),
            ("F13", "F13"),
            ("pageup", "Page Up"),
            ("media:play_pause", "Play / pause"),
            ("mouse:back", "Back"),
            ("dpi:next", "DPI: next step"),
            ("dpi:sniper", "Sniper while held"),
            ("launch:C:\\Windows\\notepad.EXE", "Open notepad"),
            ("disabled", "Nothing"),
            ("text:Hi\nyou", "Type \"Hi\""),
            ("macro:Copy all", "Macro: Copy all"),
            ("profile:next", "Profile: next"),
            ("profile:Default", "Profile: All programs"),
            ("equalizer:Music", "Equalizer: Music"),
            ("bogus+key", "Unknown: bogus+key"),
        ] {
            assert_eq!(describe(action), text);
        }
    }

    #[test]
    fn every_choice_is_valid_and_in_its_kind() {
        for (list, k) in [(MEDIA, Kind::Media), (MOUSE, Kind::Mouse), (DPI, Kind::Dpi), (PROFILES, Kind::Switch), (EQUALIZERS, Kind::Switch)] {
            for (_, a) in list {
                assert!(parse_action(a).is_ok(), "{a}");
                assert_eq!(kind(a), k);
            }
        }
        assert!(OTHER_KEYS.iter().all(|k| parse_action(k).is_ok() && kind(k) == Kind::Key));
    }
}
