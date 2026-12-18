//! The worker thread owns every HID handle. It rediscovers devices when asked
//! (start, hot-plug, menu), reads batteries on a timer, and runs software
//! binds: a key map per active profile, heartbeats, and one
//! event thread per bound device that performs the actions.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::history::Recorder;
use hidra_core::binds::{self, Action, DpiAction, KeyboardAction, Profile, Switch};
use hidra_core::{lighting, ButtonSource, Device, Driver, ModelInfo, Mouse, MouseControl, TransportError};
use hidra_core::model::Kind;
use hidra_core::settings::{Control, Values, EQUALIZER};
use hidra_hid::{Brand, Found, HidApi, Notify};

use hidra_config::devices::{self, DeviceSettings};
use hidra_config::status::{self, Paused, Status};
use hidra_config::battery;
use hidra_config::{Config, DpiConfig, Effect, LightingConfig};

use crate::brands;
use crate::dpi::DpiControl;
use crate::macros::Player;
use crate::state::{DeviceState, Snapshot};

pub enum Cmd {
    /// Re-enumerate (hot-plug or menu), then read batteries.
    Rediscover,
    /// A wireless mouse woke up: see if it is still ours.
    Check,
    /// New config from the UI thread.
    Config(Box<Config>),
    /// The foreground program changed.
    Foreground(String),
    /// Someone switches to another profile or equalizer preset.
    Switch(Switch),
    /// Go to this DPI step, counted from 0.
    Dpi(usize),
    /// A button has changed the DPI: write down what there is now.
    Looked,
    /// Show the widget for a while, so that it can be moved.
    Place,
    Quit,
}

/// What the UI thread hears from us.
pub enum News {
    Snapshot(Snapshot),
    /// The status file says something else now.
    Status,
    /// Something to show for a moment: what changed, and to what.
    Changed(&'static str, String),
}

/// Performs an action half: (action, pressed).
pub type Injector = Arc<dyn Fn(&Action, bool) + Send + Sync>;

/// Seconds the widget shows for someone who wants to move it.
const PLACING: u64 = 60;
const HEARTBEAT: Duration = Duration::from_secs(10);
/// Time between frames of an animated lighting effect.
const FRAME: Duration = Duration::from_millis(50);

/// Steps of the keyboard's brightness keys, in percent of the brightness set in
/// the settings window.
const KEY_LIGHT_STEPS: [u8; 4] = [0, 33, 66, 100];

/// What the special keys of a keyboard have set.
struct KeyState {
    locked: AtomicBool,
    /// Index into [`KEY_LIGHT_STEPS`].
    light: AtomicU8,
}

impl KeyState {
    /// The same for every time we take this model over, so plugging in another
    /// device doesn't unlock the Windows key.
    fn of(model: &'static ModelInfo) -> Arc<Self> {
        static ALL: Mutex<BTreeMap<&str, Arc<KeyState>>> = Mutex::new(BTreeMap::new());
        let new = || Arc::new(Self { locked: AtomicBool::new(false), light: AtomicU8::new(3) });
        Arc::clone(ALL.lock().unwrap().entry(model.name).or_insert_with(new))
    }

    fn perform(&self, action: KeyboardAction, device: &dyn MouseControl) -> Result<(), TransportError> {
        let last = KEY_LIGHT_STEPS.len() as u8 - 1;
        let light = self.light.load(Ordering::SeqCst);
        let light = match action {
            KeyboardAction::Lock => {
                let on = !self.locked.load(Ordering::SeqCst);
                device.set_windows_lock(on)?;
                self.locked.store(on, Ordering::SeqCst);
                return Ok(());
            }
            KeyboardAction::Brightness => (light + 1) % (last + 1),
            KeyboardAction::Brighter => last.min(light + 1),
            KeyboardAction::Dimmer => light.saturating_sub(1),
        };
        self.light.store(light, Ordering::SeqCst);
        Ok(())
    }

