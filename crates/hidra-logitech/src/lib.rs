//! Logitech devices that speak HID++ 2.0. They describe themselves, so there is
//! no table of models here. Protocol notes: docs/protocol/logitech.md.

mod buttons;
mod control;
mod discover;
mod dpi;
mod driver;
#[cfg(test)]
mod fake;
mod hidpp;
mod lights;
mod models;

use hidra_hid::{Brand, Found, HidApi, Notify, Supported};

pub struct Logitech;

/// G HUB, Gaming Software, Options, Options+ and SetPoint. G HUB's updater
/// always runs and doesn't touch devices. On Linux: Solaar and LogiOps.
const PROGRAMS: [&str; 11] = ["solaar", "logid", "lghub", "lghub_agent", "g hub agent", "lcore", "logioptions", "logioptionsplus", "logioptionsplus_agent", "logimgrdaemon", "setpoint"];

impl Brand for Logitech {
    fn name(&self) -> &'static str {
        "Logitech"
    }

    /// They take devices over as we do, and change what we set.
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
