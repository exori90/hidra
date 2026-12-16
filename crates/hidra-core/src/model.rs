//! What a kind of mouse has: facts from `data/models/*.toml`.

/// Buttons shown together in the settings window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ButtonGroup {
    pub name: &'static str,
    pub columns: u8,
    /// Indices into [`ModelInfo::buttons`].
    pub buttons: &'static [u8],
}

/// Hand-maintained per-model facts from `data/models/*.toml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModelInfo {
    pub name: &'static str,
    pub pids: &'static [u16],
    /// Button names; index = key-map byte = event bit.
    pub buttons: &'static [&'static str],
    /// Older mice number their buttons and lights; empty on the others.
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
    pub leds: &'static [&'static str],
    /// The product ID is the receiver's, which belongs to this mouse alone.
    pub is_receiver: bool,
    /// Used with the real mouse.
    pub tested: bool,
}
