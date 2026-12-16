//! Devices of which the app only sets the lights. A brand module says how to
//! show colours ([`Panel`]); the rest is the same for all of them.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};

use crate::lighting::Effect;
use crate::{Battery, ButtonSource, ChargeState, Device, Driver, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};

/// The lights of one device.
pub trait Panel: Send {
    /// Show these colours, one per light of the model. Must not store them.
    fn show(&mut self, colors: &[[u8; 3]]) -> Result<(), TransportError>;

    /// Back to the device's own lighting, if there is a command for that.
    fn release(&mut self) -> Result<(), TransportError> {
        Ok(())
    }

    /// The device goes back to its own lighting by itself unless it gets the
    /// colours again within this time.
    fn repeat(&self) -> Option<Duration> {
        None
    }

    /// As [`Driver::battery`]. After [`ChargeState::Disconnected`] it gets its
    /// colours again.
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        Ok(None)
    }

    /// As [`Driver::battery_step`].
    fn battery_step(&self) -> u8 {
        1
    }
}

struct State {
    panel: Box<dyn Panel>,
    /// What it shows of ours, and since when.
    shown: Option<(Vec<[u8; 3]>, Instant)>,
    /// It said so last time, or has no battery.
    awake: bool,
}

struct Shared {
    state: Mutex<State>,
    gone: AtomicBool,
}

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Any failure means the device is gone.
    fn check<T>(&self, r: Result<T, TransportError>) -> Result<T, TransportError> {
        r.inspect_err(|_| self.gone.store(true, Ordering::SeqCst))
    }

    fn still_there(&self) -> Result<(), TransportError> {
        if self.gone.load(Ordering::SeqCst) { Err(TransportError("unplugged".into())) } else { Ok(()) }
    }

    fn show(&self, colors: &[[u8; 3]]) -> Result<(), TransportError> {
        let mut s = self.state();
        // Before sending, so that a failure halfway is undone too.
        s.shown = Some((colors.to_vec(), Instant::now()));
        self.check(s.panel.show(colors))
    }

    fn release(&self) {
        let mut s = self.state();
        if s.shown.take().is_some() {
            let _ = self.check(s.panel.release());
        }
    }

    fn battery(&self) -> Result<Option<Battery>, TransportError> {
        self.still_there()?;
        let mut s = self.state();
        let State { panel, shown, awake } = &mut *s;
        let battery = self.check(panel.battery())?;
        let now = battery.is_none_or(|b| b.state != ChargeState::Disconnected);
        if let (false, true, Some((colors, _))) = (std::mem::replace(awake, now), now, shown) {
            self.check(panel.show(colors))?;
        }
        Ok(battery)
    }

    /// Send the colours again if they were last sent `every` ago. How long until
    /// the next look; `None` if there is nothing to repeat.
    fn repeat(&self, every: Duration) -> Option<Duration> {
        let mut s = self.state();
        let State { panel, shown, .. } = &mut *s;
        let (colors, since) = shown.as_mut()?;
        if since.elapsed() >= every {
            *since = Instant::now();
            self.check(panel.show(colors)).ok()?;
        }
        Some(every.saturating_sub(since.elapsed()).max(Duration::from_millis(1)))
    }
}

/// Everything we hold, for [`restore_all`].
static HELD: Mutex<Vec<Arc<Shared>>> = Mutex::new(Vec::new());

fn held() -> MutexGuard<'static, Vec<Arc<Shared>>> {
    HELD.lock().unwrap_or_else(|e| e.into_inner())
}

/// Give every such device back its own lighting, whatever its brand.
pub fn restore_all() {
    let all = std::mem::take(&mut *held());
    all.iter().for_each(|s| s.release());
}

