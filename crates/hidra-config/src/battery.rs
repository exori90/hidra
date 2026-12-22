//! How full the batteries were over the last weeks, and how long they will last. The tray
//! app writes it down, the settings window draws it. It stays on this computer.

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

pub const DAY: u64 = 24 * 3600;
const KEEP: u64 = 31 * DAY;
/// A device that can't make up its mind would fill the disk otherwise.
const MOST: usize = 5000;
/// Percent between two levels from which on we estimate what is in between.
const COARSE: u8 = 10;
/// A battery that rested may show the level above for this many seconds.
const REBOUND: u64 = 600;
/// How many of the latest times a step was seen from start to end count.
const LATEST: usize = 4;

/// A time the device was on, with one level throughout.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "Row", into = "Row")]
pub struct Stretch {
    /// Seconds since 1970, as all times here.
    pub from: u64,
    pub to: u64,
    pub percent: u8,
    pub charging: bool,
}

type Row = (u64, u64, u8, bool);

impl From<Row> for Stretch {
    fn from((from, to, percent, charging): Row) -> Self {
        Self { from, to: to.max(from), percent: percent.min(100), charging }
    }
}

impl From<Stretch> for Row {
    fn from(s: Stretch) -> Self {
        (s.from, s.to, s.percent, s.charging)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct History {
    pub name: String,
    /// Percent between two levels the device can report.
    pub step: u8,
    /// Oldest first. Between two of them the device was off, or nobody looked.
    pub log: Vec<Stretch>,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    batteries: Vec<History>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

pub fn path() -> PathBuf {
    crate::log_dir().join("battery-history.toml")
}

pub fn load(path: &Path) -> Vec<History> {
    std::fs::read_to_string(path).ok().and_then(|t| toml::from_str::<File>(&t).ok()).unwrap_or_default().batteries
}

/// Through a temporary file, so that the window never reads half of it.
pub fn save(path: &Path, batteries: &[History]) -> Result<(), String> {
    let text = toml::to_string(&File { batteries: batteries.to_vec() }).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

impl History {
    pub fn new(name: &str, step: u8) -> Self {
        Self { name: name.into(), step, log: Vec::new() }
    }

    /// Write down a level. `gap`: after so many seconds without one, the device was off in
    /// between. True if this is more than the last one going on.
    pub fn add(&mut self, now: u64, percent: u8, charging: bool, gap: u64) -> bool {
        // The clock was wrong before.
        self.log.retain(|s| s.from <= now && s.to + KEEP > now);
        if let Some(last) = self.log.last_mut() {
            last.to = last.to.min(now);
            if now - last.to <= gap {
                last.to = now;
                if (last.percent, last.charging) == (percent, charging) {
                    return false;
                }
            }
        }
        self.log.push(Stretch { from: now, to: now, percent, charging });
        let extra = self.log.len().saturating_sub(MOST);
        self.log.drain(..extra);
        true
    }

    /// The log without the moments in which a coarse level went up after a rest and came
    /// straight back. Nobody charged it, so the level goes on. One that has only just gone
    /// up is taken for such a moment too, until it has lasted longer.
    fn settled(&self) -> Vec<Stretch> {
        let mut log = self.log.clone();
        if self.step >= COARSE {
            for i in 1..log.len() {
                let (a, b, c) = (log[i - 1], log[i], log.get(i + 1).copied());
                let moment = b.to - b.from < REBOUND && !a.charging && !b.charging && c.is_none_or(|c| !c.charging);
                if moment && c.is_none_or(|c| c.percent == a.percent) && b.percent == a.percent.saturating_add(self.step) {
                    log[i].percent = a.percent;
                }
            }
        }
        log
    }

    /// Seconds of use left, going by how fast it went down before. `None` while it charges,
    /// or if too little is known. Only time the device was on counts.
    pub fn left(&self) -> Option<u64> {
        self.forecast().map(|(left, _)| left)
    }

    /// Where a device that only knows big steps is between two of them. Never outside the
    /// step it says, or the one before while it may only have rested.
    pub fn estimate(&self) -> Option<u8> {
        let level = self.settled().last()?.percent;
        if self.step < COARSE || level == 0 {
            return None;
        }
        let (_, percent) = self.forecast()?;
        Some(percent.clamp(level.saturating_sub(self.step) + 1, level))
    }

    /// As people see it.
    pub fn text(&self, percent: u8) -> String {
        level_text(percent, self.estimate())
    }

    /// Seconds and percent left.
    fn forecast(&self) -> Option<(u64, u8)> {
        let log = self.settled();
        let last = log.last().filter(|s| !s.charging)?;
        // Some go up by a percent or two at times without being charged.
        let wobble = if self.step > 1 { 0 } else { 3 };
        let (mut drop, mut time) = (0u64, 0u64);
        // The newest time without charging first, then older ones if that isn't enough.
        let runs = log.chunk_by(|a, b| !a.charging && !b.charging && b.percent <= a.percent.saturating_add(wobble));
        for run in runs.rev().filter(|r| !r[0].charging) {
            // When the first level and the last began isn't known or not over yet.
            let end = run[run.len() - 1].percent;
            let Some(i) = run.iter().position(|s| s.percent < run[0].percent) else { continue };
            let Some(j) = run.iter().position(|s| s.percent <= end).filter(|j| *j > i) else { continue };
            drop += u64::from(run[i].percent.saturating_sub(end));
            time += run[i..j].iter().map(|s| s.to - s.from).sum::<u64>();
            if drop >= u64::from(self.step.max(10)) * 2 {
                break;
            }
        }
        if drop < u64::from(self.step.max(5)) || time < 600 {
            return None;
        }
        let spent: u64 = log.iter().rev().take_while(|s| !s.charging && s.percent == last.percent).map(|s| s.to - s.from).sum();
        if self.step >= COARSE {
            if last.percent == 0 {
                return Some((0, 0));
            }
            return Some(self.by_step(&log, last.percent, spent, (u64::from(self.step) * time / drop).max(1)));
        }
        let lasts = |percent: u8| u64::from(percent) * time / drop;
        let left = lasts(last.percent).saturating_sub(spent).max(lasts(last.percent.saturating_sub(self.step)));
        Some((left, (left * drop).div_ceil(time).min(100) as u8))
    }

    /// Seconds and percent left for a device with big steps. They can differ a lot in how
    /// long they last, so each goes by its own time. `average`: for those not timed yet.
    fn by_step(&self, log: &[Stretch], level: u8, spent: u64, average: u64) -> (u64, u8) {
        let lasts = |percent| self.lasted(log, percent).unwrap_or(average);
        let here = lasts(level);
        let rest = here.saturating_sub(spent);
        // With steps of 33 % the last one ends at 1.
        let below = (1..).map_while(|n: u8| level.checked_sub(n.checked_mul(self.step)?)).take_while(|p| *p > self.step / 2);
        let percent = u64::from(level.saturating_sub(self.step)) + (u64::from(self.step) * rest).div_ceil(here);
        (rest + below.map(lasts).sum::<u64>(), percent.min(100) as u8)
    }

    /// Seconds the step that begins at `percent` took lately, if it was seen from start to end.
    fn lasted(&self, log: &[Stretch], percent: u8) -> Option<u64> {
        let next = |a: u8, b: u8| a > b && a - b <= self.step.saturating_add(1);
        let mut times = Vec::new();
        let mut before: Option<Stretch> = None;
        for run in log.chunk_by(|a, b| !a.charging && !b.charging && b.percent <= a.percent) {
            let levels: Vec<&[Stretch]> = run.chunk_by(|a, b| a.percent == b.percent).collect();
            for (i, level) in levels.iter().enumerate() {
                let p = level[0].percent;
                let began = match i {
                    // Charged, or another battery. One step up may only be a rest.
                    0 => p == 100 && before.is_some_and(|b| b.charging || !next(p, b.percent) && b.percent < p),
                    _ => next(levels[i - 1][0].percent, p),
                };
                let ended = levels.get(i + 1).is_some_and(|l| next(p, l[0].percent));
                if began && ended && p.abs_diff(percent) <= self.step / 4 {
                    times.push(level.iter().map(|s| s.to - s.from).sum::<u64>());
                }
            }
            before = run.last().copied();
        }
        let latest = &times[times.len().saturating_sub(LATEST)..];
        // A moment says nothing.
        (!latest.is_empty()).then(|| latest.iter().sum::<u64>() / latest.len() as u64).filter(|t| *t >= REBOUND)
    }
}

/// "62%", or "~16%" for an estimate.
pub fn level_text(percent: u8, estimate: Option<u8>) -> String {
    estimate.map_or(format!("{percent}%"), |e| format!("~{e}%"))
}

/// "about 14 hours left"
pub fn left_text(seconds: u64) -> String {
    match seconds / 3600 {
        0 => "less than an hour left".into(),
        1 => "about an hour left".into(),
        h @ 2..48 => format!("about {h} hours left"),
        h => format!("about {} days of use left", (h + 12) / 24),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MIN: u64 = 60;

    /// On for `minutes`, seen every minute, with the level that `percent` says.
    fn on(h: &mut History, at: &mut u64, minutes: u64, charging: bool, percent: impl Fn(u64) -> u8) {
        for m in 0..minutes {
            h.add(*at, percent(m), charging, 150);
            *at += MIN;
        }
    }

    #[test]
    fn one_stretch_for_each_level() {
        let mut h = History::new("Mouse", 1);
        assert!(h.add(1000, 80, false, 150));
        assert!(!h.add(1060, 80, false, 150));
        assert!(h.add(1120, 79, false, 150));
        // It was off.
        assert!(h.add(9000, 79, false, 150));
        let rows: Vec<Row> = h.log.iter().map(|s| (*s).into()).collect();
        assert_eq!(rows, [(1000, 1120, 80, false), (1120, 1120, 79, false), (9000, 9000, 79, false)]);
        // The clock went back, and then far ahead.
        h.add(1100, 78, false, 150);
        assert_eq!(h.log.len(), 2);
        assert_eq!(h.log[0].to, 1100);
        h.add(1100 + 2 * KEEP, 50, false, 150);
        assert_eq!(h.log.len(), 1);
    }

    #[test]
    fn time_left_by_the_time_it_was_on() {
        // 1 % in 10 minutes.
        let (mut h, mut at) = (History::new("Mouse", 1), 100_000);
        on(&mut h, &mut at, 40, false, |m| 90 - (m / 10) as u8);
        assert_eq!(h.left(), None, "too early to say");
        on(&mut h, &mut at, 60, false, |m| 86 - (m / 10) as u8);
        at += 12 * 3600; // off for the night
        on(&mut h, &mut at, 60, false, |m| 80 - (m / 10) as u8);
        let left = h.left().unwrap() / MIN;
        assert!((735..=755).contains(&left), "{left}");
        assert_eq!(left_text(h.left().unwrap()), "about 12 hours left");
        on(&mut h, &mut at, 30, true, |m| 75 + m as u8 / 2);
        assert_eq!(h.left(), None, "charging");
        // What was learned before still counts.
        on(&mut h, &mut at, 5, false, |_| 90);
        let left = h.left().unwrap() / MIN;
        assert!((885..=900).contains(&left), "{left}");
    }

    #[test]
    fn headsets_with_four_levels() {
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        on(&mut h, &mut at, 100, false, |_| 100);
        on(&mut h, &mut at, 100, false, |_| 75);
        assert_eq!(h.left(), None, "nobody knows how long 75 % took");
        on(&mut h, &mut at, 200, false, |_| 75);
        on(&mut h, &mut at, 31, false, |_| 50);
        assert_eq!(h.left().unwrap() / MIN, 600 - 30);
        on(&mut h, &mut at, 600, false, |_| 50);
        assert_eq!(h.left().unwrap() / MIN, 300, "at least what the next level has");
    }

    #[test]
    fn between_two_levels() {
        // 25 % in 300 minutes.
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        on(&mut h, &mut at, 100, false, |_| 75);
        on(&mut h, &mut at, 30, false, |_| 50);
        assert_eq!(h.estimate(), None, "nothing to go by yet");
        assert_eq!(h.text(50), "50%");
        on(&mut h, &mut at, 270, false, |_| 50);
        on(&mut h, &mut at, 1, false, |_| 25);
        assert_eq!(h.estimate(), Some(25));
        on(&mut h, &mut at, 120, false, |_| 25);
        assert_eq!((h.estimate(), h.text(25).as_str()), (Some(15), "~15%"));
        // Longer than we thought: it stays in its step.
        on(&mut h, &mut at, 900, false, |_| 25);
        assert_eq!(h.estimate(), Some(1));
        on(&mut h, &mut at, 1, false, |_| 0);
        assert_eq!(h.estimate(), None, "it says itself that it is empty");
        assert_eq!(h.left(), Some(0));
        // Another battery.
        on(&mut h, &mut at, 1, false, |_| 100);
        assert_eq!(h.estimate(), Some(100));
        on(&mut h, &mut at, 2000, false, |_| 100);
        assert_eq!(h.estimate(), Some(76));
        on(&mut h, &mut at, 5, true, |_| 75);
        assert_eq!(h.estimate(), None, "charging");
        // One that counts in percent has no need for it.
        let mut h = History::new("Mouse", 1);
        on(&mut h, &mut at, 300, false, |m| 90 - (m / 10) as u8);
        assert!(h.left().is_some() && h.estimate().is_none());
    }

    #[test]
    fn each_step_has_its_own_time() {
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        let battery = |h: &mut History, at: &mut u64, minutes: [u64; 4]| {
            for (m, p) in minutes.into_iter().zip([100, 75, 50, 25]) {
                on(h, at, m, false, |_| p);
            }
            on(h, at, 1, false, |_| 0);
        };
        battery(&mut h, &mut at, [100, 120, 180, 240]);
        // Nobody saw when the first one began, so 100 % goes by the average of the latest.
        on(&mut h, &mut at, 91, false, |_| 100);
        assert_eq!(h.estimate(), Some(88));
        assert_eq!(h.left().unwrap() / MIN, 90 + 120 + 180 + 240);
        on(&mut h, &mut at, 9, false, |_| 100);
        on(&mut h, &mut at, 61, false, |_| 75);
        assert_eq!(h.estimate(), Some(63));
        assert_eq!(h.left().unwrap() / MIN, 60 + 180 + 240);
        on(&mut h, &mut at, 59, false, |_| 75);
        on(&mut h, &mut at, 180, false, |_| 50);
        on(&mut h, &mut at, 121, false, |_| 25);
        assert_eq!((h.estimate(), h.left().unwrap() / MIN), (Some(13), 120));
        on(&mut h, &mut at, 119, false, |_| 25);
        on(&mut h, &mut at, 1, false, |_| 0);
        // Now 100 % has a time of its own.
        on(&mut h, &mut at, 51, false, |_| 100);
        assert_eq!(h.estimate(), Some(88));
        // Only the latest count.
        for _ in 0..LATEST {
            on(&mut h, &mut at, 1, false, |_| 0);
            battery(&mut h, &mut at, [200, 240, 360, 480]);
        }
        on(&mut h, &mut at, 101, false, |_| 100);
        assert_eq!(h.estimate(), Some(88));
    }

    #[test]
    fn only_steps_seen_from_start_to_end_count() {
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        // A battery that was half empty when it came in, and a step that was skipped.
        for (m, p) in [(90, 25), (40, 75), (100, 50), (100, 0), (40, 100), (100, 50), (200, 25), (1, 0)] {
            on(&mut h, &mut at, m, false, |_| p);
        }
        let lasted = |h: &History, p| h.lasted(&h.settled(), p).map(|t| t / MIN);
        assert_eq!([100, 75, 50, 25].map(|p| lasted(&h, p)), [None, None, None, Some(200)]);
        // Up by one step after a long rest is the same battery.
        for (m, p) in [(50, 100), (50, 75), (20, 100), (50, 75)] {
            on(&mut h, &mut at, m, false, |_| p);
        }
        assert_eq!(lasted(&h, 100), Some(50));
        // Charged to the top counts.
        on(&mut h, &mut at, 60, true, |_| 100);
        on(&mut h, &mut at, 150, false, |_| 100);
        on(&mut h, &mut at, 1, false, |_| 75);
        assert_eq!(lasted(&h, 100), Some(100));
    }

    #[test]
    fn steps_of_a_third() {
        let (mut h, mut at) = (History::new("Mouse", 33), 100_000);
        for (m, p) in [(10, 100), (100, 66), (200, 33), (1, 0), (100, 100), (100, 66), (1, 33)] {
            on(&mut h, &mut at, m, false, |_| p);
        }
        assert_eq!((h.estimate(), h.left().unwrap() / MIN), (Some(33), 200));
        on(&mut h, &mut at, 200, false, |_| 33);
        on(&mut h, &mut at, 1, false, |_| 0);
        on(&mut h, &mut at, 1, false, |_| 100);
        assert_eq!((h.estimate(), h.left().unwrap() / MIN), (Some(100), 400));
    }

    /// Replays the history of this computer: what was shown at each change of level.
    #[test]
    #[ignore = "needs a battery history"]
    fn replay() {
        for h in load(&path()) {
            let mut part = History::new(&h.name, h.step);
            for s in &h.log {
                let mut at = s.from;
                while at < s.to {
                    part.add(at, s.percent, s.charging, 150);
                    at += MIN;
                }
                part.add(s.to, s.percent, s.charging, 150);
                println!("{} {} for {} min: {:?}, {:?} min left", h.name, s.percent, (s.to - s.from) / MIN, part.estimate(), part.left().map(|l| l / MIN));
            }
        }
    }

    #[test]
    fn a_battery_that_rested_goes_on_where_it_was() {
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        on(&mut h, &mut at, 20, false, |_| 75);
        on(&mut h, &mut at, 100, false, |_| 50);
        at += 12 * 3600;
        on(&mut h, &mut at, 1, false, |_| 75);
        assert!(h.estimate().is_none_or(|e| e <= 50));
        on(&mut h, &mut at, 1, false, |_| 75);
        on(&mut h, &mut at, 98, false, |_| 50);
        on(&mut h, &mut at, 101, false, |_| 25);
        // 200 minutes for the step, of which 100 are gone.
        let e = h.estimate().unwrap();
        assert!((12..=13).contains(&e), "{e}");
    }

    #[test]
    fn a_new_battery_shows_after_a_while() {
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        for (m, p) in [(100, 75), (200, 50), (300, 25)] {
            on(&mut h, &mut at, m, false, |_| p);
        }
        at += 600;
        // It doesn't say 50 % for these minutes, nor warn again when it goes back.
        on(&mut h, &mut at, 5, false, |_| 50);
        assert_eq!(h.estimate(), Some(1));
        on(&mut h, &mut at, 6, false, |_| 50);
        assert_eq!(h.estimate(), Some(49));
        // More than one step up is another battery straight away.
        let (mut h, mut at) = (History::new("Headset", 25), 100_000);
        for (m, p) in [(100, 75), (200, 50), (300, 25), (1, 75)] {
            on(&mut h, &mut at, m, false, |_| p);
        }
        assert_eq!(h.estimate(), Some(75));
    }

    #[test]
    fn a_wobbling_level_is_not_charging() {
        let (mut h, mut at) = (History::new("Mouse", 1), 100_000);
        on(&mut h, &mut at, 300, false, |m| 90 - (m / 10) as u8 + (m % 7 == 0) as u8);
        let left = h.left().unwrap() / MIN;
        assert!((560..=660).contains(&left), "{left}");
    }

    #[test]
    fn texts() {
        let text = |h: u64| left_text(h * 3600);
        assert_eq!([0, 1, 2, 47, 48, 70].map(text), ["less than an hour left", "about an hour left", "about 2 hours left", "about 47 hours left", "about 2 days of use left", "about 3 days of use left"]);
    }

    #[test]
    fn survives_the_file() {
        let path = std::env::temp_dir().join(format!("hidra-battery-{}.toml", std::process::id()));
        assert_eq!(load(&path), []);
        let mut h = History::new("Mouse", 1);
        h.add(1000, 80, false, 150);
        h.add(1060, 79, true, 150);
        save(&path, std::slice::from_ref(&h)).unwrap();
        assert_eq!(load(&path), [h]);
        std::fs::remove_file(&path).unwrap();
    }
}
