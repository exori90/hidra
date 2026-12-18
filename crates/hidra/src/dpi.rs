//! DPI steps. In software mode the mouse doesn't change DPI by itself, so
//! the DPI button arrives as an event and the app sets the live value. Some
//! mice never report their buttons; those get all steps.

use std::collections::BTreeMap;
use std::sync::mpsc::Sender;
use std::sync::{Arc, OnceLock};

use hidra_config::DpiConfig;
use hidra_core::binds::DpiAction;
use hidra_core::{MouseControl, TransportError};

/// Hears [`Cmd::Looked`] when a button changes the step.
///
/// [`Cmd::Looked`]: crate::worker::Cmd::Looked
pub static LISTENER: OnceLock<Sender<crate::worker::Cmd>> = OnceLock::new();

pub struct DpiControl {
    mouse: Arc<dyn MouseControl>,
    stages: Vec<u16>,
    sniper: u16,
    stage: usize,
    range: (u16, u16),
    /// The step that was in use with other steps, for when a game ends.
    before: BTreeMap<Vec<u16>, usize>,
    /// The DPI we set. `None` if we didn't, or if the mouse goes through the steps itself.
    now: Option<u16>,
}

impl DpiControl {
    pub fn new(mouse: Arc<dyn MouseControl>, cfg: &DpiConfig, range: (u16, u16)) -> Self {
        let mut d = Self { mouse, stages: Vec::new(), sniper: 0, stage: 0, range, before: BTreeMap::new(), now: None };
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
        let before = std::mem::take(&mut self.stages);
        self.set(cfg);
        if self.stages == before {
            return Ok(());
        }
        let old = before.get(self.stage).copied();
        self.before.insert(before, self.stage);
        self.stage = self.before.get(&self.stages).copied().unwrap_or(self.stage).min(self.stages.len() - 1);
        let same = self.stages.get(self.stage).copied() == old;
        if self.mouse.set_dpi_steps(&self.stages, self.stage)? {
            self.now = None;
            return Ok(());
        }
        if same { Ok(()) } else { self.apply() }
    }

    pub fn now(&self) -> Option<u16> {
        self.now
    }

    /// Set the step used last time, or on a first run the one nearest to the
    /// mouse's current DPI.
    pub fn start(&mut self) -> Result<(), TransportError> {
        self.stage = match hidra_config::load_dpi_stage().filter(|&s| s < self.stages.len()) {
            Some(s) => s,
            None => nearest(&self.stages, self.mouse.dpi()?.map_or(0, |(x, _)| x)),
        };
        self.apply()
    }

    fn apply(&mut self) -> Result<(), TransportError> {
        let dpi = self.stages[self.stage];
        let by_itself = self.mouse.set_dpi_steps(&self.stages, self.stage)?;
        if !by_itself {
            self.mouse.set_dpi(dpi)?;
        }
        self.now = (!by_itself).then_some(dpi);
        tracing::info!("DPI step {}: {dpi}", self.stage + 1);
        Ok(())
    }

    /// Straight to a step, as the quick panel asks.
    pub fn go_to(&mut self, stage: usize) -> Result<(), TransportError> {
        if stage >= self.stages.len() || stage == self.stage {
            return Ok(());
        }
        self.stage = stage;
        hidra_config::save_dpi_stage(stage);
        self.apply()
    }

    pub fn perform(&mut self, action: DpiAction, down: bool) -> Result<(), TransportError> {
        let n = self.stages.len();
        match (action, down) {
            (DpiAction::Sniper, true) => return self.mouse.set_dpi(self.sniper),
            (DpiAction::Sniper, false) => return self.apply(),
            (_, false) => return Ok(()),
            (DpiAction::Next, true) => self.stage = (self.stage + 1) % n,
            (DpiAction::Prev, true) => self.stage = (self.stage + n - 1) % n,
        }
        hidra_config::save_dpi_stage(self.stage);
        self.apply()?;
        if let Some(l) = LISTENER.get() {
            let _ = l.send(crate::worker::Cmd::Looked);
        }
        Ok(())
    }
}

fn nearest(stages: &[u16], dpi: u16) -> usize {
    (0..stages.len()).min_by_key(|&i| stages[i].abs_diff(dpi)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    /// A mouse that goes through the steps itself, or not.
    struct Fake(bool, Mutex<Vec<(Vec<u16>, usize)>>);

    impl MouseControl for Fake {
        fn heartbeat(&self) -> Result<bool, TransportError> {
            Ok(true)
        }
        fn set_key_map(&self, _: &[u8]) -> Result<(), TransportError> {
            Ok(())
        }
        fn set_lighting(&self, _: &[[u8; 3]]) -> Result<(), TransportError> {
            Ok(())
        }
        fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
            Ok(false)
        }
        fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
            self.1.lock().unwrap().push((vec![value], 0));
            Ok(())
        }
        fn set_dpi_steps(&self, steps: &[u16], at: usize) -> Result<bool, TransportError> {
            if self.0 {
                self.1.lock().unwrap().push((steps.to_vec(), at));
            }
            Ok(self.0)
        }
        fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
            Ok(None)
        }
    }

    /// What is sent for new steps, when the second is in use.
    fn sent(own_steps: bool, stages: &[u16]) -> Vec<(Vec<u16>, usize)> {
        let config = |stages: &[u16]| DpiConfig { stages: stages.to_vec(), ..DpiConfig::default() };
        let mouse = Arc::new(Fake(own_steps, Mutex::default()));
        let mut d = DpiControl::new(mouse.clone(), &config(&[800, 1600]), (100, 5000));
        d.stage = 1;
        d.reconfigure(&config(stages)).unwrap();
        let sent = mouse.1.lock().unwrap().clone();
        sent
    }

    #[test]
    fn new_steps() {
        assert_eq!(sent(false, &[800, 1600]), []);
        assert_eq!(sent(false, &[400, 1600]), [], "not the one in use");
        assert_eq!(sent(false, &[800, 9000]), [(vec![5000], 0)]);
        assert_eq!(sent(true, &[800, 1600]), []);
        assert_eq!(sent(true, &[400, 1600]), [(vec![400, 1600], 1)]);
        assert_eq!(sent(true, &[400]), [(vec![400], 0)]);
    }

    #[test]
    fn a_game_ends_and_the_old_step_is_back() {
        let config = |stages: &[u16]| DpiConfig { stages: stages.to_vec(), ..DpiConfig::default() };
        let mouse = Arc::new(Fake(false, Mutex::default()));
        let mut d = DpiControl::new(mouse.clone(), &config(&[800, 1600, 3200]), (100, 5000));
        d.stage = 2;
        d.reconfigure(&config(&[400])).unwrap();
        d.reconfigure(&config(&[800, 1600, 3200])).unwrap();
        assert_eq!(*mouse.1.lock().unwrap(), [(vec![400], 0), (vec![3200], 0)]);
        assert_eq!(d.now(), Some(3200));
        d.perform(DpiAction::Sniper, true).unwrap();
        assert_eq!(d.now(), Some(3200), "only for a moment");
        // One that goes through its steps itself doesn't say where it is.
        let mut d = DpiControl::new(Arc::new(Fake(true, Mutex::default())), &config(&[800, 1600]), (100, 5000));
        d.apply().unwrap();
        assert_eq!(d.now(), None);
    }

    #[test]
    fn nearest_stage() {
        assert_eq!(super::nearest(&[800, 1500, 3000], 1500), 1);
        assert_eq!(super::nearest(&[800, 1500, 3000], 9000), 2);
        assert_eq!(super::nearest(&[800, 1500, 3000], 0), 0);
    }
}
