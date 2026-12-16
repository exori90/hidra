//! SteelSeries mice: DPI, lights and batteries.
//!
//! A mouse can't say what it is set to, so there is nothing to put back: our
//! settings last until it loses power. It goes through the DPI steps itself,
//! and its buttons never report to us.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use hidra_core::{Battery, ButtonSource, ChargeState, Driver, ModelInfo, Mouse, MouseControl, TakenOver, TransportError};
use hidra_hid::{Change, Notify};

use crate::mouse_models::{Ask, MouseModel, WITHOUT_CABLE};
use crate::Wire;

const REPLY_TIME: Duration = Duration::from_millis(200);
const OFF: Battery = Battery { percent: None, state: ChargeState::Disconnected };

/// What the battery and the settings share.
pub struct Link {
    about: &'static MouseModel,
    wire: Mutex<Box<dyn Wire>>,
    gone: AtomicBool,
    /// It didn't answer last time.
    away: AtomicBool,
    /// It was away and so forgot our settings.
    lost: AtomicBool,
}

impl Link {
    pub fn new(about: &'static MouseModel, wire: impl Wire + 'static) -> Arc<Self> {
        Arc::new(Self { about, wire: Mutex::new(Box::new(wire)), gone: AtomicBool::default(), away: AtomicBool::default(), lost: AtomicBool::default() })
    }

    /// Use the wire; any failure means the device is gone.
    fn with<T>(&self, f: impl FnOnce(&mut dyn Wire) -> Result<T, TransportError>) -> Result<T, TransportError> {
        let mut wire = self.wire.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut **wire).inspect_err(|_| self.gone.store(true, Ordering::SeqCst))
    }

    fn write(&self, wire: &mut dyn Wire, command: &[u8]) -> Result<(), TransportError> {
        let mut command = command.to_vec();
        if self.about.flagged {
            command[0] |= WITHOUT_CABLE;
        }
        wire.write(&command)
    }

    fn send(&self, commands: &[impl AsRef<[u8]>]) -> Result<(), TransportError> {
        for c in commands {
            self.with(|w| {
                self.write(w, c.as_ref())?;
                // The receiver answers each command. A mouse that is off doesn't.
                if self.about.flagged && !self.away.load(Ordering::SeqCst) {
                    w.read(REPLY_TIME.as_millis() as i32)?;
                }
                std::thread::sleep(Duration::from_millis(self.about.family.wait_ms));
                Ok(())
            })?;
        }
        Ok(())
    }

    /// `None`: no answer.
    fn ask(&self, ask: Ask) -> Result<Option<Battery>, TransportError> {
        let battery = self.with(|w| {
            while !w.read(0)?.is_empty() {} // old reports
            self.write(w, ask.command())?;
            let end = Instant::now() + REPLY_TIME;
            loop {
                let left = end.saturating_duration_since(Instant::now()).as_millis() as i32;
                if left == 0 {
                    return Ok(None);
                }
                if let Some(b) = ask.read(&w.read(left)?) {
                    return Ok(Some(b));
                }
            }
        })?;
        if self.away.swap(battery.is_none(), Ordering::SeqCst) && battery.is_some() {
            self.lost.store(true, Ordering::SeqCst);
        }
        Ok(battery)
    }

    fn still_there(&self) -> Result<(), TransportError> {
        if self.gone.load(Ordering::SeqCst) {
            Err(TransportError("unplugged".into()))
        } else {
            Ok(())
        }
    }
}

pub struct MouseDriver {
    pub link: Arc<Link>,
    pub notify: Notify,
}

impl Driver for MouseDriver {
    fn battery(&mut self) -> Result<Option<Battery>, TransportError> {
        let Some(ask) = self.link.about.family.battery else {
            return self.link.still_there().map(|()| None);
        };
        let before = self.link.lost.load(Ordering::SeqCst);
        let battery = self.link.ask(ask)?;
        if !before && self.link.lost.load(Ordering::SeqCst) {
            (self.notify)(Change::Woke);
        }
        Ok(Some(battery.unwrap_or(OFF)))
    }

    fn battery_step(&self) -> u8 {
        if matches!(self.link.about.family.battery, Some(Ask::Steps)) {
            5
        } else {
            1
        }
    }

    fn always_on(&self) -> bool {
        self.link.about.family.battery.is_none()
    }
}

pub struct SteelMouse {
    pub model: &'static ModelInfo,
    pub link: Arc<Link>,
}

impl Mouse for SteelMouse {
    fn model(&self) -> &'static ModelInfo {
        self.model
    }

    fn take_over(&mut self) -> Result<TakenOver, TransportError> {
        Ok((Arc::new(Control { link: Arc::clone(&self.link), steady: AtomicBool::new(false) }), Box::new(NoButtons)))
    }

    /// We can't see whether it has settings of ours.
    fn tidy_up(&mut self) -> Result<bool, TransportError> {
        Ok(false)
    }
}

/// For devices whose buttons never report to us.
pub struct NoButtons;

impl ButtonSource for NoButtons {
    fn read(&mut self, timeout_ms: i32) -> Result<Option<u32>, TransportError> {
        std::thread::sleep(Duration::from_millis(timeout_ms.max(1) as u64));
        Ok(None)
    }
}

struct Control {
    link: Arc<Link>,
    /// It was told to show our colours instead of its effect.
    steady: AtomicBool,
}

impl MouseControl for Control {
    fn heartbeat(&self) -> Result<bool, TransportError> {
        self.link.still_there()?;
        if let Some(ask) = self.link.about.family.battery {
            self.link.ask(ask)?;
        }
        Ok(!self.link.lost.load(Ordering::SeqCst))
    }

