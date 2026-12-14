//! `%APPDATA%\corsair-tray\config.toml`. Created with defaults on first run.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Notify once per discharge when a device drops to this level or below.
    pub low_battery_percent: u8,
    /// Seconds between battery reads.
    pub poll_seconds: u64,
    /// Seconds between reads while any device is at or below the threshold.
    pub poll_seconds_low: u64,
}

impl Default for Config {
    fn default() -> Self {
        Self { low_battery_percent: 15, poll_seconds: 60, poll_seconds_low: 30 }
    }
}

impl Config {
    /// Clamp values so a typo can't make the app hammer the devices.
    fn sanitized(mut self) -> Self {
        self.poll_seconds = self.poll_seconds.clamp(30, 3600);
        self.poll_seconds_low = self.poll_seconds_low.clamp(30, 3600);
        self.low_battery_percent = self.low_battery_percent.min(100);
        self
    }
}

fn base(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
        .unwrap_or_else(|| PathBuf::from("."))
        .join("corsair-tray")
}

pub fn config_dir() -> PathBuf {
    base("APPDATA", ".config")
}

pub fn log_dir() -> PathBuf {
    base("LOCALAPPDATA", ".local/state")
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Load the config, writing the defaults if the file doesn't exist. A broken
/// file is reported and the defaults are used (the file is left untouched).
pub fn load() -> Config {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<Config>(&text) {
            Ok(c) => c.sanitized(),
            Err(e) => {
                tracing::warn!("{}: {e}; using defaults", path.display());
                Config::default()
            }
        },
        Err(_) => {
            let c = Config::default();
            let _ = std::fs::create_dir_all(config_dir());
            let text = format!(
                "# corsair-tray settings. Changes apply on \"Refresh now\" or restart.\n{}",
                toml::to_string(&c).unwrap_or_default()
            );
            if let Err(e) = std::fs::write(&path, text) {
                tracing::warn!("cannot write {}: {e}", path.display());
            }
            c
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_file_uses_defaults_and_clamps() {
        let c: Config = toml::from_str("poll_seconds = 1").unwrap();
        let c = c.sanitized();
        assert_eq!(c.poll_seconds, 30);
        assert_eq!(c.low_battery_percent, 15);
    }
}
