//! What a kind of mouse or keyboard has: facts from `data/models/*.toml`, or a
//! [`Description`] of a device that says itself what it has.

use std::sync::Mutex;

use serde::{Deserialize, Serialize};

include!(concat!(env!("OUT_DIR"), "/keys.rs"));

/// Buttons shown together in the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonGroup {
    pub name: &'static str,
    pub columns: u8,
    /// Indices into [`ModelInfo::buttons`].
    pub buttons: &'static [u8],
}

/// How a keyboard wants its colours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LightFormat {
    /// Bragi: all reds, then all greens, then all blues.
    Planar,
    /// Bragi: red, green and blue of each light in turn.
    Rgb,
    /// NXP: 8 bits per colour.
    Nxp24,
    /// NXP: 3 bits per colour, for the first RGB keyboards.
    Nxp9,
    /// NXP: the three zones of the K55 RGB.
    Zones,
    /// The brand module knows.
    Own,
}

/// A key that only reports to us while we hold the keyboard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyFunction {
    pub key: u8,
    /// Only together with the Fn key.
    pub with_fn: bool,
    /// As in a bind.
    pub action: &'static str,
}

/// What a keyboard has beyond buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyboardInfo {
    pub lights: LightFormat,
    /// For each light how far it is to the right, 0 to 255.
    pub positions: &'static [u8],
    /// The key each light belongs to, or "Zone 1" and so on; "" for others.
    pub light_names: &'static [&'static str],
    /// The light that shows that the Windows key is locked.
    pub lock_light: Option<u8>,
    /// Bragi: keys in the key map, and the value of a normal and a modifier key
    /// in it.
    pub key_map: (u8, u8, u8),
    pub windows_keys: &'static [u8],
    pub functions: &'static [KeyFunction],
    /// The volume wheel reports to us too.
    pub wheel: bool,
}

/// Where a key is, in quarters of a normal key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyPlace {
    pub name: &'static str,
    pub row: u8,
    pub left: u8,
    pub width: u8,
    /// How far to the right it really is, 0 to 255.
    pub along: u8,
}

/// The number of the Fn key on Bragi keyboards.
const FN_KEY: u8 = 122;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Mouse,
    Keyboard,
    Mousepad,
    Stand,
    Headset,
}

impl Kind {
    /// What to call the device in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
            Self::Mousepad => "mousepad",
            Self::Stand => "headset stand",
            Self::Headset => "headset",
        }
    }
}

/// Hand-maintained per-model facts from `data/models/*.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelInfo {
    pub name: &'static str,
    pub kind: Kind,
    pub pids: &'static [u16],
    /// Button names; index = key-map byte = event bit.
    pub buttons: &'static [&'static str],
    /// Keyboards and older mice number their buttons, older mice also their
    /// lights; empty on the others.
    pub button_ids: &'static [u8],
    pub led_ids: &'static [u8],
    /// Button indices that must never be disabled.
    pub protected: &'static [u8],
    pub groups: &'static [ButtonGroup],
    /// The button that steps through DPI stages, if the model has one.
    pub dpi_button: Option<u8>,
    /// The button that steps back, if there is one.
    pub dpi_back_button: Option<u8>,
    /// Lowest and highest DPI the sensor takes; `None` = DPI not supported.
    pub dpi_range: Option<(u16, u16)>,
    /// The mouse goes through the DPI steps itself, and takes at most this many.
    pub dpi_steps: Option<u8>,
    /// LED names in the order of the lighting resource; empty = no lighting.
    /// A keyboard has one for all its keys.
    pub leds: &'static [&'static str],
    pub keyboard: Option<KeyboardInfo>,
    /// The product ID is the receiver's, which belongs to this mouse alone.
    pub is_receiver: bool,
    /// Used with the real mouse.
    pub tested: bool,
}

impl ModelInfo {
    /// Whether the device reports to us at all.
    pub fn has_keys(&self) -> bool {
        self.keyboard.is_some() || !self.buttons.is_empty()
    }

