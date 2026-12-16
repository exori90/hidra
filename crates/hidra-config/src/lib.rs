//! `%APPDATA%\Hidra\config.toml`, or `~/.config/hidra/config.toml` on Linux, or
//! `~/Library/Application Support/Hidra/config.toml` on macOS, shared by the tray app and the settings window. Created with defaults on first run.

#[cfg(windows)]
pub mod autostart;
#[cfg(target_os = "linux")]
#[path = "linux/autostart.rs"]
pub mod autostart;
#[cfg(target_os = "macos")]
#[path = "macos/autostart.rs"]
pub mod autostart;
pub mod crash;
pub mod headset;
#[cfg(target_os = "linux")]
pub mod linux;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod mice;
pub mod status;
#[cfg(unix)]
pub mod unix;
pub mod updates;
#[cfg(windows)]
pub mod window;
#[cfg(unix)]
#[path = "unix/window.rs"]
pub mod window;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

pub use hidra_core::lighting::{color_text, parse_color, Effect};
pub use hidra_core::binds::Repeat;
use hidra_core::binds::{parse_step, Action, Macro};
use hidra_core::model::Kind;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// The welcome page was seen. Files from before there was one don't say.
    #[serde(default = "yes")]
    pub welcomed: bool,
    /// Notify once per discharge when a device drops to this level or below.
    pub low_battery_percent: u8,
    /// Look for new versions on GitHub and download them.
    pub check_updates: bool,
    /// Seconds between battery reads.
    pub poll_seconds: u64,
    /// Seconds between reads while any device is at or below the threshold.
    pub poll_seconds_low: u64,
    /// Button binds. The first profile whose `apps` lists the foreground
    /// program wins; otherwise the first profile without `apps`.
    pub profiles: Vec<ProfileConfig>,
    /// By name; a bind "macro:Name" plays one.
    pub macros: BTreeMap<String, MacroConfig>,
    pub dpi: DpiConfig,
    pub lighting: LightingConfig,
    pub keyboard_lighting: LightingConfig,
    pub mousepad_lighting: LightingConfig,
    pub stand_lighting: LightingConfig,
    pub headset_lighting: LightingConfig,
    pub headset: HeadsetConfig,
}

fn yes() -> bool {
    true
}

/// Headset settings; a missing one is left as it is in the headset.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct HeadsetConfig {
    /// 0 = off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sidetone: Option<u8>,
    /// 0 = never.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub auto_off_minutes: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct DpiConfig {
    /// Steps the DPI button goes through.
    pub stages: Vec<u16>,
    /// DPI while a "dpi:sniper" button is held.
    pub sniper: u16,
}

