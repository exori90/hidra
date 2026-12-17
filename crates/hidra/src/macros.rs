//! Plays macros, each on a thread of its own, so a long one doesn't hold up the
//! other buttons.

use std::collections::BTreeMap;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use hidra_core::binds::{Macro, Repeat, Step};

use crate::worker::Injector;

/// How long a key stays down, and the pause after it. Games look at the
/// keyboard once per frame and miss anything shorter.
const TAP: Duration = Duration::from_millis(20);

struct Playing {
    /// Dropping it stops the macro.
    stop: Option<Sender<()>>,
    thread: JoinHandle<()>,
}

/// The macros started by one device.
pub struct Player {
    inject: Injector,
    playing: Mutex<BTreeMap<String, Playing>>,
}

impl Player {
    pub fn new(inject: Injector) -> Self {
        Self { inject, playing: Mutex::default() }
    }

    /// The button of a macro went down or up.
    pub fn button(&self, m: &Arc<Macro>, down: bool) {
        let mut playing = self.playing.lock().unwrap();
        let on = playing.get(&m.name).is_some_and(|p| p.stop.is_some() && !p.thread.is_finished());
        match (m.repeat, down) {
            (Repeat::Once | Repeat::Held, true) if on => {}
            (Repeat::Held, false) | (Repeat::Toggle, true) if on => {
                if let Some(p) = playing.get_mut(&m.name) {
                    p.stop = None;
                }
            }
            (_, true) => {
                // The last round may still be letting go of its key.
                let before = playing.remove(&m.name).map(|p| p.thread);
                let (stop, stopped) = channel();
                let (m2, inject) = (Arc::clone(m), Arc::clone(&self.inject));
                let thread = std::thread::spawn(move || {
                    if let Some(t) = before {
                        let _ = t.join();
                    }
                    play(&m2, &inject, &stopped);
                });
                playing.insert(m.name.clone(), Playing { stop: Some(stop), thread });
            }
            (_, false) => {}
        }
    }

    /// Stop everything and wait until all keys are up.
    pub fn stop_all(&self) {
        let all = std::mem::take(&mut *self.playing.lock().unwrap());
        // First all, then wait.
        let threads: Vec<_> = all.into_values().map(|p| p.thread).collect();
        for t in threads {
            let _ = t.join();
        }
    }
}

impl Drop for Player {
    fn drop(&mut self) {
        self.stop_all();
    }
}

fn play(m: &Macro, inject: &Injector, stopped: &Receiver<()>) {
    // False when the macro has to stop.
    let wait = |d| matches!(stopped.recv_timeout(d), Err(RecvTimeoutError::Timeout));
    loop {
        for s in &m.steps {
            let go_on = match s {
                Step::Wait(d) => wait(*d),
                Step::Do(a) => {
                    inject(a, true);
                    let go_on = wait(TAP);
                    inject(a, false);
                    go_on && wait(TAP)
                }
            };
            if !go_on {
                return;
            }
        }
        // The pause keeps a macro without steps from running hot.
        if m.repeat == Repeat::Once || !wait(Duration::from_millis(1)) {
            return;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::binds::Action;

    type Log = Arc<Mutex<Vec<(u16, bool)>>>;

    fn player() -> (Player, Log) {
        let log = Log::default();
        let l = Arc::clone(&log);
        let inject: Injector = Arc::new(move |a, down| {
            let Action::Keys(k) = a else { panic!("{a:?}") };
            l.lock().unwrap().push((k[0], down));
        });
        (Player::new(inject), log)
    }

    fn keys(repeat: Repeat) -> Arc<Macro> {
        let steps = vec![Step::Do(Action::Keys(vec![1])), Step::Wait(Duration::from_millis(5)), Step::Do(Action::Keys(vec![2]))];
        Arc::new(Macro { name: "m".into(), repeat, steps })
    }

    fn pause(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }

    /// A busy computer may take its time.
    fn until_played(log: &Log, events: usize) {
        for _ in 0..100 {
            if log.lock().unwrap().len() >= events {
                break;
            }
            pause(50);
        }
    }

    #[test]
    fn once_plays_to_the_end_after_the_button_is_up() {
        let (p, log) = player();
        let m = keys(Repeat::Once);
        p.button(&m, true);
        p.button(&m, false);
        p.button(&m, true); // still playing: ignored
        until_played(&log, 4);
        pause(200); // and no more than that
        assert_eq!(*log.lock().unwrap(), [(1, true), (1, false), (2, true), (2, false)]);
    }

    #[test]
    fn held_and_toggle_repeat_until_stopped() {
        for repeat in [Repeat::Held, Repeat::Toggle] {
            let (p, log) = player();
            let m = keys(repeat);
            p.button(&m, true);
            if repeat == Repeat::Toggle {
                p.button(&m, false); // means nothing
            }
            until_played(&log, 7);
            p.button(&m, repeat == Repeat::Toggle);
            pause(400);
            let n = log.lock().unwrap().len();
            assert!(n > 4, "{repeat:?} played {n} events");
            pause(100);
            assert_eq!(log.lock().unwrap().len(), n, "{repeat:?} stopped");
            assert_eq!(n % 2, 0, "no key left down");
        }
    }

    #[test]
    fn dropping_lets_go_of_the_keys() {
        let (p, log) = player();
        p.button(&keys(Repeat::Toggle), true);
        pause(10);
        drop(p);
        assert!(!log.lock().unwrap().last().unwrap().1);
    }
}