    /// Dim a frame, and show the lock on its light.
    fn show(&self, frame: &mut [[u8; 3]], lock_light: Option<u8>) {
        let step = u16::from(KEY_LIGHT_STEPS[usize::from(self.light.load(Ordering::SeqCst))]);
        frame.iter_mut().flatten().for_each(|c| *c = (u16::from(*c) * step / 100) as u8);
        if self.locked.load(Ordering::SeqCst) {
            if let Some(l) = lock_light.and_then(|l| frame.get_mut(usize::from(l))) {
                *l = [255; 3];
            }
        }
    }
}

/// A mouse or keyboard we have taken over: binds, DPI steps and lighting.
struct Binder {
    name: String,
    model: &'static ModelInfo,
    mouse: Arc<dyn MouseControl>,
    /// Colours to send again now and then, when the effect stands still.
    still_frame: Option<Vec<[u8; 3]>>,
    profiles: Vec<Profile>,
    map: Vec<u8>,
    active: Arc<Mutex<BTreeMap<usize, Action>>>,
    /// Plays macros; they stop when another profile takes over.
    player: Arc<Player>,
    profile: Option<String>,
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
    dpi: Option<Arc<Mutex<DpiControl>>>,
    keys: Arc<KeyState>,
    lighting: LightingConfig,
    light_stop: Arc<AtomicBool>,
    light_thread: Option<JoinHandle<()>>,
}

/// What the config asks of one model.
struct Wanted {
    profiles: Vec<Profile>,
}

/// `None` when the config leaves this model alone, so it needn't be taken
/// over.
fn wanted(cfg: &Config, m: &ModelInfo) -> Option<Wanted> {
    let mut profiles: Vec<Profile> = cfg.profiles.iter().map(|p| p.resolve(m.buttons, &cfg.macros)).collect();
    let has_binds = profiles.iter().any(|p| !p.binds.is_empty());
    let has_lighting = cfg.lighting_for(m).effect != Effect::Own && !m.leds.is_empty();
    let has_dpi = cfg.dpi != DpiConfig::default() && m.dpi_range.is_some();
    if m.dpi_range.is_some() {
        let steps = [(m.dpi_button, DpiAction::Next), (m.dpi_back_button, DpiAction::Prev)];
        let steps: Vec<_> = steps.into_iter().filter_map(|(b, a)| Some((usize::from(b?), a))).collect();
        binds::add_dpi_buttons(&mut profiles, &steps);
    }
    let own: Vec<_> = m.own_actions().into_iter().filter_map(|(bit, a)| Some((bit, binds::parse_action(a).ok()?))).collect();
    binds::add_actions(&mut profiles, &own);
    (has_binds || has_lighting || has_dpi).then_some(Wanted { profiles })
}

impl Binder {
    fn start(name: &str, dev: &mut dyn Mouse, profiles: Vec<Profile>, cfg: &Config, profile: Option<usize>, inject: Injector) -> Result<Self, String> {
        let model = dev.model();
        let (mouse, mut events) = dev.take_over().map_err(|e| e.to_string())?;
        let active = Arc::new(Mutex::new(BTreeMap::new()));
        let stop = Arc::new(AtomicBool::new(false));
        // A problem with DPI or lights must not take the binds down.
        let dpi = model.dpi_range.map(|range| {
            let mut d = DpiControl::new(Arc::clone(&mouse), &cfg.dpi, range);
            // A mouse with its own steps can't say what they are, so it keeps
            // them until someone asks for others.
            let keep = model.dpi_steps.is_some() && cfg.dpi == DpiConfig::default();
            if let Err(e) = if keep { Ok(()) } else { d.start() } {
                tracing::warn!("{name}: DPI: {e}");
            }
            Arc::new(Mutex::new(d))
        });
        let keys = KeyState::of(model);
        if keys.locked.load(Ordering::SeqCst) {
            if let Err(e) = mouse.set_windows_lock(true) {
                tracing::warn!("{name}: Windows lock: {e}");
            }
        }
        let (dpi_events, key_events, control) = (dpi.clone(), Arc::clone(&keys), Arc::clone(&mouse));
        let player = Arc::new(Player::new(Arc::clone(&inject)));
        let macros = Arc::clone(&player);
        let (a, s, device) = (Arc::clone(&active), Arc::clone(&stop), name.to_string());
        let thread = std::thread::spawn(move || {
            let mut perform = |action: &Action, down: bool| match (action, dpi_events.as_ref()) {
                (Action::Dpi(d), Some(dpi)) => {
                    if let Err(e) = dpi.lock().unwrap().perform(*d, down) {
                        tracing::warn!("{device}: DPI: {e}");
                    }
                }
                (Action::Keyboard(k), _) => {
                    if let Some(Err(e)) = down.then(|| key_events.perform(*k, &*control)) {
                        tracing::warn!("{device}: {k:?}: {e}");
                    }
                }
                (Action::Macro(m), _) => macros.button(m, down),
                _ => inject(action, down),
            };
            event_loop(&mut *events, &a, &s, &mut perform, &device);
        });
        let mut b = Self {
            name: name.to_string(),
            model,
            mouse,
            still_frame: None,
            profiles,
            map: Vec::new(),
            active,
            player,
            profile: None,
            stop,
            thread: Some(thread),
            dpi,
            keys,
            lighting: cfg.lighting_for(model).clone(),
            light_stop: Arc::default(),
            light_thread: None,
        };
        b.apply(profile)?;
        b.light();
        Ok(b)
    }

    /// Take new settings without giving the mouse back, so the lights don't
    /// blink and the binds keep working while someone edits.
    fn update(&mut self, w: Wanted, cfg: &Config, profile: Option<usize>) -> Result<(), String> {
        let changed = self.profiles != w.profiles;
        self.profiles = w.profiles;
        self.apply(profile)?;
        if changed {
            // The button that stops a macro may not be bound to it any more.
            self.player.stop_all();
        }
        if let Some(dpi) = &self.dpi {
            dpi.lock().unwrap().reconfigure(&cfg.dpi).map_err(|e| e.to_string())?;
        }
        let lighting = cfg.lighting_for(self.model);
        if self.lighting != *lighting {
            self.stop_lights();
            self.lighting = lighting.clone();
            self.light();
        }
        Ok(())
    }

    fn stop_lights(&mut self) {
        self.light_stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.light_thread.take() {
            let _ = t.join();
        }
        self.light_stop = Arc::default();
        self.still_frame = None;
    }

    /// Start the lighting effect: one write, or a thread for an animation and for
    /// keyboards, whose lights also show what their special keys do.
    fn light(&mut self) {
        let cfg = &self.lighting;
        if self.model.leds.is_empty() {
            return;
        }
        let keyboard_lights = self.model.keyboard.map(|k| k.light_names);
        let (effect, level, colors) = (cfg.effect, cfg.brightness, cfg.colors(keyboard_lights.unwrap_or(self.model.leds)));
        let keyboard = self.model.keyboard.filter(|_| effect != Effect::Own);
        let positions = keyboard.map_or(&[][..], |k| k.positions);
        if !matches!(effect, Effect::Own | Effect::Off) {
            match self.mouse.ensure_full_brightness() {
                Ok(true) => tracing::info!("{}: stored brightness was not full; raised it", self.name),
                Ok(false) => {}
                Err(e) => tracing::warn!("{}: brightness: {e}", self.name),
            }
        }
        match self.mouse.show_effect(effect, &colors, level) {
            Ok(false) => {}
            Ok(true) => return,
            Err(e) => {
                tracing::warn!("{}: lighting: {e}", self.name);
                return;
            }
        }
        if !effect.animated() && keyboard.is_none() {
            self.still_frame = lighting::frame(effect, &colors, positions, level, 0.0);
            self.refresh_lights();
            return;
        }
        let (mouse, stop, name) = (Arc::clone(&self.mouse), Arc::clone(&self.light_stop), self.name.clone());
        let keys = Arc::clone(&self.keys);
        self.light_thread = Some(std::thread::spawn(move || {
            // Kept while the effect plays.
            let _following = crate::ambient::want(effect);
            let start = Instant::now();
            let mut last = None;
            let mut sent = Instant::now();
            while !stop.load(Ordering::SeqCst) {
                let live = if effect.live() { crate::ambient::now() } else { lighting::Live::default() };
                let mut frame = lighting::frame_live(effect, &colors, positions, level, start.elapsed().as_secs_f32(), &live);
                if let Some((k, f)) = keyboard.zip(frame.as_deref_mut()) {
                    keys.show(f, k.lock_light);
                }
                // Now and then also when nothing changes.
                if sent.elapsed() > HEARTBEAT {
                    last = None;
                }
                if frame != last {
                    if let Err(e) = mouse.set_lighting(frame.as_deref().unwrap_or_default()) {
                        tracing::warn!("{name}: lighting stopped: {e}");
                        return;
                    }
                    last = frame;
                    sent = Instant::now();
                }
                std::thread::sleep(FRAME);
            }
        }));
    }

