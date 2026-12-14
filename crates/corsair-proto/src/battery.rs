//! Battery state, shared by all families.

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
