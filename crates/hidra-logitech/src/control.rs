//! Taking a device over, and giving it back as it was.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use hidra_core::lighting::Effect;
use hidra_core::model::{Description, Kind};
use hidra_core::{ButtonSource, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};
use hidra_hid::{Change, Notify};

use crate::buttons::Buttons;
use crate::dpi::Dpi;
use crate::hidpp::{be16, feature, Event, Fail, Link, DIRECT};
use crate::lights::{Lights, Shown};

/// `feature::PROFILES`: who decides what the device does.
const MODE_DEVICE: u8 = 1;
const MODE_HOST: u8 = 2;

/// What a device has for us to handle.
pub struct Parts {
    pub link: Arc<Link>,
    buttons: Option<Buttons>,
    dpi: Option<Dpi>,
    lights: Option<Lights>,
    /// Set when the device was away or restarted, and so forgot us.
    pub lost: AtomicBool,
}

impl Parts {
    /// Ask the device what it has.
    pub fn read(link: Arc<Link>, kind: Kind) -> Result<Self, Fail> {
        // A part that refuses to be described is left alone.
        fn part<T>(r: Result<Option<T>, Fail>) -> Result<Option<T>, Fail> {
            match r {
                Err(Fail::Refused(_) | Fail::Missing(_)) => Ok(None),
                r => r,
            }
        }
        Ok(Self {
            buttons: part(Buttons::read(&link, kind))?,
            dpi: if kind == Kind::Mouse { part(Dpi::read(&link))? } else { None },
            lights: part(Lights::read(&link))?,
            link,
            lost: AtomicBool::new(false),
        })
    }

    /// `None` if there is nothing to set.
    pub fn model(&self, name: &str, kind: Kind) -> Option<&'static ModelInfo> {
        let b = self.buttons.as_ref();
        let d = Description {
            name: name.into(),
            kind,
            buttons: b.map(|b| b.names.clone()).unwrap_or_default(),
            protected: b.map(|b| b.protected.clone()).unwrap_or_default(),
            dpi_button: b.and_then(|b| b.dpi),
            dpi_back_button: b.and_then(|b| b.dpi_back),
            dpi_range: self.dpi.as_ref().map(Dpi::range),
            dpi_steps: None,
            leds: self.lights.as_ref().map(Lights::zone_names).unwrap_or_default(),
            keys: self.lights.as_ref().filter(|_| kind == Kind::Keyboard).map(Lights::keys).unwrap_or_default(),
            groups: b.map(|b| b.groups(kind)).unwrap_or_default(),
        };
        let nothing = d.buttons.is_empty() && d.leds.is_empty() && d.dpi_range.is_none();
        (!nothing).then(|| d.model())
    }
}

pub struct HidppMouse {
    pub model: &'static ModelInfo,
    pub parts: Arc<Parts>,
    pub notify: Notify,
}

/// What has to be put back.
#[derive(Default)]
struct Before {
    host_mode: bool,
    /// The last key map had a 0 in it.
    buttons: bool,
    dpi: Option<(u16, u16)>,
    brightness: Option<u16>,
    shown: Shown,
}

struct Held {
    parts: Arc<Parts>,
    before: Mutex<Before>,
    /// It didn't answer. Don't send it anything until it is back.
    away: AtomicBool,
    released: AtomicBool,
}

/// Everything we hold, for [`restore_all`].
static HELD: Mutex<Vec<Arc<Held>>> = Mutex::new(Vec::new());

pub fn restore_all() {
    let all = HELD.lock().map(|mut h| std::mem::take(&mut *h)).unwrap_or_default();
    all.iter().for_each(|h| h.release());
}

/// Gives the device back when the app lets go of it.
struct Control(Arc<Held>);

impl Drop for Control {
    fn drop(&mut self) {
        if let Ok(mut all) = HELD.lock() {
            all.retain(|h| !Arc::ptr_eq(h, &self.0));
        }
        self.0.release();
    }
}

fn set_host_mode(link: &Link, on: bool) -> Result<(), Fail> {
    if link.has(feature::PROFILES_2)? {
        link.call(feature::PROFILES_2, 6, &[if on { 5 } else { 3 }])?;
    }
    if link.has(feature::PROFILES)? {
        link.call(feature::PROFILES, 1, &[if on { MODE_HOST } else { MODE_DEVICE }])?;
    }
    Ok(())
}

