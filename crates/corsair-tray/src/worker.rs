//! The worker thread owns every HID handle. It rediscovers devices when asked
//! (start, hot-plug, menu), reads batteries on a timer, and runs software
//! binds: software mode + key map per active profile, heartbeats, and one
//! event thread per bound device that performs the actions.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use corsair_core::binds::{self, Action, Profile};
use corsair_core::safety::{self, SoftwareModeGuard};
use corsair_core::{icue, lighting, Device, EventSource};
use corsair_devices::{model, ModelInfo};
use corsair_hid::{discover::discover, HidApi};
use corsair_proto::bragi::{self, Event};

use corsair_config::{Config, DpiConfig, Effect, LightingConfig};

use crate::dpi::DpiControl;
use crate::state::{DeviceState, Snapshot};

pub enum Cmd {
    /// Re-enumerate (hot-plug or menu), then read batteries.
    Rediscover,
    /// New config from the UI thread.
    Config(Config),
    /// The foreground program changed.
    Foreground(String),
    Quit,
}

/// Performs an action half: (action, pressed).
pub type Injector = Arc<dyn Fn(&Action, bool) + Send + Sync>;

const HEARTBEAT: Duration = Duration::from_secs(10);
/// Time between frames of an animated lighting effect.
const FRAME: Duration = Duration::from_millis(50);

/// A device held in software mode: binds, DPI steps and lighting.
struct Binder {
    name: String,
    model: &'static ModelInfo,
    guard: Arc<SoftwareModeGuard>,
    /// Colours to send again now and then, when the effect stands still.
    still_frame: Option<Vec<[u8; 3]>>,
    profiles: Vec<Profile>,
    map: Vec<u8>,
    active: Arc<Mutex<BTreeMap<usize, Action>>>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
}

impl Binder {
    fn start(dev: &mut Device, model: &'static ModelInfo, profiles: Vec<Profile>, cfg: &Config, fg: Option<&str>, inject: Injector) -> Result<Self, String> {
        let ctl = dev.bragi.clone().ok_or("not a Bragi device")?;
        let mut events = dev.events.take().ok_or("no event collection")?;
        let guard = Arc::new(SoftwareModeGuard::enter(ctl.transport, ctl.target, ctl.packet_size).map_err(|e| e.to_string())?);
        let active = Arc::new(Mutex::new(BTreeMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        // A problem with DPI or lights must not take the binds down.
        let mut dpi = model.dpi_range.map(|range| DpiControl::new(Arc::clone(&guard), &cfg.dpi, range));
        if let Some(Err(e)) = dpi.as_mut().map(DpiControl::start) {
            tracing::warn!("{}: DPI: {e}", dev.name);
        }
        let (a, s, name) = (Arc::clone(&active), Arc::clone(&stop), dev.name.clone());
        let threads = vec![std::thread::spawn(move || {
            let mut perform = |action: &Action, down: bool| match (action, dpi.as_mut()) {
                (Action::Dpi(d), Some(dpi)) => {
                    if let Err(e) = dpi.perform(*d, down) {
                        tracing::warn!("{name}: DPI: {e}");
                    }
                }
                _ => inject(action, down),
            };
            event_loop(&mut *events, &a, &s, &mut perform, &name);
        })];
        let mut b = Self { name: dev.name.clone(), model, guard, still_frame: None, profiles, map: Vec::new(), active, stop, threads };
        b.apply(fg)?;
        b.light(&cfg.lighting);
        Ok(b)
    }

    /// Start the lighting effect: one write, or a thread for an animation.
    fn light(&mut self, cfg: &LightingConfig) {
        if self.model.leds.is_empty() {
            return;
        }
        let (effect, level, colors) = (cfg.effect, cfg.brightness, cfg.colors(self.model.leds));
        if !matches!(effect, Effect::Mouse | Effect::Off) {
            match self.guard.ensure_full_brightness() {
                Ok(true) => tracing::info!("{}: stored brightness was not full; raised it", self.name),
                Ok(false) => {}
                Err(e) => tracing::warn!("{}: brightness: {e}", self.name),
            }
        }
        if !effect.animated() {
            self.still_frame = lighting::frame(effect, &colors, level, 0.0);
            self.refresh_lights();
            return;
        }
        let (guard, stop, name) = (Arc::clone(&self.guard), Arc::clone(&self.stop), self.name.clone());
        self.threads.push(std::thread::spawn(move || {
            let start = Instant::now();
            let mut last = None;
            while !stop.load(Ordering::SeqCst) {
                let frame = lighting::frame(effect, &colors, level, start.elapsed().as_secs_f32());
                if frame != last {
                    if let Err(e) = guard.set_lighting(frame.as_deref().unwrap_or_default()) {
                        tracing::warn!("{name}: lighting stopped: {e}");
                        return;
                    }
                    last = frame;
                }
                std::thread::sleep(FRAME);
            }
        }));
    }

    fn refresh_lights(&self) {
        if let Some(Err(e)) = self.still_frame.as_deref().map(|f| self.guard.set_lighting(f)) {
            tracing::warn!("{}: lighting: {e}", self.name);
        }
    }

    /// Make the profile for `fg` active: rewrite the key map if it changed.
    fn apply(&mut self, fg: Option<&str>) -> Result<(), String> {
        let p = binds::select_profile(&self.profiles, fg);
        let map = binds::key_map(p, self.model.buttons.len(), self.model.protected);
        if map != self.map {
            self.guard.set_key_map(&map, self.model.protected).map_err(|e| e.to_string())?;
            tracing::info!("{}: profile {:?}", self.name, p.map(|p| p.name.as_str()));
            self.map = map;
        }
        *self.active.lock().unwrap() = p.map(|p| p.binds.clone()).unwrap_or_default();
        Ok(())
    }
}

impl Drop for Binder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        // With the threads gone this holds the last reference to the guard,
        // which undoes everything when it drops.
    }
}

