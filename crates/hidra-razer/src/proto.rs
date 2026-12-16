//! One command at a time: a report of 90 bytes there, and one back
//! (docs/protocol/razer.md).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use hidra_core::TransportError;

/// With the report ID, which is 0.
pub const REPORT_LEN: usize = 91;
pub const ARGS: usize = 80;

const BUSY: u8 = 1;
const OK: u8 = 2;
const NO_ANSWER: u8 = 4;

/// How long to ask for an answer before the device counts as away.
const PATIENCE: Duration = Duration::from_millis(600);
const ASK_AGAIN: Duration = Duration::from_millis(4);
/// Between two reports nobody waits for.
const PAUSE: Duration = Duration::from_millis(1);

/// What to do: a class and a command in it. Commands that ask have bit 0x80.
pub type Command = (u8, u8);

pub mod command {
    use super::Command;
    pub const FIRMWARE: Command = (0x00, 0x81);
    pub const SET_BUTTON: Command = (0x02, 0x0C);
    pub const BUTTON: Command = (0x02, 0x8C);
    pub const SET_BRIGHTNESS: Command = (0x03, 0x03);
    pub const BRIGHTNESS: Command = (0x03, 0x83);
    pub const EFFECT: Command = (0x03, 0x0A);
    pub const FRAME: Command = (0x03, 0x0B);
    pub const LINEAR_FRAME: Command = (0x03, 0x0C);
    pub const SET_DPI: Command = (0x04, 0x05);
    pub const DPI: Command = (0x04, 0x85);
    pub const BATTERY: Command = (0x07, 0x80);
    pub const CHARGING: Command = (0x07, 0x84);
    pub const SET_EFFECT_2: Command = (0x0F, 0x02);
    pub const EFFECT_2: Command = (0x0F, 0x82);
    pub const FRAME_2: Command = (0x0F, 0x03);
    pub const SET_BRIGHTNESS_2: Command = (0x0F, 0x04);
    pub const BRIGHTNESS_2: Command = (0x0F, 0x84);
}

/// Takes effect now and is forgotten at power-off. The others, 1 to 5, are in
/// the device's memory; we only ever read those.
pub const LIVE: u8 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Fail {
    /// Asleep, switched off or out of reach.
    Away,
    /// It doesn't know the command, or doesn't like the values.
    Refused,
    /// Unplugged, or Windows doesn't let us.
    Gone(String),
}

impl From<Fail> for TransportError {
    fn from(f: Fail) -> Self {
        Self(match f {
            Fail::Away => "no answer".into(),
            Fail::Refused => "the device refused".into(),
            Fail::Gone(why) => why,
        })
    }
}

/// Feature reports of one collection.
pub trait Port: Send {
    fn send(&mut self, report: &[u8; REPORT_LEN]) -> Result<(), String>;
    fn receive(&mut self) -> Result<[u8; REPORT_LEN], String>;
}

fn report(id: u8, (class, command): Command, size: usize, args: &[u8]) -> [u8; REPORT_LEN] {
    let mut r = [0; REPORT_LEN];
    r[2] = id;
    r[6] = size.max(args.len()) as u8;
    r[7] = class;
    r[8] = command;
    r[9..9 + args.len()].copy_from_slice(args);
    r[89] = r[3..89].iter().fold(0, |crc, b| crc ^ b);
    r
}

pub struct Link {
    port: Mutex<Box<dyn Port>>,
    wait: Duration,
    gone: AtomicBool,
}

impl Link {
    pub fn new(port: Box<dyn Port>, wait_ms: u16) -> Self {
        Self { port: Mutex::new(port), wait: Duration::from_millis(wait_ms.into()), gone: AtomicBool::new(false) }
    }

    pub fn is_gone(&self) -> bool {
        self.gone.load(Ordering::SeqCst)
    }

    fn port(&self) -> MutexGuard<'_, Box<dyn Port>> {
        self.port.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn check<T>(&self, r: Result<T, String>) -> Result<T, Fail> {
        r.map_err(|why| {
            self.gone.store(true, Ordering::SeqCst);
            Fail::Gone(why)
        })
    }

