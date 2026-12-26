//! Application update checks, signed downloads and in-place installation from
//! the OpenScrcpy GitHub releases.
//!
//! Release artifacts (and their `.sig` sidecars) are verified with Minisign
//! before the current AppImage/executable is replaced. The public key is
//! embedded here and checked against `packaging/updater.pub`.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use base64::Engine as _;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};

use crate::binaries::compare_versions;
use crate::http::http_client;

pub const RELEASES_LATEST_URL: &str =
    "https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest";
const RELEASES_API_URL: &str =
    "https://api.github.com/repos/yanhenrique-dev/OpenScrcpy/releases/latest";
const RELEASES_PAGE_PREFIX: &str = "https://github.com/yanhenrique-dev/OpenScrcpy/releases/";
const RELEASE_ASSET_PREFIX: &str =
    "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/";
const GITHUB_API_ACCEPT: &str = "application/vnd.github+json";
const GITHUB_API_VERSION: &str = "2022-11-28";
const MAX_SIGNATURE_BYTES: usize = 16 * 1024;
/// Same Minisign public key published in `packaging/updater.pub` (base64 of
/// the `minisign.pub` text).
const APP_UPDATE_PUBKEY_B64: &str = "dW50cnVzdGVkIGNvbW1lbnQ6IG1pbmlzaWduIHB1YmxpYyBrZXk6IDk1RTJBQjgzQjIyMDBCMUMKUldRY0N5Q3lnNnZpbFo5SjIvM3BZKytLanVSTmdLcjhES3RMb3NNWGZoZjBpQ0FnaUhwTUh4aHYK";
const MAX_UPDATE_BYTES: usize = 512 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppUpdate {
    pub latest: String,
    pub notes: String,
    pub url: String,
    #[serde(default)]
    pub download_url: Option<String>,
    #[serde(default)]
    pub signature: Option<String>,
    #[serde(default)]
    pub asset_name: Option<String>,
}

impl AppUpdate {
    pub fn is_installable(&self) -> bool {
        self.download_url.is_some() && self.signature.is_some()
    }
}

fn base64_to_string(row: &str) -> Result<String, String> {
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(row.trim())
        .map_err(|error| format!("Invalid base64 in update metadata: {error}"))?;
    String::from_utf8(bytes).map_err(|error| format!("Invalid UTF-8 in update metadata: {error}"))
}

fn trusted_release_asset_url(url: &str) -> bool {
    crate::http::is_trusted_github_url(url) && url.starts_with(RELEASE_ASSET_PREFIX)
}

