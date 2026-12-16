//! The mice, keyboards and other devices the tray app saw last, with what they
//! have, so the settings window can show it. Not edited by the user.

use std::path::{Path, PathBuf};

use hidra_core::model::Description;
use hidra_core::ModelInfo;
use serde::{Deserialize, Serialize};

#[derive(Default, PartialEq, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    devices: Vec<Description>,
}

pub fn path() -> PathBuf {
    crate::log_dir().join("devices.toml")
}

fn read(path: &Path) -> File {
    std::fs::read_to_string(path).ok().and_then(|t| toml::from_str(&t).ok()).unwrap_or_default()
}

pub fn load(path: &Path) -> Vec<&'static ModelInfo> {
    read(path).devices.iter().map(Description::model).collect()
}

/// Does nothing if that is what the file says already.
pub fn save(path: &Path, models: &[&ModelInfo]) -> Result<(), String> {
    let file = File { devices: models.iter().map(|m| Description::from(*m)).collect() };
    if read(path) == file {
        return Ok(());
    }
    let text = toml::to_string(&file).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::model::{Group, KeyLight, Kind};

    #[test]
    fn descriptions_survive_the_file() {
        let d = Description {
            name: "G915".into(),
            kind: Kind::Keyboard,
            buttons: vec!["G1".into()],
            protected: vec![],
            dpi_button: None,
            dpi_back_button: None,
            dpi_range: Some((100, 25600)),
            dpi_steps: Some(5),
            leds: vec!["Keys".into()],
            keys: vec![KeyLight { name: "\\".into(), along: 3 }],
            groups: vec![Group { name: "G-keys".into(), columns: 3, buttons: vec![0] }],
        };
        let path = std::env::temp_dir().join(format!("hidra-devices-test-{}.toml", std::process::id()));
        save(&path, &[d.model()]).unwrap();
        assert_eq!(load(&path), [d.model()]);
        std::fs::remove_file(&path).unwrap();
        assert!(load(&path).is_empty());
    }
}