impl Default for DpiConfig {
    /// The Scimitar RGB Elite's own factory steps.
    fn default() -> Self {
        Self { stages: vec![800, 1500, 3000, 6000, 9000], sniper: 400 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightingConfig {
    /// "own" (leave the lights alone), "off", "static", "breathing",
    /// "cycle" or "rainbow".
    pub effect: Effect,
    /// "#rrggbb", for static and breathing.
    pub color: String,
    /// 0-100.
    pub brightness: u8,
    /// LED name (from data/models) or key (from data/keys.toml) -> colour, where it differs from `color`.
    pub zones: BTreeMap<String, String>,
}

impl Default for LightingConfig {
    fn default() -> Self {
        Self { effect: Effect::Own, color: "#ffffff".into(), brightness: 100, zones: BTreeMap::new() }
    }
}

impl LightingConfig {
    /// Base colour per LED. A bad colour is logged and replaced: a zone falls
    /// back to the main colour, the main colour to white.
    pub fn colors(&self, leds: &[&str]) -> Vec<[u8; 3]> {
        let parse = |what: &str, s: &str| {
            let c = parse_color(s);
            if c.is_none() {
                tracing::warn!("lighting: {what}: {s:?} is not a #rrggbb colour");
            }
            c
        };
        let main = parse("color", &self.color).unwrap_or([255; 3]);
        leds.iter()
            .map(|led| {
                let zone = self.zones.iter().find(|(name, _)| name.trim().eq_ignore_ascii_case(led));
                zone.and_then(|(n, c)| parse(n, c)).unwrap_or(main)
            })
            .collect()
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct MacroConfig {
    /// "once", "held" or "toggle".
    pub repeat: Repeat,
    /// Action strings and pauses, e.g. "ctrl+c", "wait 100", "text:Hello".
    pub steps: Vec<String>,
}

impl MacroConfig {
    /// `None` if a step is wrong: half a macro could do something unexpected.
    pub fn resolve(&self, name: &str) -> Option<Macro> {
        let steps: Result<_, String> = self.steps.iter().map(|s| parse_step(s)).collect();
        let steps = steps.map_err(|e| tracing::warn!("macro {name:?}: {e}")).ok()?;
        Some(Macro { name: name.into(), repeat: self.repeat, steps })
    }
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
    /// Resolve against a model's button names. Buttons it doesn't have are
    /// skipped: they may be on another device. Bad actions are logged and
    /// skipped so one typo doesn't disable every bind.
    pub fn resolve(&self, buttons: &[&str], macros: &BTreeMap<String, MacroConfig>) -> hidra_core::binds::Profile {
        let mut binds = BTreeMap::new();
        for (button, action) in &self.binds {
            let Some(i) = hidra_core::binds::button_index(buttons, button) else {
                tracing::debug!("profile {:?}: no button {button:?} here", self.name);
                continue;
            };
            match hidra_core::binds::parse_action(action) {
                Ok(Action::Macro(m)) => {
                    // Without its steps the button still must not do its normal thing.
                    let found = macros.iter().find(|(n, _)| n.eq_ignore_ascii_case(&m.name)).and_then(|(n, c)| c.resolve(n));
                    binds.insert(i, found.map_or(Action::Disabled, |m| Action::Macro(Arc::new(m))));
                }
                Ok(a) => {
                    binds.insert(i, a);
                }
                Err(e) => tracing::warn!("profile {:?}, {button}: {e}", self.name),
            }
        }
        hidra_core::binds::Profile { name: self.name.clone(), apps: self.apps.clone(), binds }
    }
}

impl Default for Config {
    fn default() -> Self {
        Self { welcomed: false, low_battery_percent: 15, check_updates: true, poll_seconds: 60, poll_seconds_low: 30, profiles: Vec::new(), macros: BTreeMap::new(), dpi: DpiConfig::default(), lighting: LightingConfig::default(), keyboard_lighting: LightingConfig::default(), mousepad_lighting: LightingConfig::default(), stand_lighting: LightingConfig::default(), headset_lighting: LightingConfig::default(), headset: HeadsetConfig::default() }
    }
}

impl Config {
    pub fn lighting_for(&self, model: &hidra_core::ModelInfo) -> &LightingConfig {
        match model.kind {
            Kind::Mouse => &self.lighting,
            Kind::Keyboard => &self.keyboard_lighting,
            Kind::Mousepad => &self.mousepad_lighting,
            Kind::Stand => &self.stand_lighting,
            Kind::Headset => &self.headset_lighting,
        }
    }

    pub fn lighting_for_mut(&mut self, model: &hidra_core::ModelInfo) -> &mut LightingConfig {
        match model.kind {
            Kind::Mouse => &mut self.lighting,
            Kind::Keyboard => &mut self.keyboard_lighting,
            Kind::Mousepad => &mut self.mousepad_lighting,
            Kind::Stand => &mut self.stand_lighting,
            Kind::Headset => &mut self.headset_lighting,
        }
    }

    /// Clamp values so a typo can't make the app hammer the devices.
    fn sanitized(mut self) -> Self {
        self.poll_seconds = self.poll_seconds.clamp(30, 3600);
        self.poll_seconds_low = self.poll_seconds_low.clamp(30, 3600);
        self.low_battery_percent = self.low_battery_percent.min(100);
        for l in [&mut self.lighting, &mut self.keyboard_lighting, &mut self.mousepad_lighting, &mut self.stand_lighting, &mut self.headset_lighting] {
            l.brightness = l.brightness.min(100);
        }
        if self.dpi.stages.is_empty() {
            self.dpi.stages = DpiConfig::default().stages;
        }
        self
    }
}

const FOLDER: &str = if cfg!(target_os = "linux") { "hidra" } else { "Hidra" };
const CONFIG_HOME: &str = if cfg!(windows) { "APPDATA" } else { "XDG_CONFIG_HOME" };
const STATE_HOME: &str = if cfg!(windows) { "LOCALAPPDATA" } else { "XDG_STATE_HOME" };
/// Where those are in the home folder if the system doesn't say.
const CONFIG_BASE: &str = if cfg!(target_os = "macos") { "Library/Application Support" } else { ".config" };
const STATE_BASE: &str = if cfg!(target_os = "macos") { "Library/Logs" } else { ".local/state" };
/// What the app was called up to version 0.2.
const OLD_FOLDER: &str = "corsair-tray";

fn base(var: &str, fallback: &str) -> PathBuf {
    std::env::var_os(var)
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(fallback)))
        .unwrap_or_else(|| PathBuf::from("."))
}

/// Where this program is. On Linux an update replaces it while it runs, and then the
/// system says "(deleted)" after the name of the old one.
pub fn own_exe() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    let name = exe.file_name().and_then(|n| n.to_str()).and_then(|n| n.strip_suffix(" (deleted)"));
    Ok(match name {
        Some(n) if cfg!(target_os = "linux") => exe.with_file_name(n),
        _ => exe,
    })
}

pub fn config_dir() -> PathBuf {
    base(CONFIG_HOME, CONFIG_BASE).join(FOLDER)
}

/// What Windows knows the app by. The installer gives it the name and icon that
/// notices show, and puts it on the Start menu shortcut.
pub const APP_ID: &str = "GustavSivander.Hidra";

/// Say that this program is part of the app, so that its notices and windows go
/// under it. Call this before showing either.
#[cfg(windows)]
pub fn set_app_id() {
    let id: Vec<u16> = APP_ID.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated string that outlives the call.
    let r = unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
    if r < 0 {
        tracing::warn!("cannot set the app ID ({r:#010x})");
    }
}

pub fn log_dir() -> PathBuf {
    base(STATE_HOME, STATE_BASE).join(FOLDER)
}

pub fn config_path() -> PathBuf {
    config_dir().join("config.toml")
}

/// Take over the settings from before the app was called Hidra. The old files
/// are left where they are. Call this before anything is loaded.
pub fn migrate() {
    copy_old(&base(CONFIG_HOME, CONFIG_BASE), "config.toml");
    copy_old(&base(STATE_HOME, STATE_BASE), "dpi-stage.txt");
}

fn copy_old(base: &Path, file: &str) {
    let (old, new) = (base.join(OLD_FOLDER).join(file), base.join(FOLDER).join(file));
    if new.exists() || !old.exists() {
        return;
    }
    let done = std::fs::create_dir_all(base.join(FOLDER)).and_then(|()| std::fs::copy(&old, &new));
    match done {
        Ok(_) => tracing::info!("took over {}", old.display()),
        Err(e) => tracing::warn!("cannot take over {}: {e}", old.display()),
    }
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

/// Copy the file to `config.toml.bak`, if there is one.
pub fn backup(path: &Path) -> Result<(), String> {
    if path.exists() {
        std::fs::copy(path, path.with_extension("toml.bak")).map_err(|e| format!("cannot back up {}: {e}", path.display()))?;
    }
    Ok(())
}

/// Write the config through a temporary file, so a crash can't leave half a
/// file. Comments the user added are not kept; the example block is written
/// again.
pub fn save_to(path: &Path, c: &Config) -> Result<(), String> {
    let err = |what: &str, e: &dyn std::fmt::Display| format!("cannot {what} {}: {e}", path.display());
    let body = toml::to_string(&c.clone().sanitized()).map_err(|e| err("encode", &e))?;
    let text = format!("# Hidra settings.\n{body}\n{EXAMPLE}");
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir).map_err(|e| err("create the folder for", &e))?;
    }
    let tmp = path.with_extension("toml.tmp");
    std::fs::write(&tmp, text).map_err(|e| err("write", &e))?;
    std::fs::rename(&tmp, path).map_err(|e| err("replace", &e))
}

/// The DPI step in use, so it comes back after a restart. Kept apart from
/// the config, which belongs to the user.
fn dpi_stage_path() -> PathBuf {
    log_dir().join("dpi-stage.txt")
}

pub fn load_dpi_stage() -> Option<usize> {
    std::fs::read_to_string(dpi_stage_path()).ok()?.trim().parse().ok()
}

pub fn save_dpi_stage(stage: usize) {
    if let Err(e) = std::fs::write(dpi_stage_path(), stage.to_string()) {
        tracing::warn!("cannot save the DPI step: {e}");
    }
}

const EXAMPLE: &str = r#"# Button binds (buttons and keys are named in data/models, e.g. "Side 1", "G1").
# Bound buttons stop sending their normal input; the app performs the action.
# Actions: "F13", "ctrl+shift+s", "media:play_pause", "mouse:back",
#          "launch:C:\\Windows\\notepad.exe", "dpi:next", "dpi:sniper",
#          "text:Hello", "macro:Name", "disabled".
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
#
# [macros."Copy all"]
# repeat = "once"     # or "held" or "toggle"
# steps = ["ctrl+a", "wait 50", "ctrl+c"]
"#;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_installer_registers_our_app_id() {
        let iss = include_str!("../../../installer/hidra.iss");
        assert!(iss.contains(&format!("#define AppId \"{APP_ID}\"")));
        assert!(iss.contains("AppUserModelID: \"{#AppId}\""));
    }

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
            "Side 3" = "macro:good"
            "Side 4" = "macro:bad"
            [macros.Good]
            repeat = "held"
            steps = ["F1", "wait 20"]
            [macros.bad]
            steps = ["F1", "nonsense+key"]
            "#,
        )
        .unwrap();
        let p = c.profiles[0].resolve(&["Left", "Side 1", "Side 2", "Side 3", "Side 4"], &c.macros);
        assert_eq!(p.binds.len(), 3);
        assert!(matches!(&p.binds[&3], Action::Macro(m) if m.repeat == Repeat::Held && m.steps.len() == 2));
        assert_eq!(p.binds[&4], Action::Disabled);
        assert!(p.binds.contains_key(&1));
    }

    #[test]
    fn example_is_valid_toml_when_uncommented() {
        let start = EXAMPLE.find("# [[profiles]]").unwrap();
        let text: String = EXAMPLE[start..].lines().map(|l| l.strip_prefix("# ").unwrap_or(l)).filter(|l| !l.starts_with('#')).collect::<Vec<_>>().join("\n");
        let c: Config = toml::from_str(&text).unwrap();
        assert_eq!(c.profiles.len(), 2);
        assert!(c.macros["Copy all"].resolve("Copy all").is_some());
    }

    #[test]
    fn save_round_trips_and_keeps_a_backup() {
        let dir = std::env::temp_dir().join(format!("hidra-config-test-{}", std::process::id()));
        let path = dir.join("config.toml");
        assert_eq!(load_from(&path), Ok(Config::default()));
        let headset = HeadsetConfig { sidetone: Some(4), auto_off_minutes: None };
        let mut c = Config { low_battery_percent: 20, headset, ..Config::default() };
        c.profiles.push(ProfileConfig {
            name: "Game \"1\"".into(),
            apps: vec!["game.exe".into()],
            binds: BTreeMap::from([("Side 1".into(), r"launch:C:\Windows\notepad.exe".into())]),
        });
        save_to(&path, &c).unwrap();
        assert_eq!(load_from(&path), Ok(c.clone()));
        backup(&path).unwrap();
        save_to(&path, &Config::default()).unwrap();
        assert_eq!(load_from(&path.with_extension("toml.bak")), Ok(c));
        std::fs::write(&path, "profiles = 3").unwrap();
        assert!(load_from(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn old_settings_are_taken_over_once() {
        let base = std::env::temp_dir().join(format!("hidra-migrate-test-{}", std::process::id()));
        std::fs::create_dir_all(base.join(OLD_FOLDER)).unwrap();
        let (old, new) = (base.join(OLD_FOLDER).join("a"), base.join(FOLDER).join("a"));
        std::fs::write(&old, "1").unwrap();
        copy_old(&base, "a");
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "1");
        std::fs::write(&old, "2").unwrap();
        copy_old(&base, "a");
        assert_eq!(std::fs::read_to_string(&new).unwrap(), "1");
        copy_old(&base, "missing");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn lighting_colors() {
        let c: Config = toml::from_str("[lighting]\neffect = \"static\"\ncolor = \"#0000ff\"\n[lighting.zones]\nlogo = \"#ff0000\"\nFront = \"red\"\n").unwrap();
        assert_eq!(c.lighting.effect, Effect::Static);
        assert_eq!(c.lighting.colors(&["Logo", "Front", "Side"]), [[255, 0, 0], [0, 0, 255], [0, 0, 255]]);
    }

    #[test]
    fn partial_file_uses_defaults_and_clamps() {
        let c: Config = toml::from_str("poll_seconds = 1").unwrap();
        let c = c.sanitized();
        assert_eq!(c.poll_seconds, 30);
        assert_eq!(c.low_battery_percent, 15);
    }
}
