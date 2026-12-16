//! What a kind of mouse or keyboard has: facts from `data/models/*.toml`.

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
}

/// The number of the Fn key on Bragi keyboards.
const FN_KEY: u8 = 122;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Mouse,
    Keyboard,
    Mousepad,
    Stand,
}

impl Kind {
    /// What to call the device in a sentence.
    pub fn name(self) -> &'static str {
        match self {
            Self::Mouse => "mouse",
            Self::Keyboard => "keyboard",
            Self::Mousepad => "mousepad",
            Self::Stand => "headset stand",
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