/// The function that reads the report rate, the one that sets it, and the rate.
fn report_rate(link: &Link) -> Option<(u16, u8, u8)> {
    [(feature::RATE_2, 2, 3), (feature::RATE, 1, 2)].into_iter().find_map(|(id, get, set)| Some((id, set, link.call(id, get, &[]).ok()?[0])))
}

impl Held {
    fn enter(parts: Arc<Parts>) -> Result<Arc<Self>, Fail> {
        let held = Arc::new(Self { parts, before: Mutex::default(), away: AtomicBool::new(false), released: AtomicBool::new(false) });
        if let Ok(mut all) = HELD.lock() {
            all.push(Arc::clone(&held));
        }
        let link = &held.parts.link;
        let entered = (|| {
            // A mouse may go back to a slow rate when the app takes over.
            let rate = report_rate(link);
            held.before().host_mode = true;
            set_host_mode(link, true)?;
            if let Some((id, set, value)) = rate.filter(|r| report_rate(link) != Some(*r)) {
                // Not worth giving up for.
                let _ = link.call(id, set, &[value]);
            }
            Ok(())
        })();
        if let Err(e) = entered {
            drop(Control(held));
            return Err(e);
        }
        Ok(held)
    }

    fn before(&self) -> MutexGuard<'_, Before> {
        self.before.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Do something with the device unless it is away. Being away is no error:
    /// once it is back, the app takes it over again with all settings.
    fn with<T>(&self, otherwise: T, f: impl FnOnce(&Link, &mut Before) -> Result<T, Fail>) -> Result<T, TransportError> {
        if self.away.load(Ordering::SeqCst) || self.parts.lost.load(Ordering::SeqCst) {
            return Ok(otherwise);
        }
        match f(&self.parts.link, &mut self.before()) {
            Err(Fail::Away | Fail::Unpaired) => {
                self.away.store(true, Ordering::SeqCst);
                Ok(otherwise)
            }
            r => r.map_err(Into::into),
        }
    }

    /// Undo everything, once. Each step is tried even if another fails.
    fn release(&self) {
        if self.released.swap(true, Ordering::SeqCst) {
            return;
        }
        let link = &self.parts.link;
        link.hub.listen(link.index, None);
        // Nothing to undo in a device that is gone, and each step would wait.
        if link.ping().is_err() {
            return;
        }
        let mut b = self.before();
        if let Some(l) = &self.parts.lights {
            let _ = l.release(link, &mut b.shown);
        }
        if let Some(v) = b.brightness.take() {
            let _ = link.call(feature::BRIGHTNESS, 2, &v.to_be_bytes());
        }
        if let Some(buttons) = self.parts.buttons.as_ref().filter(|_| std::mem::take(&mut b.buttons)) {
            let _ = buttons.set(link, &vec![1; buttons.names.len()]);
        }
        if let Some((dpi, v)) = self.parts.dpi.as_ref().zip(b.dpi.take()) {
            let _ = dpi.set(link, v);
        }
        if std::mem::take(&mut b.host_mode) {
            let _ = set_host_mode(link, false);
        }
    }
}

impl Mouse for HidppMouse {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        let link = &self.parts.link;
        let wireless_status = link.find(feature::WIRELESS_STATUS)?;
        let (pressed, events) = channel();
        // The parts own the link, and the link's hub owns the listener.
        let (parts, notify) = (Arc::downgrade(&self.parts), Arc::clone(&self.notify));
        let listener = move |e: &Event| {
            let Some(parts) = parts.upgrade() else { return };
            if Some(e.feature) == wireless_status && e.function == 0 {
                parts.lost.store(true, Ordering::SeqCst);
                notify(Change::Woke);
            } else if let Some(bits) = parts.buttons.as_ref().and_then(|b| b.pressed(e)) {
                let _ = pressed.send(bits);
            }
        };
        let held = Held::enter(Arc::clone(&self.parts))?;
        link.hub.listen(link.index, Some(Arc::new(listener)));
        Ok((Arc::new(Control(held)), Box::new(Pressed(events))))
    }

    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        let link = &self.parts.link;
        if !link.has(feature::PROFILES)? || link.call(feature::PROFILES, 2, &[])?[0] != MODE_HOST {
            return Ok(false);
        }
        if let Some(b) = &self.parts.buttons {
            b.set(link, &vec![1; b.names.len()])?;
        }
        set_host_mode(link, false)?;
        Ok(true)
    }
}