/// A device of which we only set the lights, and may know the battery.
pub fn device(key: String, model: &'static ModelInfo, panel: impl Panel + 'static) -> Device {
    let state = Mutex::new(State { panel: Box::new(panel), shown: None, awake: true });
    let shared = Arc::new(Shared { state, gone: AtomicBool::new(false) });
    Device { key, name: model.name.into(), driver: Box::new(LightDriver(Arc::clone(&shared))), mouse: Some(Box::new(Lit { model, shared })) }
}

struct LightDriver(Arc<Shared>);

impl Driver for LightDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        self.0.battery()
    }

    fn battery_step(&self) -> u8 {
        self.0.state().panel.battery_step()
    }

    fn always_on(&self) -> bool {
        true
    }
}

struct Lit {
    model: &'static ModelInfo,
    shared: Arc<Shared>,
}

impl Mouse for Lit {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let every = self.shared.state().panel.repeat();
        let repeater = every.map(|every| spawn_repeater(Arc::downgrade(&self.shared), every)).transpose()?;
        held().push(Arc::clone(&self.shared));
        Ok((Arc::new(Control { shared: Arc::clone(&self.shared), repeater }), Box::new(NoButtons)))
    }

    /// We can't see whether it shows colours of ours.
    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        Ok(false)
    }
}

struct Repeater {
    thread: std::thread::Thread,
    stop: Arc<AtomicBool>,
}

/// Sleeps while there is nothing to repeat.
fn spawn_repeater(shared: Weak<Shared>, every: Duration) -> Result<Repeater, TransportError> {
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let run = move || {
        while !stopped.load(Ordering::SeqCst) {
            let Some(s) = shared.upgrade() else { return };
            let next = s.repeat(every);
            drop(s);
            match next {
                Some(wait) => std::thread::park_timeout(wait),
                None => std::thread::park(),
            }
        }
    };
    let handle = std::thread::Builder::new().name("lights".into()).spawn(run).map_err(|e| TransportError(e.to_string()))?;
    Ok(Repeater { thread: handle.thread().clone(), stop })
}

/// For devices whose buttons never report to us.
pub struct NoButtons;

impl ButtonSource for NoButtons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        std::thread::sleep(Duration::from_millis(timeout_ms.max(1) as u64));
        Ok(None)
    }
}

/// Gives the device back when the app lets go of it.
struct Control {
    shared: Arc<Shared>,
    repeater: Option<Repeater>,
}

impl Drop for Control {
    fn drop(&mut self) {
        if let Some(r) = &self.repeater {
            r.stop.store(true, Ordering::SeqCst);
            r.thread.unpark();
        }
        held().retain(|s| !Arc::ptr_eq(s, &self.shared));
        self.shared.release();
    }
}