fn event_loop(events: &mut dyn EventSource, active: &Mutex<BTreeMap<usize, Action>>, stop: &AtomicBool, perform: &mut dyn FnMut(&Action, bool), name: &str) {
    let mut prev = 0u32;
    // Actions whose press we performed, so the release matches even if the
    // profile changes while a button is held.
    let mut held: BTreeMap<usize, Action> = BTreeMap::new();
    while !stop.load(Ordering::SeqCst) {
        let data = match events.read(200) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!("{name}: event read failed: {e}");
                break;
            }
        };
        let Some(Event::Buttons(bits)) = bragi::parse_event(&data) else { continue };
        let changed = bits ^ prev;
        prev = bits;
        for b in 0..32usize {
            if changed & (1 << b) == 0 {
                continue;
            }
            if bits & (1 << b) != 0 {
                if let Some(a) = active.lock().unwrap().get(&b).cloned() {
                    perform(&a, true);
                    held.insert(b, a);
                }
            } else if let Some(a) = held.remove(&b) {
                perform(&a, false);
            }
        }
    }
    for a in held.values() {
        perform(a, false);
    }
}

pub fn run(cmds: Receiver<Cmd>, out: Sender<Snapshot>, wake: impl Fn(), mut cfg: Config, inject: Injector) {
    let mut api = match HidApi::new() {
        Ok(a) => Some(a),
        Err(e) => {
            tracing::error!("HID init failed: {e}");
            None
        }
    };
    let mut devices: Vec<Device> = Vec::new();
    let mut binders: Vec<Binder> = Vec::new();
    let mut need_discover = true;
    let mut next_poll = Instant::now();
    let mut next_heartbeat = Instant::now() + HEARTBEAT;
    let mut foreground: Option<String> = None;

    loop {
        let due = if binders.is_empty() { next_poll } else { next_poll.min(next_heartbeat) };
        match cmds.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Cmd::Rediscover) => {
                // Debounce bursts of hot-plug events (one per collection).
                while let Ok(c) = cmds.recv_timeout(Duration::from_millis(750)) {
                    match c {
                        Cmd::Quit => return,
                        Cmd::Config(c) => cfg = c,
                        Cmd::Foreground(f) => foreground = Some(f),
                        Cmd::Rediscover => {}
                    }
                }
                need_discover = true;
            }
            Ok(Cmd::Config(c)) => {
                cfg = c;
                need_discover = true; // rebuild binders with the new profiles
            }
            Ok(Cmd::Foreground(f)) => {
                if foreground.as_deref() != Some(f.as_str()) {
                    foreground = Some(f);
                    for b in &mut binders {
                        if let Err(e) = b.apply(foreground.as_deref()) {
                            tracing::warn!("{}: {e}", b.name);
                        }
                    }
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        if !binders.is_empty() && Instant::now() >= next_heartbeat {
            for b in &binders {
                if let Err(e) = b.guard.heartbeat() {
                    tracing::warn!("{}: heartbeat: {e}", b.name);
                    need_discover = true;
                }
                b.refresh_lights();
            }
            next_heartbeat = Instant::now() + HEARTBEAT;
            if Instant::now() < next_poll && !need_discover {
                continue;
            }
        }

        let mut snap = Snapshot { icue: icue::running(), ..Default::default() };
        if !snap.icue.is_empty() {
            // Two programs on one device confuse request/reply matching.
            // Restore our devices, close the handles, and wait.
            binders.clear();
            devices.clear();
            need_discover = true;
            tracing::info!("iCUE running ({}); not touching devices", snap.icue.join(", "));
        } else if let Some(api) = api.as_mut() {
            if need_discover {
                binders.clear(); // restores before handles go away
                devices.clear();
                if let Err(e) = api.refresh_devices() {
                    tracing::warn!("HID refresh failed: {e}");
                }
                let (mut found, skipped) = discover(api);
                for s in &skipped {
                    tracing::debug!("skipped {:04X}: {}", s.pid, s.reason);
                }
                tracing::info!("devices: {:?}", found.iter().map(|d| &d.name).collect::<Vec<_>>());
                for d in &mut found {
                    setup_device(d, &cfg, foreground.as_deref(), &inject, &mut binders);
                }
                devices = found;
                next_heartbeat = Instant::now() + HEARTBEAT;
                need_discover = false;
            }
            for d in &mut devices {
                let battery = match d.driver.battery() {
                    Ok(b) => b,
                    Err(e) => {
                        tracing::warn!("{}: {e}", d.name);
                        need_discover = true; // probably unplugged
                        None
                    }
                };
                snap.devices.push(DeviceState { key: d.key.clone(), name: d.name.clone(), battery });
            }
        }

        let low = snap.lowest().is_some_and(|(p, _)| p <= cfg.low_battery_percent);
        let secs = if low { cfg.poll_seconds_low } else { cfg.poll_seconds };
        next_poll = Instant::now() + Duration::from_secs(secs);
        if out.send(snap).is_err() {
            break;
        }
        wake();
    }
    drop(binders);
    safety::restore_all();
}

/// Take over a device that has a model file when the config asks for binds,
/// lighting or other DPI steps than its own. If there is nothing to do but it was left in software mode (a crash, another program),
/// put it back in hardware mode.
fn setup_device(d: &mut Device, cfg: &Config, fg: Option<&str>, inject: &Injector, binders: &mut Vec<Binder>) {
    let Some(ctl) = d.bragi.clone() else { return };
    let Some(m) = model(d.pid) else { return };
    let mut profiles: Vec<Profile> = cfg.profiles.iter().map(|p| p.resolve(m.buttons)).collect();
    let has_binds = profiles.iter().any(|p| !p.binds.is_empty());
    let has_lighting = cfg.lighting.effect != Effect::Mouse && !m.leds.is_empty();
    let has_dpi = cfg.dpi != DpiConfig::default() && m.dpi_range.is_some();
    if (has_binds || has_lighting || has_dpi) && d.events.is_some() {
        if let (Some(b), Some(_)) = (m.dpi_button, m.dpi_range) {
            binds::add_dpi_button(&mut profiles, usize::from(b));
        }
        match Binder::start(d, m, profiles, cfg, fg, Arc::clone(inject)) {
            Ok(b) => binders.push(b),
            Err(e) => tracing::warn!("{}: not taken over: {e}", d.name),
        }
        return;
    }
    if let Ok(Some(mode)) = safety::mode(&ctl.transport, ctl.target) {
        if mode != 1 {
            tracing::info!("{}: found in mode {mode}; restoring hardware mode", d.name);
            if let Ok(g) = SoftwareModeGuard::enter(ctl.transport, ctl.target, ctl.packet_size) {
                // Restore an all-enabled key map too, in case a crash left one.
                let _ = g.set_key_map(&vec![1; m.buttons.len()], m.protected);
                let _ = g.release();
            }
        }
    }
}