    fn refresh_lights(&self) {
        if let Some(Err(e)) = self.still_frame.as_deref().map(|f| self.mouse.set_lighting(f)) {
            tracing::warn!("{}: lighting: {e}", self.name);
        }
    }

    /// Make a profile active: rewrite the key map if it changed. With none, it is the one
    /// that [`wanted`] may have added.
    fn apply(&mut self, profile: Option<usize>) -> Result<(), String> {
        let p = match profile {
            Some(i) => self.profiles.get(i),
            None => self.profiles.iter().find(|p| p.apps.is_empty()),
        };
        let map = binds::key_map(p, self.model.buttons.len(), self.model.protected);
        if map != self.map {
            self.mouse.set_key_map(&map).map_err(|e| e.to_string())?;
            tracing::info!("{}: profile {:?}", self.name, p.map(|p| p.name.as_str()));
            self.map = map;
        }
        let name = p.map(|p| p.name.clone());
        *self.active.lock().unwrap() = p.map(|p| p.binds.clone()).unwrap_or_default();
        if name != self.profile {
            self.player.stop_all();
            self.profile = name;
        }
        Ok(())
    }
}

impl Drop for Binder {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        self.stop_lights();
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
        // With the threads gone this holds the last reference to the
        // mouse, which is given back when it drops.
    }
}

