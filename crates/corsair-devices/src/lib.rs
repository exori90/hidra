//! The Corsair peripheral table. Generated at build time from
//! `data/devices.csv`; see `docs/devices.md` for the column meanings.

#![forbid(unsafe_code)]

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Protocol {
    Bragi,
    Nxp,
    /// Pre-RGB devices; recognised, never talked to.
    Legacy,
    HeadsetLegacy,
    /// SABRE v2/v3 PRO; recognised, not supported yet.
    SabreUltralight,
    /// Out of scope (cooling, PSU, displays, ...).
    None,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeviceInfo {
    pub pid: u16,
    pub name: &'static str,
    /// mouse, keyboard, headset, receiver, headset-receiver, mousepad, stand,
    /// or out-of-scope:<kind>.
    pub category: &'static str,
    pub protocol: Protocol,
    pub packet_size: Option<u16>,
    /// unnumbered, report-02/01, report-id-cmd, or empty when unknown.
    pub framing: &'static str,
    pub wireless: bool,
    pub interface: Option<u8>,
    pub usage_page: Option<u16>,
    pub in_scope: bool,
    pub notes: &'static str,
}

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
    /// Button indices that must never be disabled.
    pub protected: &'static [u8],
    pub groups: &'static [ButtonGroup],
    /// The button that steps through DPI stages, if the model has one.
    pub dpi_button: Option<u8>,
    /// Lowest and highest DPI the sensor takes; `None` = DPI not supported.
    pub dpi_range: Option<(u16, u16)>,
    /// LED names in the order of the lighting resource; empty = no lighting.
    pub leds: &'static [&'static str],
}

include!(concat!(env!("OUT_DIR"), "/table.rs"));

/// Per-model overlay for a product ID, if one exists.
pub fn model(pid: u16) -> Option<&'static ModelInfo> {
    MODELS.iter().find(|m| m.pids.contains(&pid))
}

/// Look up a Corsair product ID.
pub fn lookup(pid: u16) -> Option<&'static DeviceInfo> {
    DEVICES.binary_search_by_key(&pid, |d| d.pid).ok().map(|i| &DEVICES[i])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scimitar_elite_bragi() {
        let d = lookup(0x1BE3).unwrap();
        assert_eq!(d.protocol, Protocol::Bragi);
        assert_eq!(d.packet_size, Some(128));
        assert_eq!(d.category, "mouse");
        assert_eq!(d.interface, Some(1));
    }

    #[test]
    fn scimitar_elite_nxp_is_a_different_device() {
        assert_eq!(lookup(0x1B8B).unwrap().protocol, Protocol::Nxp);
    }

    #[test]
    fn scimitar_overlay() {
        let m = model(0x1BE3).unwrap();
        assert_eq!(m.buttons.len(), 17);
        assert_eq!(m.protected, &[0]);
        assert_eq!(m.groups.iter().map(|g| g.buttons.len()).sum::<usize>(), 16);
        assert_eq!(m.dpi_button, Some(3));
        assert_eq!(m.dpi_range, Some((100, 18000)));
        assert_eq!(m.leds.len(), 5);
    }

    #[test]
    fn sorted_and_sized() {
        assert!(DEVICES.windows(2).all(|w| w[0].pid < w[1].pid));
        assert!(DEVICES.len() > 200);
        assert!(lookup(0xFFFF).is_none());
    }
}
