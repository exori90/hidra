//! A HID++ device for tests. It answers like the documents say; anything
//! it wasn't told about is refused.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};

use crate::hidpp::{Hub, Link};

/// Feature, function, parameters.
pub type Asked = (u16, u8, Vec<u8>);

#[derive(Default)]
pub struct Fake {
    features: Vec<u16>,
    /// (feature, function, first parameters) -> answer; the longest match wins.
    answers: BTreeMap<(u16, u8, Vec<u8>), Vec<u8>>,
    /// Everything but questions about features.
    pub log: Arc<Mutex<Vec<Asked>>>,
    /// Doesn't answer while this is set.
    pub asleep: Arc<AtomicBool>,
}

pub const INDEX: u8 = 1;

impl Fake {
    /// Answer `function` of `feature` when the parameters start with `params`.
    pub fn on(mut self, feature: u16, function: u8, params: &[u8], answer: &[u8]) -> Self {
        if !self.features.contains(&feature) {
            self.features.push(feature);
        }
        self.answers.insert((feature, function, params.to_vec()), answer.to_vec());
        self
    }

    /// Take these functions without saying anything.
    pub fn takes(self, feature: u16, functions: &[u8]) -> Self {
        functions.iter().fold(self, |f, n| f.on(feature, *n, &[], &[]))
    }

    pub fn link(self) -> Arc<Link> {
        Arc::new(Link::new(self.hub(), INDEX))
    }

    pub fn hub(self) -> Arc<Hub> {
        Hub::new(true, |me: &Weak<Hub>| {
            let me = me.clone();
            Box::new(move |r| {
                if let (Some(a), Some(hub)) = (self.answer(r), me.upgrade()) {
                    hub.deliver(&a);
                }
                Ok(())
            })
        })
    }

    /// The index the device gives a feature.
    pub fn index(features: &[u16], id: u16) -> u8 {
        features.iter().position(|f| *f == id).map_or(0, |i| i as u8 + 1)
    }

    fn answer(&self, r: &[u8]) -> Option<Vec<u8>> {
        let (index, feature, function, params) = (r[1], r[2], r[3], &r[4..]);
        if index != INDEX {
            return Some(vec![0x10, index, 0x8F, feature, function, 8, 0]);
        }
        if self.asleep.load(Ordering::SeqCst) {
            return Some(vec![0x10, index, 0x8F, feature, function, 4, 0]);
        }
        let reply = |p: &[u8]| {
            let mut a = vec![0x11, index, feature, function];
            a.extend(p);
            a.resize(20, 0);
            Some(a)
        };
        if feature == 0 {
            return match function >> 4 {
                0 => reply(&[Self::index(&self.features, u16::from_be_bytes([params[0], params[1]]))]),
                _ => reply(&[4, 2, params[2]]),
            };
        }
        let id = self.features[usize::from(feature) - 1];
        self.log.lock().unwrap().push((id, function >> 4, params.to_vec()));
        let best = self.answers.iter().filter(|((f, n, p), _)| (*f, *n) == (id, function >> 4) && params.starts_with(p)).max_by_key(|((.., p), _)| p.len());
        match best {
            Some((_, a)) => reply(a),
            None => Some(vec![0x11, index, 0xFF, feature, function, 2]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hidpp::{Event, Fail};

    #[test]
    fn questions_answers_and_events() {
        let link = Fake::default().on(0x1004, 1, &[], &[55, 4, 0]).link();
        assert_eq!(link.ping(), Ok(()));
        assert_eq!(link.hub.ping(2), Err(Fail::Unpaired));
        assert_eq!(link.call(0x1004, 1, &[]).unwrap()[..3], [55, 4, 0]);
        assert_eq!(link.call(0x1004, 5, &[]), Err(Fail::Refused(2)));
        assert_eq!(link.call(0x8110, 0, &[]), Err(Fail::Missing(0x8110)));

        let seen = Arc::new(Mutex::new(Vec::new()));
        let s = Arc::clone(&seen);
        link.hub.listen(INDEX, Some(Arc::new(move |e: &Event| s.lock().unwrap().push(e.clone()))));
        link.hub.deliver(&[0x11, INDEX, 1, 0x00, 54]);
        link.hub.deliver(&[0x11, 2, 1, 0x00, 53]);
        assert_eq!(*seen.lock().unwrap(), [Event { feature: 1, function: 0, params: vec![54] }]);
        let (tx, rx) = std::sync::mpsc::channel();
        link.hub.watch_links(tx);
        link.hub.deliver(&[0x10, 3, 0x41, 0x04, 0x61, 0, 0]);
        link.hub.deliver(&[0x10, 3, 0x41, 0x04, 0x21, 0, 0]);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [(3, false), (3, true)]);
    }

    #[test]
    fn asleep_and_unplugged() {
        let fake = Fake::default();
        let asleep = Arc::clone(&fake.asleep);
        let link = fake.link();
        asleep.store(true, Ordering::SeqCst);
        assert_eq!(link.ping(), Err(Fail::Away));
        link.hub.set_gone();
        asleep.store(false, Ordering::SeqCst);
        assert!(matches!(link.ping(), Err(Fail::Gone(_))));
    }
}
