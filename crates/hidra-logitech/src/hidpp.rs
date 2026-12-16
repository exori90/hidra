//! HID++ 2.0 messages: one request at a time, and events in between.
//! Protocol notes: docs/protocol/logitech.md.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, Weak};
use std::time::{Duration, Instant};

use hidra_core::TransportError;

pub const LONG: u8 = 0x11;
pub const LONG_LEN: usize = 20;
pub const VERY_LONG: u8 = 0x12;
pub const VERY_LONG_LEN: usize = 64;
const SHORT: u8 = 0x10;

/// Marks our requests, so answers to other programs aren't taken for ours.
/// Events have 0 here.
const SOFTWARE_ID: u8 = 0x0B;
/// The index of a device that is connected directly, or of the receiver.
pub const DIRECT: u8 = 0xFF;

const TIMEOUT: Duration = Duration::from_millis(600);
const BUSY: u8 = 8;
const BUSY_WAITS: [u64; 3] = [30, 60, 90];
/// A device came or went behind a receiver.
const LINK_EVENT: u8 = 0x41;

pub mod feature {
    pub const ROOT: u16 = 0x0000;
    pub const NAME: u16 = 0x0005;
    pub const BATTERY: u16 = 0x1000;
    pub const VOLTAGE: u16 = 0x1001;
    pub const UNIFIED_BATTERY: u16 = 0x1004;
    pub const CONTROLS: u16 = 0x1B04;
    pub const WIRELESS_STATUS: u16 = 0x1D4B;
    pub const HEADSET_BATTERY: u16 = 0x1F20;
    pub const DPI: u16 = 0x2201;
    pub const DPI_2: u16 = 0x2202;
    pub const G_KEYS: u16 = 0x8010;
    pub const BRIGHTNESS: u16 = 0x8040;
    pub const RATE: u16 = 0x8060;
    pub const RATE_2: u16 = 0x8061;
    pub const ZONES: u16 = 0x8070;
    pub const ZONES_2: u16 = 0x8071;
    pub const KEYS: u16 = 0x8080;
    pub const KEYS_2: u16 = 0x8081;
    pub const PROFILES: u16 = 0x8100;
    pub const PROFILES_2: u16 = 0x8101;
    pub const BUTTONS: u16 = 0x8110;
    pub const SIDETONE: u16 = 0x8300;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// Unplugged.
    Gone(String),
    /// Asleep, switched off or out of range.
    Away,
    /// Nothing is paired at this index.
    Unpaired,
    /// It speaks the older HID++ 1.0.
    Old,
    /// The device has no such feature.
    Missing(u16),
    Refused(u8),
}

impl From<Fail> for TransportError {
    fn from(f: Fail) -> Self {
        Self(match f {
            Fail::Gone(e) => e,
            Fail::Away => "no answer".into(),
            Fail::Unpaired => "not paired".into(),
            Fail::Old => "speaks HID++ 1.0".into(),
            Fail::Missing(id) => format!("no feature {id:#06x}"),
            Fail::Refused(code) => format!("the device refused, code {code}"),
        })
    }
}

/// What a device says without being asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Event {
    pub feature: u8,
    pub function: u8,
    pub params: Vec<u8>,
}

type Write = Box<dyn FnMut(&[u8]) -> Result<(), TransportError> + Send>;
/// Called on the thread that also delivers answers, so it must not send
/// requests.
type Listener = Arc<dyn Fn(&Event) + Send + Sync>;

/// One USB or Bluetooth device: a receiver with up to six devices, or a device.
pub struct Hub {
    write: Mutex<Write>,
    answers: Mutex<Receiver<Vec<u8>>>,
    answered: Sender<Vec<u8>>,
    listeners: Mutex<BTreeMap<u8, Listener>>,
    /// Who wants to know which device came (`true`) or went.
    links: Mutex<Option<Sender<(u8, bool)>>>,
    gone: AtomicBool,
    /// Takes very long reports.
    pub very_long: bool,
}

fn poisoned<T>(_: T) -> Fail {
    Fail::Gone("a thread that used the device crashed".into())
}

impl Hub {
    /// `open` gets the hub that reports have to be given to.
    pub fn new(very_long: bool, open: impl FnOnce(&Weak<Hub>) -> Write) -> Arc<Self> {
        Arc::new_cyclic(|me| {
            let (answered, answers) = channel();
            Self {
                write: Mutex::new(open(me)),
                answers: Mutex::new(answers),
                answered,
                listeners: Mutex::default(),
                links: Mutex::default(),
                gone: AtomicBool::new(false),
                very_long,
            }
        })
    }

