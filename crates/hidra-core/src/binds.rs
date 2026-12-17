//! Button binds: what an action string means, which profile is active, and
//! which buttons the key map must disable. Pure logic; injecting the action
//! is the app's job.
//!
//! Action strings (case-insensitive):
//!   `F13`, `ctrl+shift+s`, `alt+tab`      keys, held while the button is held
//!   `media:play_pause`, `media:next`, `media:prev`, `media:stop`,
//!   `media:volume_up`, `media:volume_down`, `media:mute`
//!   `mouse:left|right|middle|back|forward`
//!   `dpi:next`, `dpi:prev`, `dpi:sniper`  DPI stage; sniper while held
//!   `keyboard:lock`                       Windows key on or off
//!   `keyboard:brightness|brighter|dimmer` keyboard light: next step, up, down
//!   `profile:next`, `profile:prev`        the other profiles, one after another
//!   `profile:Name`                        the profile with that name
//!   `equalizer:next|prev|Name`            an equalizer preset of the headset
//!   `launch:C:\path\to\program.exe`       started on press
//!   `text:Hello!`                         types this text
//!   `macro:Name`                          plays the macro with that name
//!   `disabled`                            the button does nothing

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

/// Windows virtual-key codes. Other platforms map these when they're added.
pub type Vk = u16;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DpiAction {
    Next,
    Prev,
    /// Low DPI while the button is held.
    Sniper,
}

/// What the special keys of a keyboard do; the app does it for them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyboardAction {
    /// Switch the Windows key off or on again.
    Lock,
    /// The next brightness, and off after the highest.
    Brightness,
    Brighter,
    Dimmer,
}

/// Which of several to change to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    Next,
    Prev,
    Name(String),
    /// By its place, as the quick panel picks it.
    At(usize),
}

impl Pick {
    fn parse(s: &str) -> Result<Self, String> {
        Ok(match s.trim() {
            "" => return Err("nothing to change to".into()),
            n if n.eq_ignore_ascii_case("next") => Self::Next,
            n if n.eq_ignore_ascii_case("prev") || n.eq_ignore_ascii_case("previous") => Self::Prev,
            n => Self::Name(n.into()),
        })
    }

    /// Its place among these, when `now` is in use. The first and last are neighbours.
    pub fn among(&self, names: &[&str], now: Option<usize>) -> Option<usize> {
        let n = names.len();
        match self {
            _ if n == 0 => None,
            Self::Next => Some(now.map_or(0, |i| (i + 1) % n)),
            Self::Prev => Some(now.map_or(n - 1, |i| (i + n - 1) % n)),
            Self::Name(name) => names.iter().position(|o| o.trim().eq_ignore_ascii_case(name)),
            Self::At(i) => (*i < n).then_some(*i),
        }
    }
}

/// Changes for all devices at once. Not something for one device, so the app does it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Switch {
    Profile(Pick),
    Equalizer(Pick),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// Pressed in order on button down, released in reverse on button up.
    Keys(Vec<Vk>),
    Mouse(MouseButton),
    Dpi(DpiAction),
    Keyboard(KeyboardAction),
    Switch(Switch),
    Launch(String),
    Text(String),
    /// From [`parse_action`] it only has its name; the config knows the steps.
    Macro(Arc<Macro>),
    Disabled,
}

/// How often a macro plays.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    #[default]
    Once,
    /// Again and again while the button is held.
    Held,
    /// Again and again until the button is pressed once more.
    Toggle,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
    /// Press and let go.
    Do(Action),
    Wait(Duration),
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Macro {
    pub name: String,
    pub repeat: Repeat,
    pub steps: Vec<Step>,
}

/// The longest pause in a macro, in milliseconds.
pub const MAX_WAIT: u32 = 60_000;

