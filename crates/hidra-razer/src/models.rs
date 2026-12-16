//! What we know about each product, from data/razer.csv.

use hidra_core::model::Kind;
use hidra_hid::Supported;

include!(concat!(env!("OUT_DIR"), "/table.rs"));

/// The commands that set lights.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Extended,
    Standard,
    Linear,
}

#[derive(Debug, Clone, Copy)]
pub struct LightInfo {
    pub format: Format,
    /// Transaction ID.
    pub id: u8,
    /// The zone that stands for the whole device in effects.
    pub led: u8,
    pub rows: u8,
    pub cols: u8,
    /// Name and number of lights, in the order of the lights.
    pub zones: &'static [(&'static str, u8)],
    layout: &'static str,
}

impl LightInfo {
    #[cfg(test)]
    pub fn count(&self) -> usize {
        usize::from(self.rows) * usize::from(self.cols)
    }

    /// One name for each light: "Logo", "LED Strip 1", "LED Strip 2".
    pub fn names(&self) -> Vec<String> {
        let one = |&(name, count): &(&str, u8)| (1..=count).map(move |n| if count == 1 { name.to_string() } else { format!("{name} {n}") }).collect::<Vec<_>>();
        self.zones.iter().flat_map(one).collect()
    }

    /// The key at a light, "" if there is none or we don't know.
    pub fn key(&self, row: usize, col: usize) -> &'static str {
        let layout = LAYOUTS.iter().find(|(n, _)| *n == self.layout).map_or(&[][..], |(_, rows)| rows);
        layout.get(row).and_then(|r| r.get(col)).copied().unwrap_or_default()
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Model {
    pub pid: u16,
    pub name: &'static str,
    pub kind: Kind,
    /// Connected without a cable.
    pub wireless: bool,
    /// Transaction ID, for everything but lights; 0 if we don't know it.
    pub id: u8,
    /// How long the device needs before it has an answer.
    pub wait_ms: u16,
    pub battery: bool,
    /// Says whether it is charging.
    pub charging: bool,
    pub dpi_max: Option<u16>,
    pub lights: Option<LightInfo>,
    /// The collection that takes commands: interface, usage page and usage.
    pub place: (Option<i32>, u16, u16),
}

/// Whose button commands are documented. Other new mice are asked whether they
/// have the same.
const BUTTONS_KNOWN: [u16; 3] = [0x0099, 0x00AA, 0x00AB];

/// They speak other protocols.
const OTHER_HEADSETS: [&str; 11] = [
    "BlackShark V2 Pro", "Kraken 7.1 Chroma", "Kraken 7.1 V2", "Kraken Kitty V2", "Kraken Kitty V2 Pro", "Kraken Kitty V3 Pro", "Kraken Ultimate", "Kraken V3", "Kraken V3 HyperSense",
    "Kraken V3 X", "Kraken V4",
];

impl Model {
    pub fn find(pid: u16) -> Option<&'static Self> {
        MODELS.iter().find(|m| m.pid == pid && m.id != 0)
    }

    /// The same for the mouse on its cable and on its receiver.
    pub fn short_name(&self) -> String {
        [" (Wired)", " (Wireless)", " (Receiver)", " (Bluetooth)"].iter().fold(self.name.to_string(), |n, s| n.replace(s, ""))
    }

    /// Mice of the generation whose buttons can be changed for now, without
    /// storing it.
    pub fn may_have_buttons(&self) -> bool {
        self.kind == Kind::Mouse && self.id == 0x1F
    }
}

pub fn supported() -> Vec<Supported> {
    let one = |m: &Model| Supported {
        kind: m.kind.name().into(),
        name: m.short_name(),
        features: [(BUTTONS_KNOWN.contains(&m.pid), "buttons"), (m.dpi_max.is_some(), "DPI"), (m.lights.is_some(), "lighting"), (m.battery, "battery")]
            .into_iter()
            .filter_map(|(has, what)| (has && m.id != 0).then_some(what))
            .collect(),
        tested: false,
    };
    let other = OTHER_HEADSETS.iter().map(|n| Supported { kind: Kind::Headset.name().into(), name: n.to_string(), features: Vec::new(), tested: false });
    MODELS.iter().map(one).chain(other).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_table_makes_sense() {
        assert!(MODELS.is_sorted_by_key(|m| m.pid));
        for m in MODELS {
            let Some(l) = m.lights else { continue };
            assert_eq!(l.names().len(), l.count(), "{}", m.name);
            assert!(l.cols <= 25, "{}: a row has to fit in a report", m.name);
            assert!(m.id != 0 && l.id != 0, "{}", m.name);
            for (r, c) in (0..12).flat_map(|r| (0..30).map(move |c| (r, c))).filter(|&(r, c)| !l.key(r, c).is_empty()) {
                assert!(r < usize::from(l.rows) && c < usize::from(l.cols), "{}: {} is outside", m.name, l.key(r, c));
                assert!(hidra_core::model::KEY_PLACES.iter().any(|p| p.name == l.key(r, c)), "{}", l.key(r, c));
            }
        }
    }

    #[test]
    fn a_mouse_and_a_keyboard() {
        let m = Model::find(0x00AB).unwrap();
        assert_eq!((m.short_name().as_str(), m.wireless, m.battery, m.dpi_max, m.may_have_buttons()), ("Basilisk V3 Pro", true, true, Some(30000), true));
        assert_eq!(m.lights.unwrap().names()[..3], ["Scroll Wheel", "Logo", "LED Strip 1"]);
        let k = Model::find(0x024E).unwrap().lights.unwrap();
        assert_eq!((k.key(0, 1), k.key(3, 2), k.key(0, 0), k.key(9, 9)), ("Esc", "A", "", ""));
    }
}
