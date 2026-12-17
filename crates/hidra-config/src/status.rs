//! What the tray app sees right now, for the settings window. Not edited by the
//! user.

use std::path::{Path, PathBuf};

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

/// Does nothing if that is what the file says already.
pub fn save(path: &Path, status: &Status) -> Result<(), String> {
    if path.exists() && load(path) == *status {
        return Ok(());
    }
    let text = toml::to_string(status).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn survives_the_file() {
        let path = std::env::temp_dir().join(format!("hidra-status-test-{}.toml", std::process::id()));
        assert_eq!(load(&path), Status::default());
        let s = Status { devices: vec!["Mouse".into()], paused: vec![Paused { brand: "Brand".into(), program: "its.exe".into() }], denied: vec!["Keyboard".into()], profile: Some("Game".into()) };
        save(&path, &s).unwrap();
        assert_eq!(load(&path), s);
        std::fs::remove_file(&path).unwrap();
    }
}
