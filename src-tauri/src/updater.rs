//! Built-in Windows auto-updater backed by GitHub Releases and SHA-256 verification.
//!
//! - Detects whether the app was installed via NSIS installer (`uninstall.exe` beside exe)
//!   or is running as a standalone/portable executable.
//! - Fetches latest stable release from GitHub Releases API (strict HTTPS GitHub host allowlist).
//! - Downloads `SHA256SUMS.txt` and verifies the downloaded installer/zip SHA-256 before applying.
//! - Portable / standalone: atomically swaps running `.exe` -> `.exe.old`, writes new `.exe`,
//!   releases single-instance mutex, and restarts automatically.
//! - NSIS installer: verifies `setup-x64.exe`, launches it, and signals clean exit.

use anyhow::{anyhow, Context, Result};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fmt;
use std::fs;
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Once;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tracing::{debug, info, warn};

pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/Holorigg/open-arctis-companion/releases/latest";
pub const RELEASES_PAGE_URL: &str =
    "https://github.com/Holorigg/open-arctis-companion/releases/latest";
pub const AUTO_CHECK_INTERVAL_SECS: u64 = 24 * 60 * 60;

const MAX_API_BYTES: u64 = 2 * 1024 * 1024;
const MAX_CHECKSUM_BYTES: u64 = 512 * 1024;
const MAX_ASSET_BYTES: u64 = 128 * 1024 * 1024;
const ALLOWED_HOSTS: [&str; 5] = [
    "github.com",
    "api.github.com",
    "objects.githubusercontent.com",
    "release-assets.githubusercontent.com",
    "github-releases.githubusercontent.com",
];

static RUSTLS_INIT: Once = Once::new();

#[allow(deprecated)]
fn ensure_rustls_provider() {
    RUSTLS_INIT.call_once(|| {
        let _ = rustls::crypto::ring::default_provider().install_default();
    });
}

