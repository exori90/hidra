//! DPI steps. In software mode the mouse doesn't change DPI by itself, so
//! the DPI button arrives as an event and the app sets the live value.

use std::sync::Arc;

use corsair_config::DpiConfig;
use corsair_core::binds::DpiAction;
use corsair_core::safety::SoftwareModeGuard;
use corsair_core::TransportError;

pub struct DpiControl {
    guard: Arc<SoftwareModeGuard>,
    stages: Vec<u16>,
    sniper: u16,
    stage: usize,
    range: (u16, u16),
}

impl DpiControl {
    pub fn new(guard: Arc<SoftwareModeGuard>, cfg: &DpiConfig, range: (u16, u16)) -> Self {
        let mut d = Self { guard, stages: Vec::new(), sniper: 0, stage: 0, range };
        d.set(cfg);
        d
    }

    fn set(&mut self, cfg: &DpiConfig) {
        let (min, max) = self.range;
        self.stages = cfg.stages.iter().map(|s| (*s).clamp(min, max)).collect();
        self.sniper = cfg.sniper.clamp(min, max);
    }

    /// New steps from the settings; applied at once if the step in use changed.
    pub fn reconfigure(&mut self, cfg: &DpiConfig) -> Result<(), TransportError> {
        let before = self.stages[self.stage];
        self.set(cfg);
        self.stage = self.stage.min(self.stages.len() - 1);
        if self.stages[self.stage] == before { Ok(()) } else { self.apply() }
    }

    /// Set the step used last time, or on a first run the one nearest to the
    /// mouse's current DPI.
    pub fn start(&mut self) -> Result<(), TransportError> {
        self.stage = match corsair_config::load_dpi_stage().filter(|&s| s < self.stages.len()) {
            Some(s) => s,
            None => nearest(&self.stages, self.guard.dpi()?.map_or(0, |(x, _)| x)),
        };
        self.apply()
    }

    fn apply(&self) -> Result<(), TransportError> {
        let dpi = self.stages[self.stage];
        self.guard.set_dpi(dpi)?;
        tracing::info!("DPI step {}: {dpi}", self.stage + 1);
        Ok(())
    }

    pub fn perform(&mut self, action: DpiAction, down: bool) -> Result<(), TransportError> {
        let n = self.stages.len();
        match (action, down) {
            (DpiAction::Sniper, true) => return self.guard.set_dpi(self.sniper),
            (DpiAction::Sniper, false) => return self.apply(),
            (_, false) => return Ok(()),
            (DpiAction::Next, true) => self.stage = (self.stage + 1) % n,
            (DpiAction::Prev, true) => self.stage = (self.stage + n - 1) % n,
        }
        corsair_config::save_dpi_stage(self.stage);
        self.apply()
    }
}

fn nearest(stages: &[u16], dpi: u16) -> usize {
    (0..stages.len()).min_by_key(|&i| stages[i].abs_diff(dpi)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    #[test]
    fn nearest_stage() {
        assert_eq!(super::nearest(&[800, 1500, 3000], 1500), 1);
        assert_eq!(super::nearest(&[800, 1500, 3000], 9000), 2);
        assert_eq!(super::nearest(&[800, 1500, 3000], 0), 0);
    }
}
