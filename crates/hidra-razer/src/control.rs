//! Taking a device over, and giving it back as it was.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use hidra_core::lighting::Effect;
use hidra_core::model::{Description, Kind};
use hidra_core::{ButtonSource, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};

use crate::buttons::Buttons;
use crate::lights;
use crate::models::Model;
use crate::proto::{command, Fail, Link, LIVE};

const DPI_MIN: u16 = 100;

/// A device and what it has for us to handle.
pub struct Parts {
    pub link: Arc<Link>,
    pub about: &'static Model,
    buttons: Option<Buttons>,
    /// Set when the device was away or restarted, and so forgot us.
    pub lost: AtomicBool,
}

impl Parts {
    /// `reports`: we can read its media keys, without which buttons can't
    /// report to us.
    pub fn read(link: Arc<Link>, about: &'static Model, reports: bool) -> Result<Self, Fail> {
        let buttons = if reports && about.may_have_buttons() { Buttons::read(&link, about.id)? } else { None };
        Ok(Self { link, about, buttons, lost: AtomicBool::new(false) })
    }

    pub fn ping(&self) -> Result<(), Fail> {
        self.link.call(self.about.id, command::FIRMWARE, 2, &[]).map(|_| ())
    }

    /// `None` if there is nothing to set.
    pub fn model(&self) -> Option<&'static ModelInfo> {
        let b = self.buttons.as_ref();
        let d = Description {
            name: self.about.short_name(),
            kind: self.about.kind,
            buttons: b.map(|b| b.names.clone()).unwrap_or_default(),
            protected: b.map(|b| b.protected.clone()).unwrap_or_default(),
            dpi_button: b.and_then(|b| b.dpi),
            dpi_back_button: None,
            dpi_range: self.about.dpi_max.filter(|_| self.about.kind == Kind::Mouse).map(|max| (DPI_MIN, max)),
            dpi_steps: None,
            leds: lights::names(self.about),
            keys: lights::keys(self.about),
            groups: b.map(Buttons::groups).unwrap_or_default(),
        };
        let nothing = d.buttons.is_empty() && d.leds.is_empty() && d.dpi_range.is_none();
        (!nothing).then(|| d.model())
    }

    fn dpi(&self) -> Result<(u16, u16), Fail> {
        let r = self.link.call(self.about.id, command::DPI, 7, &[LIVE])?;
        Ok((u16::from_be_bytes([r[1], r[2]]), u16::from_be_bytes([r[3], r[4]])))
    }

    fn set_dpi(&self, (x, y): (u16, u16)) -> Result<(), Fail> {
        let ([a, b], [c, d]) = (x.to_be_bytes(), y.to_be_bytes());
        self.link.call(self.about.id, command::SET_DPI, 7, &[LIVE, a, b, c, d]).map(|_| ())
    }
}

/// Gives the next report for media keys, or an empty one when there is none in
/// that many milliseconds.
pub type Reports = Box<dyn Fn(i32) -> Result<Vec<u8>, String> + Send>;

pub struct RazerMouse {
    pub model: &'static ModelInfo,
    pub parts: Arc<Parts>,
    pub reports: Option<Reports>,
}

