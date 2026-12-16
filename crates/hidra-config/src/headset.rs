//! What the tray app knows about the connected headset. Headsets can't be
//! asked for their settings, so the app remembers what it set, and the settings
//! window reads here what the headset can do. Not edited by the user.

use std::path::{Path, PathBuf};

use hidra_core::HeadsetInfo;
use serde::{Deserialize, Serialize};

use crate::HeadsetConfig;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HeadsetState {
    pub name: String,
    pub info: HeadsetInfo,
    /// What we set last; nothing if we haven't.
    #[serde(default)]
    pub set: HeadsetConfig,
}

pub fn path() -> PathBuf {
    crate::log_dir().join("headset.toml")
}

pub fn load(path: &Path) -> Option<HeadsetState> {
    toml::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

pub fn save(path: &Path, state: &HeadsetState) -> Result<(), String> {
    let text = toml::to_string(state).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
