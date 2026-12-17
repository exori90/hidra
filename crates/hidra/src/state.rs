//! What the worker reports to the UI, and the low-battery notification rule.

use std::collections::HashMap;

use hidra_config::status::Paused;
use hidra_core::{Battery, ChargeState};

#[derive(Debug, Clone)]
pub struct DeviceState {
    pub key: String,
    pub name: String,
    pub battery: Option<Battery>,
    /// Percent between two levels the device can report.
    pub step: u8,
    /// Seconds of use left, if that is known.
    pub left: Option<u64>,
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

    pub fn is_low(&self, threshold: u8) -> bool {
        self.battery.and_then(|b| b.percent).is_some_and(|p| p <= self.warn_at(threshold))
    }

    pub fn line(&self) -> String {
        match &self.battery {
            None => format!("{}: connected", self.name),
            Some(b) => match (b.percent, b.state) {
                (_, ChargeState::Disconnected) => format!("{}: disconnected", self.name),
                (Some(p), ChargeState::Charging) => format!("{}: {p}% charging", self.name),
                (Some(p), ChargeState::Full) => format!("{}: {p}% full", self.name),
                (Some(p), _) => format!("{}: {p}%", self.name),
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
            .filter_map(|d| d.battery.and_then(|b| b.percent.map(|p| (p, b.state))))
            .min_by_key(|(p, _)| *p)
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
                *line += &format!(", {}", hidra_config::battery::left_text(s));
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

/// Notify once per discharge cycle: when a device first reaches the threshold
/// while discharging, re-armed when it charges or rises 5 points above it.
#[derive(Default)]
pub struct LowBatteryNotifier {
    notified: HashMap<String, bool>,
}

impl LowBatteryNotifier {
    pub fn check(&mut self, snap: &Snapshot, threshold: u8) -> Vec<String> {
        let mut out = Vec::new();
        for d in &snap.devices {
            let Some(b) = d.battery else { continue };
            let threshold = d.warn_at(threshold);
            let flag = self.notified.entry(d.key.clone()).or_default();
            match (b.percent, b.state) {
                (_, ChargeState::Charging | ChargeState::Full) => *flag = false,
                (Some(p), _) if p > threshold.saturating_add(5) => *flag = false,
                (Some(p), ChargeState::Discharging) if p <= threshold && !*flag => {
                    *flag = true;
                    out.push(format!("{} battery is at {p}%", d.name));
                }
                _ => {}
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
                battery: Some(Battery { percent: Some(p), state: s }),
                step: 1,
                left: None,
            }],
            ..Snapshot::default()
        }
    }

    #[test]
    fn notifies_once_per_cycle() {
        let mut n = LowBatteryNotifier::default();
        assert!(n.check(&snap(50, ChargeState::Discharging), 15).is_empty());
        assert_eq!(n.check(&snap(15, ChargeState::Discharging), 15).len(), 1);
        assert!(n.check(&snap(12, ChargeState::Discharging), 15).is_empty());
        assert!(n.check(&snap(13, ChargeState::Charging), 15).is_empty());
        assert_eq!(n.check(&snap(14, ChargeState::Discharging), 15).len(), 1);
    }

    #[test]
    fn coarse_levels_warn_at_the_last_step() {
        let mut n = LowBatteryNotifier::default();
        let mut s = snap(50, ChargeState::Discharging);
        s.devices[0].step = 25;
        assert!(n.check(&s, 15).is_empty());
        s.devices[0].battery = snap(25, ChargeState::Discharging).devices[0].battery;
        assert!(s.devices[0].is_low(15) && !s.devices[0].is_low(0));
        assert_eq!(n.check(&s, 15).len(), 1);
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
