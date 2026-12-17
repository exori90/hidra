//! What the tray app knows about the settings of the connected devices: which there are, how
//! the device is set, and what we set. The settings window reads it. Not edited by the user.

use std::path::{Path, PathBuf};

use hidra_core::settings::{Owner, Setting, Values};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceSettings {
    pub name: String,
    pub owner: Owner,
    /// What we set last. The device may have been changed elsewhere since.
    #[serde(default)]
    pub set: Values,
    /// How it is set now; nothing for devices that don't say.
    #[serde(default)]
    pub now: Values,
    pub settings: Vec<Setting>,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    #[serde(default)]
    devices: Vec<DeviceSettings>,
}

pub fn path() -> PathBuf {
    crate::log_dir().join("device-settings.toml")
}

pub fn load(path: &Path) -> Vec<DeviceSettings> {
    std::fs::read_to_string(path).ok().and_then(|t| toml::from_str::<File>(&t).ok()).unwrap_or_default().devices
}

pub fn save(path: &Path, devices: &[DeviceSettings]) -> Result<(), String> {
    let text = toml::to_string(&File { devices: devices.to_vec() }).map_err(|e| e.to_string())?;
    std::fs::write(path, text).map_err(|e| format!("cannot write {}: {e}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use hidra_core::settings;

    #[test]
    fn files_of_their_own() {
        let files = [path(), crate::mice::path(), crate::status::path()];
        assert!(files[0] != files[1] && files[0] != files[2] && files[1] != files[2]);
    }

    #[test]
    fn round_trip() {
        let path = std::env::temp_dir().join(format!("hidra-devices-{}.toml", std::process::id()));
        assert_eq!(load(&path), []);
        let d = DeviceSettings {
            name: "Headset".into(),
            owner: Owner::Headset,
            set: Values::from([("sidetone".into(), 2)]),
            now: Values::new(),
            settings: vec![settings::sidetone(9), settings::auto_off(&[0, 10])],
        };
        save(&path, &[d.clone(), d.clone()]).unwrap();
        assert_eq!(load(&path), [d.clone(), d]);
        std::fs::remove_file(&path).unwrap();
    }
}
