//! What the worker reports to the UI, and the low-battery notification rule.

use std::collections::HashMap;

use hidra_config::battery::{left_text, level_text};
use hidra_config::status::{self, Paused};
use hidra_core::model::Kind;
use hidra_core::{Battery, ChargeState};

#[derive(Debug, Clone)]
pub struct DeviceState {
    pub key: String,
    pub name: String,
    pub kind: Option<Kind>,
    pub battery: Option<Battery>,
    /// Percent between two levels the device can report.
    pub step: u8,
    /// Seconds of use left, if that is known.
    pub left: Option<u64>,
    /// Percent by our reckoning, if the device only knows big steps.
    pub estimate: Option<u8>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub devices: Vec<DeviceState>,
    /// Brands we leave alone because of their own software.
    pub paused: Vec<Paused>,
    /// What the system doesn't let us use, on Linux.
    pub denied: Vec<String>,
}

impl DeviceState {
    /// The level to warn at. A device that only knows 0, 25, 50... would
    /// otherwise be empty before it gets to a lower one.
    fn warn_at(&self, threshold: u8) -> u8 {
        if threshold == 0 { 0 } else { threshold.max(self.step) }
    }

    /// The levels to tell someone at.
    fn warnings(&self, a: Alerts) -> Vec<u8> {
        let mut at = vec![self.warn_at(a.low)];
        if self.estimate.is_some() {
            // An estimate may be too high, so the step of the device itself stays.
            at.extend([a.low, a.very_low]);
        } else {
            // Coarse levels can't tell the two apart.
            at.push(self.warn_at(a.very_low));
        }
        at.retain(|l| *l > 0);
        at.sort_unstable();
        at.dedup();
        at
    }

    pub fn is_low(&self, threshold: u8) -> bool {
        self.battery.and_then(|b| b.percent).is_some_and(|p| p <= self.warn_at(threshold))
    }

    /// The best we know.
    fn level(&self) -> Option<u8> {
        self.estimate.or(self.battery?.percent)
    }

    /// Not switched off or out of reach, as far as we know.
    pub fn is_on(&self) -> bool {
        self.battery.is_none_or(|b| b.state != ChargeState::Disconnected)
    }

    pub fn line(&self) -> String {
        match &self.battery {
            None => format!("{}: connected", self.name),
            Some(b) => match (b.percent.map(|p| level_text(p, self.estimate)), b.state) {
                (_, ChargeState::Disconnected) => format!("{}: disconnected", self.name),
                (Some(p), ChargeState::Charging) => format!("{}: {p} charging", self.name),
                (Some(p), ChargeState::Full) => format!("{}: {p} full", self.name),
                (Some(p), _) => format!("{}: {p}", self.name),
                (None, s) => format!("{}: {s}", self.name),
            },
        }
    }
}

impl Snapshot {
    /// The lowest battery among devices that report a level.
    pub fn lowest(&self) -> Option<(u8, ChargeState)> {
        self.devices
            .iter()
            .filter_map(|d| Some((d.level()?, d.battery?.state)))
            .min_by_key(|(p, _)| *p)
    }

    /// For the widget.
    pub fn batteries(&self) -> Vec<status::Battery> {
        let level = |d: &DeviceState| {
            let b = d.battery.filter(|_| d.is_on())?;
            Some(status::Battery { name: d.name.clone(), kind: d.kind, percent: b.percent?, step: d.step, charging: b.state == ChargeState::Charging, left: d.left, estimate: d.estimate })
        };
        self.devices.iter().filter_map(level).collect()
    }

    pub fn lines(&self) -> Vec<String> {
        if self.paused.is_empty() && self.devices.is_empty() && self.denied.is_empty() {
            return vec!["No devices found".into()];
        }
        let paused = self.paused.iter().map(|p| format!("{}: paused, {} is running", p.brand, p.program));
        let denied = self.denied.iter().map(|d| format!("{d}: not allowed to use it"));
        paused.chain(denied).chain(self.devices.iter().map(DeviceState::line)).collect()
    }

    /// The same with how long the batteries will last, for which a tooltip has no room.
    pub fn menu(&self) -> Vec<String> {
        let mut lines = self.lines();
        let first = lines.len().saturating_sub(self.devices.len());
        for (line, d) in lines[first..].iter_mut().zip(&self.devices) {
            if let Some(s) = d.left {
                *line += &format!(", {}", left_text(s));
            }
        }
        lines
    }