    /// The keys of a keyboard as event bits: the buttons, then the functions.
    /// The volume wheel comes after those, see [`Self::wheel_bit`].
    pub fn key_bits(&self, down: impl Fn(u8) -> bool) -> u32 {
        let buttons = self.button_ids.iter().map(|&id| down(id));
        let functions = self.keyboard.iter().flat_map(|k| k.functions).map(|f| down(f.key) && (!f.with_fn || down(FN_KEY)));
        buttons.chain(functions).enumerate().map(|(n, on)| u32::from(on) << n).sum()
    }

    /// The event bit for turning the volume wheel up or down.
    pub fn wheel_bit(&self, up: bool) -> u32 {
        let functions = self.keyboard.map_or(0, |k| k.functions.len());
        1 << (self.buttons.len() + functions + usize::from(!up))
    }

    /// What the functions and the wheel do: event bit and action.
    pub fn own_actions(&self) -> Vec<(usize, &'static str)> {
        let Some(k) = self.keyboard else { return Vec::new() };
        let wheel: &[&str] = if k.wheel { &["media:volume_up", "media:volume_down"] } else { &[] };
        k.functions.iter().map(|f| f.action).chain(wheel.iter().copied()).enumerate().map(|(i, a)| (self.buttons.len() + i, a)).collect()
    }
}

/// What a device says it has. The settings window reads these from a file, since
/// it never talks to a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Description {
    pub name: String,
    pub kind: Kind,
    pub buttons: Vec<String>,
    pub protected: Vec<u8>,
    pub dpi_button: Option<u8>,
    pub dpi_back_button: Option<u8>,
    pub dpi_range: Option<(u16, u16)>,
    #[serde(default)]
    pub dpi_steps: Option<u8>,
    pub leds: Vec<String>,
    /// A keyboard's lights, in order.
    pub keys: Vec<KeyLight>,
    pub groups: Vec<Group>,
}

/// See [`KeyboardInfo::light_names`] and [`KeyboardInfo::positions`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyLight {
    pub name: String,
    pub along: u8,
}

/// An owned [`ButtonGroup`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Group {
    pub name: String,
    pub columns: u8,
    pub buttons: Vec<u8>,
}

impl From<&ModelInfo> for Description {
    fn from(m: &ModelInfo) -> Self {
        let strings = |v: &[&str]| v.iter().map(|s| s.to_string()).collect();
        let keys = m.keyboard.iter().flat_map(|k| k.light_names.iter().zip(k.positions));
        Self {
            name: m.name.into(),
            kind: m.kind,
            buttons: strings(m.buttons),
            protected: m.protected.to_vec(),
            dpi_button: m.dpi_button,
            dpi_back_button: m.dpi_back_button,
            dpi_range: m.dpi_range,
            dpi_steps: m.dpi_steps,
            leds: strings(m.leds),
            keys: keys.map(|(n, &along)| KeyLight { name: n.to_string(), along }).collect(),
            groups: m.groups.iter().map(|g| Group { name: g.name.into(), columns: g.columns, buttons: g.buttons.to_vec() }).collect(),
        }
    }
}

impl KeyLight {
    /// The light of a key with a known place; any other name is at `along`.
    pub fn new(name: &str, along: u8) -> Self {
        let along = KEY_PLACES.iter().find(|p| p.name == name).map_or(along, |p| p.along);
        Self { name: name.into(), along }
    }

    /// `count` zones from left to right.
    pub fn zones(count: u8) -> Vec<Self> {
        (0..count).map(|i| Self { name: format!("Zone {}", i + 1), along: spread(i, count) }).collect()
    }
}

/// How far to the right number `i` of `count` is, 0 to 255.
pub fn spread(i: u8, count: u8) -> u8 {
    (u16::from(i) * 255 / u16::from(count.max(2) - 1)) as u8
}

impl Description {
    /// A device with nothing but lights: `keys` for a keyboard, `leds` for others.
    pub fn lights(name: &str, kind: Kind, leds: Vec<String>, keys: Vec<KeyLight>) -> Self {
        Self {
            name: name.into(),
            kind,
            buttons: Vec::new(),
            protected: Vec::new(),
            dpi_button: None,
            dpi_back_button: None,
            dpi_range: None,
            dpi_steps: None,
            leds: if kind == Kind::Keyboard { vec!["Keys".into()] } else { leds },
            keys,
            groups: Vec::new(),
        }
    }

