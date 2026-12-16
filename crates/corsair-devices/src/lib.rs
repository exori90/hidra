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

use hidra_core::model::{ButtonGroup, KeyFunction, KeyboardInfo, Kind, LightFormat};
use hidra_core::ModelInfo;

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
    use hidra_core::model::KEY_PLACES;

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
    fn models_fit_their_protocol() {
        for m in MODELS {
            for &pid in m.pids {
                let nxp = lookup(pid).unwrap().protocol == Protocol::Nxp;
                assert_eq!(lookup(pid).unwrap().category, if m.kind == Kind::Stand { "stand" } else { m.kind.name() }, "{}", m.name);
                assert_eq!(m.kind == Kind::Keyboard, m.keyboard.is_some(), "{}", m.name);
                if let Some(k) = m.keyboard {
                    assert_eq!(matches!(k.lights, LightFormat::Planar | LightFormat::Rgb), !nxp, "{}", m.name);
                    assert_eq!(k.key_map.0 == 0, nxp, "{}", m.name);
                    for (_, a) in m.own_actions() {
                        hidra_core::binds::parse_action(a).unwrap();
                    }
                } else if m.kind == Kind::Mouse {
                    assert_eq!(!m.button_ids.is_empty(), nxp, "{}", m.name);
                }
            }
        }
    }

    #[test]
    fn lights_have_names_and_places() {
        for m in MODELS {
            let Some(k) = m.keyboard else { continue };
            assert_eq!(k.positions.len(), k.light_names.len());
            let named: Vec<_> = k.light_names.iter().filter(|n| !n.is_empty()).collect();
            if named[0].starts_with("Zone ") {
                assert_eq!(named.len(), k.positions.len(), "{}", m.name);
                continue;
            }
            for n in ["A", "Space", "F12"] {
                assert!(named.contains(&&n), "{}: {n}", m.name);
            }
            assert!(named.iter().all(|n| KEY_PLACES.iter().any(|p| p.name == **n)), "{}", m.name);
            assert_eq!(named.contains(&&"G1"), m.buttons.contains(&"G1"), "{}", m.name);
        }
    }

    #[test]
    fn keys_do_not_overlap() {
        for (i, a) in KEY_PLACES.iter().enumerate() {
            assert!(a.left + a.width <= 90, "{}", a.name);
            for b in &KEY_PLACES[i + 1..] {
                assert!(a.row != b.row || a.left + a.width <= b.left || b.left + b.width <= a.left, "{} {}", a.name, b.name);
            }
        }
    }

    #[test]
    fn sorted_and_sized() {
        assert!(DEVICES.windows(2).all(|w| w[0].pid < w[1].pid));
        assert!(DEVICES.len() > 200);
        assert!(lookup(0xFFFF).is_none());
    }
}