/// What has to be put back.
#[derive(Default)]
struct Before {
    /// The last key map; empty is all 1.
    map: Vec<u8>,
    dpi: Option<(u16, u16)>,
    /// Setting the DPI has worked once.
    dpi_works: bool,
    lights: lights::Before,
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

impl Held {
    fn before(&self) -> MutexGuard<'_, Before> {
        self.before.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Do something with the device unless it is away. Being away is no error:
    /// once it is back, the app takes it over again with all settings.
    fn with<T>(&self, otherwise: T, f: impl FnOnce(&Parts, &mut Before) -> Result<T, Fail>) -> Result<T, TransportError> {
        if self.away.load(Ordering::SeqCst) || self.parts.lost.load(Ordering::SeqCst) {
            return Ok(otherwise);
        }
        match f(&self.parts, &mut self.before()) {
            Err(Fail::Away) => {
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
        let p = &self.parts;
        // Nothing to undo in a device that is gone, and each step would wait.
        if p.ping().is_err() {
            return;
        }
        let mut b = self.before();
        lights::release(p.about, &p.link, &mut b.lights);
        if let Some(buttons) = &p.buttons {
            let _ = buttons.set(&p.link, p.about.id, &std::mem::take(&mut b.map), &[]);
        }
        if let Some(dpi) = b.dpi.take() {
            let _ = p.set_dpi(dpi);
        }
    }
}

impl Mouse for RazerMouse {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        self.tidy_up()?;
        let held = Arc::new(Held { parts: Arc::clone(&self.parts), before: Mutex::default(), away: AtomicBool::new(false), released: AtomicBool::new(false) });
        if let Ok(mut all) = HELD.lock() {
            all.push(Arc::clone(&held));
        }
        let pressed = Pressed { parts: Arc::clone(&self.parts), reports: self.reports.take(), last: 0 };
        Ok((Arc::new(Control(held)), Box::new(pressed)))
    }

    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        let p = &self.parts;
        let Some(b) = p.buttons.as_ref().filter(|b| b.left_over) else { return Ok(false) };
        b.set(&p.link, p.about.id, &vec![0; b.names.len()], &[])?;
        Ok(true)
    }
}

struct Pressed {
    parts: Arc<Parts>,
    reports: Option<Reports>,
    last: u32,
}

impl ButtonSource for Pressed {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        let (Some(reports), Some(buttons)) = (&self.reports, &self.parts.buttons) else {
            std::thread::sleep(Duration::from_millis(timeout_ms.max(1) as u64));
            return Ok(None);
        };
        let report = reports(timeout_ms).map_err(TransportError)?;
        if report.is_empty() {
            return Ok(None);
        }
        let bits = buttons.pressed(&report);
        Ok((std::mem::replace(&mut self.last, bits) != bits).then_some(bits))
    }
}

impl MouseControl for Control {
    /// Devices with a cable can't forget us without being plugged in again, so
    /// those aren't asked.
    fn heartbeat(&self) -> Result<bool, TransportError> {
        let h = &self.0;
        let p = &h.parts;
        if p.link.is_gone() {
            return Err(TransportError("unplugged".into()));
        }
        if h.away.load(Ordering::SeqCst) {
            if p.ping().is_ok() {
                p.lost.store(true, Ordering::SeqCst);
            }
        } else if p.about.wireless {
            let still = h.with(true, |p, before| match &p.buttons {
                Some(b) => b.still_set(&p.link, p.about.id, &before.map),
                None => p.ping().map(|()| true),
            })?;
            if !still {
                p.lost.store(true, Ordering::SeqCst);
            }
        }
        Ok(!p.lost.load(Ordering::SeqCst))
    }

    fn set_key_map(&self, map: &[u8]) -> Result<(), TransportError> {
        self.0.with((), |p, before| {
            let Some(b) = &p.buttons else { return Ok(()) };
            let old = std::mem::replace(&mut before.map, map.to_vec());
            b.set(&p.link, p.about.id, &old, map)
        })
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        self.0.with((), |p, before| if leds.is_empty() { Ok(()) } else { lights::show(p.about, &p.link, &mut before.lights, leds) })
    }

    fn show_effect(&self, effect: Effect, colors: &[[u8; 3]], brightness: u8) -> Result<bool, TransportError> {
        self.0.with(true, |p, before| lights::show_effect(p.about, &p.link, &mut before.lights, effect, colors, brightness))
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        self.0.with(false, |p, before| lights::ensure_full_brightness(p.about, &p.link, &mut before.lights))
    }

    fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        let took = self.0.with(true, |p, before| {
            if p.about.dpi_max.is_none() {
                return Ok(true);
            }
            if before.dpi.is_none() {
                before.dpi = Some(p.dpi()?);
            }
            p.set_dpi((value, value))?;
            // Some may only take what they can store, and we don't store.
            before.dpi_works = before.dpi_works || p.dpi()? == (value, value);
            Ok(before.dpi_works)
        })?;
        if took { Ok(()) } else { Err(TransportError("the mouse doesn't take a DPI without storing it".into())) }
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        self.0.with(None, |p, _| if p.about.dpi_max.is_some() { p.dpi().map(Some) } else { Ok(None) })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::buttons::tests::mouse;
    use crate::fake::{sent, Fake, Log};

