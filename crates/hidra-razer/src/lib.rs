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
const PROGRAMS: [&str; 7] = ["openrazer-daemon", "razerappengine", "razer synapse 3", "razer synapse service process", "rzsynapse", "razer synapse", "rzdeviceengine"];

impl Brand for Razer {
    fn name(&self) -> &'static str {
        "Razer"
    }

    /// They change the same settings as we do.
    fn blocked_by(&self) -> Vec<String> {
        hidra_core::processes::running(&PROGRAMS)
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
