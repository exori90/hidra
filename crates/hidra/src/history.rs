//! Writes down how full the batteries are.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use hidra_config::battery::{self, History};
use hidra_core::ChargeState;

use crate::state::Snapshot;

/// Between two saves if no level changes.
const SAVE_EVERY: Duration = Duration::from_secs(600);

pub struct Recorder {
    batteries: Vec<History>,
    saved: Instant,
}

impl Recorder {
    pub fn load() -> Self {
        Self { batteries: battery::load(&battery::path()), saved: Instant::now() }
    }

    /// Add what the devices say now, and tell the snapshot how long they will last. `every`:
    /// seconds between two looks.
    pub fn record(&mut self, snap: &mut Snapshot, every: u64) {
        if self.add(snap, battery::now(), every) || self.saved.elapsed() > SAVE_EVERY {
            self.save();
        }
    }

    /// True if a level has changed.
    fn add(&mut self, snap: &mut Snapshot, now: u64, every: u64) -> bool {
        let mut changed = false;
        let mut seen = BTreeMap::new();
        for d in &mut snap.devices {
            let Some((percent, state)) = d.battery.and_then(|b| Some((b.percent?, b.state))) else { continue };
            if state == ChargeState::Disconnected {
                continue;
            }
            // Someone may have two of the same.
            let n = seen.entry(d.name.clone()).and_modify(|n| *n += 1).or_insert(1);
            let name = if *n > 1 { format!("{} ({n})", d.name) } else { d.name.clone() };
            let i = self.batteries.iter().position(|b| b.name == name).unwrap_or_else(|| {
                self.batteries.push(History::new(&name, d.step));
                self.batteries.len() - 1
            });
            let h = &mut self.batteries[i];
            h.step = d.step;
            let before = h.estimate();
            changed |= h.add(now, percent, matches!(state, ChargeState::Charging | ChargeState::Full), every * 2 + 30);
            d.left = h.left();
            d.estimate = h.estimate();
            // The window works it out from the file.
            changed |= d.estimate != before;
        }
        changed
    }

    pub fn save(&mut self) {
        self.saved = Instant::now();
        if self.batteries.is_empty() {
            return;
        }
        if let Err(e) = battery::save(&battery::path(), &self.batteries) {
            tracing::warn!("{e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::DeviceState;
    use hidra_core::Battery;

    #[test]
    fn devices_that_are_on_are_written_down() {
        let device = |percent, state| DeviceState { key: "k".into(), name: "Mouse".into(), kind: None, battery: Some(Battery { percent, state }), step: 1, left: None, estimate: None };
        let mut snap = Snapshot { devices: vec![device(Some(80), ChargeState::Discharging), device(Some(30), ChargeState::Full), device(None, ChargeState::Disconnected)], ..Snapshot::default() };
        let mut r = Recorder { batteries: Vec::new(), saved: Instant::now() };
        assert!(r.add(&mut snap, 1000, 60));
        assert!(!r.add(&mut snap, 1060, 60));
        assert_eq!(r.batteries.iter().map(|b| (b.name.as_str(), b.log[0].percent, b.log[0].charging)).collect::<Vec<_>>(), [("Mouse", 80, false), ("Mouse (2)", 30, true)]);
        for m in 2..200 {
            snap.devices[0].battery = Some(Battery { percent: Some(80 - (m / 10) as u8), state: ChargeState::Discharging });
            r.add(&mut snap, 1000 + m * 60, 60);
        }
        assert!(snap.devices[0].left.is_some() && snap.devices[1].left.is_none());
        assert!(snap.menu()[0].starts_with("Mouse: 61%, about "), "{:?}", snap.menu());
        assert_eq!(snap.lines()[0], "Mouse: 61%");
    }
}
