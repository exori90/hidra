//! The mice and keyboards the tray app saw last, so the settings window shows
//! their buttons.
//! One model name per line. Not edited by the user.

use std::path::{Path, PathBuf};

pub fn path() -> PathBuf {
    crate::log_dir().join("mice.txt")
}

pub fn load(path: &Path) -> Vec<String> {
    std::fs::read_to_string(path).unwrap_or_default().lines().map(str::to_string).collect()
}

/// Does nothing if that is what the file says already.
pub fn save(path: &Path, models: &[&str]) -> Result<(), String> {
    if load(path) == models {
        return Ok(());
    }
    std::fs::write(path, models.join("\n")).map_err(|e| format!("cannot write {}: {e}", path.display()))
}
