//! Where a downloaded update waits. The settings program downloads and checks
//! it; the tray app only looks here to offer it. A file in this folder is not
//! trusted: it is checked again right before it is started.

use std::path::{Path, PathBuf};

pub type Version = (u64, u64, u64);

pub fn current() -> Version {
    parse_version(env!("CARGO_PKG_VERSION")).expect("workspace version")
}

/// "1.2.3" or "v1.2.3".
pub fn parse_version(s: &str) -> Option<Version> {
    let mut parts = s.strip_prefix('v').unwrap_or(s).split('.').map(|p| p.parse().ok());
    let v = (parts.next()??, parts.next()??, parts.next()??);
    parts.next().is_none().then_some(v)
}

pub fn version_text((a, b, c): Version) -> String {
    format!("{a}.{b}.{c}")
}

/// What the installer is called, around its version. On Linux the package
/// manager does that work, so there it is only a note that there is something new.
const NAME: (&str, &str) = if cfg!(windows) { ("hidra-setup-", ".exe") } else { ("new-", ".txt") };

/// The installer's file name, as `tools/Publish.ps1` makes it.
pub fn file_name(v: Version) -> String {
    format!("{}{}{}", NAME.0, version_text(v), NAME.1)
}

pub fn dir() -> PathBuf {
    crate::log_dir().join("updates")
}

/// The newest installer in `dir` that is newer than this version.
pub fn pending(dir: &Path) -> Option<(Version, PathBuf)> {
    installers(dir).into_iter().filter(|(v, _)| *v > current()).max()
}

/// Every installer in `dir`, by the version in its name.
pub fn installers(dir: &Path) -> Vec<(Version, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok()?;
            let v = parse_version(name.strip_prefix(NAME.0)?.strip_suffix(NAME.1)?)?;
            Some((v, e.path()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions() {
        assert_eq!(parse_version("v1.20.3"), Some((1, 20, 3)));
        assert!(parse_version("1.20.0") > parse_version("1.3.9"));
        for bad in ["1.2", "1.2.3.4", "1.2.x", "", "1.2.3-beta"] {
            assert_eq!(parse_version(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_newer_installers_are_pending() {
        let dir = std::env::temp_dir().join(format!("hidra-updates-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let names = [(0, 0, 1), (900, 2, 0), (900, 10, 0)].map(file_name);
        for name in names.iter().map(String::as_str).chain(["hidra-setup-999.0.0.part", "x.exe"]) {
            std::fs::write(dir.join(name), "").unwrap();
        }
        assert_eq!(pending(&dir).unwrap().0, (900, 10, 0));
        assert_eq!(installers(&dir).len(), 3);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(pending(&dir), None);
    }
}
