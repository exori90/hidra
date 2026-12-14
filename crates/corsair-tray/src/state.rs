//! What the worker reports to the UI, and the low-battery notification rule.

use std::collections::HashMap;

use corsair_core::{Battery, ChargeState};

#[derive(Debug, Clone)]
pub struct DeviceState {
    pub key: String,
    pub name: String,
    pub battery: Option<Battery>,
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    pub devices: Vec<DeviceState>,
    /// Names of iCUE processes; while non-empty the worker doesn't touch devices.
    pub icue: Vec<String>,
}

impl DeviceState {
    pub fn line(&self) -> String {
        match &self.battery {
            None => format!("{}: no battery", self.name),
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

    pub fn tooltip(&self) -> String {
        let mut t = if !self.icue.is_empty() {
            "Paused: iCUE is running".to_string()
        } else if self.devices.is_empty() {
            "No Corsair devices".to_string()
        } else {
            self.devices.iter().map(DeviceState::line).collect::<Vec<_>>().join("\n")
        };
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
            }],
            icue: vec![],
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
    fn tooltip_lines() {
        assert_eq!(snap(73, ChargeState::Discharging).tooltip(), "Mouse: 73%");
        let mut s = snap(73, ChargeState::Discharging);
        s.icue = vec!["iCUE.exe".into()];
        assert_eq!(s.tooltip(), "Paused: iCUE is running");
    }
}
