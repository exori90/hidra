//! A device for tests. It knows the commands it was told about, and remembers
//! what is set.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use crate::proto::{Command, Link, Port, REPORT_LEN};

/// Arguments that were sent, without the zeros at the end.
pub type Log = Arc<Mutex<Vec<(Command, Vec<u8>)>>>;

/// Command and first arguments -> answer.
type Answers = BTreeMap<(Command, Vec<u8>), Vec<u8>>;

#[derive(Default)]
pub struct Fake {
    answers: Mutex<Answers>,
    takes: Vec<(Command, usize)>,
    pub log: Log,
    pub asleep: Arc<AtomicBool>,
    last: Option<[u8; REPORT_LEN]>,
}

impl Fake {
    /// Answer a question that starts with `key`, with those and `answer`.
    pub fn on(self, command: Command, key: &[u8], answer: &[u8]) -> Self {
        self.answers.lock().unwrap().insert((command, key.to_vec()), [key, answer].concat());
        self
    }

    /// Take a command. Its first `key` arguments say what is set, and the
    /// question for it gets the new value from then on.
    pub fn takes(mut self, command: Command, key: usize) -> Self {
        self.takes.push((command, key));
        self
    }

    pub fn link(self) -> Arc<Link> {
        Arc::new(Link::new(Box::new(self), 0))
    }
}

/// What was set since the last time.
pub fn sent(log: &Log) -> Vec<(Command, Vec<u8>)> {
    std::mem::take(&mut *log.lock().unwrap())
}

impl Port for Fake {
    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), String> {
        let mut r = *report;
        let command = (r[7], r[8]);
        let args = &report[9..89];
        let mut answers = self.answers.lock().unwrap();
        if self.asleep.load(Ordering::SeqCst) {
            r[1] = 4;
        } else if command.1 & 0x80 != 0 {
            let found = answers.iter().find(|((c, key), _)| *c == command && args.starts_with(key)).map(|(_, a)| a);
            r[1] = if found.is_some() { 2 } else { 5 };
            for (to, from) in r[9..89].iter_mut().zip(found.into_iter().flatten()) {
                *to = *from;
            }
        } else if let Some((_, key)) = self.takes.iter().find(|(c, _)| *c == command) {
            r[1] = 2;
            answers.insert(((command.0, command.1 | 0x80), args[..*key].to_vec()), args[..usize::from(r[6])].to_vec());
            let end = args.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
            self.log.lock().unwrap().push((command, args[..end].to_vec()));
        } else {
            r[1] = 5;
        }
        self.last = Some(r);
        Ok(())
    }

    fn receive(&mut self) -> Result<[u8; REPORT_LEN], String> {
        self.last.ok_or("nothing was asked".into())
    }
}