/// A step of a macro: `wait 50` (milliseconds), or the action string of
/// something that needs no device and is no macro itself.
pub fn parse_step(s: &str) -> Result<Step, String> {
    if let Some(ms) = s.trim().strip_prefix("wait ") {
        let ms = ms.trim().parse::<u32>().ok().filter(|ms| *ms <= MAX_WAIT);
        return ms.map(|ms| Step::Wait(Duration::from_millis(ms.into()))).ok_or_else(|| format!("bad pause {s:?}"));
    }
    // Unlike a bind, a step may still be without its text: someone is typing it.
    if let Some(text) = s.strip_prefix("text:") {
        return Ok(Step::Do(Action::Text(text.into())));
    }
    match parse_action(s)? {
        Action::Dpi(_) | Action::Keyboard(_) | Action::Switch(_) | Action::Macro(_) | Action::Disabled => Err(format!("{s:?} can't be part of a macro")),
        a => Ok(Step::Do(a)),
    }
}

fn key_vk(name: &str) -> Option<Vk> {
    let n = name.to_ascii_lowercase();
    if n.len() == 1 {
        let c = n.as_bytes()[0];
        if c.is_ascii_lowercase() {
            return Some(u16::from(c.to_ascii_uppercase()));
        }
        if c.is_ascii_digit() {
            return Some(u16::from(c));
        }
    }
    if let Some(num) = n.strip_prefix('f').and_then(|d| d.parse::<u16>().ok()) {
        if (1..=24).contains(&num) {
            return Some(0x70 + num - 1);
        }
    }
    if let Some(num) = n.strip_prefix("num").and_then(|d| d.parse::<u16>().ok()) {
        if num <= 9 {
            return Some(0x60 + num);
        }
    }
    Some(match n.as_str() {
        "ctrl" | "control" => 0x11,
        "shift" => 0x10,
        "alt" => 0x12,
        "win" | "super" => 0x5B,
        "enter" | "return" => 0x0D,
        "esc" | "escape" => 0x1B,
        "tab" => 0x09,
        "space" => 0x20,
        "backspace" => 0x08,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        "home" => 0x24,
        "end" => 0x23,
        "pageup" | "pgup" => 0x21,
        "pagedown" | "pgdn" => 0x22,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "printscreen" | "prtsc" => 0x2C,
        "capslock" => 0x14,
        "minus" | "-" => 0xBD,
        "equals" | "=" => 0xBB,
        "comma" | "," => 0xBC,
        "period" | "." => 0xBE,
        "media:play_pause" => 0xB3,
        "media:next" => 0xB0,
        "media:prev" | "media:previous" => 0xB1,
        "media:stop" => 0xB2,
        "media:volume_up" => 0xAF,
        "media:volume_down" => 0xAE,
        "media:mute" => 0xAD,
        _ => return None,
    })
}