impl MouseControl for Control {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        self.shared.still_there().map(|()| true)
    }

    fn set_key_map(&self, _: &[u8]) -> Result<(), TransportError> {
        Ok(())
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        if leds.is_empty() {
            return Ok(());
        }
        self.shared.show(leds)?;
        if let Some(r) = &self.repeater {
            r.thread.unpark();
        }
        Ok(())
    }

    /// Plays nothing by itself, but can go back to its own lighting.
    fn show_effect(&self, effect: Effect, _: &[[u8; 3]], _: u8) -> Result<bool, TransportError> {
        if effect == Effect::Own {
            self.shared.release();
        }
        Ok(effect == Effect::Own)
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        Ok(false)
    }

    fn set_dpi(&self, _: u16) -> Result<(), TransportError> {
        Ok(())
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Description, Kind};

    #[derive(Debug, Clone, PartialEq)]
    enum Did {
        Show(Vec<[u8; 3]>),
        Release,
    }

    struct Fake {
        log: Arc<Mutex<Vec<Did>>>,
        repeat: Option<Duration>,
        broken: bool,
        battery: Option<ChargeState>,
    }

    impl Panel for Fake {
        fn show(&mut self, c: &[[u8; 3]]) -> Result<(), TransportError> {
            self.log.lock().unwrap().push(Did::Show(c.to_vec()));
            if self.broken { Err(TransportError("gone".into())) } else { Ok(()) }
        }

        fn release(&mut self) -> Result<(), TransportError> {
            self.log.lock().unwrap().push(Did::Release);
            Ok(())
        }

        fn repeat(&self) -> Option<Duration> {
            self.repeat
        }

        /// Asleep and awake in turn.
        fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
            let next = if self.battery == Some(ChargeState::Disconnected) { ChargeState::Discharging } else { ChargeState::Disconnected };
            let state = self.battery.as_mut().map(|s| std::mem::replace(s, next));
            Ok(state.map(|state| Battery { percent: None, state }))
        }
    }

    /// [`restore_all`] is for all devices, so one test at a time.
    static ONE: Mutex<()> = Mutex::new(());

    fn fake(repeat: Option<Duration>, broken: bool) -> (Device, Arc<Mutex<Vec<Did>>>) {
        with_battery(repeat, broken, None)
    }

    fn with_battery(repeat: Option<Duration>, broken: bool, battery: Option<ChargeState>) -> (Device, Arc<Mutex<Vec<Did>>>) {
        let model = Description::lights("Test", Kind::Mousepad, vec!["Logo".into()], Vec::new()).model();
        let log = Arc::default();
        (device("k".into(), model, Fake { log: Arc::clone(&log), repeat, broken, battery }), log)
    }

    const RED: [[u8; 3]; 1] = [[255, 0, 0]];

    #[test]
    fn gives_back_once() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut d, log) = fake(None, false);
        let (c, _) = d.mouse.as_mut().unwrap().take_over().unwrap();
        c.set_lighting(&[]).unwrap();
        assert!(c.show_effect(Effect::Own, &[], 100).unwrap());
        assert!(log.lock().unwrap().is_empty(), "nothing of ours to undo");
        c.set_lighting(&RED).unwrap();
        assert!(!c.show_effect(Effect::Static, &RED, 100).unwrap());
        restore_all();
        drop(c);
        assert_eq!(*log.lock().unwrap(), [Did::Show(RED.to_vec()), Did::Release]);
    }

    #[test]
    fn repeats_until_given_back() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut d, log) = fake(Some(Duration::from_millis(5)), false);
        let (c, _) = d.mouse.as_mut().unwrap().take_over().unwrap();
        c.set_lighting(&RED).unwrap();
        let end = Instant::now() + Duration::from_secs(10);
        while log.lock().unwrap().len() < 4 {
            assert!(Instant::now() < end, "not repeated");
            std::thread::sleep(Duration::from_millis(1));
        }
        c.show_effect(Effect::Own, &[], 100).unwrap();
        let n = log.lock().unwrap().len();
        std::thread::sleep(Duration::from_millis(40));
        let log = log.lock().unwrap();
        assert_eq!((log.len(), log.last()), (n, Some(&Did::Release)));
        assert!(log[..n - 1].iter().all(|d| *d == Did::Show(RED.to_vec())));
    }

    #[test]
    fn shows_again_when_it_wakes_up() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut d, log) = with_battery(None, false, Some(ChargeState::Discharging));
        let (c, _) = d.mouse.as_mut().unwrap().take_over().unwrap();
        c.set_lighting(&RED).unwrap();
        let mut shown = || {
            d.driver.battery().unwrap();
            log.lock().unwrap().len()
        };
        assert_eq!([shown(), shown(), shown(), shown(), shown()], [1, 1, 2, 2, 3]);
        c.show_effect(Effect::Own, &[], 100).unwrap();
        assert_eq!([shown(), shown()], [4, 4], "ours no more");
    }

    #[test]
    fn a_failure_means_unplugged() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (mut d, _) = fake(None, true);
        let (c, _) = d.mouse.as_mut().unwrap().take_over().unwrap();
        assert!(d.driver.battery().is_ok() && c.heartbeat().unwrap());
        assert!(c.set_lighting(&RED).is_err());
        assert!(d.driver.battery().is_err() && c.heartbeat().is_err());
    }
}
