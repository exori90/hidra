//! `%APPDATA%\corsair-tray\config.toml`. Created with defaults on first run.

use std::collections::BTreeMap;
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
    /// Button binds. The first profile whose `apps` lists the foreground
    /// program wins; otherwise the first profile without `apps`.
    pub profiles: Vec<ProfileConfig>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProfileConfig {
    pub name: String,
    /// Program file names, e.g. "game.exe". Empty = default profile.
    pub apps: Vec<String>,
    /// Button name (from data/models) -> action, e.g. "Side 1" = "F13".
    pub binds: BTreeMap<String, String>,
}

impl ProfileConfig {
    /// Resolve against a model's button names. Bad entries are logged and
    /// skipped so one typo doesn't disable every bind.
    pub fn resolve(&self, buttons: &[&str]) -> corsair_core::binds::Profile {
        let mut binds = BTreeMap::new();
        for (button, action) in &self.binds {
            let Some(i) = corsair_core::binds::button_index(buttons, button) else {
                tracing::warn!("profile {:?}: unknown button {button:?}", self.name);
                continue;
            };
            match corsair_core::binds::parse_action(action) {
                Ok(a) => {
                    binds.insert(i, a);
                }
                Err(e) => tracing::warn!("profile {:?}, {button}: {e}", self.name),
            }
        }
        corsair_core::binds::Profile { name: self.name.clone(), apps: self.apps.clone(), binds }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self { low_battery_percent: 15, poll_seconds: 60, poll_seconds_low: 30, profiles: Vec::new() }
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
                "# corsair-tray settings. Changes apply on \"Refresh now\" or restart.\n{}\n{EXAMPLE}",
                toml::to_string(&c).unwrap_or_default()
            );
            if let Err(e) = std::fs::write(&path, text) {
                tracing::warn!("cannot write {}: {e}", path.display());
            }
            c
        }
    }
}

const EXAMPLE: &str = r#"# Button binds (mouse buttons are named in data/models, e.g. "Side 1").
# Bound buttons stop sending their normal input; the app performs the action.
# Actions: "F13", "ctrl+shift+s", "media:play_pause", "mouse:back",
#          "launch:C:\\Windows\\notepad.exe", "disabled".
#
# [[profiles]]
# name = "Default"
# [profiles.binds]
# "Side 1" = "F13"
# "Side 2" = "media:play_pause"
#
# [[profiles]]
# name = "Game"
# apps = ["game.exe"]
# [profiles.binds]
# "Side 1" = "ctrl+1"
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profiles_parse_and_resolve() {
        let c: Config = toml::from_str(
            r#"
            [[profiles]]
            name = "Default"
            [profiles.binds]
            "Side 1" = "F13"
            "Side 99" = "F14"
            "Side 2" = "nonsense+key"
            "#,
        )
        .unwrap();
        let p = c.profiles[0].resolve(&["Left", "Side 1", "Side 2"]);
        assert_eq!(p.binds.len(), 1);
        assert!(p.binds.contains_key(&1));
    }

    #[test]
    fn example_is_valid_toml_when_uncommented() {
        let start = EXAMPLE.find("# [[profiles]]").unwrap();
        let text: String = EXAMPLE[start..].lines().map(|l| l.strip_prefix("# ").unwrap_or(l)).filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n");
        let c: Config = toml::from_str(&text).unwrap();
        assert_eq!(c.profiles.len(), 2);
    }

    #[test]
    fn partial_file_uses_defaults_and_clamps() {
        let c: Config = toml::from_str("poll_seconds = 1").unwrap();
        let c = c.sanitized();
        assert_eq!(c.poll_seconds, 30);
        assert_eq!(c.low_battery_percent, 15);
    }
}
