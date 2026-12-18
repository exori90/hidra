//! What the quick panel asks the tray app to do. It is a file next to the settings, which
//! the tray app watches already; it reads the file and removes it.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "lowercase")]
pub enum Request {
    /// The profile at this place in the settings.
    Profile { index: usize },
    /// An equalizer preset by its name.
    Equalizer { name: String },
    /// A DPI step, counted from 0.
    Dpi { step: usize },
    /// Show the widget for a while, so that it can be moved.
    Place,
}

pub fn path() -> PathBuf {
    crate::config_dir().join("request.toml")
}

/// Written whole, so the tray app never reads half of it.
pub fn send(path: &Path, r: &Request) -> std::io::Result<()> {
    let text = toml::to_string(r).map_err(std::io::Error::other)?;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, path)
}

/// The request, if there is one. It is gone afterwards, also when it can't be read.
pub fn take(path: &Path) -> Option<Request> {
    let text = std::fs::read_to_string(path).ok()?;
    let _ = std::fs::remove_file(path);
    match toml::from_str(&text) {
        Ok(r) => Some(r),
        Err(e) => {
            tracing::warn!("request not understood: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sent_and_taken_once() {
        let dir = std::env::temp_dir().join(format!("hidra-request-{}", std::process::id()));
        let path = dir.join("request.toml");
        for r in [Request::Profile { index: 2 }, Request::Equalizer { name: "Music".into() }, Request::Dpi { step: 1 }, Request::Place] {
            send(&path, &r).unwrap();
            assert_eq!(take(&path), Some(r));
            assert_eq!(take(&path), None);
        }
        std::fs::write(&path, "do = \"format the disk\"").unwrap();
        assert_eq!(take(&path), None);
        assert!(!path.exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