struct Pressed(Receiver<u32>);

impl ButtonSource for Pressed {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        let timeout = Duration::from_millis(timeout_ms.max(1) as u64);
        match self.0.recv_timeout(timeout) {
            Ok(bits) => Ok(Some(bits)),
            Err(RecvTimeoutError::Timeout) => Ok(None),
            Err(RecvTimeoutError::Disconnected) => {
                // Given back already; the app is about to stop asking.
                std::thread::sleep(timeout);
                Ok(None)
            }
        }
    }
}

impl MouseControl for Control {
    /// Sends nothing while all is well, so that a wireless device can sleep.
    fn heartbeat(&self) -> Result<bool, TransportError> {
        let h = &self.0;
        if h.parts.link.hub.is_gone() {
            return Err(TransportError("unplugged".into()));
        }
        if h.away.load(Ordering::SeqCst) && h.parts.link.ping().is_ok() {
            h.parts.lost.store(true, Ordering::SeqCst);
        }
        Ok(!h.parts.lost.load(Ordering::SeqCst))
    }

    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError> {
        let Some(buttons) = &self.0.parts.buttons else { return Ok(()) };
        self.0.with((), |link, before| {
            let bound = map.contains(&0);
            if bound || before.buttons {
                before.buttons = true;
                buttons.set(link, map)?;
                before.buttons = bound;
            }
            Ok(())
        })
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        let Some(lights) = &self.0.parts.lights else { return Ok(()) };
        self.0.with((), |link, before| if leds.is_empty() { Ok(()) } else { lights.show(link, &mut before.shown, leds) })
    }

    fn show_effect(&self, effect: Effect, colors: &[[u8; 3]], brightness: u8) -> Result<bool, TransportError> {
        let Some(lights) = &self.0.parts.lights else { return Ok(true) };
        let wireless = self.0.parts.link.index != DIRECT;
        self.0.with(true, |link, before| lights.show_effect(link, &mut before.shown, wireless, effect, colors, brightness))
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        self.0.with(false, |link, before| {
            if !link.has(feature::BRIGHTNESS)? {
                return Ok(false);
            }
            let full = be16(&link.call(feature::BRIGHTNESS, 0, &[])?);
            let now = be16(&link.call(feature::BRIGHTNESS, 1, &[])?);
            if full == 0 || now >= full {
                return Ok(false);
            }
            link.call(feature::BRIGHTNESS, 2, &full.to_be_bytes())?;
            before.brightness.get_or_insert(now);
            Ok(true)
        })
    }

    fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        let Some(dpi) = &self.0.parts.dpi else { return Ok(()) };
        self.0.with((), |link, before| {
            if before.dpi.is_none() {
                before.dpi = Some(dpi.get(link)?);
            }
            dpi.set(link, (value, value))
        })
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        let Some(dpi) = &self.0.parts.dpi else { return Ok(None) };
        self.0.with(None, |link, _| dpi.get(link).map(Some))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fake::{Fake, INDEX};

    /// Serialises the tests that look at what `restore_all` does.
    static ONE: Mutex<()> = Mutex::new(());

    fn mouse() -> Fake {
        Fake::default()
            .on(feature::BUTTONS, 0, &[], &[3])
            .takes(feature::BUTTONS, &[1, 2, 4])
            .on(feature::DPI, 1, &[], &[0, 0, 100, 0xE0, 50, 0x64, 0])
            .on(feature::DPI, 2, &[], &[0, 3, 32])
            .takes(feature::DPI, &[3])
            .on(feature::RATE, 1, &[], &[1])
            .takes(feature::RATE, &[2])
            .on(feature::PROFILES, 2, &[], &[MODE_DEVICE])
            .takes(feature::PROFILES, &[1])
            .takes(feature::WIRELESS_STATUS, &[])
            .on(feature::WIRELESS_STATUS, 9, &[], &[])
    }

    fn take(fake: Fake, notify: Notify) -> (HidppMouse, Arc<dyn MouseControl>, Box<dyn ButtonSource>) {
        let parts = Arc::new(Parts::read(fake.link(), Kind::Mouse).unwrap());
        let model = parts.model("Test", Kind::Mouse).unwrap();
        let mut m = HidppMouse { model, parts, notify };
        let (c, b) = m.take_over().unwrap();
        (m, c, b)
    }

