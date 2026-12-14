//! The worker thread owns every HID handle. It rediscovers devices when asked
//! (start, hot-plug, menu) and reads batteries on a timer. GET requests only.

use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use corsair_core::{icue, Device};
use corsair_hid::{discover::discover, HidApi};

use crate::config::Config;
use crate::state::{DeviceState, Snapshot};

pub enum Cmd {
    /// Re-enumerate (hot-plug or menu), then read batteries.
    Rediscover,
    /// New config from the UI thread.
    Config(Config),
    Quit,
}

pub fn run(cmds: Receiver<Cmd>, out: Sender<Snapshot>, wake: impl Fn(), mut cfg: Config) {
    let mut api = match HidApi::new() {
        Ok(a) => Some(a),
        Err(e) => {
            tracing::error!("HID init failed: {e}");
            None
        }
    };
    let mut devices: Vec<Device> = Vec::new();
    let mut need_discover = true;
    let mut next_poll = Instant::now();

    loop {
        let wait = next_poll.saturating_duration_since(Instant::now());
        match cmds.recv_timeout(wait) {
            Ok(Cmd::Quit) | Err(RecvTimeoutError::Disconnected) => break,
            Ok(Cmd::Rediscover) => {
                // Debounce bursts of hot-plug events (one per collection).
                while let Ok(c) = cmds.recv_timeout(Duration::from_millis(750)) {
                    match c {
                        Cmd::Quit => return,
                        Cmd::Config(c) => cfg = c,
                        Cmd::Rediscover => {}
                    }
                }
                need_discover = true;
            }
            Ok(Cmd::Config(c)) => {
                cfg = c;
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
        }

        let mut snap = Snapshot { icue: icue::running(), ..Default::default() };
        if !snap.icue.is_empty() {
            // Two programs on one device confuse request/reply matching.
            // Close our handles and wait.
            devices.clear();
            need_discover = true;
            tracing::info!("iCUE running ({}); not touching devices", snap.icue.join(", "));
        } else if let Some(api) = api.as_mut() {
            if need_discover {
                devices.clear();
                if let Err(e) = api.refresh_devices() {
                    tracing::warn!("HID refresh failed: {e}");
                }
                let (found, skipped) = discover(api);
                for s in &skipped {
                    tracing::debug!("skipped {:04X}: {}", s.pid, s.reason);
                }
                tracing::info!("devices: {:?}", found.iter().map(|d| &d.name).collect::<Vec<_>>());
                devices = found;
                need_discover = false;
            }
            for d in &mut devices {
                let battery = match d.driver.battery() {
                    Ok(b) => b,
                    Err(e) => {
                        tracing::warn!("{}: {e}", d.name);
                        need_discover = true; // probably unplugged
                        None
                    }
                };
                snap.devices.push(DeviceState { key: d.key.clone(), name: d.name.clone(), battery });
            }
        }

        let low = snap.lowest().is_some_and(|(p, _)| p <= cfg.low_battery_percent);
        let secs = if low { cfg.poll_seconds_low } else { cfg.poll_seconds };
        next_poll = Instant::now() + Duration::from_secs(secs);
        if out.send(snap).is_err() {
            break;
        }
        wake();
    }
}