    fn set_key_map(&self, _: &[u8]) -> Result<(), TransportError> {
        Ok(())
    }

    fn set_lighting(&self, leds: &[[u8; 3]]) -> Result<(), TransportError> {
        let Some(lights) = self.link.about.family.lights.as_ref().filter(|_| !leds.is_empty()) else {
            return Ok(());
        };
        if !self.steady.load(Ordering::SeqCst) {
            self.link.send(lights.steady)?;
            self.steady.store(true, Ordering::SeqCst);
        }
        self.link.send(&self.link.about.light_commands(leds))
    }

    fn ensure_full_brightness(&self) -> Result<bool, TransportError> {
        let bright = self.link.about.family.lights.as_ref().and_then(|l| l.bright);
        self.link.send(bright.as_slice()).map(|()| false)
    }

    fn set_dpi(&self, value: u16) -> Result<(), TransportError> {
        self.set_dpi_steps(&[value], 0).map(|_| ())
    }

    fn set_dpi_steps(&self, steps: &[u16], at: usize) -> Result<bool, TransportError> {
        self.link.send(&self.link.about.dpi_commands(steps, at)).map(|()| true)
    }

    fn dpi(&self) -> Result<Option<(u16, u16)>, TransportError> {
        Ok(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[derive(Default)]
    struct State {
        sent: Vec<Vec<u8>>,
        /// The battery answer; empty when it is off.
        answer: Vec<u8>,
        queue: VecDeque<Vec<u8>>,
        broken: bool,
    }

    #[derive(Clone, Default)]
    struct Fake(Arc<Mutex<State>>);

    impl Fake {
        fn sent(&self) -> Vec<Vec<u8>> {
            std::mem::take(&mut self.0.lock().unwrap().sent)
        }
    }

    impl Wire for Fake {
        fn write(&mut self, p: &[u8]) -> Result<(), TransportError> {
            let mut s = self.0.lock().unwrap();
            if s.broken {
                return Err(TransportError("gone".into()));
            }
            s.sent.push(p.to_vec());
            if !s.answer.is_empty() {
                let reply = if p[0] & !WITHOUT_CABLE == 0x92 { s.answer.clone() } else { vec![p[0]] };
                s.queue.push_back(reply);
            }
            Ok(())
        }

        fn read(&mut self, timeout: i32) -> Result<Vec<u8>, TransportError> {
            let r = self.0.lock().unwrap().queue.pop_front();
            if r.is_none() {
                std::thread::sleep(Duration::from_millis(timeout as u64));
            }
            Ok(r.unwrap_or_default())
        }
    }

    fn take(pid: u16, answer: &[u8]) -> (Fake, MouseDriver, Arc<dyn MouseControl>, Arc<Mutex<u32>>) {
        let fake = Fake::default();
        fake.0.lock().unwrap().answer = answer.to_vec();
        let about = MouseModel::find(pid).unwrap();
        let link = Link::new(about, fake.clone());
        let woke = Arc::new(Mutex::new(0));
        let w = Arc::clone(&woke);
        let driver = MouseDriver { link: Arc::clone(&link), notify: Arc::new(move |_| *w.lock().unwrap() += 1) };
        let (control, _) = SteelMouse { model: about.model(), link }.take_over().unwrap();
        (fake, driver, control, woke)
    }

    #[test]
    fn a_wired_mouse() {
        let (fake, mut d, c, _) = take(0x1824, &[]);
        assert!(c.set_dpi_steps(&[800, 1600], 0).unwrap());
        c.set_lighting(&[[1, 2, 3]; 4]).unwrap();
        assert_eq!(fake.sent()[..3], [vec![0x0B, 0, 2, 1, 0x12, 0x24], vec![6, 0, 4], vec![5, 0, 1, 1, 2, 3, 0x64]]);
        c.set_lighting(&[[1, 2, 3]; 4]).unwrap();
        assert_eq!(fake.sent().len(), 4, "the effect was switched off already");
        assert_eq!((d.battery().unwrap(), d.always_on(), c.heartbeat().unwrap()), (None, true, true));
        assert!(fake.sent().is_empty());
    }

    #[test]
    fn unplugged() {
        let (fake, mut d, c, _) = take(0x1824, &[]);
        fake.0.lock().unwrap().broken = true;
        assert!(c.set_dpi(800).is_err());
        assert!(c.heartbeat().is_err() && d.battery().is_err());
    }

    #[test]
    fn through_a_receiver() {
        let (fake, mut d, c, _) = take(0x1838, &[0xD2, 11]);
        c.set_dpi_steps(&[800], 0).unwrap();
        c.set_lighting(&[[9, 8, 7]; 3]).unwrap();
        assert!(fake.0.lock().unwrap().queue.is_empty(), "answers are read");
        assert_eq!(d.battery().unwrap().unwrap().percent, Some(50));
        let sent = fake.sent();
        assert_eq!((&sent[0][..], &sent[1][..], &sent[4][..]), (&[0x6D, 1, 0, 9][..], &[0x61, 1, 0, 9, 8, 7][..], &[0xD2][..]));
    }

    #[test]
    fn one_that_was_off_is_taken_again() {
        let (fake, mut d, c, woke) = take(0x1838, &[0xD2, 11]);
        assert!(c.heartbeat().unwrap());
        fake.0.lock().unwrap().answer.clear();
        assert_eq!(d.battery().unwrap(), Some(OFF));
        assert!(c.heartbeat().unwrap(), "still ours while it is off");
        fake.0.lock().unwrap().answer = vec![0xD2, 11];
        assert!(d.battery().unwrap().unwrap().percent.is_some());
        assert!(!c.heartbeat().unwrap());
        assert_eq!(*woke.lock().unwrap(), 1);
    }
}
