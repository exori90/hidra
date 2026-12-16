//! Updates from GitHub releases. Runs in the settings program, which has only
//! the user's normal rights, never in the tray app.
//!
//! Nothing that comes over the network is trusted by itself. An installer is
//! kept, and later started, only if Windows accepts its signature, the signer
//! is us, and the signed file says it is this app in a newer version.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use corsair_config::updates::{self, file_name, parse_version, Version};

#[cfg(windows)]
mod signature;

/// The public repository that holds only the installers.
const REPO: &str = "exori90/corsair-tray-releases";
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

/// The installer to download, if this release is newer than `current`.
fn newer(release: &Release, current: Version) -> Result<Option<(Version, &Asset)>, String> {
    let v = parse_version(&release.tag_name).ok_or_else(|| format!("odd version {:?}", release.tag_name))?;
    if v <= current {
        return Ok(None);
    }
    let name = file_name(v);
    let asset = release.assets.iter().find(|a| a.name == name).ok_or_else(|| format!("{name} is missing from the release"))?;
    if asset.size > MAX_SIZE || !asset.browser_download_url.starts_with("https://github.com/") {
        return Err(format!("{name} doesn't look right"));
    }
    Ok(Some((v, asset)))
}

fn agent() -> ureq::Agent {
    use ureq::tls::{RootCerts, TlsConfig, TlsProvider};
    let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
    ureq::Agent::config_builder()
        .tls_config(tls)
        .https_only(true)
        .user_agent("corsair-tray")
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

    let path = dir.join(file_name(v));
    if verify(&path, true).is_ok_and(|found| found == v) {
        return Ok(Some(v)); // downloaded before
    }
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let part = path.with_extension("part");
    let result = download(&agent, asset, &part).and_then(|()| match verify(&part, true)? {
        found if found == v => std::fs::rename(&part, &path).map_err(|e| e.to_string()),
        found => Err(format!("the installer says it is {}", updates::version_text(found))),
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&part);
    }
    result.map(|()| Some(v))
}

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

#[cfg(not(windows))]
fn verify(_: &Path, _: bool) -> Result<Version, String> {
    Err("not supported on this system".into())
}

#[cfg(not(windows))]
pub fn install() -> Result<(), String> {
    Err("not supported on this system".into())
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
        const URL: &str = "https://github.com/x/y/releases/download/v1.2.0/corsair-tray-setup-1.2.0.exe";
        let good = release("v1.2.0", "corsair-tray-setup-1.2.0.exe", URL);
        assert_eq!(newer(&good, (1, 1, 9)).unwrap().unwrap().0, (1, 2, 0));
        assert!(newer(&good, (1, 2, 0)).unwrap().is_none());
        assert!(newer(&good, (2, 0, 0)).unwrap().is_none());
        assert!(newer(&release("v1.2.0", "other.exe", URL), (1, 0, 0)).is_err());
        assert!(newer(&release("latest", "other.exe", URL), (1, 0, 0)).is_err());
        assert!(newer(&release("v1.2.0", "corsair-tray-setup-1.2.0.exe", "http://example.com/a"), (1, 0, 0)).is_err());
    }
}
