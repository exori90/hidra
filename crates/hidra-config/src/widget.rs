//! The widget: a small window that stays on top of the others and shows batteries, the
//! profile and so on. The tray app starts it when it should show, and it closes by itself
//! when it shouldn't; both ask [`WidgetConfig::shows`].

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::status::{Battery, Status};

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Size {
    Small,
    #[default]
    Normal,
    Large,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct WidgetConfig {
    pub on: bool,
    pub batteries: bool,
    /// Devices whose battery is left out, also when looking at whether one is low.
    pub hidden: Vec<String>,
    /// How long the batteries will last. Not `time_left`, which was off unless someone
    /// wanted it and is in the files of 0.18 and 0.19.
    pub estimate: bool,
    /// What the devices are called, next to their icons.
    pub names: bool,
    pub profile: bool,
    pub equalizer: bool,
    pub dpi: bool,
    pub size: Size,
    /// Of the background, in percent.
    pub opacity: u8,
    /// Clicks go to what is behind it, so it can't be moved either.
    pub locked: bool,
    /// Without this, it shows while one of the things below is true.
    pub always: bool,
    /// A battery is at this level or below; 0 is never.
    pub below: u8,
    pub charging: bool,
    /// One of these profiles is in use, by their titles.
    pub profiles: Vec<String>,
    /// The profile, equalizer or DPI has changed.
    pub switched: bool,
    /// A device has come or gone.
    pub devices: bool,
    /// How long those two show it.
    pub seconds: u8,
}

impl Default for WidgetConfig {
    fn default() -> Self {
        Self {
            on: false,
            batteries: true,
            hidden: Vec::new(),
            estimate: true,
            names: false,
            profile: true,
            equalizer: false,
            dpi: false,
            size: Size::Normal,
            opacity: 90,
            locked: false,
            always: true,
            below: 20,
            charging: false,
            profiles: Vec::new(),
            switched: false,
            devices: false,
            seconds: 5,
        }
    }
}

impl WidgetConfig {
    pub(crate) fn sanitize(&mut self) {
        self.opacity = self.opacity.clamp(20, 100);
        self.below = self.below.min(100);
        self.seconds = self.seconds.clamp(2, 60);
    }

    /// The batteries it shows and looks at.
    pub fn batteries<'a>(&'a self, s: &'a Status) -> impl Iterator<Item = &'a Battery> {
        s.batteries.iter().filter(|b| !self.hidden.contains(&b.name))
    }

    /// Whether the name of this one is there. Two with the same icon need it.
    pub fn names(&self, b: &Battery, s: &Status) -> bool {
        self.names || self.batteries(s).filter(|o| o.kind == b.kind).count() > 1
    }

    /// Whether it is on the screen. `now` is in seconds since 1970.
    pub fn shows(&self, s: &Status, now: u64) -> bool {
        // Not for a time in the future, after the clock was set back.
        let lately = |t: u64| now >= t && now - t < u64::from(self.seconds);
        self.on
            && (self.always
                || s.placing(now)
                || self.batteries(s).any(|b| (self.below > 0 && b.level() <= if b.estimate.is_some() { self.below } else { self.below.max(b.step) }) || (self.charging && b.charging))
                || s.profile.as_ref().is_some_and(|p| self.profiles.contains(p))
                || (self.switched && lately(s.switched))
                || (self.devices && lately(s.devices_changed)))
    }

    /// Whether anything can make it show.
    pub fn can_show(&self) -> bool {
        self.always || self.below > 0 || self.charging || !self.profiles.is_empty() || self.switched || self.devices
    }
}

/// Where someone put it: the corner that is nearest to a corner of the screen, so that it
/// grows away from the edge. In pixels.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Place {
    pub x: f32,
    pub y: f32,
    pub right: bool,
    pub bottom: bool,
}

impl Place {
    /// For a window here, on a screen of this size.
    pub fn of([x, y]: [f32; 2], [w, h]: [f32; 2], screen: [f32; 2]) -> Self {
        let (right, bottom) = (x + w / 2.0 > screen[0] / 2.0, y + h / 2.0 > screen[1] / 2.0);
        Self { x: if right { x + w } else { x }, y: if bottom { y + h } else { y }, right, bottom }
    }

    /// The upper left corner of a window of this size.
    pub fn corner(&self, [w, h]: [f32; 2]) -> [f32; 2] {
        [if self.right { self.x - w } else { self.x }, if self.bottom { self.y - h } else { self.y }]
    }
}

/// Apart from the settings, which the settings window writes.
pub fn place_path() -> PathBuf {
    crate::log_dir().join("widget-place.toml")
}