pub fn parse_action(s: &str) -> Result<Action, String> {
    // Spaces at the end of a text count.
    let start = s.trim_start();
    if let Some(text) = start.get(5..).filter(|_| start[..5].eq_ignore_ascii_case("text:")) {
        return if text.is_empty() { Err("text: needs a text".into()) } else { Ok(Action::Text(text.into())) };
    }
    let s = s.trim();
    let lower = s.to_ascii_lowercase();
    if let Some(name) = s.get(6..).filter(|_| lower.starts_with("macro:")) {
        return Ok(Action::Macro(Arc::new(Macro { name: name.trim().into(), ..Macro::default() })));
    }
    if let Some(p) = s.get(8..).filter(|_| lower.starts_with("profile:")) {
        return Pick::parse(p).map(|p| Action::Switch(Switch::Profile(p)));
    }
    if let Some(p) = s.get(10..).filter(|_| lower.starts_with("equalizer:")) {
        return Pick::parse(p).map(|p| Action::Switch(Switch::Equalizer(p)));
    }
    if lower == "disabled" {
        return Ok(Action::Disabled);
    }
    if let Some(path) = s.get(7..).filter(|_| lower.starts_with("launch:")) {
        if path.trim().is_empty() {
            return Err("launch: needs a program path".into());
        }
        return Ok(Action::Launch(path.trim().to_string()));
    }
    if let Some(b) = lower.strip_prefix("mouse:") {
        return Ok(Action::Mouse(match b {
            "left" => MouseButton::Left,
            "right" => MouseButton::Right,
            "middle" => MouseButton::Middle,
            "back" | "x1" => MouseButton::Back,
            "forward" | "x2" => MouseButton::Forward,
            other => return Err(format!("unknown mouse button {other:?}")),
        }));
    }
    if let Some(d) = lower.strip_prefix("dpi:") {
        return Ok(Action::Dpi(match d {
            "next" => DpiAction::Next,
            "prev" | "previous" => DpiAction::Prev,
            "sniper" => DpiAction::Sniper,
            other => return Err(format!("unknown DPI action {other:?}")),
        }));
    }
    if let Some(k) = lower.strip_prefix("keyboard:") {
        return Ok(Action::Keyboard(match k {
            "lock" => KeyboardAction::Lock,
            "brightness" => KeyboardAction::Brightness,
            "brighter" => KeyboardAction::Brighter,
            "dimmer" => KeyboardAction::Dimmer,
            other => return Err(format!("unknown keyboard action {other:?}")),
        }));
    }
    // `media:` names contain no '+', so a whole-string lookup covers them.
    if lower.starts_with("media:") {
        return key_vk(&lower).map(|v| Action::Keys(vec![v])).ok_or_else(|| format!("unknown media key {s:?}"));
    }
    let keys: Result<Vec<Vk>, String> = s
        .split('+')
        .map(|k| key_vk(k.trim()).ok_or_else(|| format!("unknown key {:?} in {s:?}", k.trim())))
        .collect();
    let keys = keys?;
    if keys.is_empty() {
        return Err("empty bind".into());
    }
    Ok(Action::Keys(keys))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Profile {
    pub name: String,
    /// Executable names (e.g. `game.exe`) this profile applies to. The first without any
    /// is for all other programs.
    pub apps: Vec<String>,
    /// Button index -> action.
    pub binds: BTreeMap<usize, Action>,
}

/// The profile for the foreground app: the first whose `apps` contains it,
/// else the first profile without apps.
///
/// Takes the `apps` of each profile and returns its place.
pub fn select_profile<'a>(profiles: impl Iterator<Item = &'a [String]> + Clone, exe: Option<&str>) -> Option<usize> {
    let mut all = profiles.clone();
    let its_own = exe.and_then(|e| all.position(|apps| apps.iter().any(|a| a.eq_ignore_ascii_case(e))));
    its_own.or_else(|| profiles.clone().position(<[String]>::is_empty))
}

/// Key enable map for a profile: bound buttons disabled (0), others normal
/// (1). Protected buttons always stay 1.
pub fn key_map(profile: Option<&Profile>, buttons: usize, protected: &[u8]) -> Vec<u8> {
    let mut m = vec![1u8; buttons];
    if let Some(p) = profile {
        for &i in p.binds.keys() {
            if i < buttons && !protected.contains(&(i as u8)) {
                m[i] = 0;
            }
        }
    }
    m
}

/// Make these buttons step the DPI in every profile that doesn't bind them, and make
/// sure there is a profile for programs no profile names. In software mode
/// the device no longer does this by itself.
pub fn add_dpi_buttons(profiles: &mut Vec<Profile>, buttons: &[(usize, DpiAction)]) {
    let actions: Vec<_> = buttons.iter().map(|&(b, a)| (b, Action::Dpi(a))).collect();
    add_actions(profiles, &actions);
}

/// The same for any action, such as those of a keyboard's special keys.
pub fn add_actions(profiles: &mut Vec<Profile>, actions: &[(usize, Action)]) {
    if actions.is_empty() {
        return;
    }
    if !profiles.iter().any(|p| p.apps.is_empty()) {
        profiles.push(Profile { name: "(none)".into(), apps: Vec::new(), binds: BTreeMap::new() });
    }
    for p in profiles {
        for (button, action) in actions {
            p.binds.entry(*button).or_insert_with(|| action.clone());
        }
    }
}