    pub fn tooltip(&self) -> String {
        let mut t = self.lines().join("\n");
        // Windows limits tray tooltips to 127 characters.
        if t.chars().count() > 127 {
            t = t.chars().take(124).collect::<String>() + "...";
        }
        t
    }
}

/// When to tell someone about a battery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Alerts {
    pub low: u8,
    /// A second warning; 0 is none.
    pub very_low: u8,
    pub full: bool,
}

impl Alerts {
    pub fn of(cfg: &hidra_config::Config) -> Self {
        Self { low: cfg.low_battery_percent, very_low: cfg.very_low_battery_percent, full: cfg.full_battery_notice }
    }
}

/// What was told about one device.
#[derive(Default, Clone, Copy)]
struct Told {
    /// The level of the last warning.
    warned: Option<u8>,
    full: bool,
}

/// Each warning once per discharge, re-armed when the device charges or rises 5 points
/// above it. "Full" once per charge, re-armed when it runs on its battery again.
#[derive(Default)]
pub struct BatteryNotifier {
    told: HashMap<String, Told>,
}

impl BatteryNotifier {
    /// Title and text of each notice.
    pub fn check(&mut self, snap: &Snapshot, a: Alerts) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();
        for d in &snap.devices {
            let Some(b) = d.battery else { continue };
            let told = self.told.entry(d.key.clone()).or_default();
            if matches!(b.state, ChargeState::Charging | ChargeState::Full) {
                told.warned = None;
            }
            if let Some(p) = d.level() {
                let at = d.warnings(a);
                // Back above the one it was told about: that one counts again.
                while let Some(w) = told.warned.filter(|w| p > w.saturating_add(5)) {
                    told.warned = at.iter().copied().filter(|l| *l > w).min();
                }
                let due = at.iter().copied().filter(|l| p <= *l).min();
                if let (Some(due), ChargeState::Discharging) = (due.filter(|l| told.warned.is_none_or(|w| *l < w)), b.state) {
                    told.warned = Some(due);
                    let now = if d.estimate.is_some() { format!("about {p}%") } else { format!("{p}%") };
                    let second = if d.estimate.is_some() { due == a.very_low && due < a.low } else { due < d.warn_at(a.low) };
                    out.push(if second {
                        ("Battery almost empty", format!("{} battery is at {now}. Charge it soon.", d.name))
                    } else {
                        ("Low battery", format!("{} battery is at {now}", d.name))
                    });
                }
            }
            let full = b.state == ChargeState::Full || (b.state == ChargeState::Charging && b.percent == Some(100));
            if b.state == ChargeState::Discharging {
                told.full = false;
            } else if full && !told.full {
                told.full = true;
                if a.full {
                    out.push(("Battery full", format!("{} is fully charged", d.name)));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snap(p: u8, s: ChargeState) -> Snapshot {
        Snapshot {
            devices: vec![DeviceState {
                key: "k".into(),
                name: "Mouse".into(),
                kind: None,
                battery: Some(Battery { percent: Some(p), state: s }),
                step: 1,
                left: None,
                estimate: None,
            }],
            ..Snapshot::default()
        }
    }

    const ONE: Alerts = Alerts { low: 15, very_low: 0, full: false };
    const ALL: Alerts = Alerts { low: 15, very_low: 5, full: true };

    fn titles(n: &mut BatteryNotifier, s: &Snapshot, a: Alerts) -> Vec<&'static str> {
        n.check(s, a).into_iter().map(|t| t.0).collect()
    }

    #[test]
    fn notifies_once_per_cycle() {
        let mut n = BatteryNotifier::default();
        assert!(n.check(&snap(50, ChargeState::Discharging), ONE).is_empty());
        assert_eq!(n.check(&snap(15, ChargeState::Discharging), ONE).len(), 1);
        assert!(n.check(&snap(12, ChargeState::Discharging), ONE).is_empty());
        assert!(n.check(&snap(13, ChargeState::Charging), ONE).is_empty());
        assert_eq!(n.check(&snap(14, ChargeState::Discharging), ONE).len(), 1);
        assert!(n.check(&snap(2, ChargeState::Discharging), ONE).is_empty());
    }

    #[test]
    fn warns_again_when_almost_empty() {
        let mut n = BatteryNotifier::default();
        assert_eq!(titles(&mut n, &snap(14, ChargeState::Discharging), ALL), ["Low battery"]);
        assert!(titles(&mut n, &snap(8, ChargeState::Discharging), ALL).is_empty());
        assert_eq!(titles(&mut n, &snap(5, ChargeState::Discharging), ALL), ["Battery almost empty"]);
        assert!(titles(&mut n, &snap(3, ChargeState::Discharging), ALL).is_empty());
        // A wobble up and down again says nothing new.
        assert!(titles(&mut n, &snap(9, ChargeState::Discharging), ALL).is_empty());
        assert!(titles(&mut n, &snap(5, ChargeState::Discharging), ALL).is_empty());
        // Straight past both says the second.
        let mut n = BatteryNotifier::default();
        assert_eq!(titles(&mut n, &snap(4, ChargeState::Discharging), ALL), ["Battery almost empty"]);
    }

    #[test]
    fn tells_when_full_once_per_charge() {
        let mut n = BatteryNotifier::default();
        assert!(titles(&mut n, &snap(90, ChargeState::Charging), ALL).is_empty());
        assert_eq!(titles(&mut n, &snap(100, ChargeState::Charging), ALL), ["Battery full"]);
        assert!(titles(&mut n, &snap(100, ChargeState::Full), ALL).is_empty());
        assert!(titles(&mut n, &snap(99, ChargeState::Discharging), ALL).is_empty());
        assert_eq!(titles(&mut n, &snap(100, ChargeState::Full), ALL), ["Battery full"]);
        assert!(titles(&mut n, &snap(100, ChargeState::Full), ONE).is_empty());
        let mut n = BatteryNotifier::default();
        assert!(titles(&mut n, &snap(100, ChargeState::Full), ONE).is_empty());
    }

    #[test]
    fn coarse_levels_warn_at_the_last_step() {
        let mut n = BatteryNotifier::default();
        let mut s = snap(50, ChargeState::Discharging);
        s.devices[0].step = 25;
        assert!(n.check(&s, ALL).is_empty());
        s.devices[0].battery = snap(25, ChargeState::Discharging).devices[0].battery;
        assert!(s.devices[0].is_low(15) && !s.devices[0].is_low(0));
        // Only one warning: its next level is empty.
        assert_eq!(titles(&mut n, &s, ALL), ["Low battery"]);
        s.devices[0].battery = snap(0, ChargeState::Discharging).devices[0].battery;
        assert!(n.check(&s, ALL).is_empty());
    }

    #[test]
    fn an_estimate_warns_at_the_chosen_levels_too() {
        let mut n = BatteryNotifier::default();
        let mut s = snap(50, ChargeState::Discharging);
        s.devices[0].step = 25;
        let mut at = |percent, estimate| {
            s.devices[0].battery = snap(percent, ChargeState::Discharging).devices[0].battery;
            s.devices[0].estimate = Some(estimate);
            n.check(&s, ALL)
        };
        assert!(at(50, 26).is_empty());
        assert_eq!(at(25, 25), [("Low battery", "Mouse battery is at about 25%".into())]);
        assert!(at(25, 16).is_empty());
        assert_eq!(at(25, 15), [("Low battery", "Mouse battery is at about 15%".into())]);
        assert!(at(25, 14).is_empty() && at(25, 6).is_empty());
        assert_eq!(at(25, 5), [("Battery almost empty", "Mouse battery is at about 5%. Charge it soon.".into())]);
        assert!(at(25, 1).is_empty());
        // Another battery, and all over again.
        assert!(at(100, 100).is_empty());
        assert_eq!(at(25, 4), [("Battery almost empty", "Mouse battery is at about 4%. Charge it soon.".into())]);
        // Nobody wants any.
        assert!(BatteryNotifier::default().check(&s, Alerts { low: 0, very_low: 0, full: false }).is_empty());
        assert_eq!(s.tooltip(), "Mouse: ~4%");
        assert_eq!(s.lowest(), Some((4, ChargeState::Discharging)));
    }

    #[test]
    fn the_widget_gets_levels_of_devices_that_are_on() {
        let b = snap(40, ChargeState::Charging).batteries();
        assert_eq!((b[0].name.as_str(), b[0].percent, b[0].charging), ("Mouse", 40, true));
        assert!(snap(40, ChargeState::Disconnected).batteries().is_empty());
    }

    #[test]
    fn tooltip_lines() {
        assert_eq!(snap(73, ChargeState::Discharging).tooltip(), "Mouse: 73%");
        let mut s = snap(73, ChargeState::Discharging);
        s.paused = vec![Paused { brand: "Corsair".into(), program: "iCUE.exe".into() }];
        assert_eq!(s.tooltip(), "Corsair: paused, iCUE.exe is running\nMouse: 73%");
        assert_eq!(Snapshot::default().tooltip(), "No devices found");
    }
}