pub fn load_place(path: &Path) -> Option<Place> {
    toml::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

pub fn save_place(path: &Path, p: &Place) -> Result<(), String> {
    let text = toml::to_string(p).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: u64 = 1_000_000;

    fn when() -> WidgetConfig {
        WidgetConfig { on: true, always: false, below: 0, ..WidgetConfig::default() }
    }

    fn mouse(percent: u8) -> Status {
        let b = Battery { name: "Mouse".into(), percent, step: 1, ..Battery::default() };
        Status { batteries: vec![b], profile: Some("Game".into()), ..Status::default() }
    }

    #[test]
    fn always_or_never() {
        let s = mouse(50);
        assert!(!WidgetConfig::default().shows(&s, NOW), "off until someone wants it");
        assert!(WidgetConfig { on: true, ..WidgetConfig::default() }.shows(&s, NOW));
        assert!(!when().shows(&s, NOW) && !when().can_show());
    }

    #[test]
    fn names_where_icons_are_not_enough() {
        let mut s = mouse(50);
        let c = WidgetConfig::default();
        assert!(!c.names(&s.batteries[0], &s));
        assert!(WidgetConfig { names: true, ..c.clone() }.names(&s.batteries[0], &s));
        s.batteries.push(Battery { name: "Other mouse".into(), ..s.batteries[0].clone() });
        assert!(c.names(&s.batteries[0], &s));
        let hidden = WidgetConfig { hidden: vec!["Other mouse".into()], ..c };
        assert!(!hidden.names(&s.batteries[0], &s));
        // From a version where it was off by itself.
        let old: WidgetConfig = toml::from_str("on = true\ntime_left = false").unwrap();
        assert!(old.on && old.estimate);
    }

    #[test]
    fn when_a_battery_is_low() {
        let c = WidgetConfig { below: 20, ..when() };
        assert_eq!([21, 20, 3].map(|p| c.shows(&mouse(p), NOW)), [false, true, true]);
        let hidden = WidgetConfig { hidden: vec!["Mouse".into()], ..c.clone() };
        assert!(!hidden.shows(&mouse(3), NOW));
        // One that only knows 0, 25, 50...
        let mut coarse = mouse(25);
        coarse.batteries[0].step = 25;
        assert!(c.shows(&coarse, NOW));
        // Where we know better.
        assert_eq!([21, 20].map(|e| { coarse.batteries[0].estimate = Some(e); c.shows(&coarse, NOW) }), [false, true]);
        assert!(!when().shows(&mouse(0), NOW));
    }

    #[test]
    fn when_something_else_is_true() {
        let mut charging = mouse(50);
        charging.batteries[0].charging = true;
        let c = WidgetConfig { charging: true, ..when() };
        assert!(c.shows(&charging, NOW) && !c.shows(&mouse(50), NOW));
        let game = |p: &str| WidgetConfig { profiles: vec![p.into()], ..when() };
        assert!(game("Game").shows(&mouse(50), NOW) && !game("Other").shows(&mouse(50), NOW));
    }

    #[test]
    fn for_some_seconds_after_a_change() {
        let c = WidgetConfig { switched: true, seconds: 5, ..when() };
        let s = Status { switched: NOW, ..mouse(50) };
        assert_eq!([NOW - 1, NOW, NOW + 4, NOW + 5].map(|t| c.shows(&s, t)), [false, true, true, false]);
        assert!(!c.shows(&Status { devices_changed: NOW, ..mouse(50) }, NOW), "the other one");
        // To put it in its place.
        let s = Status { placing_until: NOW + 60, ..mouse(50) };
        assert!(when().shows(&s, NOW) && !when().shows(&s, NOW + 60));
    }

    #[test]
    fn it_grows_away_from_the_edge() {
        let screen = [1920.0, 1080.0];
        let p = Place::of([1700.0, 900.0], [200.0, 100.0], screen);
        assert_eq!(p, Place { x: 1900.0, y: 1000.0, right: true, bottom: true });
        assert_eq!(p.corner([300.0, 150.0]), [1600.0, 850.0]);
        assert_eq!(Place::of([10.0, 20.0], [200.0, 100.0], screen).corner([300.0, 150.0]), [10.0, 20.0]);
        let path = std::env::temp_dir().join(format!("hidra-place-{}.toml", std::process::id()));
        assert_eq!(load_place(&path), None);
        save_place(&path, &p).unwrap();
        assert_eq!(load_place(&path), Some(p));
        std::fs::remove_file(&path).unwrap();
    }
}