    /// As a model. Each different description is kept for as long as the program
    /// runs; there are only as many as there are devices.
    pub fn model(&self) -> &'static ModelInfo {
        static KNOWN: Mutex<Vec<(Description, &'static ModelInfo)>> = Mutex::new(Vec::new());
        let mut known = KNOWN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, m)) = known.iter().find(|(d, _)| d == self) {
            return m;
        }
        let m = self.leak();
        known.push((self.clone(), m));
        m
    }

    fn leak(&self) -> &'static ModelInfo {
        fn text(s: &str) -> &'static str {
            String::from(s).leak()
        }
        fn list<T>(v: impl Iterator<Item = T>) -> &'static [T] {
            v.collect::<Vec<_>>().leak()
        }
        let keyboard = (self.kind == Kind::Keyboard).then(|| KeyboardInfo {
            lights: LightFormat::Own,
            positions: list(self.keys.iter().map(|k| k.along)),
            light_names: list(self.keys.iter().map(|k| text(&k.name))),
            lock_light: None,
            key_map: (0, 0, 0),
            windows_keys: &[],
            functions: &[],
            wheel: false,
        });
        Box::leak(Box::new(ModelInfo {
            name: text(&self.name),
            kind: self.kind,
            pids: &[],
            buttons: list(self.buttons.iter().map(|b| text(b))),
            button_ids: &[],
            led_ids: &[],
            protected: list(self.protected.iter().copied()),
            groups: list(self.groups.iter().map(|g| ButtonGroup { name: text(&g.name), columns: g.columns, buttons: list(g.buttons.iter().copied()) })),
            dpi_button: self.dpi_button,
            dpi_back_button: self.dpi_back_button,
            dpi_range: self.dpi_range,
            dpi_steps: self.dpi_steps,
            leds: list(self.leds.iter().map(|l| text(l))),
            keyboard,
            is_receiver: false,
            tested: false,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MODEL: ModelInfo = ModelInfo {
        name: "Test",
        kind: Kind::Keyboard,
        pids: &[1],
        buttons: &["G1", "G2"],
        button_ids: &[131, 132],
        led_ids: &[],
        protected: &[],
        groups: &[],
        dpi_button: None,
        dpi_back_button: None,
        dpi_range: None,
        dpi_steps: None,
        leds: &["Keys"],
        keyboard: Some(KeyboardInfo {
            lights: LightFormat::Rgb,
            positions: &[0],
            light_names: &["A"],
            lock_light: None,
            key_map: (137, 1, 1),
            windows_keys: &[108],
            functions: &[KeyFunction { key: 114, with_fn: false, action: "keyboard:lock" }, KeyFunction { key: 62, with_fn: true, action: "media:stop" }],
            wheel: true,
        }),
        is_receiver: false,
        tested: false,
    };

    #[test]
    fn descriptions_are_kept_once() {
        let d = Description::from(&MODEL);
        let m = d.model();
        assert_eq!(Description::from(m), d);
        assert_eq!((m.buttons, m.keyboard.unwrap().light_names), (MODEL.buttons, &["A"][..]));
        assert!(std::ptr::eq(m, d.clone().model()));
    }

    #[test]
    fn keys_to_bits() {
        let bits = |down: &[u8]| MODEL.key_bits(|k| down.contains(&k));
        assert_eq!(bits(&[132, 4]), 0b10);
        assert_eq!(bits(&[114]), 0b100);
        assert_eq!(bits(&[62]), 0, "F5 alone is a normal key");
        assert_eq!(bits(&[62, 122]), 0b1000);
        assert_eq!(MODEL.wheel_bit(true), 1 << 4);
        assert_eq!(MODEL.own_actions()[2..], [(4, "media:volume_up"), (5, "media:volume_down")]);
    }
}