fn event_loop(events: &mut dyn ButtonSource, active: &Mutex<BTreeMap<usize, Action>>, stop: &AtomicBool, perform: &mut dyn FnMut(&Action, bool), name: &str) {
    let mut prev = 0u32;
    // Actions whose press we performed, so the release matches even if the
    // profile changes while a button is held.
    let mut held: BTreeMap<usize, Action> = BTreeMap::new();
    // Log each button once, to tell a dead button from a key a program ignores.
    let mut logged = 0u32;
    while !stop.load(Ordering::SeqCst) {
        let bits = match events.read(200) {
            Ok(Some(bits)) => bits,
            Ok(None) => continue,
            Err(e) => {
                tracing::warn!("{name}: event read failed: {e}");
                break;
            }
        };
        let changed = bits ^ prev;
        prev = bits;
        for b in 0..32usize {
            if changed & (1 << b) == 0 {
                continue;
            }
            if bits & (1 << b) != 0 {
                if let Some(a) = active.lock().unwrap().get(&b).cloned() {
                    if logged & (1 << b) == 0 {
                        logged |= 1 << b;
                        tracing::info!("{name}: first press of button {b}: {a:?}");
                    }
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

/// One brand and what we hold of it. The binders come first, so they give their
/// mice back before the handles go away.
struct Held {
    binders: Vec<Binder>,
    devices: Vec<Device>,
    watchers: Vec<Box<dyn Send>>,
    brand: Box<dyn Brand>,
    need_discover: bool,
    /// The programs we are waiting for, as last logged.
    blocked: Vec<String>,
}

impl Held {
    fn let_go(&mut self) {
        self.watchers.clear();
        self.binders.clear();
        self.devices.clear();
        self.need_discover = true;
    }

    fn heartbeat(&mut self) {
        for b in &self.binders {
            match b.mouse.heartbeat() {
                Ok(true) => {}
                Ok(false) => {
                    tracing::warn!("{}: no longer ours; taking it over again", b.name);
                    self.need_discover = true;
                }
                Err(e) => {
                    tracing::warn!("{}: heartbeat: {e}", b.name);
                    self.need_discover = true;
                }
            }
            b.refresh_lights();
        }
    }

    fn discover(&mut self, api: &HidApi, cfg: &Config, profile: Option<usize>, inject: &Injector, notify: &Notify) {
        let Found { devices: found, skipped, watchers } = self.brand.discover(api, notify);
        self.watchers = watchers;
        for s in &skipped {
            tracing::info!("{}: skipped {:04X}: {}", self.brand.name(), s.pid, s.reason);
        }
        tracing::info!("{} devices: {:?}", self.brand.name(), found.iter().map(|d| &d.name).collect::<Vec<_>>());
        self.devices = found;
        for d in &mut self.devices {
            self.binders.extend(setup_device(d, cfg, profile, inject));
        }
        self.need_discover = false;
    }

    /// Apply new settings to the mice we hold. False if that isn't enough: one
    /// has to be taken over or given back, or an update failed.
    fn update(&mut self, cfg: &Config, profile: Option<usize>) -> bool {
        let models = self.devices.iter().filter_map(|d| Some((&d.name, d.mouse.as_deref()?.model())));
        let is_held = |name: &str, m: &ModelInfo| self.binders.iter().any(|b| b.name == name && b.model.name == m.name);
        models.into_iter().all(|(name, m)| wanted(cfg, m).is_some() == is_held(name, m))
            && self.binders.iter_mut().all(|b| {
                // "Leave the lights alone" needs the mouse's own lighting back.
                let lights_off_hand = cfg.lighting_for(b.model).effect == Effect::Own && b.lighting.effect != Effect::Own;
                let Some(w) = wanted(cfg, b.model).filter(|_| !lights_off_hand) else { return false };
                b.update(w, cfg, profile).map_err(|e| tracing::warn!("{}: {e}", b.name)).is_ok()
            })
    }
}

/// Which profile is in use, and what someone switched to by hand.
#[derive(Default)]
struct Choice {
    /// The one for the program in front.
    by_program: Option<usize>,
    /// Holds until a program with another profile comes to the front.
    by_hand: Option<usize>,
    /// The equalizer, for just as long.
    equalizer: Option<u16>,
}

impl Choice {
    fn profile(&self) -> Option<usize> {
        self.by_hand.or(self.by_program)
    }

    /// Look which profile the program in front has.
    fn look(&mut self, cfg: &Config, foreground: Option<&str>) {
        let now = cfg.profile_for(foreground);
        if now != self.by_program {
            *self = Self { by_program: now, ..Self::default() };
        }
    }

    /// The settings have changed, so the place of a profile may mean another one.
    fn reload(&mut self, old: &Config, new: &Config, foreground: Option<&str>) {
        let names = |c: &Config| c.profiles.iter().map(|p| p.name.clone()).collect::<Vec<_>>();
        if names(old) != names(new) {
            self.by_hand = None;
        }
        if old.headset != new.headset {
            self.equalizer = None;
        }
        self.look(new, foreground);
    }

    /// Switch to another profile. Returns its title.
    fn switch_profile(&mut self, cfg: &Config, pick: &binds::Pick) -> Option<String> {
        let names: Vec<&str> = cfg.profiles.iter().map(|p| p.name.as_str()).collect();
        let i = pick.among(&names, self.profile())?;
        self.by_hand = Some(i).filter(|i| Some(*i) != self.by_program);
        self.equalizer = None;
        Some(cfg.profile_title(i))
    }
}

/// A setting of a headset that is different for a while. It isn't stored there.
struct Passing {
    /// How it was before.
    before: Option<u16>,
    sent: u16,
}

/// By device and setting.
type AllPassing = BTreeMap<(String, String), Passing>;

/// What the window calls a device: mice go by the name of their model.
fn shown_name(d: &Device) -> &str {
    d.mouse.as_ref().map_or(d.name.as_str(), |m| m.model().name)
}

/// Give a device the settings that go with the profile in use, and put back what went with
/// the last one. `known` is what we know about this device.
fn pass(known: &mut DeviceSettings, driver: &mut dyn Driver, cfg: &Config, choice: &Choice, passing: &mut AllPassing) {
    let of_profile = choice.profile().and_then(|i| cfg.profiles.get(i)).filter(|_| known.owner == hidra_config::Owner::Headset);
    for s in known.settings.iter().filter(|s| s.quick) {
        let by_hand = choice.equalizer.filter(|_| s.id == EQUALIZER);
        let want = by_hand.or_else(|| of_profile?.headset.get(&s.id).copied()).map(|v| s.fit(v));
        let key = (known.name.clone(), s.id.clone());
        let last = passing.get(&key);
        if want == last.map(|l| l.sent) {
            continue;
        }
        let Some(mut device) = driver.settings() else { return };
        let now = device.read().ok().and_then(|v| v.get(&s.id).copied());
        let next = match (want, last) {
            (Some(v), _) => Some(v),
            // Changed on the device itself: that stays.
            (None, Some(l)) if now.is_some_and(|n| n != l.sent) => None,
            (None, l) => cfg.settings_of(known.owner).get(&s.id).map(|v| s.fit(*v)).or_else(|| l?.before),
        };
        if let Some(v) = next.filter(|v| now != Some(*v)) {
            if let Err(e) = device.set(&s.id, v) {
                tracing::warn!("{}: {}: {e}", known.name, s.name);
                continue;
            }
            known.now.insert(s.id.clone(), v);
        }
        match want {
            Some(sent) => {
                let before = last.map_or(now, |l| l.before);
                passing.insert(key, Passing { before, sent });
            }
            None => drop(passing.remove(&key)),
        }
    }
}

/// [`pass`] for all devices.
fn pass_all(held: &mut [Held], known: &mut [DeviceSettings], cfg: &Config, choice: &Choice, passing: &mut AllPassing) {
    for d in held.iter_mut().flat_map(|h| &mut h.devices) {
        let name = shown_name(d).to_string();
        if let Some(k) = known.iter_mut().find(|k| k.name == name) {
            pass(k, &mut *d.driver, cfg, choice, passing);
        }
    }
}

/// Switch to another equalizer preset. Returns its name.
fn switch_equalizer(held: &mut [Held], known: &[DeviceSettings], choice: &mut Choice, pick: &binds::Pick) -> Option<String> {
    for d in held.iter_mut().flat_map(|h| &mut h.devices) {
        let Some(k) = known.iter().find(|k| k.name == shown_name(d)) else { continue };
        let Some(s) = k.settings.iter().find(|s| s.id == EQUALIZER && s.quick) else { continue };
        let Control::Choice(presets) = &s.control else { continue };
        // It may have been changed on the device a moment ago.
        let now = d.driver.settings().and_then(|mut d| d.read().ok()).and_then(|v| v.get(&s.id).copied()).or(k.now.get(&s.id).copied());
        let names: Vec<&str> = presets.iter().map(|p| p.1.as_str()).collect();
        let (value, name) = &presets[pick.among(&names, presets.iter().position(|p| Some(p.0) == now))?];
        choice.equalizer = Some(*value);
        return Some(name.clone());
    }
    None
}

pub fn run(cmds: Receiver<Cmd>, out: Sender<News>, wake: impl Fn(), mut cfg: Config, inject: Injector, notify: Notify) {
    let mut api = match HidApi::new() {
        Ok(a) => Some(a),
        Err(e) => {
            tracing::error!("HID init failed: {e}");
            None
        }
    };
    let mut held: Vec<Held> = brands::all()
        .into_iter()
        .map(|brand| Held { binders: Vec::new(), devices: Vec::new(), watchers: Vec::new(), brand, need_discover: true, blocked: Vec::new() })
        .collect();
    let mut next_poll = Instant::now();
    let mut next_heartbeat = Instant::now() + HEARTBEAT;
    let mut foreground: Option<String> = None;
    let mut known = devices::load(&devices::path());
    let mut refused = Refused::new();
    let mut choice = Choice::default();
    choice.look(&cfg, None);
    let mut passing = AllPassing::new();
    let mut history = Recorder::load();
    let mut status = Status::default();
    // The names of the devices that are switched on, once we have looked.
    let mut on: Option<Vec<String>> = None;
    // Write down what is in use now, and say so if it is something else than before.
    let tell = |status: &mut Status, cfg: &Config, choice: &Choice, held: &[Held], known: &[DeviceSettings]| {
        if save_status(status, cfg, choice, held, known) && out.send(News::Status).is_ok() {
            wake();
        }
    };

    'main: loop {
        let busy = held.iter().any(|h| !h.binders.is_empty());
        let due = if busy { next_poll.min(next_heartbeat) } else { next_poll };
        match cmds.recv_timeout(due.saturating_duration_since(Instant::now())) {
            Ok(Cmd::Foreground(f)) if is_our_panel(&f) => continue,
            Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Cmd::Rediscover) => {
                // Debounce bursts of hot-plug events (one per collection).
                while let Ok(c) = cmds.recv_timeout(Duration::from_millis(750)) {
                    match c {
                        Cmd::Quit => break 'main,
                        Cmd::Config(c) => {
                            choice.reload(&cfg, &c, foreground.as_deref());
                            cfg = *c;
                        }
                        Cmd::Foreground(f) if is_our_panel(&f) => {}
                        Cmd::Foreground(f) => {
                            foreground = Some(f);
                            choice.look(&cfg, foreground.as_deref());
                        }
                        Cmd::Place => status.placing_until = battery::now() + PLACING,
                        Cmd::Rediscover | Cmd::Check | Cmd::Switch(_) | Cmd::Dpi(_) | Cmd::Looked => {}
                    }
                }
                held.iter_mut().for_each(|h| h.need_discover = true);
            }
            Ok(Cmd::Check) if busy => next_heartbeat = Instant::now(),
            Ok(Cmd::Check) => continue,
            Ok(Cmd::Dpi(step)) => {
                for dpi in held.iter().flat_map(|h| &h.binders).filter_map(|b| b.dpi.as_ref()) {
                    if let Err(e) = dpi.lock().unwrap().go_to(step) {
                        tracing::warn!("DPI: {e}");
                    }
                }
                tell(&mut status, &cfg, &choice, &held, &known);
                continue;
            }
            Ok(c @ (Cmd::Looked | Cmd::Place)) => {
                if let Cmd::Place = c {
                    status.placing_until = battery::now() + PLACING;
                }
                tell(&mut status, &cfg, &choice, &held, &known);
                continue;
            }
            Ok(Cmd::Config(c)) => {
                let settings_changed = (&c.headset, &c.mouse) != (&cfg.headset, &cfg.mouse);
                choice.reload(&cfg, &c, foreground.as_deref());
                cfg = *c;
                use_profile(&mut held, &cfg, &choice);
                pass_all(&mut held, &mut known, &cfg, &choice, &mut passing);
                tell(&mut status, &cfg, &choice, &held, &known);
                if !settings_changed && !held.iter().any(|h| h.need_discover) {
                    continue;
                }
            }
            Ok(c @ (Cmd::Foreground(_) | Cmd::Switch(_))) => {
                let before = (choice.profile(), choice.equalizer);
                let changed = match c {
                    Cmd::Foreground(f) => {
                        foreground = Some(f);
                        choice.look(&cfg, foreground.as_deref());
                        None
                    }
                    Cmd::Switch(Switch::Profile(p)) => Some(("Profile", choice.switch_profile(&cfg, &p).ok_or("There is no such profile"))),
                    Cmd::Switch(Switch::Equalizer(p)) => Some(("Equalizer", switch_equalizer(&mut held, &known, &mut choice, &p).ok_or("No headset has this preset"))),
                    _ => None,
                };
                let mut again = false;
                if before.0 != choice.profile() {
                    again = use_profile(&mut held, &cfg, &choice);
                }
                if before != (choice.profile(), choice.equalizer) {
                    pass_all(&mut held, &mut known, &cfg, &choice, &mut passing);
                    tell(&mut status, &cfg, &choice, &held, &known);
                }
                if let Some((what, name)) = changed {
                    let name = name.unwrap_or_else(str::to_string);
                    tracing::info!("{what}: {name}");
                    if cfg.show_changes && out.send(News::Changed(what, name)).is_ok() {
                        wake();
                    }
                }
                if !again {
                    continue;
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        if busy && Instant::now() >= next_heartbeat {
            held.iter_mut().for_each(Held::heartbeat);
            next_heartbeat = Instant::now() + HEARTBEAT;
            if Instant::now() < next_poll && !held.iter().any(|h| h.need_discover) {
                continue;
            }
        }

        let mut snap = Snapshot::default();
        let mut refreshed = false;
        let known_before = known.clone();
        let mut with_settings = Vec::new();
        for h in &mut held {
            let blocked = h.brand.blocked_by();
            if let Some(program) = blocked.first() {
                snap.paused.push(Paused { brand: h.brand.name().into(), program: program.clone() });
                h.let_go();
                if blocked != h.blocked {
                    tracing::info!("{}: {} running; not touching the devices", h.brand.name(), blocked.join(", "));
                }
                h.blocked = blocked;
                continue;
            }
            h.blocked = blocked;
            let Some(api) = api.as_mut() else { continue };
            if h.need_discover {
                h.let_go();
                if !std::mem::replace(&mut refreshed, true) {
                    if let Err(e) = api.refresh_devices() {
                        tracing::warn!("HID refresh failed: {e}");
                    }
                }
                h.discover(api, &cfg.with_profile(choice.profile()), choice.profile(), &inject, &notify);
                if !busy {
                    next_heartbeat = Instant::now() + HEARTBEAT;
                }
            }
            for d in &mut h.devices {
                let battery = d.driver.battery().unwrap_or_else(|e| {
                    tracing::warn!("{}: {e}", d.name);
                    h.need_discover = true; // probably unplugged
                    None
                });
                let on = battery.is_some_and(|b| b.percent.is_some()) || d.driver.always_on();
                let name = shown_name(d).to_string();
                let before = known.iter().position(|k| k.name == name);
                let is_passing = |id: &str| passing.contains_key(&(name.clone(), id.to_string()));
                if let Some(mut s) = apply_settings(&name, &mut *d.driver, on, &cfg, before.map(|i| &known[i]), &mut refused, &is_passing) {
                    pass(&mut s, &mut *d.driver, &cfg, &choice, &mut passing);
                    with_settings.push(name);
                    match before {
                        Some(i) => known[i] = s,
                        None => known.push(s),
                    }
                }
                let owner = known.iter().find(|k| k.name == shown_name(d)).map(|k| match k.owner {
                    hidra_config::Owner::Headset => Kind::Headset,
                    hidra_config::Owner::Mouse => Kind::Mouse,
                });
                let kind = d.mouse.as_deref().map(|m| m.model().kind).or(owner);
                snap.devices.push(DeviceState { key: d.key.clone(), name: d.name.clone(), kind, battery, step: d.driver.battery_step(), left: None, estimate: None });
            }
        }

        #[cfg(target_os = "linux")]
        {
            snap.denied = api.as_ref().map(hidra_hid::linux::denied).unwrap_or_default();
        }
        #[cfg(unix)]
        if !crate::input::init() {
            snap.denied.push("a virtual keyboard for your buttons".into());
        }

        // The connected ones first, as the window shows the first of each kind. The others
        // are kept, so that they don't get everything again when they come back.
        known.sort_by_key(|k| !with_settings.contains(&k.name));
        if known != known_before {
            if let Err(e) = devices::save(&devices::path(), &known) {
                tracing::warn!("{e}");
            }
        }

        // Only what is there now; with none, the last ones stay.
        let mut mice: Vec<&ModelInfo> = held.iter().flat_map(|h| &h.devices).filter_map(|d| Some(d.mouse.as_deref()?.model())).collect();
        mice.dedup();
        if !mice.is_empty() {
            if let Err(e) = hidra_config::mice::save(&hidra_config::mice::path(), &mice) {
                tracing::warn!("{e}");
            }
        }

        let low = snap.devices.iter().any(|d| d.is_low(cfg.low_battery_percent));
        let secs = if low { cfg.poll_seconds_low } else { cfg.poll_seconds };
        next_poll = Instant::now() + Duration::from_secs(secs);
        history.record(&mut snap, secs);

        let there: Vec<String> = snap.devices.iter().filter(|d| d.is_on()).map(|d| d.name.clone()).collect();
        if on.as_ref().is_some_and(|o| *o != there) {
            status.devices_changed = battery::now();
        }
        on = Some(there);
        status.devices = snap.devices.iter().map(|d| d.name.clone()).collect();
        status.paused = snap.paused.clone();
        status.denied = snap.denied.clone();
        status.batteries = snap.batteries();
        tell(&mut status, &cfg, &choice, &held, &known);
        if out.send(News::Snapshot(snap)).is_err() {
            break;
        }
        wake();
    }
    history.save();
    // What was only for a while goes back.
    pass_all(&mut held, &mut known, &Config { profiles: Vec::new(), ..cfg }, &Choice::default(), &mut passing);
    drop(held);
    brands::restore_all();
}

/// The quick panel and the widget belong to whatever program is behind them, so a click on
/// them changes no profile. They are the same program as the settings window.
fn is_our_panel(program: &str) -> bool {
    ["hidra-settings.exe", "hidra-settings", "Hidra.app"].iter().any(|p| p.eq_ignore_ascii_case(program)) && !hidra_config::window::settings_running()
}

/// For the settings window and the widget, with the profile, equalizer and DPI in use. True
/// if it says something new.
fn save_status(status: &mut Status, cfg: &Config, choice: &Choice, held: &[Held], known: &[DeviceSettings]) -> bool {
    let devices: Vec<&str> = held.iter().flat_map(|h| &h.devices).map(shown_name).collect();
    let profile = choice.profile().filter(|i| *i < cfg.profiles.len()).map(|i| cfg.profile_title(i));
    let equalizer = known.iter().filter(|k| devices.contains(&k.name.as_str())).find_map(equalizer_name);
    let dpi = held.iter().flat_map(|h| &h.binders).find_map(|b| b.dpi.as_ref()?.lock().unwrap().now());
    if note(status, profile, equalizer, dpi) {
        status.switched = battery::now();
    }
    let path = status::path();
    let new = status::load(&path) != *status;
    if let Err(e) = status::save(&path, status) {
        tracing::warn!("{e}");
    }
    new
}

/// Write down what is in use. True if someone switched: not when something is only known
/// now, or not any more, as when a device comes or goes.
fn note(status: &mut Status, profile: Option<String>, equalizer: Option<String>, dpi: Option<u16>) -> bool {
    fn differ<T: PartialEq>(a: &Option<T>, b: &Option<T>) -> bool {
        a.is_some() && b.is_some() && a != b
    }
    let switched = differ(&status.profile, &profile) || differ(&status.equalizer, &equalizer) || differ(&status.dpi, &dpi);
    (status.profile, status.equalizer, status.dpi) = (profile, equalizer, dpi);
    switched
}

/// The preset a headset has now.
fn equalizer_name(k: &DeviceSettings) -> Option<String> {
    let Control::Choice(presets) = &k.settings.iter().find(|s| s.id == EQUALIZER)?.control else { return None };
    let now = k.now.get(EQUALIZER)?;
    presets.iter().find(|p| p.0 == *now).map(|p| p.1.clone())
}

/// Apply the settings with the profile in use. True if a device has to be taken over or
/// given back for it.
fn use_profile(held: &mut [Held], cfg: &Config, choice: &Choice) -> bool {
    let now = cfg.with_profile(choice.profile());
    let mut again = false;
    for h in held.iter_mut().filter(|h| !h.need_discover) {
        h.need_discover = !h.update(&now, choice.profile());
        again |= h.need_discover;
    }
    again
}

/// Values that a device refused since we started, by device and setting.
type Refused = BTreeMap<(String, String), u16>;

/// Give a device the settings it doesn't have yet. It keeps them itself, so each is sent
/// once: a later change on the device or in another program stays. Returns what there is to
/// know about its settings; `before` is what we knew. A setting that `is_passing` is sent
/// even if it already has the value, since the device doesn't keep that one.
fn apply_settings(name: &str, driver: &mut dyn Driver, on: bool, cfg: &Config, before: Option<&DeviceSettings>, refused: &mut Refused, is_passing: &dyn Fn(&str) -> bool) -> Option<DeviceSettings> {
    let device = driver.settings()?;
    #[cfg(windows)]
    let device = crate::mic::with_mic(device);
    let mut device = device;
    let owner = device.owner();
    let settings = device.list();
    if settings.is_empty() {
        return None;
    }
    let mut now = device.read().unwrap_or_else(|e| {
        tracing::warn!("{name}: {e}");
        Values::new()
    });
    if let Some(b) = before.filter(|_| now.is_empty()) {
        now = b.now.clone();
    }
    // Another device may not have what is set for this one.
    let want: Values = settings.iter().filter_map(|s| Some((s.id.clone(), s.fit(*cfg.settings_of(owner).get(&s.id)?)))).collect();
    let mut set = before.map(|b| b.set.clone()).unwrap_or_default();
    set.retain(|id, _| want.contains_key(id));
    let mut changed = false;
    for s in &settings {
        let Some(&value) = want.get(&s.id).filter(|v| set.get(&s.id) != Some(v)) else { continue };
        if is_passing(&s.id) || !now.get(&s.id).is_some_and(|n| s.same(*n, value)) {
            let key = (name.to_string(), s.id.clone());
            if !(on || device.anytime()) || refused.get(&key) == Some(&value) {
                continue;
            }
            if let Err(e) = device.set(&s.id, value) {
                tracing::warn!("{name}: {}: {e}", s.name);
                refused.insert(key, value);
                continue;
            }
            tracing::info!("{name}: {} set", s.name);
            refused.remove(&key);
            changed = true;
            if let Some(v) = now.get_mut(&s.id) {
                *v = value;
            }
        }
        set.insert(s.id.clone(), value);
    }
    if changed {
        if let Err(e) = device.keep() {
            tracing::warn!("{name}: {e}");
        }
    }
    drop(device);
    Some(DeviceSettings { name: name.into(), owner, set, now, settings })
}

/// Take a mouse or keyboard over when the config asks for binds, lighting or other DPI
/// steps than its own. If there is nothing to do, make sure a crash or another
/// program didn't leave it taken over.
fn setup_device(d: &mut Device, cfg: &Config, profile: Option<usize>, inject: &Injector) -> Option<Binder> {
    let m = d.mouse.as_deref_mut()?;
    let Some(w) = wanted(cfg, m.model()) else {
        match m.tidy_up() {
            Ok(true) => tracing::info!("{}: was left taken over; put back to normal", d.name),
            Ok(false) => {}
            Err(e) => tracing::warn!("{}: {e}", d.name),
        }
        return None;
    };
    Binder::start(&d.name, m, w.profiles, cfg, profile, Arc::clone(inject)).map_err(|e| tracing::warn!("{}: not taken over: {e}", d.name)).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_config::ProfileConfig;
    use hidra_core::settings::{self, Owner, Setting, Settings};

    fn model(name: &str) -> &'static ModelInfo {
        corsair_devices::MODELS.iter().find(|m| m.name == name).unwrap()
    }

    #[test]
    fn only_a_switch_counts_as_one() {
        let mut s = Status::default();
        let some = |t: &str| Some(t.to_string());
        assert!(!note(&mut s, some("Game"), None, None), "the start");
        assert!(!note(&mut s, some("Game"), some("Music"), Some(800)), "a device came");
        assert!(note(&mut s, some("Game"), some("Music"), Some(1600)));
        assert!(note(&mut s, some("Game"), some("Voice"), Some(1600)));
        assert!(!note(&mut s, some("Game"), None, None), "it went");
        assert!(note(&mut s, some("Other"), None, None));
        assert_eq!(s.profile, some("Other"));
    }

    #[test]
    fn a_keyboard_is_only_taken_over_for_a_reason() {
        let k = model("K95 Platinum XT");
        let mut cfg = Config::default();
        assert!(wanted(&cfg, k).is_none());
        cfg.lighting.effect = Effect::Rainbow;
        assert!(wanted(&cfg, k).is_none(), "that is the mouse's lighting");
        cfg.keyboard_lighting.effect = Effect::Static;
        let w = wanted(&cfg, k).unwrap();
        // Its special keys keep working, and no key is switched off for it.
        let p = w.profiles.iter().find(|p| p.apps.is_empty()).unwrap();
        assert_eq!(p.binds[&k.buttons.len()], Action::Keyboard(KeyboardAction::Lock));
        assert!(binds::key_map(Some(p), k.buttons.len(), k.protected).iter().all(|&b| b == 1));
    }

    /// A headset that tells how it is set and doesn't take the equalizer.
    #[derive(Default)]
    struct Told {
        now: Values,
        sent: Vec<(String, u16)>,
        kept: usize,
        /// It takes the equalizer after all, and only for a while.
        quick: bool,
    }

    impl Driver for Told {
        fn battery(&mut self) -> Result<Option<hidra_core::Battery>, TransportError> {
            Ok(None)
        }
        fn settings(&mut self) -> Option<Box<dyn Settings + '_>> {
            Some(Box::new(self))
        }
    }

    impl Settings for Told {
        fn owner(&self) -> Owner {
            Owner::Headset
        }
        fn list(&self) -> Vec<Setting> {
            vec![settings::sidetone(9), settings::auto_off(&[0, 10, 20]), Setting { quick: self.quick, ..Setting::new("equalizer", "equalizer", "", 0, Control::Level(5)) }]
        }
        fn read(&mut self) -> Result<Values, TransportError> {
            Ok(self.now.clone())
        }
        fn set(&mut self, id: &str, value: u16) -> Result<(), TransportError> {
            self.sent.push((id.into(), value));
            if id == "equalizer" && !self.quick {
                return Err(TransportError("no".into()));
            }
            self.now.insert(id.into(), value);
            Ok(())
        }
        fn keep(&mut self) -> Result<(), TransportError> {
            self.kept += 1;
            Ok(())
        }
    }

    fn values(v: &[(&str, u16)]) -> Values {
        v.iter().map(|(id, v)| (id.to_string(), *v)).collect()
    }

    #[test]
    fn each_setting_is_sent_once_and_only_if_it_differs() {
        let mut d = Told { now: values(&[("sidetone", 4), ("auto_off_minutes", 0)]), ..Told::default() };
        let mut refused = Refused::new();
        let mut cfg = Config { headset: values(&[("sidetone", 4), ("auto_off_minutes", 15), ("elsewhere", 1)]), ..Config::default() };

        // Switched off: what it has already counts, the rest waits.
        let s = apply_settings("H", &mut d, false, &cfg, None, &mut refused, &|_| false).unwrap();
        assert_eq!((s.set.clone(), d.sent.len(), d.kept), (values(&[("sidetone", 4)]), 0, 0));
        let s = apply_settings("H", &mut d, true, &cfg, Some(&s), &mut refused, &|_| false).unwrap();
        assert_eq!((&d.sent[..], d.kept), (&[("auto_off_minutes".to_string(), 10)][..], 1));
        assert_eq!(s.now, values(&[("sidetone", 4), ("auto_off_minutes", 10)]));

        // Changed on the device: that stays until the user sets something else here.
        d.now.insert("sidetone".into(), 7);
        let s = apply_settings("H", &mut d, true, &cfg, Some(&s), &mut refused, &|_| false).unwrap();
        assert_eq!((s.now["sidetone"], d.sent.len()), (7, 1));
        cfg.headset.insert("sidetone".into(), 2);
        let s = apply_settings("H", &mut d, true, &cfg, Some(&s), &mut refused, &|_| false).unwrap();
        assert_eq!((d.sent.len(), d.kept), (2, 2));

        // Refused: asked once, not every minute.
        cfg.headset.insert("equalizer".into(), 3);
        for _ in 0..2 {
            let s = apply_settings("H", &mut d, true, &cfg, Some(&s), &mut refused, &|_| false).unwrap();
            assert!(!s.set.contains_key("equalizer"));
        }
        assert_eq!((d.sent.len(), d.kept), (3, 2));
    }

    #[test]
    fn a_game_has_its_equalizer_until_it_ends() {
        let mut d = Told { now: values(&[("sidetone", 4), ("equalizer", 1)]), quick: true, ..Told::default() };
        let game = ProfileConfig { name: "Game".into(), apps: vec!["game.exe".into()], headset: values(&[("equalizer", 4)]), ..ProfileConfig::default() };
        let quiet = ProfileConfig { name: "Quiet".into(), headset: values(&[("equalizer", 5)]), ..ProfileConfig::default() };
        let mut cfg = Config { profiles: vec![ProfileConfig::default(), game, quiet], ..Config::default() };
        let mut known = apply_settings("H", &mut d, true, &cfg, None, &mut Refused::new(), &|_| false).unwrap();
        let (mut choice, mut passing) = (Choice::default(), AllPassing::new());
        let mut step = |choice: &Choice, cfg: &Config, d: &mut Told| {
            pass(&mut known, d, cfg, choice, &mut passing);
            assert_eq!(known.now["equalizer"], d.now["equalizer"]);
            (d.now["equalizer"], d.sent.len())
        };
        choice.look(&cfg, None);
        assert_eq!(step(&choice, &cfg, &mut d), (1, 0));
        choice.look(&cfg, Some("game.exe"));
        assert_eq!(step(&choice, &cfg, &mut d), (4, 1));
        assert_eq!(step(&choice, &cfg, &mut d), (4, 1));
        // By hand, in the game.
        choice.equalizer = Some(2);
        assert_eq!(step(&choice, &cfg, &mut d), (2, 2));
        assert_eq!(choice.switch_profile(&cfg, &binds::Pick::Next).as_deref(), Some("Quiet"));
        assert_eq!(step(&choice, &cfg, &mut d), (5, 3));
        // The same program doesn't undo that, another one does.
        choice.look(&cfg, Some("Game.exe"));
        assert_eq!(step(&choice, &cfg, &mut d), (5, 3));
        choice.look(&cfg, Some("other.exe"));
        assert_eq!(step(&choice, &cfg, &mut d), (1, 4));

        // Changed on the headset during the game: that stays.
        choice.look(&cfg, Some("game.exe"));
        step(&choice, &cfg, &mut d);
        d.now.insert("equalizer".into(), 3);
        choice.look(&cfg, None);
        assert_eq!(d.now["equalizer"], 3);
        pass(&mut known, &mut d, &cfg, &choice, &mut passing);
        assert_eq!((d.now["equalizer"], d.sent.len(), d.kept), (3, 5, 0), "nothing is stored");

        // The profile picked by hand is gone.
        choice.switch_profile(&cfg, &binds::Pick::Name("quiet".into()));
        assert_eq!(choice.profile(), Some(2));
        let old = cfg.clone();
        cfg.profiles.pop();
        choice.reload(&old, &cfg, None);
        assert_eq!(choice.profile(), Some(0));
        assert_eq!(choice.switch_profile(&cfg, &binds::Pick::Name("quiet".into())), None);
    }

    #[test]
    fn a_device_is_taken_over_for_the_game_that_needs_it() {
        let k = model("K95 Platinum XT");
        let red = LightingConfig { effect: Effect::Static, ..LightingConfig::default() };
        let game = ProfileConfig { apps: vec!["game.exe".into()], keyboard_lighting: Some(red), ..ProfileConfig::default() };
        let cfg = Config { profiles: vec![ProfileConfig::default(), game], ..Config::default() };
        assert!(wanted(&cfg.with_profile(Some(0)), k).is_none());
        assert!(wanted(&cfg.with_profile(Some(1)), k).is_some());
    }

    /// `cargo test -p hidra -- --ignored --nocapture connected_devices`
    #[test]
    #[ignore = "asks the connected devices; changes nothing"]
    fn connected_devices_say_how_they_are_set() {
        let api = HidApi::new().unwrap();
        let notify: Notify = Arc::new(|_| {});
        for brand in brands::all() {
            for mut d in brand.discover(&api, &notify).devices {
                if let Some(s) = apply_settings(&d.name, &mut *d.driver, false, &Config::default(), None, &mut Refused::new(), &|_| false) {
                    println!("{}:", s.name);
                    for i in &s.settings {
                        println!("    {}: {:?}", i.name, s.now.get(&i.id));
                    }
                }
            }
        }
    }

    #[test]
    fn special_keys() {
        struct Fake(AtomicBool);
        impl MouseControl for Fake {
            fn heartbeat(&self) -> Result<bool, TransportError> {
                Ok(true)
            }
            fn set_key_map(&self, _: &[u8]) -> Result<(), TransportError> {
                Ok(())
            }
            fn set_windows_lock(&self, on: bool) -> Result<(), TransportError> {
                self.0.store(on, Ordering::SeqCst);
                Ok(())
            }
            fn set_lighting(&self, _: &[[u8; 3]]) -> Result<(), TransportError> {
                Ok(())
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
        let dev = Fake(AtomicBool::new(false));
        let keys = KeyState::of(model("K60 RGB PRO"));
        let frame = || {
            let mut f = [[100, 200, 0]; 2];
            keys.show(&mut f, Some(1));
            f
        };
        assert_eq!(frame(), [[100, 200, 0]; 2]);
        keys.perform(KeyboardAction::Dimmer, &dev).unwrap();
        assert_eq!(frame(), [[66, 132, 0]; 2]);
        keys.perform(KeyboardAction::Brighter, &dev).unwrap();
        keys.perform(KeyboardAction::Brightness, &dev).unwrap();
        keys.perform(KeyboardAction::Lock, &dev).unwrap();
        assert!(dev.0.load(Ordering::SeqCst));
        assert_eq!(frame(), [[0; 3], [255; 3]], "dark, but the lock shows");
        assert!(KeyState::of(model("K60 RGB PRO")).locked.load(Ordering::SeqCst), "kept for the next time");
    }
}