fn http_agent() -> ureq::Agent {
    ensure_rustls_provider();
    let cfg = ureq::Agent::config_builder()
        .timeout_global(Some(Duration::from_secs(60)))
        .timeout_connect(Some(Duration::from_secs(12)))
        .max_redirects(8)
        .user_agent(format!(
            "OpenArctisCompanion/{} (Windows)",
            env!("CARGO_PKG_VERSION")
        ))
        .build();
    ureq::Agent::new_with_config(cfg)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct SemVer {
    pub major: u32,
    pub minor: u32,
    pub patch: u32,
}

impl SemVer {
    pub fn parse_stable(raw: &str) -> Option<Self> {
        let trimmed = raw
            .trim()
            .strip_prefix('v')
            .or_else(|| raw.trim().strip_prefix('V'))
            .unwrap_or(raw.trim());
        if trimmed.contains('-') || trimmed.contains('+') {
            return None;
        }
        let mut parts = trimmed.split('.');
        let major = parts.next()?.parse::<u32>().ok()?;
        let minor = parts.next()?.parse::<u32>().ok()?;
        let patch = parts.next()?.parse::<u32>().ok()?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }

    pub fn current() -> Self {
        Self::parse_stable(env!("CARGO_PKG_VERSION")).unwrap_or(Self {
            major: 1,
            minor: 0,
            patch: 0,
        })
    }
}

impl fmt::Display for SemVer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum InstallFlavor {
    WindowsNsis,
    WindowsPortable,
}

impl InstallFlavor {
    pub fn detect() -> Self {
        if let Ok(exe) = std::env::current_exe() {
            if let Some(dir) = exe.parent() {
                if dir.join("uninstall.exe").exists() {
                    return Self::WindowsNsis;
                }
            }
        }
        Self::WindowsPortable
    }

    pub fn expected_asset_name(self, version: SemVer) -> String {
        match self {
            Self::WindowsNsis => format!("Open-Arctis-Companion-{version}-setup-x64.exe"),
            Self::WindowsPortable => format!("Open-Arctis-Companion-{version}-portable-x64.zip"),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateCheckResultDto {
    pub current_version: String,
    pub latest_version: String,
    pub update_available: bool,
    pub release_url: String,
    pub release_notes: String,
    pub install_flavor: InstallFlavor,
    pub asset_name: Option<String>,
    pub asset_url: Option<String>,
    pub asset_size: Option<u64>,
    pub checksum_url: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UpdateProgressDto {
    pub stage: String, // "checksum" | "downloading" | "verifying" | "installing"
    pub downloaded_bytes: u64,
    pub total_bytes: Option<u64>,
}

#[derive(Debug, Deserialize)]
struct GhRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
    #[serde(default)]
    body: String,
    #[serde(default)]
    assets: Vec<GhAsset>,
}

#[derive(Debug, Deserialize)]
struct GhAsset {
    name: String,
    browser_download_url: String,
    size: u64,
}

pub fn now_epoch_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

pub fn should_auto_check(last_check_epoch: u64, now_secs: u64) -> bool {
    last_check_epoch == 0 || now_secs.saturating_sub(last_check_epoch) >= AUTO_CHECK_INTERVAL_SECS
}

pub fn is_allowed_github_url(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let host_port = rest.split('/').next().unwrap_or("");
    if host_port.is_empty() || host_port.contains('@') {
        return false;
    }
    let host = host_port.split(':').next().unwrap_or("");
    ALLOWED_HOSTS
        .iter()
        .any(|allowed| host.eq_ignore_ascii_case(allowed))
}

pub fn parse_sha256sums(content: &str, asset_name: &str) -> Option<String> {
    for raw_line in content.lines() {
        let line = raw_line.trim().trim_start_matches('\u{feff}');
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut parts = line.splitn(2, char::is_whitespace);
        let hash = parts.next()?.trim();
        let rest = parts.next()?.trim();
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            continue;
        }
        let file = rest
            .trim_start_matches('*')
            .trim_start_matches("./")
            .trim_start_matches(".\\");
        if file == asset_name {
            return Some(hash.to_ascii_lowercase());
        }
    }
    None
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Remove leftover `.exe.old` from a previous portable self-update.
pub fn cleanup_old_executable() {
    if let Ok(exe) = std::env::current_exe() {
        let old = old_exe_path(&exe);
        if old.exists() {
            if let Err(e) = fs::remove_file(&old) {
                debug!("Could not remove old exe {}: {e}", old.display());
            } else {
                info!("Cleaned up previous executable {}", old.display());
            }
        }
    }
}

fn old_exe_path(exe: &Path) -> PathBuf {
    let mut os = exe.as_os_str().to_os_string();
    os.push(".old");
    PathBuf::from(os)
}

/// Check GitHub Releases for a newer stable release.
pub fn check_for_updates() -> Result<UpdateCheckResultDto> {
    let current = SemVer::current();
    let flavor = InstallFlavor::detect();

    let agent = http_agent();
    let mut resp = agent
        .get(RELEASES_API_URL)
        .header("Accept", "application/vnd.github+json")
        .call()
        .context("Failed to reach GitHub Releases API")?;

    let mut body = Vec::new();
    resp.body_mut()
        .as_reader()
        .take(MAX_API_BYTES)
        .read_to_end(&mut body)
        .context("Failed to read GitHub Releases response")?;

    let rel: GhRelease =
        serde_json::from_slice(&body).context("Invalid JSON from GitHub Releases API")?;

    if rel.draft || rel.prerelease {
        return Ok(UpdateCheckResultDto {
            current_version: current.to_string(),
            latest_version: current.to_string(),
            update_available: false,
            release_url: RELEASES_PAGE_URL.into(),
            release_notes: String::new(),
            install_flavor: flavor,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            checksum_url: None,
        });
    }

    let Some(latest) = SemVer::parse_stable(&rel.tag_name) else {
        return Ok(UpdateCheckResultDto {
            current_version: current.to_string(),
            latest_version: current.to_string(),
            update_available: false,
            release_url: rel.html_url,
            release_notes: String::new(),
            install_flavor: flavor,
            asset_name: None,
            asset_url: None,
            asset_size: None,
            checksum_url: None,
        });
    };

    let update_available = latest > current;
    let expected_name = flavor.expected_asset_name(latest);
    let asset = rel
        .assets
        .iter()
        .find(|a| a.name == expected_name)
        .or_else(|| {
            // Fallback to portable ZIP if NSIS setup isn't present
            let alt = InstallFlavor::WindowsPortable.expected_asset_name(latest);
            rel.assets.iter().find(|a| a.name == alt)
        });
    let checksum = rel.assets.iter().find(|a| a.name == "SHA256SUMS.txt");

    Ok(UpdateCheckResultDto {
        current_version: current.to_string(),
        latest_version: latest.to_string(),
        update_available,
        release_url: if is_allowed_github_url(&rel.html_url) {
            rel.html_url
        } else {
            RELEASES_PAGE_URL.into()
        },
        release_notes: rel.body,
        install_flavor: flavor,
        asset_name: asset.map(|a| a.name.clone()),
        asset_url: asset.map(|a| a.browser_download_url.clone()),
        asset_size: asset.map(|a| a.size),
        checksum_url: checksum.map(|c| c.browser_download_url.clone()),
    })
}

fn download_bytes<F: FnMut(u64, Option<u64>)>(
    url: &str,
    max_bytes: u64,
    expected_total: Option<u64>,
    mut on_progress: F,
) -> Result<Vec<u8>> {
    if !is_allowed_github_url(url) {
        return Err(anyhow!("Blocked non-GitHub download URL: {url}"));
    }
    let agent = http_agent();
    let mut resp = agent
        .get(url)
        .call()
        .with_context(|| format!("Download failed for {url}"))?;

    let content_len = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok())
        .or(expected_total);

    if let Some(len) = content_len {
        if len > max_bytes {
            return Err(anyhow!("Asset exceeds maximum size limit ({len} bytes)"));
        }
    }

    let mut reader = resp.body_mut().as_reader().take(max_bytes + 1);
    let mut out = Vec::with_capacity(content_len.unwrap_or(65536).min(16 * 1024 * 1024) as usize);
    let mut buf = [0u8; 32768];
    let mut last_emit = 0u64;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buf[..n]);
        if out.len() as u64 > max_bytes {
            return Err(anyhow!("Downloaded file exceeded safety size limit"));
        }
        let downloaded = out.len() as u64;
        if downloaded.saturating_sub(last_emit) >= 65536 {
            last_emit = downloaded;
            on_progress(downloaded, content_len);
        }
    }
    on_progress(out.len() as u64, content_len);
    Ok(out)
}

/// Download, SHA-256 verify, and apply the update.
/// Calls `release_lock` right before spawning the updated executable / installer.
pub fn download_and_install_update<P, R>(
    info: &UpdateCheckResultDto,
    mut on_progress: P,
    release_lock: R,
) -> Result<()>
where
    P: FnMut(UpdateProgressDto),
    R: FnOnce(),
{
    let asset_name = info
        .asset_name
        .as_deref()
        .ok_or_else(|| anyhow!("No compatible Windows release asset found"))?;
    let asset_url = info
        .asset_url
        .as_deref()
        .ok_or_else(|| anyhow!("Missing download URL for release asset"))?;
    let checksum_url = info
        .checksum_url
        .as_deref()
        .ok_or_else(|| anyhow!("Release is missing SHA256SUMS.txt — refusing unverified update"))?;

    // 1. Download SHA256SUMS.txt
    on_progress(UpdateProgressDto {
        stage: "checksum".into(),
        downloaded_bytes: 0,
        total_bytes: None,
    });
    let sums_bytes = download_bytes(checksum_url, MAX_CHECKSUM_BYTES, None, |_, _| {})?;
    let sums_text = String::from_utf8(sums_bytes).context("SHA256SUMS.txt is not valid UTF-8")?;
    let expected_hash = parse_sha256sums(&sums_text, asset_name)
        .ok_or_else(|| anyhow!("No SHA-256 entry found for {asset_name} in SHA256SUMS.txt"))?;

    // 2. Download package
    on_progress(UpdateProgressDto {
        stage: "downloading".into(),
        downloaded_bytes: 0,
        total_bytes: info.asset_size,
    });
    let pkg_bytes = download_bytes(asset_url, MAX_ASSET_BYTES, info.asset_size, |dl, tot| {
        on_progress(UpdateProgressDto {
            stage: "downloading".into(),
            downloaded_bytes: dl,
            total_bytes: tot,
        });
    })?;

    // 3. Verify SHA-256
    on_progress(UpdateProgressDto {
        stage: "verifying".into(),
        downloaded_bytes: pkg_bytes.len() as u64,
        total_bytes: Some(pkg_bytes.len() as u64),
    });
    let actual_hash = sha256_hex(&pkg_bytes);
    if !actual_hash.eq_ignore_ascii_case(&expected_hash) {
        return Err(anyhow!(
            "SHA-256 verification failed! Expected {expected_hash}, got {actual_hash}"
        ));
    }
    info!("SHA-256 verified OK for {asset_name}");

    // 4. Install
    on_progress(UpdateProgressDto {
        stage: "installing".into(),
        downloaded_bytes: pkg_bytes.len() as u64,
        total_bytes: Some(pkg_bytes.len() as u64),
    });

    if asset_name.ends_with(".exe") {
        // NSIS installer path
        let tmp_path = std::env::temp_dir().join(asset_name);
        fs::write(&tmp_path, &pkg_bytes)
            .with_context(|| format!("Failed to write installer to {}", tmp_path.display()))?;
        release_lock();
        Command::new(&tmp_path)
            .spawn()
            .with_context(|| format!("Failed to launch installer {}", tmp_path.display()))?;
        return Ok(());
    }

    if asset_name.ends_with(".zip") {
        // Portable / standalone atomic self-replace on Windows
        let mut archive = zip::ZipArchive::new(Cursor::new(&pkg_bytes))
            .context("Failed to open portable update ZIP")?;
        let mut new_exe_bytes = Vec::new();
        let mut found = false;
        for i in 0..archive.len() {
            let mut file = archive.by_index(i)?;
            let name = file.name().to_ascii_lowercase();
            if name.ends_with(".exe") {
                file.read_to_end(&mut new_exe_bytes)?;
                found = true;
                break;
            }
        }
        if !found || new_exe_bytes.is_empty() {
            return Err(anyhow!("Portable ZIP did not contain an executable"));
        }

        let current_exe = std::env::current_exe().context("Cannot determine current exe path")?;
        let old_exe = old_exe_path(&current_exe);
        let staged_exe = current_exe.with_extension("exe.new");

        {
            let mut f = fs::File::create(&staged_exe).with_context(|| {
                format!("Cannot write update next to {}", current_exe.display())
            })?;
            f.write_all(&new_exe_bytes)?;
            f.sync_all()?;
        }

        let _ = fs::remove_file(&old_exe);
        fs::rename(&current_exe, &old_exe).with_context(|| {
            let _ = fs::remove_file(&staged_exe);
            "Failed to move current executable aside"
        })?;
        if let Err(e) = fs::rename(&staged_exe, &current_exe) {
            let _ = fs::rename(&old_exe, &current_exe);
            warn!("Rollback executed after rename error: {e}");
            return Err(anyhow!("Failed to move updated executable into place: {e}"));
        }

        release_lock();
        Command::new(&current_exe)
            .spawn()
            .with_context(|| format!("Failed to relaunch {}", current_exe.display()))?;
        return Ok(());
    }

    Err(anyhow!("Unsupported update package format: {asset_name}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_semver_and_compares() {
        let v100 = SemVer::parse_stable("v1.0.0").unwrap();
        let v101 = SemVer::parse_stable("1.0.1").unwrap();
        assert!(v101 > v100);
        assert!(SemVer::parse_stable("v1.1.0-beta.1").is_none());
    }

    #[test]
    fn validates_github_hosts_and_sha256sums() {
        assert!(is_allowed_github_url(
            "https://github.com/Holorigg/open-arctis-companion/releases/latest"
        ));
        assert!(is_allowed_github_url(
            "https://objects.githubusercontent.com/foo/bar.zip"
        ));
        assert!(!is_allowed_github_url("http://github.com/insecure"));
        assert!(!is_allowed_github_url("https://evil.com/github.com/bar.zip"));

        let sums = "69b6aaca25b974aa3fcec870ebbc561cfbf38a5af69233f5761bc1fc1f89395f  Open-Arctis-Companion-1.0.0-portable-x64.zip\n";
        assert_eq!(
            parse_sha256sums(sums, "Open-Arctis-Companion-1.0.0-portable-x64.zip").as_deref(),
            Some("69b6aaca25b974aa3fcec870ebbc561cfbf38a5af69233f5761bc1fc1f89395f")
        );
        assert_eq!(
            sha256_hex(b"hello"),
            "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824"
        );
    }
}
