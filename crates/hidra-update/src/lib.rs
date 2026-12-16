//! Updates from GitHub releases. Runs in the settings program, which has only
//! the user's normal rights, never in the tray app.
//!
//! On Linux the package manager installs programs, and on macOS the user does, so
//! there it only looks for a newer version and shows its page.
//!
//! On Windows nothing that comes over the network is trusted by itself. An installer is
//! kept, and later started, only if Windows accepts its signature, the signer
//! is us, and the signed file says it is this app in a newer version.

#[cfg(windows)]
use std::io::{Read, Write};
#[cfg(windows)]
use std::path::{Path, PathBuf};
use std::time::Duration;

use hidra_config::updates::{self, file_name, parse_version, Version};

#[cfg(windows)]
mod signature;

/// Where the releases are.
const REPO: &str = "exori90/hidra";
const MAX_SIZE: u64 = 100 << 20;

#[derive(serde::Deserialize)]
struct Release {
    tag_name: String,
    assets: Vec<Asset>,
}

#[derive(serde::Deserialize)]
struct Asset {
    name: String,
    size: u64,
    browser_download_url: String,
}

/// What to download.
fn asset_name(v: Version) -> String {
    let version = updates::version_text(v);
    if cfg!(windows) {
        file_name(v)
    } else if cfg!(target_os = "macos") {
        format!("hidra-{version}-macos.dmg")
    } else {
        format!("hidra_{version}_amd64.deb")
    }
}

/// The installer to download, if this release is newer than `current`.
fn newer(release: &Release, current: Version) -> Result<Option<(Version, &Asset)>, String> {
    let v = parse_version(&release.tag_name).ok_or_else(|| format!("odd version {:?}", release.tag_name))?;
    if v <= current {
        return Ok(None);
    }
    let name = asset_name(v);
    let asset = release.assets.iter().find(|a| a.name == name).ok_or_else(|| format!("{name} is missing from the release"))?;
    if asset.size > MAX_SIZE || !asset.browser_download_url.starts_with("https://github.com/") {
        return Err(format!("{name} doesn't look right"));
    }
    Ok(Some((v, asset)))
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    #[cfg(windows)]
    let provider = TlsProvider::NativeTls;
    #[cfg(not(windows))]
    let provider = TlsProvider::Rustls;
    let tls = TlsConfig::builder().provider(provider).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent("hidra")
        .timeout_connect(Some(Duration::from_secs(20)))
        .timeout_global(Some(Duration::from_secs(600)))
        .build()
        .into()
}

/// Look for a newer version and download it. Returns the version that is ready
/// to install, or `None` if this is the newest.
pub fn check() -> Result<Option<Version>, String> {
    let dir = updates::dir();
    for (v, path) in updates::installers(&dir) {
        if v <= updates::current() {
            let _ = std::fs::remove_file(path);
        }
    }
    let agent = agent();
    let url = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let mut response = match agent.get(&url).header("Accept", "application/vnd.github+json").call() {
        Ok(r) => r,
        Err(ureq::Error::StatusCode(404)) => return Ok(None), // no release yet
        Err(e) => return Err(format!("cannot look for updates: {e}")),
    };
    let body = response.body_mut().with_config().limit(1 << 20).read_to_string().map_err(|e| e.to_string())?;
    let release: Release = serde_json::from_str(&body).map_err(|e| e.to_string())?;
    let Some((v, asset)) = newer(&release, updates::current())? else { return Ok(None) };
    keep(&agent, v, asset, &dir).map(|()| Some(v))
}

#[cfg(not(windows))]
fn keep(_: &ureq::Agent, v: Version, _: &Asset, dir: &std::path::Path) -> Result<(), String> {
    std::fs::create_dir_all(dir).and_then(|()| std::fs::write(dir.join(file_name(v)), "")).map_err(|e| e.to_string())
}

/// Download the installer, unless it is there already.
#[cfg(windows)]
fn keep(agent: &ureq::Agent, v: Version, asset: &Asset, dir: &Path) -> Result<(), String> {
    let path = dir.join(file_name(v));
    if verify(&path, true).is_ok_and(|found| found == v) {
        return Ok(()); // downloaded before
    }
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let part = path.with_extension("part");
    let result = download(agent, asset, &part).and_then(|()| match verify(&part, true)? {
        found if found == v => std::fs::rename(&part, &path).map_err(|e| e.to_string()),
        found => Err(format!("the installer says it is {}", updates::version_text(found))),
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result
}

#[cfg(windows)]
fn download(agent: &ureq::Agent, asset: &Asset, to: &Path) -> Result<(), String> {
    let mut response = agent.get(&asset.browser_download_url).call().map_err(|e| format!("download failed: {e}"))?;
    let mut body = response.body_mut().as_reader().take(MAX_SIZE);
    let mut file = std::fs::File::create(to).map_err(|e| e.to_string())?;
    let n = std::io::copy(&mut body, &mut file).map_err(|e| format!("download failed: {e}"))?;
    file.flush().map_err(|e| e.to_string())?;
    if n == asset.size { Ok(()) } else { Err("the download was cut short".into()) }
}

/// The version of a genuine installer; an error for anything else.
/// `online` also asks whether the certificate was revoked.
#[cfg(windows)]
fn verify(path: &Path, online: bool) -> Result<Version, String> {
    signature::Installer::open(path, online).map(|i| i.version)
}

/// Start the downloaded update. Windows asks for administrator rights; the
/// installer then closes the app and starts the new version.
#[cfg(windows)]
pub fn install() -> Result<(), String> {
    let (_, path): (_, PathBuf) = updates::pending(&updates::dir()).ok_or("there is no update to install")?;
    let installer = signature::Installer::open(&path, false).inspect_err(|_| drop(std::fs::remove_file(&path)))?;
    if installer.version <= updates::current() {
        return Err("the downloaded version isn't newer".into());
    }
    installer.start()
}

/// Show the page of the new version, where its packages are.
#[cfg(not(windows))]
pub fn install() -> Result<(), String> {
    let (v, _) = updates::pending(&updates::dir()).ok_or("there is no update to install")?;
    hidra_config::window::open(&format!("https://github.com/{REPO}/releases/tag/v{}", updates::version_text(v)), "")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn release(tag: &str, name: &str, url: &str) -> Release {
        let json = format!(r#"{{"tag_name":"{tag}","other":1,"assets":[{{"name":"{name}","size":5,"browser_download_url":"{url}"}}]}}"#);
        serde_json::from_str(&json).unwrap()
    }

    #[test]
    fn picks_only_a_newer_release_with_our_installer() {
        const URL: &str = "https://github.com/x/y/releases/download/v1.2.0/file";
        let name = asset_name((1, 2, 0));
        let good = release("v1.2.0", &name, URL);
        assert_eq!(newer(&good, (1, 1, 9)).unwrap().unwrap().0, (1, 2, 0));
        assert!(newer(&good, (1, 2, 0)).unwrap().is_none());
        assert!(newer(&good, (2, 0, 0)).unwrap().is_none());
        assert!(newer(&release("v1.2.0", "other.exe", URL), (1, 0, 0)).is_err());
        assert!(newer(&release("latest", "other.exe", URL), (1, 0, 0)).is_err());
        assert!(newer(&release("v1.2.0", &name, "http://example.com/a"), (1, 0, 0)).is_err());
    }
}
