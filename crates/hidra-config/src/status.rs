//! What the tray app sees right now, for the settings window. Not edited by the
//! user.

use std::path::{Path, PathBuf};

use hidra_core::model::Kind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Status {
    /// Names of the devices that were found, also those with nothing to set.
    pub devices: Vec<String>,
    /// Brands we leave alone, because their own program is running.
    pub paused: Vec<Paused>,
    /// What the system doesn't let us use, on Linux.
    pub denied: Vec<String>,
    /// What people know the profile in use by.
    pub profile: Option<String>,
    /// The equalizer preset of the headset that is there.
    pub equalizer: Option<String>,
    /// What we have set. Not known for mice that go through their steps by themselves.
    pub dpi: Option<u16>,
    /// When one of those three last changed, in seconds since 1970, as all times here.
    pub switched: u64,
    /// When a device last came or went.
    pub devices_changed: u64,
    /// Until then the widget shows whatever its rules say, so that it can be moved.
    pub placing_until: u64,
    /// Devices that are on and tell their level.
    pub batteries: Vec<Battery>,
}

impl Status {
    pub fn placing(&self, now: u64) -> bool {
        now < self.placing_until
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Battery {
    pub name: String,
    /// What it is, if we know.
    pub kind: Option<Kind>,
    pub percent: u8,
    /// Percent between two levels the device can report.
    pub step: u8,
    pub charging: bool,
    /// Seconds of use left, if that is known.
    pub left: Option<u64>,
    /// Percent it is at by our reckoning, if the device only knows big steps.
    pub estimate: Option<u8>,
}

impl Battery {
    /// The best we know.
    pub fn level(&self) -> u8 {
        self.estimate.unwrap_or(self.percent)
    }

    pub fn text(&self) -> String {
        crate::battery::level_text(self.percent, self.estimate)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Paused {
    pub brand: String,
    /// File name of the program.
    pub program: String,
}

pub fn path() -> PathBuf {
    crate::log_dir().join("status.toml")
}

pub fn load(path: &Path) -> Status {
    std::fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
}

/// Does nothing if that is what the file says already. Through a temporary file, so that
/// nobody reads half of it.
pub fn save(path: &Path, status: &Status) -> Result<(), String> {
    if path.exists() && load(path) == *status {
        return Ok(());
    }
    let text = toml::to_string(status).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).and_then(|()| std::fs::rename(&tmp, path)).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_the_file() {
        let path = std::env::temp_dir().join(format!("hidra-status-test-{}.toml", std::process::id()));
        assert_eq!(load(&path), Status::default());
        let s = Status { devices: vec!["Mouse".into()], paused: vec![Paused { brand: "Brand".into(), program: "its.exe".into() }], denied: vec!["Keyboard".into()], profile: Some("Game".into()), switched: 5, batteries: vec![Battery { name: "Mouse".into(), kind: Some(Kind::Mouse), percent: 40, ..Battery::default() }], ..Status::default() };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        std::fs::remove_file(&path).unwrap();
    }
}
