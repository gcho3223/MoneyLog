use serde::{Deserialize, Serialize};
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const RELEASES_URL: &str = "https://api.github.com/repos/gcho3223/MoneyLog/releases/latest";
const DOWNLOAD_PREFIX: &str = "https://github.com/gcho3223/MoneyLog/releases/download/";
const USER_AGENT: &str = "MoneyLog-Updater";

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateInfo {
    pub current: String,
    pub latest: String,
    pub available: bool,
    pub notes: String,
    pub download_url: String,
    pub file_name: String,
}

#[derive(Deserialize)]
struct GithubRelease {
    tag_name: String,
    body: Option<String>,
    assets: Vec<GithubAsset>,
}

#[derive(Clone, Deserialize)]
struct GithubAsset {
    name: String,
    browser_download_url: String,
}

pub fn current_version() -> String {
    env!("CARGO_PKG_VERSION").to_string()
}

pub fn check_update() -> Result<UpdateInfo, String> {
    let current = current_version();
    let release = fetch_latest_release()?;
    let latest = normalize_version(&release.tag_name);
    if latest.is_empty() {
        return Err("The latest release has no version number.".into());
    }
    let asset = pick_windows_installer(&release.assets)?;
    Ok(UpdateInfo {
        available: is_newer(&latest, &current),
        current,
        latest,
        notes: release.body.unwrap_or_default(),
        download_url: asset.browser_download_url,
        file_name: asset.name,
    })
}

pub fn install_update(download_url: &str, file_name: &str) -> Result<PathBuf, String> {
    if !allowed_download_url(download_url) {
        return Err("The update download address is not allowed.".into());
    }
    if !allowed_file_name(file_name) {
        return Err("The update file name is not allowed.".into());
    }
    let dest = std::env::temp_dir().join(file_name);
    download_file(download_url, &dest)?;
    launch_installer(&dest)?;
    Ok(dest)
}

fn fetch_latest_release() -> Result<GithubRelease, String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(30))
        .user_agent(USER_AGENT)
        .build();
    let response = agent
        .get(RELEASES_URL)
        .set("Accept", "application/vnd.github+json")
        .call()
        .map_err(|error| format!("Could not check GitHub for updates. {error}"))?;
    response
        .into_json::<GithubRelease>()
        .map_err(|error| format!("Could not read the latest release. {error}"))
}

fn pick_windows_installer(assets: &[GithubAsset]) -> Result<GithubAsset, String> {
    assets
        .iter()
        .find(|asset| allowed_file_name(&asset.name) && allowed_download_url(&asset.browser_download_url))
        .cloned()
        .ok_or_else(|| "The latest release has no Windows installer.".to_string())
}

fn download_file(url: &str, dest: &Path) -> Result<(), String> {
    let agent = ureq::AgentBuilder::new()
        .timeout(Duration::from_secs(180))
        .user_agent(USER_AGENT)
        .build();
    let response = agent
        .get(url)
        .call()
        .map_err(|error| format!("Could not download the update. {error}"))?;
    let mut reader = response.into_reader();
    let mut file = File::create(dest).map_err(|error| format!("Could not save the update. {error}"))?;
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let read = reader
            .read(&mut buffer)
            .map_err(|error| format!("Could not download the update. {error}"))?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read])
            .map_err(|error| format!("Could not save the update. {error}"))?;
    }
    file.flush()
        .map_err(|error| format!("Could not save the update. {error}"))?;
    let size = dest.metadata().map(|meta| meta.len()).unwrap_or(0);
    if size < 1024 {
        let _ = std::fs::remove_file(dest);
        return Err("The downloaded update file is too small.".into());
    }
    Ok(())
}

fn launch_installer(path: &Path) -> Result<(), String> {
    Command::new(path)
        .args(["/UPDATE", "/P", "/R"])
        .spawn()
        .map_err(|error| format!("Could not start the installer. {error}"))?;
    Ok(())
}

fn allowed_download_url(url: &str) -> bool {
    url.starts_with(DOWNLOAD_PREFIX) && url.ends_with("_x64-setup.exe") && !url.contains("..")
}

fn allowed_file_name(name: &str) -> bool {
    name.starts_with("MoneyLog_")
        && name.ends_with("_x64-setup.exe")
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

pub fn normalize_version(value: &str) -> String {
    value.trim().trim_start_matches(['v', 'V']).to_string()
}

pub fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some(latest), Some(current)) => latest > current,
        _ => false,
    }
}

fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let cleaned = normalize_version(value);
    let mut parts = cleaned.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_versions() {
        assert!(is_newer("1.0.2", "1.0.1"));
        assert!(is_newer("v1.0.2", "1.0.1"));
        assert!(!is_newer("1.0.1", "1.0.1"));
        assert!(!is_newer("1.0.0", "1.0.1"));
        assert_eq!(normalize_version("v1.0.2"), "1.0.2");
    }

    #[test]
    fn accepts_only_moneylog_windows_installers() {
        assert!(allowed_file_name("MoneyLog_1.0.2_x64-setup.exe"));
        assert!(!allowed_file_name("other_1.0.2_x64-setup.exe"));
        assert!(allowed_download_url(
            "https://github.com/gcho3223/MoneyLog/releases/download/v1.0.2/MoneyLog_1.0.2_x64-setup.exe"
        ));
        assert!(!allowed_download_url("https://example.com/MoneyLog_1.0.2_x64-setup.exe"));
    }
}