    /// Serialises the tests that look at what `restore_all` does.
    static ONE: Mutex<()> = Mutex::new(());

    type Taken = (Log, Arc<AtomicBool>, RazerMouse, Arc<dyn MouseControl>, Box<dyn ButtonSource>);

    /// The Basilisk V3 Pro without a cable.
    fn take(fake: Fake) -> Taken {
        let fake = fake.on(command::DPI, &[0], &[3, 32, 3, 32]).takes(command::SET_DPI, 1);
        let (log, asleep) = (fake.log.clone(), Arc::clone(&fake.asleep));
        let parts = Arc::new(Parts::read(fake.link(), Model::find(0x00AB).unwrap(), true).unwrap());
        let reports = Mutex::new(vec![vec![], vec![2, 0, 0], vec![2, 10, 0], vec![2, 10, 0]]);
        let mut m = RazerMouse { model: parts.model().unwrap(), parts, reports: Some(Box::new(move |_| Ok(reports.lock().unwrap().pop().unwrap_or_default()))) };
        let (c, b) = m.take_over().unwrap();
        (log, asleep, m, c, b)
    }

    #[test]
    fn everything_is_undone_once() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (log, _, m, c, mut buttons) = take(mouse());
        assert_eq!((m.model.name, m.model.buttons.len(), m.model.dpi_button, m.model.dpi_range), ("Basilisk V3 Pro", 6, Some(5), Some((100, 30000))));
        c.set_key_map(&[1; 6]).unwrap();
        assert!(sent(&log).is_empty(), "nothing is bound yet");
        c.set_key_map(&[1, 1, 1, 0, 1, 1]).unwrap();
        c.set_dpi(1600).unwrap();
        c.set_dpi(400).unwrap();
        assert!(c.heartbeat().unwrap());
        assert_eq!([0; 4].map(|_| buttons.read(1).unwrap()), [Some(0b1000), None, Some(0), None]);
        sent(&log);
        drop(c);
        restore_all();
        assert_eq!(sent(&log), [(command::SET_BUTTON, vec![0, 4, 0, 1, 1, 4]), (command::SET_DPI, vec![0, 3, 32, 3, 32])]);
    }

    #[test]
    fn restore_all_gives_a_held_device_back() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (log, _, _m, c, _) = take(mouse());
        c.set_dpi(1600).unwrap();
        restore_all();
        assert_eq!(sent(&log).last().unwrap().1, [0, 3, 32, 3, 32]);
        drop(c);
        assert!(sent(&log).is_empty());
    }

    #[test]
    fn a_sleeping_mouse_is_left_alone_and_taken_again() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (log, asleep, _m, c, _) = take(mouse());
        asleep.store(true, Ordering::SeqCst);
        c.set_dpi(1200).unwrap();
        assert!(c.heartbeat().unwrap(), "still ours while it sleeps");
        asleep.store(false, Ordering::SeqCst);
        c.set_dpi(1200).unwrap();
        assert!(sent(&log).is_empty());
        assert!(!c.heartbeat().unwrap(), "it is back and may have forgotten us");
    }

    #[test]
    fn a_mouse_that_forgot_us_quickly() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let (_, _, m, c, _) = take(mouse());
        c.set_key_map(&[1, 1, 1, 0, 1, 1]).unwrap();
        m.parts.link.call(0x1F, command::SET_BUTTON, 10, &[0, 4, 0, 1, 1, 4]).unwrap();
        assert!(!c.heartbeat().unwrap());
    }

    #[test]
    fn a_dpi_that_is_not_taken() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let fake = Fake::default().on(command::DPI, &[0], &[3, 32, 3, 32]).takes(command::SET_DPI, 7);
        let parts = Arc::new(Parts::read(fake.link(), Model::find(0x005C).unwrap(), true).unwrap());
        let (c, _) = RazerMouse { model: parts.model().unwrap(), parts, reports: None }.take_over().unwrap();
        assert!(c.set_dpi(1600).is_err());
    }
}
