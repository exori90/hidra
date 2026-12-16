//! A receiver with its paired devices: the mode of the receiver itself, and
//! noticing that a device came or went. Windows doesn't announce that, since
//! the receiver stays plugged in.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use corsair_proto::bragi::{self, Event, Property};
use hidra_core::{SharedTransport, TransportError};
use hidra_hid::{Change, Handle, Notify};

use crate::safety::{self, SoftwareModeGuard};

/// Time a mouse needs after it shows up before it answers.
const SETTLE: Duration = Duration::from_secs(1);
/// How often to ask who is connected, in case an event got lost.
const ASK_EVERY: Duration = Duration::from_secs(10);

pub struct Receiver {
    transport: SharedTransport,
    packet_size: usize,
    /// Shared by all mice we hold through this receiver.
    mode: Mutex<Weak<SoftwareModeGuard>>,
}

impl Receiver {
    pub fn new(transport: SharedTransport, packet_size: usize) -> Self {
        Self { transport, packet_size, mode: Mutex::default() }
    }

    /// Put the receiver in software mode until the last guard is dropped.
    pub fn enter(&self) -> Result<Arc<SoftwareModeGuard>, TransportError> {
        let mut mode = self.mode.lock().map_err(|_| TransportError("poisoned".into()))?;
        if let Some(g) = mode.upgrade() {
            return Ok(g);
        }
        let g = Arc::new(SoftwareModeGuard::enter(self.transport.clone(), bragi::TARGET_SELF, self.packet_size)?);
        *mode = Arc::downgrade(&g);
        Ok(g)
    }
}

/// Bit n = the device at target 8 + n is connected.
pub fn connected(t: &SharedTransport) -> Option<u16> {
    safety::get(t, bragi::TARGET_SELF, Property::SUBDEVICE_BITFIELD).ok().flatten()
}

/// Watches one receiver until dropped.
pub struct Watcher {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Watcher {
    /// `known`: who was connected at discovery. `complete`: all of them
    /// answered, so an event with nobody new only means that one woke up.
    pub fn start(t: SharedTransport, events: Option<Handle>, known: Option<u16>, complete: bool, notify: Notify) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let s = Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let mut asked = Instant::now();
            while !s.load(Ordering::SeqCst) {
                let event = match &events {
                    Some(h) => match h.read_timeout(65, 250) {
                        Ok(r) => matches!(bragi::parse_event(&r), Some(Event::Notification { id, .. }) if u16::from(id) == Property::SUBDEVICE_BITFIELD.0),
                        Err(_) => return, // unplugged; Windows announces that
                    },
                    None => {
                        std::thread::sleep(Duration::from_millis(250));
                        false
                    }
                };
                if !event && asked.elapsed() < ASK_EVERY {
                    continue;
                }
                if event {
                    std::thread::sleep(SETTLE);
                }
                asked = Instant::now();
                let now = connected(&t);
                if now.is_some() && now != known || event && !complete {
                    notify(Change::Devices);
                    return; // whoever rediscovers starts a new watcher
                }
                if event {
                    notify(Change::Woke);
                }
            }
        });
        Self { stop, thread: Some(thread) }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::fake::FakeTransport;
    use hidra_core::share;

    #[test]
    fn the_receiver_is_given_back_once() {
        let dev = FakeTransport::new().on(&[0x08, 0x01], Some(&[0x00, 0x01, 0x00]));
        let log = Arc::clone(&dev.sent);
        let r = Receiver::new(share(dev), 64);
        let (a, b) = (r.enter().unwrap(), r.enter().unwrap());
        drop(a);
        assert_eq!(*log.lock().unwrap(), [[0x08, 0x01, 0x03, 0x00, 0x02]]);
        drop(b);
        assert_eq!(log.lock().unwrap().last().unwrap(), &[0x08, 0x01, 0x03, 0x00, 0x01]);
        assert_eq!(log.lock().unwrap().len(), 2);
    }
}