fn asset_name_and_url(asset: &serde_json::Value) -> Option<(String, String)> {
    let name = asset.get("name").and_then(serde_json::Value::as_str)?;
    let url = asset
        .get("browser_download_url")
        .and_then(serde_json::Value::as_str)?;
    let matches_name = url
        .rsplit('/')
        .next()
        .is_some_and(|segment| segment == name);
    if !matches_name || !trusted_release_asset_url(url) {
        return None;
    }
    Some((name.to_string(), url.to_string()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SelectedAsset {
    name: String,
    url: String,
    /// Only the Linux AppImage is replaced in place; other platforms open the
    /// direct package download for the user to install manually.
    installable: bool,
}

fn find_named_asset(assets: &[serde_json::Value], suffixes: &[&str]) -> Option<(String, String)> {
    for suffix in suffixes {
        if let Some(found) = assets.iter().find_map(|asset| {
            let (name, url) = asset_name_and_url(asset)?;
            if name.starts_with("OpenScrcpy_") && name.to_ascii_lowercase().ends_with(suffix) {
                Some((name, url))
            } else {
                None
            }
        }) {
            return Some(found);
        }
    }
    None
}

fn find_appimage_asset(
    assets: &[serde_json::Value],
    os: &str,
    arch: &str,
) -> Option<(String, String)> {
    if os != "linux" {
        return None;
    }
    let markers: &[&str] = match arch {
        "x86_64" | "amd64" => &["amd64", "x86_64", "x64"],
        "aarch64" | "arm64" => &["aarch64", "arm64"],
        _ => return None,
    };
    assets.iter().find_map(|asset| {
        let (name, url) = asset_name_and_url(asset)?;
        if !name.starts_with("OpenScrcpy_") || !name.ends_with(".AppImage") {
            return None;
        }
        let lower = name.to_ascii_lowercase();
        if !markers.iter().any(|marker| lower.contains(marker)) {
            return None;
        }
        Some((name, url))
    })
}

fn select_release_asset(
    assets: &[serde_json::Value],
    os: &str,
    arch: &str,
) -> Option<SelectedAsset> {
    match os {
        "linux" => find_appimage_asset(assets, os, arch).map(|(name, url)| SelectedAsset {
            name,
            url,
            installable: true,
        }),
        "macos" => find_named_asset(assets, &["_macos-universal.dmg", "_macos-universal.zip"]).map(
            |(name, url)| SelectedAsset {
                name,
                url,
                installable: false,
            },
        ),
        "windows" if matches!(arch, "x86_64" | "amd64" | "x64") => {
            find_named_asset(assets, &["_windows-x64-setup.exe", "_windows-x64.zip"]).map(
                |(name, url)| SelectedAsset {
                    name,
                    url,
                    installable: false,
                },
            )
        }
        _ => None,
    }
}

fn normalize_release_version(tag: &str) -> Result<String, String> {
    let trimmed = tag.trim();
    let version = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    let valid = !version.is_empty()
        && version.chars().next().is_some_and(|c| c.is_ascii_digit())
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'));
    if !valid {
        return Err(format!(
            "Release feed returned an invalid version tag: {tag:?}"
        ));
    }
    Ok(version.to_string())
}

async fn fetch_release_signature(
    client: &reqwest::Client,
    assets: &[serde_json::Value],
    asset_name: &str,
) -> Option<String> {
    let sig_name = format!("{asset_name}.sig");
    let (_, sig_url) = assets.iter().find_map(|asset| {
        let (name, url) = asset_name_and_url(asset)?;
        if name == sig_name {
            Some((name, url))
        } else {
            None
        }
    })?;
    let mut response = client
        .get(sig_url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .ok()?;
    if !response.status().is_success()
        || response
            .content_length()
            .is_some_and(|length| length > MAX_SIGNATURE_BYTES as u64)
    {
        return None;
    }
    let mut bytes = Vec::new();
    loop {
        let chunk = response.chunk().await.ok()?;
        let Some(chunk) = chunk else { break };
        if bytes.len().saturating_add(chunk.len()) > MAX_SIGNATURE_BYTES {
            return None;
        }
        bytes.extend_from_slice(&chunk);
    }
    let text = String::from_utf8(bytes).ok()?.trim().to_string();
    if text.is_empty() { None } else { Some(text) }
}

fn release_api_error(status: u16) -> (bool, String) {
    let retryable = status >= 500 || status == 429;
    let message = if status == 403 || status == 429 {
        format!("GitHub release API rate limit or access denied (HTTP {status})")
    } else {
        format!("Release API returned HTTP {status}")
    };
    (retryable, message)
}

async fn fetch_latest_release(client: &reqwest::Client) -> Result<serde_json::Value, String> {
    const ATTEMPTS: usize = 2;
    let mut last_error = String::new();
    for attempt in 0..ATTEMPTS {
        match client
            .get(RELEASES_API_URL)
            .header(reqwest::header::ACCEPT, GITHUB_API_ACCEPT)
            .header("X-GitHub-Api-Version", GITHUB_API_VERSION)
            .timeout(Duration::from_secs(15))
            .send()
            .await
        {
            Ok(response) => {
                let status = response.status();
                if status.is_success() {
                    return response.json().await.map_err(|error| error.to_string());
                }
                let (retryable, message) = release_api_error(status.as_u16());
                last_error = message;
                if !retryable {
                    break;
                }
            }
            Err(error) => last_error = error.to_string(),
        }
        if attempt + 1 < ATTEMPTS {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
    }
    Err(last_error)
}

/// Returns `Some(update)` when the latest published release is newer than
/// `current_version`, or `None` when the app is up to date.
pub async fn check_app_update(current_version: &str) -> Result<Option<AppUpdate>, String> {
    let client = http_client("OpenScrcpy-Updater")?;
    let json = fetch_latest_release(&client).await?;
    let tag = json["tag_name"]
        .as_str()
        .ok_or_else(|| "Release feed did not include a tag".to_string())?;
    let latest = normalize_release_version(tag)?;
    if !compare_versions(current_version, &latest) {
        return Ok(None);
    }
    let notes = json["body"].as_str().unwrap_or("").to_string();
    let url = json["html_url"]
        .as_str()
        .filter(|url| {
            crate::http::is_trusted_github_url(url) && url.starts_with(RELEASES_PAGE_PREFIX)
        })
        .map(str::to_string)
        .unwrap_or_else(|| RELEASES_LATEST_URL.to_string());
    let assets = json["assets"].as_array().cloned().unwrap_or_default();
    let mut download_url = None;
    let mut signature = None;
    let mut asset_name = None;
    if let Some(selected) =
        select_release_asset(&assets, std::env::consts::OS, std::env::consts::ARCH)
    {
        if selected.installable {
            signature = fetch_release_signature(&client, &assets, &selected.name).await;
        }
        download_url = Some(selected.url);
        asset_name = Some(selected.name);
    }
    Ok(Some(AppUpdate {
        latest,
        notes,
        url,
        download_url,
        signature,
        asset_name,
    }))
}

fn decode_public_key() -> Result<PublicKey, String> {
    let text = base64_to_string(APP_UPDATE_PUBKEY_B64)?;
    PublicKey::decode(&text).map_err(|error| format!("Invalid update public key: {error}"))
}

fn verify_signed_version(trusted_comment: &str, announced_version: &str) -> Result<(), String> {
    let signed = trusted_comment
        .split('\t')
        .find_map(|field| field.strip_prefix("version:"))
        .ok_or_else(|| "Update signature does not declare a signed version".to_string())?;
    if signed.trim().trim_start_matches('v') == announced_version.trim().trim_start_matches('v') {
        Ok(())
    } else {
        Err(format!(
            "Update signature version mismatch: signed {signed}, announced {announced_version}"
        ))
    }
}

fn verify_minisign_with_key(
    data: &[u8],
    signature_text: &str,
    public_key: &PublicKey,
    announced_version: Option<&str>,
) -> Result<(), String> {
    let signature = Signature::decode(signature_text)
        .map_err(|error| format!("Invalid update signature: {error}"))?;
    public_key
        .verify(data, &signature, true)
        .map_err(|error| format!("Update signature verification failed: {error}"))?;
    if let Some(version) = announced_version {
        verify_signed_version(signature.trusted_comment(), version)?;
    }
    Ok(())
}

/// Verifies a downloaded update against the embedded release key and checks
/// that the signature's trusted comment is bound to `announced_version`.
pub fn verify_app_update_signature(
    data: &[u8],
    signature_b64: &str,
    announced_version: &str,
) -> Result<(), String> {
    let public_key = decode_public_key()?;
    let signature_text = base64_to_string(signature_b64)?;
    verify_minisign_with_key(data, &signature_text, &public_key, Some(announced_version))
}

const APPIMAGE_PATH_ERROR: &str =
    "Could not determine the AppImage path; download the update from the releases page.";

/// True when the current executable is running from an AppImage runtime
/// mount (`/.mount_*`), an `--appimage-extract-and-run` temporary directory
/// (`/appimage_extracted_*`) or the runtime's `APPDIR`.
#[cfg(target_os = "linux")]
fn exe_inside_appimage(exe: &Path, appdir: Option<&Path>) -> bool {
    let text = exe.to_string_lossy();
    text.contains("/.mount_")
        || text.contains("/appimage_extracted_")
        || appdir.is_some_and(|dir| dir.is_absolute() && exe.starts_with(dir))
}

#[cfg(target_os = "linux")]
fn resolve_appimage_candidate(raw: &Path, base: Option<&Path>) -> Option<PathBuf> {
    let candidate = if raw.is_absolute() {
        raw.to_path_buf()
    } else {
        base?.join(raw)
    };
    let resolved = std::fs::canonicalize(&candidate).unwrap_or(candidate);
    if resolved.is_absolute()
        && resolved.file_name().is_some()
        && resolved.parent().is_some_and(|parent| parent.is_dir())
        && resolved.is_file()
    {
        Some(resolved)
    } else {
        None
    }
}

#[cfg(target_os = "linux")]
fn unescape_mountinfo(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 3 < bytes.len() {
            let digits = &bytes[i + 1..i + 4];
            if digits.iter().all(|digit| (b'0'..=b'7').contains(digit)) {
                let code = u16::from(digits[0] - b'0') * 64
                    + u16::from(digits[1] - b'0') * 8
                    + u16::from(digits[2] - b'0');
                if let Ok(byte) = u8::try_from(code) {
                    out.push(byte);
                    i += 4;
                    continue;
                }
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(target_os = "linux")]
fn appimage_from_mountinfo(exe: &Path, mountinfo: &str, base: Option<&Path>) -> Option<PathBuf> {
    for line in mountinfo.lines() {
        let Some((left, right)) = line.split_once(" - ") else {
            continue;
        };
        let left_fields: Vec<&str> = left.split_whitespace().collect();
        let Some(mount_point) = left_fields.get(4) else {
            continue;
        };
        let mount_point = unescape_mountinfo(mount_point);
        if !mount_point.contains("/.mount_") || !exe.starts_with(Path::new(&mount_point)) {
            continue;
        }
        let right_fields: Vec<&str> = right.split_whitespace().collect();
        let Some(source) = right_fields.get(1) else {
            continue;
        };
        let source = unescape_mountinfo(source);
        if let Some(path) = resolve_appimage_candidate(Path::new(&source), base) {
            return Some(path);
        }
    }
    None
}

#[cfg(target_os = "linux")]
fn appimage_path_from_candidates(
    exe: &Path,
    appimage: Option<&Path>,
    argv0: Option<&Path>,
    base: Option<&Path>,
    mountinfo: Option<&str>,
) -> Option<PathBuf> {
    // Prefer the kernel-backed mount source over inherited environment hints.
    if let Some(path) = mountinfo.and_then(|info| appimage_from_mountinfo(exe, info, base)) {
        return Some(path);
    }
    if let Some(raw) = appimage
        && let Some(path) = resolve_appimage_candidate(raw, base)
    {
        return Some(path);
    }
    argv0.and_then(|raw| resolve_appimage_candidate(raw, base))
}

#[cfg(target_os = "linux")]
fn current_appimage_path(exe: &Path) -> Option<PathBuf> {
    let owd = std::env::var_os("OWD")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let cwd = std::env::current_dir().ok();
    let base = owd.as_deref().or(cwd.as_deref());
    let appimage = std::env::var_os("APPIMAGE").map(PathBuf::from);
    let argv0 = std::env::var_os("ARGV0").map(PathBuf::from);
    let mountinfo = std::fs::read_to_string("/proc/self/mountinfo").ok();
    appimage_path_from_candidates(
        exe,
        appimage.as_deref(),
        argv0.as_deref(),
        base,
        mountinfo.as_deref(),
    )
}

/// The file that should be replaced by an in-place update: the backing
/// AppImage when present, otherwise the current executable.
pub fn current_update_target() -> Result<PathBuf, String> {
    let exe = std::env::current_exe()
        .map_err(|error| format!("Could not locate the current executable: {error}"))?;
    #[cfg(target_os = "linux")]
    {
        let appdir = std::env::var_os("APPDIR").map(PathBuf::from);
        if exe_inside_appimage(&exe, appdir.as_deref()) {
            if let Some(path) = current_appimage_path(&exe) {
                return Ok(path);
            }
            return Err(APPIMAGE_PATH_ERROR.to_string());
        }
    }
    if exe.to_string_lossy().contains("/.mount_") {
        return Err(APPIMAGE_PATH_ERROR.to_string());
    }
    Ok(exe)
}

#[cfg(target_os = "linux")]
fn fallback_update_file_name(update: &AppUpdate) -> String {
    update
        .asset_name
        .as_deref()
        .and_then(openscrcpy_core::terminal::safe_file_name)
        .filter(|name| name.ends_with(".AppImage"))
        .unwrap_or_else(|| {
            let version = openscrcpy_core::terminal::sanitize_filename_component(
                update.latest.trim_start_matches('v'),
            );
            format!("OpenScrcpy_{version}_amd64.AppImage")
        })
}

/// When the running AppImage path cannot be resolved (for example the file was
/// moved/removed after launch), save the verified update under the release
/// asset name in Downloads, the home folder, app data or the temp directory.
#[cfg(target_os = "linux")]
fn fallback_app_update_target(update: &AppUpdate) -> Result<PathBuf, String> {
    let file_name = fallback_update_file_name(update);
    let paths = crate::paths::HostPaths::resolve();
    let mut dirs = Vec::new();
    if paths.download_dir.is_dir() {
        dirs.push(paths.download_dir.clone());
    }
    if let Some(home) = paths.download_dir.parent().filter(|parent| parent.is_dir()) {
        dirs.push(home.to_path_buf());
    }
    dirs.push(paths.app_data_dir);
    for dir in dirs {
        if std::fs::create_dir_all(&dir).is_err() {
            continue;
        }
        for counter in 1..=100 {
            let candidate_name = if counter == 1 {
                file_name.clone()
            } else if let Some(stem) = file_name.strip_suffix(".AppImage") {
                format!("{stem}-{counter}.AppImage")
            } else {
                format!("{file_name}-{counter}")
            };
            let target = dir.join(candidate_name);
            if !target.exists() && !target.is_symlink() {
                return Ok(target);
            }
        }
    }
    Err("Could not choose a writable folder for the update".to_string())
}

fn resolve_update_target(update: &AppUpdate) -> Result<PathBuf, String> {
    #[cfg(target_os = "linux")]
    {
        current_update_target().or_else(|_| fallback_app_update_target(update))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = update;
        current_update_target()
    }
}

fn replace_file_atomically(
    target: &Path,
    bytes: &[u8],
    cancel: &AtomicBool,
) -> Result<bool, String> {
    #[cfg(unix)]
    use std::os::unix::fs::PermissionsExt;
    use std::sync::atomic::AtomicU64;

    static TEMP_SEQUENCE: AtomicU64 = AtomicU64::new(0);
    let parent = target
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = target
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("openscrcpy");
    let sequence = TEMP_SEQUENCE.fetch_add(1, Ordering::Relaxed);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp = parent.join(format!(
        ".{file_name}.update-{}-{sequence}-{nanos}.tmp",
        std::process::id()
    ));
    let existing_mode = std::fs::metadata(target)
        .ok()
        .map(|metadata| {
            #[cfg(unix)]
            {
                metadata.permissions().mode() & 0o7777
            }
            #[cfg(not(unix))]
            {
                let _ = metadata;
                0o755
            }
        })
        .unwrap_or(0o755);
    let result = (|| -> Result<bool, String> {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let mut file = options.open(&temp).map_err(|error| {
            format!(
                "Could not write the update next to {}: {error}",
                target.display()
            )
        })?;
        const WRITE_CHUNK: usize = 1024 * 1024;
        for chunk in bytes.chunks(WRITE_CHUNK) {
            if cancel.load(Ordering::Relaxed) {
                return Ok(false);
            }
            file.write_all(chunk).map_err(|error| error.to_string())?;
        }
        file.sync_all().map_err(|error| error.to_string())?;
        drop(file);
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        #[cfg(unix)]
        std::fs::set_permissions(
            &temp,
            std::fs::Permissions::from_mode(existing_mode | 0o100),
        )
        .map_err(|error| error.to_string())?;
        #[cfg(not(unix))]
        let _ = existing_mode;
        if cancel.load(Ordering::Relaxed) {
            return Ok(false);
        }
        std::fs::rename(&temp, target)
            .map_err(|error| format!("Could not replace {}: {error}", target.display()))?;
        Ok(true)
    })();
    if !matches!(result, Ok(true)) {
        let _ = std::fs::remove_file(&temp);
    }
    result
}

/// Limits progress callbacks to one per percent when the total size is known,
/// or one every 256 KiB for chunked responses without `Content-Length`.
struct ProgressThrottle {
    last_percent: Option<u32>,
    last_bytes: u64,
}

impl ProgressThrottle {
    fn new() -> Self {
        Self {
            last_percent: None,
            last_bytes: 0,
        }
    }

    fn should_emit(&mut self, downloaded: u64, total: Option<u64>) -> bool {
        if let Some(total) = total.filter(|total| *total > 0) {
            let percent = ((downloaded as u128 * 100) / total as u128).min(100) as u32;
            if self.last_percent != Some(percent) {
                self.last_percent = Some(percent);
                self.last_bytes = downloaded;
                return true;
            }
            return false;
        }
        const STEP: u64 = 256 * 1024;
        if downloaded > 0
            && (self.last_bytes == 0 || downloaded.saturating_sub(self.last_bytes) >= STEP)
        {
            self.last_bytes = downloaded;
            return true;
        }
        false
    }
}

/// Downloads the signed Linux AppImage for `update`, verifies its Minisign
/// signature and atomically replaces the running AppImage/executable.
///
/// Returns `Ok(None)` when `cancel` is set before installation, or
/// `Ok(Some(path))` with the replaced target path.
pub async fn download_and_install_app_update(
    update: &AppUpdate,
    cancel: Arc<AtomicBool>,
    mut on_progress: impl FnMut(u64, Option<u64>),
) -> Result<Option<String>, String> {
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let download_url = update
        .download_url
        .as_deref()
        .ok_or_else(|| "This release does not publish an installable Linux AppImage".to_string())?;
    let signature = update
        .signature
        .as_deref()
        .ok_or_else(|| "This release does not publish a signature for the update".to_string())?;
    if !trusted_release_asset_url(download_url) {
        return Err("Update download URL is not on the official release feed".to_string());
    }
    let target = resolve_update_target(update)?;
    let client = http_client("OpenScrcpy-Updater")?;
    let mut response =
        tokio::time::timeout(Duration::from_secs(30), client.get(download_url).send())
            .await
            .map_err(|_| "Timed out connecting to the update download".to_string())?
            .map_err(|error| format!("Failed to connect to the update download: {error}"))?;
    if !response.status().is_success() {
        return Err(format!(
            "Update download failed with HTTP {}",
            response.status()
        ));
    }
    let total = response.content_length();
    if total.is_some_and(|total| total > MAX_UPDATE_BYTES as u64) {
        return Err("Update download is larger than the maximum allowed size".to_string());
    }
    let started = std::time::Instant::now();
    let mut bytes: Vec<u8> = Vec::with_capacity(
        total
            .unwrap_or(0)
            .min(128 * 1024 * 1024)
            .try_into()
            .unwrap_or(0),
    );
    let mut downloaded: u64 = 0;
    let mut progress = ProgressThrottle::new();
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Ok(None);
        }
        if started.elapsed() > Duration::from_secs(900) {
            return Err("Update download exceeded the maximum duration".to_string());
        }
        let chunk = tokio::time::timeout(Duration::from_secs(30), response.chunk())
            .await
            .map_err(|_| "Update download stalled for 30 seconds".to_string())?
            .map_err(|error| format!("Update download failed: {error}"))?;
        let Some(chunk) = chunk else {
            break;
        };
        downloaded += chunk.len() as u64;
        if bytes.len().saturating_add(chunk.len()) > MAX_UPDATE_BYTES {
            return Err("Downloaded update exceeded the maximum allowed size".to_string());
        }
        bytes.extend_from_slice(&chunk);
        if progress.should_emit(downloaded, total) {
            on_progress(downloaded, total);
        }
    }
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    if cfg!(target_os = "linux") && !bytes.starts_with(b"\x7fELF") {
        return Err("Downloaded update is not a valid Linux AppImage/ELF binary".to_string());
    }
    verify_app_update_signature(&bytes, signature, &update.latest)?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(None);
    }
    let replace_target = target.clone();
    let replace_cancel = Arc::clone(&cancel);
    let replaced = tokio::task::spawn_blocking(move || {
        replace_file_atomically(&replace_target, &bytes, replace_cancel.as_ref())
    })
    .await
    .map_err(|error| format!("Update installation task failed: {error}"))??;
    if !replaced {
        return Ok(None);
    }
    Ok(Some(target.to_string_lossy().to_string()))
}

fn strip_markdown_links(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut rest = line;
    while let Some(start) = rest.find('[') {
        let Some(label_end) = rest[start + 1..]
            .find("](")
            .map(|offset| start + 1 + offset)
        else {
            break;
        };
        let url_start = label_end + 2;
        let Some(url_end) = rest[url_start..].find(')').map(|offset| url_start + offset) else {
            break;
        };
        out.push_str(&rest[..start]);
        out.push_str(&rest[start + 1..label_end]);
        rest = &rest[url_end + 1..];
    }
    out.push_str(rest);
    out
}

/// Cleans GitHub release notes for display in the update modal:
/// - strips 1–4 leading `#` headings and one leading `>` quote per line,
/// - removes Markdown links (keeping their label) and horizontal rules,
/// - removes `*` and backticks,
/// - drops empty lines, "What's changed" and any "Full changelog: …" line.
pub fn clean_release_notes(notes: &str) -> String {
    let stripped: Vec<String> = notes
        .lines()
        .map(|line| {
            let trimmed = line.trim_start();
            let hash_count = trimmed.chars().take_while(|c| *c == '#').count();
            let mut rest = if hash_count > 0 {
                let mut chars = trimmed.chars();
                for _ in 0..hash_count.min(4) {
                    chars.next();
                }
                // `/^#{1,4}\s?/` consumes at most one whitespace character.
                if chars.clone().next().is_some_and(char::is_whitespace) {
                    chars.next();
                }
                chars.as_str()
            } else {
                trimmed
            };
            if let Some(after) = rest.strip_prefix('>') {
                rest = after
                    .strip_prefix(|c: char| c.is_whitespace())
                    .unwrap_or(after);
            }
            let normalized = rest.trim_start();
            let rest = if let Some(after) = normalized
                .strip_prefix("* ")
                .or_else(|| normalized.strip_prefix("+ "))
            {
                format!("- {after}")
            } else {
                rest.to_string()
            };
            strip_markdown_links(&rest)
                .replace(['*', '`'], "")
                .trim()
                .to_string()
        })
        .filter(|line| !line.is_empty())
        .filter(|line| {
            let lower = line.to_lowercase();
            let whats_changed = lower == "what's changed" || lower == "whats changed";
            let horizontal_rule = line.chars().all(|c| c == '-' || c == '_');
            let table_row =
                line.starts_with('|') && line.ends_with('|') && line.matches('|').count() >= 2;
            !whats_changed
                && !horizontal_rule
                && !table_row
                && !lower.starts_with("full changelog:")
        })
        .collect();
    let joined = stripped.join("\n");
    let trimmed = joined.trim();
    let placeholder = trimmed.to_lowercase();
    let placeholder = placeholder.strip_suffix('.').unwrap_or(&placeholder);
    if placeholder == "see the assets below for the release" {
        String::new()
    } else {
        trimmed.to_string()
    }
}

/// Returns a compact preview of release notes for the in-app update card.
/// When the notes contain a Highlights section, only that section is kept and
/// Markdown download tables are dropped; otherwise the cleaned notes are used.
pub fn clean_release_highlights(notes: &str) -> String {
    let mut section = String::new();
    let mut section_level = None;
    for line in notes.lines() {
        let trimmed = line.trim();
        let hash_count = trimmed.chars().take_while(|c| *c == '#').count();
        if hash_count > 0 && hash_count <= 6 {
            let title = trimmed[hash_count..]
                .trim()
                .trim_end_matches(':')
                .trim()
                .to_lowercase()
                .replace('\u{2019}', "'");
            if let Some(level) = section_level {
                if hash_count <= level {
                    break;
                }
            } else if matches!(
                title.as_str(),
                "highlights"
                    | "destaques"
                    | "novidades"
                    | "what's new"
                    | "nouveautés"
                    | "neuerungen"
            ) {
                section_level = Some(hash_count);
                continue;
            }
        }
        if section_level.is_some() {
            section.push_str(line);
            section.push('\n');
        }
    }
    let cleaned = if section.trim().is_empty() {
        clean_release_notes(notes)
    } else {
        clean_release_notes(&section)
    };
    if cleaned.trim().is_empty() {
        clean_release_notes(notes)
    } else {
        cleaned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cleans_release_notes() {
        let notes = "# What's changed\n- **Fix** `audio` [docs](https://example.test/docs)\n> note\n---\n\nFull changelog: https://example.test/x\n#### Heading\n##### Keep one hash";
        assert_eq!(
            clean_release_notes(notes),
            "- Fix audio docs\nnote\nHeading\n# Keep one hash"
        );
        assert_eq!(
            clean_release_notes("See the assets below for the release."),
            ""
        );
        assert_eq!(
            clean_release_notes("see the assets below for the release"),
            ""
        );
    }

    #[test]
    fn cleans_release_notes_drops_markdown_tables_and_builds_highlight_preview() {
        let notes = "## OpenScrcpy 2.7.1\n\nSummary line\n\n### Downloads\n\n| Platform | Assets |\n| --- | --- |\n| Linux | AppImage |\n\n### Highlights\n\n- **First** item\n  - nested detail\n- Second item\n\n### Validation\n\n- tests passed\n";
        assert_eq!(
            clean_release_notes(notes),
            "OpenScrcpy 2.7.1\nSummary line\nDownloads\nHighlights\n- First item\n- nested detail\n- Second item\nValidation\n- tests passed"
        );
        assert_eq!(
            clean_release_highlights(notes),
            "- First item\n- nested detail\n- Second item"
        );
    }

    #[test]
    fn normalizes_markdown_bullets_and_falls_back_for_empty_highlights() {
        assert_eq!(
            clean_release_notes("* **Fix** audio\n+ Add tests\n1. Numbered"),
            "- Fix audio\n- Add tests\n1. Numbered"
        );
        let table_only = "## Release\n\n### Highlights\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        assert_eq!(clean_release_highlights(table_only), "Release\nHighlights");
        let curly = "## Release\n\n### What’s New\n\n* Item";
        assert_eq!(clean_release_highlights(curly), "- Item");
        let french = "## Sortie\n\n### Nouveautés\n\n- Élément";
        assert_eq!(clean_release_highlights(french), "- Élément");
    }

    #[test]
    fn normalizes_release_version_tags() {
        assert_eq!(normalize_release_version("v2.3.0").unwrap(), "2.3.0");
        assert_eq!(normalize_release_version("2.3.0").unwrap(), "2.3.0");
        assert_eq!(
            normalize_release_version("V2.3.0-rc.1").unwrap(),
            "2.3.0-rc.1"
        );
        assert!(normalize_release_version("").is_err());
        assert!(normalize_release_version("v").is_err());
        assert!(normalize_release_version("nightly").is_err());
        assert!(normalize_release_version("v2.3.0\nmalicious").is_err());
    }

    #[test]
    fn classifies_retryable_release_api_errors() {
        let (retry, message) = release_api_error(503);
        assert!(retry);
        assert!(message.contains("503"));
        let (retry, message) = release_api_error(403);
        assert!(!retry);
        assert!(message.contains("rate limit"));
        let (retry, _) = release_api_error(404);
        assert!(!retry);
    }

    #[test]
    fn selects_platform_release_assets_by_os_and_arch() {
        let assets = vec![
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_amd64.AppImage",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/OpenScrcpy_2.3.0_amd64.AppImage"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_amd64.AppImage.sig",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/OpenScrcpy_2.3.0_amd64.AppImage.sig"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_macos-universal.dmg",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/OpenScrcpy_2.3.0_macos-universal.dmg"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_macos-universal.zip",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/OpenScrcpy_2.3.0_macos-universal.zip"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_windows-x64-setup.exe",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/OpenScrcpy_2.3.0_windows-x64-setup.exe"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_windows-x64.zip",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/OpenScrcpy_2.3.0_windows-x64.zip"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.3.0_windows-x64.zip",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.3.0/other-name.zip"
            }),
        ];

        let linux = select_release_asset(&assets, "linux", "x86_64").unwrap();
        assert!(linux.installable);
        assert_eq!(linux.name, "OpenScrcpy_2.3.0_amd64.AppImage");

        let mac = select_release_asset(&assets, "macos", "aarch64").unwrap();
        assert!(!mac.installable);
        assert_eq!(mac.name, "OpenScrcpy_2.3.0_macos-universal.dmg");

        let windows = select_release_asset(&assets, "windows", "x86_64").unwrap();
        assert!(!windows.installable);
        assert_eq!(windows.name, "OpenScrcpy_2.3.0_windows-x64-setup.exe");

        assert!(select_release_asset(&assets, "windows", "aarch64").is_none());
        assert!(select_release_asset(&assets, "linux", "armv7").is_none());
    }

    #[test]
    fn progress_throttle_emits_once_per_percent_or_chunk_step() {
        let mut throttle = ProgressThrottle::new();
        assert!(throttle.should_emit(0, Some(1000)));
        assert!(!throttle.should_emit(5, Some(1000)));
        assert!(throttle.should_emit(10, Some(1000)));
        assert!(!throttle.should_emit(15, Some(1000)));
        assert!(throttle.should_emit(1000, Some(1000)));

        let mut chunked = ProgressThrottle::new();
        assert!(!chunked.should_emit(0, None));
        assert!(chunked.should_emit(64 * 1024, None));
        assert!(!chunked.should_emit(128 * 1024, None));
        assert!(chunked.should_emit(64 * 1024 + 256 * 1024, None));
    }

    #[tokio::test]
    async fn cancelled_update_returns_none_without_network_access() {
        let update = AppUpdate {
            latest: "9.9.9".into(),
            notes: String::new(),
            url: RELEASES_LATEST_URL.into(),
            download_url: Some(
                "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v9.9.9/OpenScrcpy_9.9.9_amd64.AppImage"
                    .into(),
            ),
            signature: Some("c2ln".into()),
            asset_name: Some("OpenScrcpy_9.9.9_amd64.AppImage".into()),
        };
        let cancel = Arc::new(AtomicBool::new(true));
        let result = download_and_install_app_update(&update, cancel, |_, _| {})
            .await
            .expect("cancelled update should not error");
        assert!(result.is_none());
    }

    #[test]
    fn embedded_public_key_decodes() {
        let public_key = decode_public_key().expect("embedded public key");
        assert!(public_key.untrusted_comment().is_some());
    }

    #[test]
    fn packaging_public_key_matches_the_embedded_key() {
        let expected = base64_to_string(APP_UPDATE_PUBKEY_B64).expect("embedded key text");
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packaging/updater.pub");
        let packaged = std::fs::read_to_string(&path).expect("packaging/updater.pub exists");
        assert_eq!(packaged.replace("\r\n", "\n"), expected);
    }

    #[test]
    fn selects_only_trusted_linux_appimage_assets() {
        let assets = vec![
            serde_json::json!({
                "name": "OpenScrcpy_2.0.0_amd64.deb",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.0.0/OpenScrcpy_2.0.0_amd64.deb"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.0.0_arm64.AppImage",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.0.0/OpenScrcpy_2.0.0_arm64.AppImage"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.0.0_amd64.AppImage",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.0.0/OpenScrcpy_2.0.0_amd64.AppImage"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.0.0_x86_64.AppImage",
                "browser_download_url": "https://evil.example/OpenScrcpy_2.0.0_x86_64.AppImage"
            }),
            serde_json::json!({
                "name": "OpenScrcpy_2.0.0_amd64.AppImage",
                "browser_download_url": "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.0.0/different.AppImage"
            }),
        ];
        let (name, url) = find_appimage_asset(&assets, "linux", "x86_64").unwrap();
        assert_eq!(name, "OpenScrcpy_2.0.0_amd64.AppImage");
        assert!(trusted_release_asset_url(&url));
        let (arm_name, _) = find_appimage_asset(&assets, "linux", "aarch64").unwrap();
        assert_eq!(arm_name, "OpenScrcpy_2.0.0_arm64.AppImage");
        assert!(find_appimage_asset(&assets, "windows", "x86_64").is_none());
        assert!(!trusted_release_asset_url(
            "https://evil.example/OpenScrcpy_2.0.0_amd64.AppImage"
        ));
        assert!(!trusted_release_asset_url(
            "https://github.com/yanhenrique-dev/OpenScrcpy/releases/latest"
        ));
    }

    #[test]
    fn minisign_test_vector_verifies_and_rejects_tampering() {
        const TEST_PUBKEY: &str = "untrusted comment: minisign public key E7620F1842B4E81F\nRWQf6LRCGA9i53mlYecO4IzT51TGPpvWucNSCh1CBM0QTaLn73Y7GFO3";
        const TEST_SIGNATURE: &str = "untrusted comment: signature from minisign secret key\nRUQf6LRCGA9i559r3g7V1qNyJDApGip8MfqcadIgT9CuhV3EMhHoN1mGTkUidF/z7SrlQgXdy8ofjb7bNJJylDOocrCo8KLzZwo=\ntrusted comment: timestamp:1633700835\tfile:test\tprehashed\nwLMDjy9FLAuxZ3q4NlEvkgtyhrr0gtTu6KC4KBJdITbbOeAi1zBIYo0v4iTgt8jJpIidRJnp94ABQkJAgAooBQ==";
        let public_key = PublicKey::decode(TEST_PUBKEY).expect("test key");
        assert!(verify_minisign_with_key(b"test", TEST_SIGNATURE, &public_key, None).is_ok());
        assert!(verify_minisign_with_key(b"tampered", TEST_SIGNATURE, &public_key, None).is_err());
        // Old signatures without a trusted version are rejected when a
        // version is required.
        assert!(
            verify_minisign_with_key(b"test", TEST_SIGNATURE, &public_key, Some("2.0.0")).is_err()
        );
    }

    #[test]
    fn signed_version_must_match_announced_release() {
        assert!(
            verify_signed_version("timestamp:1\tfile:app.AppImage\tversion:2.0.0", "v2.0.0")
                .is_ok()
        );
        assert!(
            verify_signed_version("timestamp:1\tfile:app.AppImage\tversion:1.9.0", "2.0.0")
                .is_err()
        );
        assert!(verify_signed_version("timestamp:1\tfile:app.AppImage", "2.0.0").is_err());
    }

    #[cfg(target_os = "linux")]
    fn updater_temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "openscrcpy-updater-{tag}-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn detects_appimage_runtime_executables() {
        assert!(exe_inside_appimage(
            Path::new("/tmp/.mount_OpenAbc/usr/bin/openscrcpy"),
            None
        ));
        assert!(exe_inside_appimage(
            Path::new("/tmp/appimage_extracted_abc/usr/bin/openscrcpy"),
            None
        ));
        assert!(exe_inside_appimage(
            Path::new("/tmp/custom/usr/bin/openscrcpy"),
            Some(Path::new("/tmp/custom"))
        ));
        assert!(!exe_inside_appimage(Path::new("/usr/bin/openscrcpy"), None));
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn resolves_appimage_candidates_from_runtime_environment_and_mountinfo() {
        let dir = updater_temp_dir("appimage-path");
        let file = dir.join("OpenScrcpy_2.5.0_amd64.AppImage");
        std::fs::write(&file, b"\x7fELFtest").unwrap();
        let canonical = std::fs::canonicalize(&file).unwrap();
        let exe = Path::new("/tmp/.mount_OpenTest/usr/bin/openscrcpy");

        let resolved = appimage_path_from_candidates(
            exe,
            Some(Path::new("./OpenScrcpy_2.5.0_amd64.AppImage")),
            None,
            Some(&dir),
            None,
        );
        assert_eq!(resolved.as_deref(), Some(canonical.as_path()));

        let resolved = appimage_path_from_candidates(
            exe,
            None,
            Some(Path::new("./OpenScrcpy_2.5.0_amd64.AppImage")),
            Some(&dir),
            None,
        );
        assert_eq!(resolved.as_deref(), Some(canonical.as_path()));

        let mountinfo = "525 38 0:78 / /tmp/.mount_OpenTest ro,nosuid,nodev shared:1 - fuse.OpenScrcpy_2.5.0_amd64.AppImage OpenScrcpy_2.5.0_amd64.AppImage ro,user_id=0\n";
        let resolved = appimage_path_from_candidates(exe, None, None, Some(&dir), Some(mountinfo));
        assert_eq!(resolved.as_deref(), Some(canonical.as_path()));

        let unrelated = "525 38 0:78 / /tmp/.mount_Other ro - fuse.OpenScrcpy_2.5.0_amd64.AppImage OpenScrcpy_2.5.0_amd64.AppImage ro\n";
        assert!(
            appimage_path_from_candidates(exe, None, None, Some(&dir), Some(unrelated)).is_none()
        );

        let spaced = dir.join("OpenScrcpy test_amd64.AppImage");
        std::fs::write(&spaced, b"\x7fELFtest").unwrap();
        let spaced_canonical = std::fs::canonicalize(&spaced).unwrap();
        let escaped = "525 38 0:78 / /tmp/.mount_OpenTest ro - fuse.OpenScrcpy\\040test_amd64.AppImage OpenScrcpy\\040test_amd64.AppImage ro\n";
        let resolved = appimage_path_from_candidates(exe, None, None, Some(&dir), Some(escaped));
        assert_eq!(resolved.as_deref(), Some(spaced_canonical.as_path()));

        assert!(resolve_appimage_candidate(Path::new("Missing.AppImage"), Some(&dir)).is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn fallback_update_target_uses_safe_release_asset_name() {
        let update = AppUpdate {
            latest: "v2.5.1".into(),
            notes: String::new(),
            url: RELEASES_LATEST_URL.into(),
            download_url: None,
            signature: None,
            asset_name: Some("nested/OpenScrcpy_2.5.1_amd64.AppImage".into()),
        };
        assert_eq!(
            fallback_update_file_name(&update),
            "OpenScrcpy_2.5.1_amd64.AppImage"
        );
        let update = AppUpdate {
            asset_name: Some("../not-an-appimage".into()),
            ..update
        };
        assert_eq!(
            fallback_update_file_name(&update),
            "OpenScrcpy_2.5.1_amd64.AppImage"
        );
        let update = AppUpdate {
            latest: "2.5.1".into(),
            asset_name: None,
            ..update
        };
        assert_eq!(
            fallback_update_file_name(&update),
            "OpenScrcpy_2.5.1_amd64.AppImage"
        );
    }

    #[test]
    fn replaces_target_file_atomically_preserving_mode() {
        let dir = std::env::temp_dir().join(format!(
            "openscrcpy-updater-test-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        let target = dir.join("OpenScrcpy.AppImage");
        std::fs::write(&target, b"old").unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&target, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        assert!(replace_file_atomically(&target, b"new-binary", &AtomicBool::new(false)).unwrap());
        assert_eq!(std::fs::read(&target).unwrap(), b"new-binary");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&target).unwrap().permissions().mode() & 0o777,
                0o755
            );
        }
        let leftovers: Vec<_> = std::fs::read_dir(&dir)
            .unwrap()
            .filter_map(|entry| entry.ok())
            .filter(|entry| entry.file_name().to_string_lossy().contains(".update-"))
            .collect();
        assert!(leftovers.is_empty());
        assert!(!replace_file_atomically(&target, b"cancelled", &AtomicBool::new(true)).unwrap());
        assert_eq!(std::fs::read(&target).unwrap(), b"new-binary");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
