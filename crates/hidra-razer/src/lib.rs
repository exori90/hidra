//! Razer devices. They can't say what they have, so that comes from
//! data/razer.csv. Protocol notes: docs/protocol/razer.md.

mod buttons;
mod control;
mod discover;
mod driver;
#[cfg(test)]
mod fake;
mod lights;
mod models;
mod proto;

use hidra_hid::{Brand, Found, HidApi, Notify, Supported};

pub struct Razer;

/// Synapse 4, 3 and 2, and OpenRazer on Linux.
const PROGRAMS: [&str; 6] = ["openrazer-daemon", "razerappengine.exe", "razer synapse 3.exe", "razer synapse service process.exe", "rzsynapse.exe", "razer synapse.exe"];

impl Brand for Razer {
    fn name(&self) -> &'static str {
        "Razer"
    }

    /// They change the same settings as we do.
    fn blocked_by(&self) -> Vec<String> {
        let mut found: Vec<String> = hidra_core::processes::processes().into_iter().map(|(_, n)| n).filter(|n| PROGRAMS.iter().any(|p| n.eq_ignore_ascii_case(p))).collect();
        found.sort();
        found.dedup();
        found
    }

    fn supported(&self) -> Vec<Supported> {
        models::supported()
    }

    fn discover(&self, api: &HidApi, notify: &Notify) -> Found {
        discover::discover(api, notify)
    }

    fn restore_all(&self) {
        control::restore_all();
    }
}