    #[test]
    fn everything_is_undone_once() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let fake = mouse();
        let log = Arc::clone(&fake.log);
        let (m, c, mut buttons) = take(fake, Arc::new(|_| {}));
        assert_eq!((m.model.buttons, m.model.dpi_range), (&["Left", "Right", "Middle"][..], Some((100, 25600))));
        let sent = || -> Vec<(u16, u8, Vec<u8>)> { std::mem::take(&mut *log.lock().unwrap()).into_iter().map(|(i, f, p)| (i, f, p[..3].to_vec())).collect() };
        assert!(sent().contains(&(feature::PROFILES, 1, vec![MODE_HOST, 0, 0])));
        c.set_key_map(&[1, 1, 1]).unwrap();
        assert!(sent().is_empty(), "nothing is bound yet");
        c.set_key_map(&[1, 1, 0]).unwrap();
        c.set_dpi(1600).unwrap();
        c.set_dpi(400).unwrap();
        assert!(c.heartbeat().unwrap());
        sent();
        m.parts.link.hub.deliver(&[0x11, INDEX, 1, 0, 0, 0b100, 0, 0, 0]);
        assert_eq!(buttons.read(50).unwrap(), Some(0b100));
        assert_eq!(buttons.read(5).unwrap(), None);
        drop(c);
        restore_all();
        let undone = [
            (feature::BUTTONS, 4, vec![1, 2, 3]),
            (feature::BUTTONS, 2, vec![0; 3]),
            (feature::DPI, 3, vec![0, 3, 32]),
            (feature::PROFILES, 1, vec![MODE_DEVICE, 0, 0]),
        ];
        assert_eq!(sent(), undone);
    }

    #[test]
    fn restore_all_gives_a_held_device_back() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let fake = mouse();
        let log = Arc::clone(&fake.log);
        let (_m, c, _) = take(fake, Arc::new(|_| {}));
        restore_all();
        assert_eq!(log.lock().unwrap().last().unwrap().2[0], MODE_DEVICE);
        let n = log.lock().unwrap().len();
        drop(c);
        assert_eq!(log.lock().unwrap().len(), n);
    }

    #[test]
    fn a_sleeping_mouse_is_left_alone_and_taken_again() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let fake = mouse();
        let (log, asleep) = (Arc::clone(&fake.log), Arc::clone(&fake.asleep));
        let (_m, c, _) = take(fake, Arc::new(|_| {}));
        asleep.store(true, Ordering::SeqCst);
        c.set_dpi(800).unwrap();
        assert!(c.heartbeat().unwrap(), "still ours while it sleeps");
        asleep.store(false, Ordering::SeqCst);
        let n = log.lock().unwrap().len();
        c.set_dpi(800).unwrap();
        assert_eq!(log.lock().unwrap().len(), n);
        assert!(!c.heartbeat().unwrap(), "it is back and may have forgotten us");
    }

    #[test]
    fn a_restarted_mouse_says_so() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let woke = Arc::new(Mutex::new(Vec::new()));
        let w = Arc::clone(&woke);
        let (m, c, _) = take(mouse(), Arc::new(move |c| w.lock().unwrap().push(c)));
        let index = m.parts.link.find(feature::WIRELESS_STATUS).unwrap().unwrap();
        m.parts.link.hub.deliver(&[0x11, INDEX, index, 0, 1, 1, 1]);
        assert_eq!(*woke.lock().unwrap(), [Change::Woke]);
        assert!(!c.heartbeat().unwrap());
    }

    #[test]
    fn a_mouse_left_in_host_mode_is_put_back() {
        let fake = mouse().on(feature::PROFILES, 2, &[], &[MODE_HOST]);
        let log = Arc::clone(&fake.log);
        let parts = Arc::new(Parts::read(fake.link(), Kind::Mouse).unwrap());
        let mut m = HidppMouse { model: parts.model("Test", Kind::Mouse).unwrap(), parts, notify: Arc::new(|_| {}) };
        assert!(m.tidy_up().unwrap());
        assert_eq!(log.lock().unwrap().last().unwrap().2[0], MODE_DEVICE);
    }
}
