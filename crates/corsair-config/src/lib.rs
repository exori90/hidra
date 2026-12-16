//! `%APPDATA%\corsair-tray\config.toml`, shared by the tray app and the
//! settings window. Created with defaults on first run.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
            if let Err(e) = save_to(&path, &c) {
                tracing::warn!("{e}");
            }
            c
        }
    }
}

/// Read a config for editing. A missing file gives the defaults; a file that
/// can't be read or parsed is an error, so an editor doesn't replace it with
/// defaults unnoticed.
pub fn load_from(path: &Path) -> Result<Config, String> {
    match std::fs::read_to_string(path) {
        Ok(text) => toml::from_str::<Config>(&text).map(Config::sanitized).map_err(|e| e.to_string()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e.to_string()),
    }
}

/// Write the config through a temporary file, so a crash can't leave half a
/// file. The previous file is kept as `config.toml.bak`. Comments the user
/// added are not kept; the example block is written again.
pub fn save_to(path: &Path, c: &Config) -> Result<(), String> {
    let err = |what: &str, e: &dyn std::fmt::Display| format!("cannot {what} {}: {e}", path.display());
    let body = toml::to_string(&c.clone().sanitized()).map_err(|e| err("encode", &e))?;
    let text = format!("# corsair-tray settings. The previous version is in config.toml.bak.\n{body}\n{EXAMPLE}");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| err("create the folder for", &e))?;
    }
    if path.exists() {
        std::fs::copy(path, path.with_extension("toml.bak")).map_err(|e| err("back up", &e))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| err("write", &e))?;
    std::fs::rename(&tmp, path).map_err(|e| err("replace", &e))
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
    fn save_round_trips_and_keeps_a_backup() {
        let dir = std::env::temp_dir().join(format!("corsair-config-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        assert_eq!(load_from(&path), Ok(Config::default()));
        let mut c = Config { low_battery_percent: 20, ..Config::default() };
        c.profiles.push(ProfileConfig {
            name: "Game \"1\"".into(),
            apps: vec!["game.exe".into()],
            binds: BTreeMap::from([("Side 1".into(), r"launch:C:\Windows\notepad.exe".into())]),
        });
        save_to(&path, &c).unwrap();
        assert_eq!(load_from(&path), Ok(c.clone()));
        save_to(&path, &Config::default()).unwrap();
        assert_eq!(load_from(&path.with_extension("toml.bak")), Ok(c));
        std::fs::write(&path, "profiles = 3").unwrap();
        assert!(load_from(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn partial_file_uses_defaults_and_clamps() {
        let c: Config = toml::from_str("poll_seconds = 1").unwrap();
        let c = c.sanitized();
        assert_eq!(c.poll_seconds, 30);
        assert_eq!(c.low_battery_percent, 15);
    }
}