    /// The device was unplugged.
    pub fn set_gone(&self) {
        self.gone.store(true, Ordering::SeqCst);
    }

    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }

    pub fn listen(&self, index: u8, l: Option<Listener>) {
        if let Ok(mut all) = self.listeners.lock() {
            match l {
                Some(l) => all.insert(index, l),
                None => all.remove(&index),
            };
        }
    }

    pub fn watch_links(&self, to: Sender<(u8, bool)>) {
        if let Ok(mut l) = self.links.lock() {
            *l = Some(to);
        }
    }

    /// Take a report from the device.
    pub fn deliver(&self, r: &[u8]) {
        let [id @ (SHORT | LONG | VERY_LONG), index, feature, function, params @ ..] = r else { return };
        // Receivers speak HID++ 1.0 in short reports.
        if *id == SHORT && *feature == LINK_EVENT && *index != DIRECT {
            let up = params.first().is_some_and(|b| b & 0x40 == 0);
            if let Some(l) = self.links.lock().ok().and_then(|l| l.clone()) {
                let _ = l.send((*index, up));
            }
            return;
        }
        if matches!(feature, 0x8F | 0xFF) || function & 0x0F != 0 {
            let _ = self.answered.send(r.to_vec());
            return;
        }
        let listener = self.listeners.lock().ok().and_then(|l| l.get(index).cloned());
        if let Some(l) = listener {
            l(&Event { feature: *feature, function: function >> 4, params: params.to_vec() });
        }
    }

    /// Ask once. `Ok` has the parameters of the answer.
    fn ask(&self, index: u8, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>, Fail> {
        let (id, len) = if params.len() > LONG_LEN - 4 { (VERY_LONG, VERY_LONG_LEN) } else { (LONG, LONG_LEN) };
        if params.len() > len - 4 || id == VERY_LONG && !self.very_long {
            return Err(Fail::Gone("the message is too long for the device".into()));
        }
        let function = function << 4 | SOFTWARE_ID;
        let mut out = vec![id, index, feature, function];
        out.extend(params);
        out.resize(len, 0);

        let answers = self.answers.lock().map_err(poisoned)?;
        while answers.try_recv().is_ok() {}
        (self.write.lock().map_err(poisoned)?)(&out).map_err(|e| Fail::Gone(e.0))?;
        let deadline = Instant::now() + TIMEOUT;
        loop {
            let left = deadline.saturating_duration_since(Instant::now()).min(Duration::from_millis(100));
            if self.is_gone() {
                return Err(Fail::Gone("unplugged".into()));
            }
            if left.is_zero() {
                return Err(Fail::Away);
            }
            let Ok(r) = answers.recv_timeout(left) else { continue };
            if r[1] != index {
                continue;
            }
            match r[2..] {
                [f, n, ref params @ ..] if (f, n) == (feature, function) => return Ok(params.to_vec()),
                [0xFF, f, n, code, ..] if (f, n) == (feature, function) => return Err(Fail::Refused(code)),
                [0x8F, f, n, code, ..] if (f, n) == (feature, function) => {
                    return Err(match code {
                        1 => Fail::Old,
                        8 => Fail::Unpaired,
                        _ => Fail::Away,
                    })
                }
                _ => {}
            }
        }
    }

    fn request(&self, index: u8, feature: u8, function: u8, params: &[u8]) -> Result<Vec<u8>, Fail> {
        for wait in BUSY_WAITS {
            match self.ask(index, feature, function, params) {
                Err(Fail::Refused(BUSY)) => std::thread::sleep(Duration::from_millis(wait)),
                r => return r,
            }
        }
        self.ask(index, feature, function, params)
    }

    /// See whether there is a device that speaks HID++ 2.0.
    pub fn ping(&self, index: u8) -> Result<(), Fail> {
        const MARK: u8 = 0x5A;
        let r = self.request(index, 0, 1, &[0, 0, MARK])?;
        match r[..] {
            [version, _, MARK, ..] if version >= 2 => Ok(()),
            _ => Err(Fail::Old),
        }
    }
}

/// One device, on its own or behind a receiver.
pub struct Link {
    pub hub: Arc<Hub>,
    pub index: u8,
    /// Where each feature is, 0 = it has none.
    features: Mutex<BTreeMap<u16, u8>>,
}

impl Link {
    pub fn new(hub: Arc<Hub>, index: u8) -> Self {
        Self { hub, index, features: Mutex::default() }
    }

    /// The index of a feature, if the device has it.
    pub fn find(&self, id: u16) -> Result<Option<u8>, Fail> {
        if let Some(&i) = self.features.lock().map_err(poisoned)?.get(&id) {
            return Ok(Some(i).filter(|i| *i != 0));
        }
        let [hi, lo] = id.to_be_bytes();
        let r = self.hub.request(self.index, feature::ROOT as u8, 0, &[hi, lo])?;
        let i = r.first().copied().unwrap_or(0);
        self.features.lock().map_err(poisoned)?.insert(id, i);
        Ok(Some(i).filter(|i| *i != 0))
    }

    pub fn has(&self, id: u16) -> Result<bool, Fail> {
        Ok(self.find(id)?.is_some())
    }

    /// Call a function. The answer has at least 16 bytes.
    pub fn call(&self, id: u16, function: u8, params: &[u8]) -> Result<Vec<u8>, Fail> {
        let i = self.find(id)?.ok_or(Fail::Missing(id))?;
        let mut r = self.hub.request(self.index, i, function, params)?;
        if r.len() < 16 {
            r.resize(16, 0);
        }
        Ok(r)
    }

    pub fn ping(&self) -> Result<(), Fail> {
        self.hub.ping(self.index)
    }
}

pub fn be16(b: &[u8]) -> u16 {
    u16::from_be_bytes([b[0], b[1]])
}
