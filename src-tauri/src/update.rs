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
    let asset = pick_installer(&release.assets)?;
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

fn pick_installer(assets: &[GithubAsset]) -> Result<GithubAsset, String> {
    for suffix in installer_suffixes() {
        if let Some(asset) = assets.iter().find(|asset| {
            asset.name.starts_with("MoneyLog_")
                && asset.name.ends_with(suffix)
                && allowed_file_name(&asset.name)
                && allowed_download_url(&asset.browser_download_url)
        }) {
            return Ok(asset.clone());
        }
    }
    Err(missing_installer_message().into())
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

#[cfg(target_os = "windows")]
fn launch_installer(path: &Path) -> Result<(), String> {
    Command::new(path)
        .args(["/UPDATE", "/P", "/R"])
        .spawn()
        .map_err(|error| format!("Could not start the installer. {error}"))?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn launch_installer(path: &Path) -> Result<(), String> {
    let bundle = current_app_bundle()?;
    ensure_bundle_writable(&bundle)?;
    let script = std::env::temp_dir().join("moneylog-update.sh");
    std::fs::write(&script, MAC_UPDATE_SCRIPT)
        .map_err(|error| format!("Could not prepare the Mac updater. {error}"))?;
    Command::new("bash")
        .arg(&script)
        .arg(std::process::id().to_string())
        .arg(path)
        .arg(&bundle)
        .spawn()
        .map_err(|error| format!("Could not start the Mac updater. {error}"))?;
    Ok(())
}

#[cfg(not(any(target_os = "windows", target_os = "macos")))]
fn launch_installer(_path: &Path) -> Result<(), String> {
    Err("Updates are supported on Windows and Mac.".into())
}

#[cfg(target_os = "macos")]
const MAC_UPDATE_SCRIPT: &str = r#"#!/bin/bash
set -euo pipefail
pid="$1"
dmg="$2"
dest="$3"
log="${TMPDIR:-/tmp}/moneylog-update.log"
exec >>"$log" 2>&1
echo "Waiting for MoneyLog $pid to quit"
for _ in $(seq 1 50); do
  if ! kill -0 "$pid" 2>/dev/null; then
    break
  fi
  sleep 0.2
done
mount="$(mktemp -d "${TMPDIR:-/tmp}/moneylog-update.XXXXXX")"
cleanup() {
  hdiutil detach "$mount" -quiet >/dev/null 2>&1 || true
  rmdir "$mount" >/dev/null 2>&1 || true
}
trap cleanup EXIT
hdiutil attach -nobrowse -mountpoint "$mount" "$dmg"
src="$(find "$mount" -maxdepth 2 -name 'MoneyLog.app' -type d | head -n 1)"
if [[ -z "$src" ]]; then
  echo "MoneyLog.app was not found in the disk image."
  exit 1
fi
rm -rf "$dest"
ditto "$src" "$dest"
xattr -dr com.apple.quarantine "$dest" >/dev/null 2>&1 || true
open "$dest"
echo "Updated $dest"
"#;

#[cfg(target_os = "macos")]
fn current_app_bundle() -> Result<PathBuf, String> {
    let exe = std::env::current_exe().map_err(|error| format!("Could not find the running app. {error}"))?;
    let bundle = exe
        .parent()
        .and_then(|path| path.parent())
        .and_then(|path| path.parent())
        .ok_or_else(|| "Could not find the MoneyLog app bundle.".to_string())?;
    if bundle.extension().and_then(|value| value.to_str()) != Some("app") {
        return Err("Updates can be installed from the MoneyLog app.".into());
    }
    Ok(bundle.to_path_buf())
}

#[cfg(target_os = "macos")]
fn ensure_bundle_writable(bundle: &Path) -> Result<(), String> {
    let parent = bundle
        .parent()
        .ok_or_else(|| "Could not find the folder that contains MoneyLog.".to_string())?;
    let probe = parent.join(".moneylog-update-write-test");
    std::fs::write(&probe, b"ok").map_err(|_| {
        "MoneyLog cannot replace the current app. Move MoneyLog.app to a folder you can edit, such as Applications or Desktop, then try Update again.".to_string()
    })?;
    let _ = std::fs::remove_file(probe);
    Ok(())
}

fn allowed_download_url(url: &str) -> bool {
    url.starts_with(DOWNLOAD_PREFIX) && installer_suffixes().iter().any(|suffix| url.ends_with(suffix)) && !url.contains("..")
}

fn allowed_file_name(name: &str) -> bool {
    name.starts_with("MoneyLog_")
        && installer_suffixes().iter().any(|suffix| name.ends_with(suffix))
        && name
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-'))
}

fn installer_suffixes() -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        &["_x64-setup.exe"]
    }
    #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
    {
        &["_aarch64.dmg", "_universal.dmg"]
    }
    #[cfg(all(target_os = "macos", target_arch = "x86_64"))]
    {
        &["_x64.dmg", "_universal.dmg"]
    }
    #[cfg(not(any(
        target_os = "windows",
        all(target_os = "macos", target_arch = "aarch64"),
        all(target_os = "macos", target_arch = "x86_64")
    )))]
    {
        &[]
    }
}

fn missing_installer_message() -> &'static str {
    #[cfg(target_os = "windows")]
    {
        "The latest release has no Windows installer."
    }
    #[cfg(target_os = "macos")]
    {
        "The latest release has no Mac installer."
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos")))]
    {
        "The latest release has no installer for this computer."
    }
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
        assert!(is_newer("1.0.3", "1.0.2"));
        assert!(is_newer("v1.0.3", "1.0.2"));
        assert!(!is_newer("1.0.2", "1.0.2"));
        assert!(!is_newer("1.0.1", "1.0.2"));
        assert_eq!(normalize_version("v1.0.3"), "1.0.3");
    }

    #[test]
    fn accepts_only_installers_for_this_computer() {
        #[cfg(target_os = "windows")]
        {
            assert!(allowed_file_name("MoneyLog_1.0.3_x64-setup.exe"));
            assert!(!allowed_file_name("MoneyLog_1.0.3_aarch64.dmg"));
            assert!(!allowed_file_name("other_1.0.3_x64-setup.exe"));
            assert!(allowed_download_url(
                "https://github.com/gcho3223/MoneyLog/releases/download/v1.0.3/MoneyLog_1.0.3_x64-setup.exe"
            ));
            assert!(!allowed_download_url(
                "https://github.com/gcho3223/MoneyLog/releases/download/v1.0.3/MoneyLog_1.0.3_aarch64.dmg"
            ));
        }
        #[cfg(all(target_os = "macos", target_arch = "aarch64"))]
        {
            assert!(allowed_file_name("MoneyLog_1.0.3_aarch64.dmg"));
            assert!(allowed_file_name("MoneyLog_1.0.3_universal.dmg"));
            assert!(!allowed_file_name("MoneyLog_1.0.3_x64-setup.exe"));
            assert!(!allowed_file_name("other_1.0.3_aarch64.dmg"));
            assert!(allowed_download_url(
                "https://github.com/gcho3223/MoneyLog/releases/download/v1.0.3/MoneyLog_1.0.3_aarch64.dmg"
            ));
            assert!(!allowed_download_url(
                "https://github.com/gcho3223/MoneyLog/releases/download/v1.0.3/MoneyLog_1.0.3_x64-setup.exe"
            ));
        }
        assert!(!allowed_download_url("https://example.com/MoneyLog_1.0.3_x64-setup.exe"));
    }
}
