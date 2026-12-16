//! Battery state, shared by all brands.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// `None` when the device reports a state but no usable level
    /// (e.g. a headset that is switched off).
    pub percent: Option<u8>,
    pub state: ChargeState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeState {
    Charging,
    Discharging,
    Full,
    /// Wireless device not connected / out of range.
    Disconnected,
    Unknown(u8),
}

impl std::fmt::Display for ChargeState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Charging => f.write_str("charging"),
            Self::Discharging => f.write_str("discharging"),
            Self::Full => f.write_str("full"),
            Self::Disconnected => f.write_str("disconnected"),
            Self::Unknown(v) => write!(f, "unknown ({v})"),
        }
    }
}