/// Resolve a button name from the model file ("Side 1") to its index.
pub fn button_index(names: &[&str], name: &str) -> Option<usize> {
    names.iter().position(|n| n.eq_ignore_ascii_case(name.trim()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_actions() {
        assert_eq!(parse_action("F13"), Ok(Action::Keys(vec![0x7C])));
        assert_eq!(parse_action("ctrl+shift+s"), Ok(Action::Keys(vec![0x11, 0x10, 0x53])));
        assert_eq!(parse_action("media:play_pause"), Ok(Action::Keys(vec![0xB3])));
        assert_eq!(parse_action("mouse:back"), Ok(Action::Mouse(MouseButton::Back)));
        assert_eq!(parse_action("launch:C:\\Windows\\notepad.exe"), Ok(Action::Launch("C:\\Windows\\notepad.exe".into())));
        assert_eq!(parse_action("disabled"), Ok(Action::Disabled));
        assert_eq!(parse_action("dpi:sniper"), Ok(Action::Dpi(DpiAction::Sniper)));
        assert!(parse_action("dpi:900").is_err());
        assert_eq!(parse_action("Profile:My game"), Ok(Action::Switch(Switch::Profile(Pick::Name("My game".into())))));
        assert_eq!(parse_action("equalizer:NEXT"), Ok(Action::Switch(Switch::Equalizer(Pick::Next))));
        assert!(parse_action("profile: ").is_err() && parse_step("profile:next").is_err());
        assert!(parse_action("ctrl+bogus").is_err());
        assert!(parse_action("F25").is_err());
    }

    #[test]
    fn picks() {
        let names = ["Flat", "Music", "Voice"];
        assert_eq!(Pick::Next.among(&names, Some(2)), Some(0));
        assert_eq!(Pick::Prev.among(&names, Some(0)), Some(2));
        assert_eq!(Pick::Next.among(&names, None), Some(0));
        assert_eq!(Pick::Name("music".into()).among(&names, Some(0)), Some(1));
        assert_eq!(Pick::Name("Bass".into()).among(&names, Some(0)), None);
        assert_eq!(Pick::Next.among(&[], None), None);
    }

    fn profile(name: &str, apps: &[&str], binds: &[(usize, Action)]) -> Profile {
        Profile {
            name: name.into(),
            apps: apps.iter().map(|s| s.to_string()).collect(),
            binds: binds.iter().cloned().collect(),
        }
    }

    #[test]
    fn profile_selection_and_key_map() {
        let ps = [
            profile("default", &[], &[(5, Action::Keys(vec![0x7C]))]),
            profile("game", &["Game.exe"], &[(0, Action::Disabled), (6, Action::Disabled)]),
        ];
        let pick = |exe| select_profile(ps.iter().map(|p| p.apps.as_slice()), exe).map(|i| &ps[i]);
        assert_eq!(pick(Some("game.EXE")).unwrap().name, "game");
        assert_eq!(pick(Some("explorer.exe")).unwrap().name, "default");
        assert_eq!(pick(None).unwrap().name, "default");
        let m = key_map(pick(Some("game.exe")), 8, &[0]);
        assert_eq!(m, vec![1, 1, 1, 1, 1, 1, 0, 1]); // left click protected
    }

    #[test]
    fn dpi_button_is_added_unless_bound() {
        let mut ps = vec![profile("game", &["game.exe"], &[(3, Action::Disabled)])];
        add_dpi_buttons(&mut ps, &[(3, DpiAction::Next)]);
        assert_eq!(ps[0].binds[&3], Action::Disabled);
        assert_eq!(ps[select_profile(ps.iter().map(|p| p.apps.as_slice()), Some("other.exe")).unwrap()].binds[&3], Action::Dpi(DpiAction::Next));
    }

    #[test]
    fn texts_and_macro_steps() {
        assert_eq!(parse_action(" Text:Hi there "), Ok(Action::Text("Hi there ".into())));
        assert!(parse_action("text:").is_err());
        assert!(parse_action("é").is_err(), "no panic on a short text with wide characters");
        assert!(parse_action("ééé").is_err());
        assert!(matches!(parse_action("macro:My one"), Ok(Action::Macro(m)) if m.name == "My one"));
        assert_eq!(parse_step("wait 50"), Ok(Step::Wait(Duration::from_millis(50))));
        assert_eq!(parse_step("F1"), Ok(Step::Do(Action::Keys(vec![0x70]))));
        for bad in ["wait", "wait -1", "wait 60001", "macro:x", "dpi:next", "disabled", "bogus"] {
            assert!(parse_step(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn button_names() {
        assert_eq!(button_index(&["Left", "Side 1"], "side 1"), Some(1));
        assert_eq!(button_index(&["Left"], "Side 9"), None);
    }
}