    /// Send a command and wait for the answer. `size` is how long the device
    /// expects the arguments to be, with those it fills in itself.
    pub fn call(&self, id: u8, command: Command, size: usize, args: &[u8]) -> Result<[u8; ARGS], Fail> {
        let mut port = self.port();
        let request = report(id, command, size, args);
        let deadline = Instant::now() + PATIENCE + self.wait;
        // A receiver that has just lost a report says so at once.
        for _ in 0..2 {
            self.check(port.send(&request))?;
            std::thread::sleep(self.wait);
            loop {
                let r = self.check(port.receive())?;
                let ours = r[2] == request[2] && r[7..9] == request[7..9];
                match r[1] {
                    OK if ours => return Ok(r[9..89].try_into().unwrap_or([0; ARGS])),
                    NO_ANSWER if ours => break,
                    // Still the question, or the answer to an earlier one.
                    0 | BUSY | OK | NO_ANSWER => {}
                    _ if ours => return Err(Fail::Refused),
                    _ => {}
                }
                if Instant::now() > deadline {
                    return Err(Fail::Away);
                }
                std::thread::sleep(ASK_AGAIN);
            }
        }
        Err(Fail::Away)
    }

    /// Send a command without waiting for the answer.
    pub fn send(&self, id: u8, command: Command, size: usize, args: &[u8]) -> Result<(), Fail> {
        let mut port = self.port();
        self.check(port.send(&report(id, command, size, args)))?;
        std::thread::sleep(PAUSE);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn a_report() {
        // Basilisk V3, DPI 800, worked out by hand from the notes.
        let r = report(0x1F, command::SET_DPI, 7, &[0, 3, 32, 3, 32]);
        assert_eq!(r[..15], [0, 0, 0x1F, 0, 0, 0, 7, 4, 5, 0, 3, 32, 3, 32, 0]);
        assert_eq!((r[89], r[90]), (7 ^ 4 ^ 5, 0));
    }

    /// Answers with these, again and again the last one.
    struct Scripted(Arc<Mutex<(usize, Vec<[u8; REPORT_LEN]>)>>);

    impl Port for Scripted {
        fn send(&mut self, _: &[u8; REPORT_LEN]) -> Result<(), String> {
            self.0.lock().unwrap().0 += 1;
            Ok(())
        }
        fn receive(&mut self) -> Result<[u8; REPORT_LEN], String> {
            let answers = &mut self.0.lock().unwrap().1;
            if answers.len() > 1 { Ok(answers.remove(0)) } else { answers.first().copied().ok_or("unplugged".into()) }
        }
    }

    fn answer(status: u8, id: u8, command: Command, args: &[u8]) -> [u8; REPORT_LEN] {
        let mut r = report(id, command, args.len(), args);
        r[1] = status;
        r
    }

    fn ask(answers: Vec<[u8; REPORT_LEN]>) -> (Result<[u8; ARGS], Fail>, usize, bool) {
        let state = Arc::new(Mutex::new((0, answers)));
        let link = Link::new(Box::new(Scripted(Arc::clone(&state))), 0);
        let r = link.call(0x1F, command::BATTERY, 2, &[]);
        let sent = state.lock().unwrap().0;
        (r, sent, link.is_gone())
    }

    #[test]
    fn answers() {
        let good = answer(OK, 0x1F, command::BATTERY, &[0, 128]);
        let (r, sent, _) = ask(vec![answer(BUSY, 0x1F, command::BATTERY, &[]), answer(OK, 0x1F, command::DPI, &[9, 9]), good]);
        assert_eq!((r.unwrap()[1], sent), (128, 1), "waits for the answer to its own question");
        let lost = answer(NO_ANSWER, 0x1F, command::BATTERY, &[]);
        assert_eq!(ask(vec![lost, good]).1, 2, "asks once more");
        assert_eq!(ask(vec![lost]).0, Err(Fail::Away));
        assert_eq!(ask(vec![answer(5, 0x1F, command::BATTERY, &[])]).0, Err(Fail::Refused));
        assert_eq!(ask(vec![]), (Err(Fail::Gone("unplugged".into())), 1, true));
    }
}
