//! Locating, checking and installing the `adb`/`scrcpy` binaries, plus
//! version/update checks and external URL opening.

use std::path::Path;
use std::time::Duration;

use openscrcpy_core::capabilities::{self, Capabilities};
use openscrcpy_core::download;
use openscrcpy_core::models::{CommandResult, DownloadStatus, SessionStatusEvent};
use openscrcpy_core::process::{create_command, output_with_timeout};
use openscrcpy_core::render::{detect_host_os, render_driver_label, render_driver_support};
use openscrcpy_core::terminal::{is_expected_asset_name, safe_file_name};
use openscrcpy_core::validate;

use crate::http::http_client;
use crate::state::ScrcpyState;

pub fn binary_name(base: &str) -> String {
    let exe_ext = std::env::consts::EXE_EXTENSION;
    if exe_ext.is_empty() {
        base.to_string()
    } else {
        format!("{}.{}", base, exe_ext)
    }
}

/// Resolves a binary in priority order: custom folder, portable folder next
/// to the executable, install dir resolved at startup, then the system PATH
/// (bare name). The current working directory is never searched implicitly.
pub fn get_binary_path(name: &str, custom_folder: Option<String>) -> String {
    let binary_filename = binary_name(name);

    if let Some(folder) = custom_folder
        && !folder.trim().is_empty()
    {
        let folder_path = Path::new(folder.trim());
        if folder_path.is_absolute()
            && let Ok(canonical) = folder_path.canonicalize()
            && canonical.is_dir()
        {
            let full_path = canonical.join(&binary_filename);
            if is_file(&full_path) {
                return full_path.to_string_lossy().to_string();
            }
        }
    }

    if let Ok(exe_path) = std::env::current_exe()
        && let Some(exe_dir) = exe_path.parent()
    {
        let local_dir = exe_dir.join("scrcpy-bin");
        let local_bin = local_dir.join(&binary_filename);
        if download::is_private_user_dir(exe_dir)
            && download::is_private_user_dir(&local_dir)
            && is_trusted_binary(&local_bin)
        {
            return local_bin.to_string_lossy().to_string();
        }
    }

    if let Some(dir) = download::install_dir() {
        let installed = dir.join(&binary_filename);
        if download::is_private_user_dir(dir) && is_trusted_binary(&installed) {
            return installed.to_string_lossy().to_string();
        }
    }

    name.to_string()
}

fn is_file(path: &Path) -> bool {
    path.exists() && path.is_file()
}

#[cfg(unix)]
fn is_trusted_binary(path: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(metadata) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
        return false;
    }
    metadata.uid() == unsafe { libc::getuid() }
}

#[cfg(not(unix))]
fn is_trusted_binary(path: &Path) -> bool {
    std::fs::symlink_metadata(path)
        .is_ok_and(|metadata| !metadata.file_type().is_symlink() && metadata.file_type().is_file())
}

pub async fn check_scrcpy(custom_path: Option<String>) -> DownloadStatus {
    let exe_path = get_binary_path("scrcpy", custom_path);
    let mut cmd = create_command(&exe_path);
    cmd.arg("--version");
    match output_with_timeout(cmd, Duration::from_secs(5)).await {
        Ok(output) if output.status.success() => DownloadStatus {
            found: true,
            message: "Scrcpy Ready".to_string(),
        },
        Ok(_) => DownloadStatus {
            found: false,
            message: "Failed to start scrcpy (Exit Code != 0)".to_string(),
        },
        Err(_) => DownloadStatus {
            found: false,
            message: "Scrcpy not found".to_string(),
        },
    }
}

pub async fn list_scrcpy_options(
    device: String,
    arg: String,
    custom_path: Option<String>,
) -> CommandResult {
    if let Err(error) = validate::device(&device) {
        return CommandResult {
            success: false,
            message: Some(error),
            ..CommandResult::default()
        };
    }
    if let Err(error) = validate::list_option(&arg) {
        return CommandResult {
            success: false,
            message: Some(error),
            ..CommandResult::default()
        };
    }
    let exe_path = get_binary_path("scrcpy", custom_path);
    let mut command = create_command(&exe_path);
    command.arg("-s").arg(&device).arg(&arg);
    match output_with_timeout(command, Duration::from_secs(15)).await {
        Ok(output) => {
            let out_text = String::from_utf8_lossy(&output.stdout);
            let err_text = String::from_utf8_lossy(&output.stderr);
            CommandResult {
                success: output.status.success(),
                output: Some(format!("{}{}", out_text, err_text)),
                ..CommandResult::default()
            }
        }
        Err(error) => CommandResult {
            success: false,
            message: Some(error),
            ..CommandResult::default()
        },
    }
}

/// Detects the long options and audio sources supported by the configured
/// scrcpy binary. Unknown/failed detection is permissive.
pub async fn get_scrcpy_capabilities(custom_path: Option<String>) -> Capabilities {
    let exe_path = get_binary_path("scrcpy", custom_path);
    capabilities::detect(&exe_path).await
}

pub async fn get_render_drivers(custom_path: Option<String>) -> serde_json::Value {
    let exe_path = get_binary_path("scrcpy", custom_path);
    let host_os = detect_host_os();
    let mut cmd = create_command(&exe_path);
    cmd.arg("--help");
    let output = output_with_timeout(cmd, Duration::from_secs(5)).await;

    match output {
        Ok(output) => {
            let out_text = String::from_utf8_lossy(&output.stdout);
            let err_text = String::from_utf8_lossy(&output.stderr);
            let combined = format!("{}{}", out_text, err_text);
            let lower = combined.to_lowercase();
            if !lower.contains("--render-driver") {
                return serde_json::json!({
                    "success": true,
                    "hostOs": host_os,
                    "supportsRenderDriver": false,
                    "detectedDrivers": [],
                    "supportedDrivers": [],
                    "diagnostics": "scrcpy does not advertise --render-driver in --help output"
                });
            }
            let support = render_driver_support(&combined, output.status.success());
            let detected = openscrcpy_core::render::detect_render_drivers_from_help(&combined);
            let supported: Vec<serde_json::Value> = support
                .supported_drivers
                .iter()
                .map(|driver| {
                    serde_json::json!({
                        "id": driver.id,
                        "label": render_driver_label(&driver.id),
                    })
                })
                .collect();
            serde_json::json!({
                "success": output.status.success(),
                "hostOs": support.host_os,
                "supportsRenderDriver": support.supports_render_driver,
                "detectedDrivers": detected,
                "supportedDrivers": supported,
                "diagnostics": "render drivers parsed from scrcpy --help"
            })
        }
        Err(error) => serde_json::json!({
            "success": false,
            "hostOs": host_os,
            "supportsRenderDriver": false,
            "detectedDrivers": [],
            "supportedDrivers": [],
            "message": error
        }),
    }
}

pub fn get_scrcpy_bin_dir() -> Result<String, String> {
    if let Some(dir) = download::install_dir()
        && dir.exists()
    {
        return Ok(dir.to_string_lossy().to_string());
    }
    let current_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|p| p.to_path_buf()))
        .or_else(|| std::env::current_dir().ok())
        .ok_or_else(|| "Could not determine application directory".to_string())?;
    let extract_path = current_dir.join("scrcpy-bin");
    if extract_path.exists() {
        Ok(extract_path.to_string_lossy().to_string())
    } else {
        Ok(current_dir.to_string_lossy().to_string())
    }
}

pub fn save_report(state: &ScrcpyState, content: String, name: String) -> Result<String, String> {
    use std::io::Write as _;
    let safe_name = safe_file_name(&name).ok_or_else(|| "Invalid report name".to_string())?;
    std::fs::create_dir_all(&state.paths.download_dir).map_err(|e| {
        format!(
            "Could not create downloads folder {}: {e}",
            state.paths.download_dir.display()
        )
    })?;
    let path = state.paths.download_dir.join(&safe_name);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut file = options
        .open(&path)
        .map_err(|e| format!("Could not create report {}: {e}", path.display()))?;
    file.write_all(content.as_bytes())
        .map_err(|e| format!("Could not write report {}: {e}", path.display()))?;
    Ok(path.to_string_lossy().to_string())
}

pub async fn get_local_scrcpy_version(custom_path: Option<String>) -> Option<String> {
    let exe_path = get_binary_path("scrcpy", custom_path);
    let mut cmd = create_command(&exe_path);
    cmd.arg("--version");
    let output = output_with_timeout(cmd, Duration::from_secs(3))
        .await
        .ok()?;
    if output.status.success() {
        let out_str = String::from_utf8_lossy(&output.stdout);
        for line in out_str.lines() {
            if line.contains("scrcpy") {
                let parts: Vec<&str> = line.split_whitespace().collect();
                if let Some(idx) = parts.iter().position(|&x| x == "scrcpy")
                    && let Some(version) = parts.get(idx + 1)
                {
                    return Some(version.trim_start_matches('v').to_string());
                }
            }
        }
    }
    None
}

pub async fn get_latest_scrcpy_version() -> Result<String, String> {
    let client = http_client("OpenScrcpy-Updater")?;
    let api_url = "https://api.github.com/repos/Genymobile/scrcpy/releases/latest";
    let api_resp = client
        .get(api_url)
        .timeout(Duration::from_secs(15))
        .send()
        .await;

    let mut tag_name = String::new();
    let mut used_fallback = false;
    if let Ok(resp) = api_resp {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<serde_json::Value>().await
                && let Some(tag) = json["tag_name"].as_str()
            {
                tag_name = tag.trim_start_matches('v').to_string();
            }
        } else if resp.status() == reqwest::StatusCode::FORBIDDEN {
            used_fallback = true;
        }
    } else {
        used_fallback = true;
    }

    if used_fallback || tag_name.is_empty() {
        let redirect_res = client
            .get("https://github.com/Genymobile/scrcpy/releases/latest")
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| format!("Fallback failed: {}", e))?;
        let final_url = redirect_res.url().as_str();
        if let Some(tag) = final_url.split('/').next_back()
            && (tag.starts_with('v') || tag.chars().next().is_some_and(|c| c.is_ascii_digit()))
        {
            tag_name = tag.trim_start_matches('v').to_string();
        }
    }
    if tag_name.is_empty() {
        return Err("Could not determine latest version".to_string());
    }
    Ok(tag_name)
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum PreRelease {
    Stable,
    Tags(Vec<String>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct SemVer {
    major: u64,
    minor: u64,
    patch: u64,
    pre: PreRelease,
}

impl Ord for SemVer {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.major, self.minor, self.patch)
            .cmp(&(other.major, other.minor, other.patch))
            .then_with(|| match (&self.pre, &other.pre) {
                (PreRelease::Stable, PreRelease::Stable) => std::cmp::Ordering::Equal,
                (PreRelease::Stable, PreRelease::Tags(_)) => std::cmp::Ordering::Greater,
                (PreRelease::Tags(_), PreRelease::Stable) => std::cmp::Ordering::Less,
                (PreRelease::Tags(left), PreRelease::Tags(right)) => {
                    for (a, b) in left.iter().zip(right.iter()) {
                        let ordering = match (a.parse::<u64>(), b.parse::<u64>()) {
                            (Ok(x), Ok(y)) => x.cmp(&y),
                            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
                            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
                            (Err(_), Err(_)) => a.cmp(b),
                        };
                        if ordering != std::cmp::Ordering::Equal {
                            return ordering;
                        }
                    }
                    left.len().cmp(&right.len())
                }
            })
    }
}

impl PartialOrd for SemVer {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

fn parse_semver(value: &str) -> Option<SemVer> {
    let value = value.trim().trim_start_matches('v');
    let (without_build, _build) = value.split_once('+').unwrap_or((value, ""));
    let (core, pre) = without_build
        .split_once('-')
        .map_or((without_build, None), |(core, pre)| (core, Some(pre)));
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    if parts.next().is_some() {
        return None;
    }
    let pre = match pre {
        None => PreRelease::Stable,
        Some("") => return None,
        Some(pre) => PreRelease::Tags(pre.split('.').map(str::to_string).collect()),
    };
    Some(SemVer {
        major,
        minor,
        patch,
        pre,
    })
}

pub fn compare_versions(local: &str, remote: &str) -> bool {
    match (parse_semver(local), parse_semver(remote)) {
        (Some(local), Some(remote)) => remote > local,
        _ => false,
    }
}

pub async fn check_scrcpy_update(custom_path: Option<String>) -> serde_json::Value {
    let local_version = match get_local_scrcpy_version(custom_path.clone()).await {
        Some(v) => v,
        None => {
            return serde_json::json!({
                "update_available": false,
                "local_version": null,
                "latest_version": null,
                "message": "Scrcpy not installed or not working"
            });
        }
    };
    let latest_version = match get_latest_scrcpy_version().await {
        Ok(v) => v,
        Err(error) => {
            return serde_json::json!({
                "update_available": false,
                "local_version": local_version,
                "latest_version": null,
                "message": format!("Could not fetch latest release: {}", error)
            });
        }
    };
    let update_available = compare_versions(&local_version, &latest_version);
    serde_json::json!({
        "update_available": update_available,
        "local_version": local_version,
        "latest_version": latest_version
    })
}

pub fn open_external_url(url: &str) -> Result<(), String> {
    validate::external_url(url)?;
    open::that_detached(url.trim()).map_err(|e| e.to_string())
}

const MAX_SCRCPY_ARCHIVE_BYTES: u64 = 512 * 1024 * 1024;

pub async fn download_scrcpy(state: &ScrcpyState) -> Result<(), String> {
    let _download_guard = state
        .download_lock
        .try_lock()
        .map_err(|_| "A scrcpy download is already in progress".to_string())?;

    let (arch_tag, extension) =
        download::resolve_asset(std::env::consts::OS, std::env::consts::ARCH)?;

    state.events.log(format!(
        "[SYSTEM] Detecting platform: {} ({})",
        std::env::consts::OS,
        arch_tag
    ));
    state.events.status(SessionStatusEvent::downloading(format!(
        "Fetching latest {} release...",
        arch_tag
    )));

    let client = http_client("OpenScrcpy-Downloader")?;
    let mut download_url = String::new();
    let mut filename = String::new();
    let mut release_tag: Option<String> = None;

    let api_url = "https://api.github.com/repos/Genymobile/scrcpy/releases/latest";
    let api_resp = client
        .get(api_url)
        .timeout(Duration::from_secs(15))
        .send()
        .await;
    let mut used_fallback = false;
    if let Ok(resp) = api_resp {
        if resp.status().is_success() {
            if let Ok(json) = resp.json::<serde_json::Value>().await {
                release_tag = json["tag_name"].as_str().map(str::to_string);
                if let Some(assets) = json["assets"].as_array() {
                    for asset in assets {
                        let name = asset["name"].as_str().unwrap_or("");
                        if name.contains(arch_tag) && name.ends_with(extension) {
                            let Some(url) = asset["browser_download_url"].as_str() else {
                                continue;
                            };
                            let expected_suffix = format!("/{}", name);
                            if crate::http::is_trusted_github_url(url)
                                && is_expected_asset_name(name, extension)
                                && url.starts_with(
                                    "https://github.com/Genymobile/scrcpy/releases/download/",
                                )
                                && url.ends_with(&expected_suffix)
                            {
                                download_url = url.to_string();
                                filename = name.to_string();
                                break;
                            }
                        }
                    }
                }
            }
        } else if resp.status() == reqwest::StatusCode::FORBIDDEN {
            state
                .events
                .log("[SYSTEM] API rate limited, attempting fallback discovery...");
            used_fallback = true;
        }
    } else {
        used_fallback = true;
    }

    if used_fallback || download_url.is_empty() {
        let redirect_res = client
            .get("https://github.com/Genymobile/scrcpy/releases/latest")
            .timeout(Duration::from_secs(15))
            .send()
            .await
            .map_err(|e| format!("Fallback failed: {}", e))?;
        if !redirect_res.status().is_success() {
            return Err(format!(
                "Fallback failed with HTTP {}",
                redirect_res.status()
            ));
        }
        let final_url = redirect_res.url().as_str();
        let tag = final_url.split('/').next_back().unwrap_or("");
        let valid_tag = tag.starts_with('v')
            && tag.len() <= 64
            && tag
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        if valid_tag {
            filename = format!("scrcpy-{}-{}{}", arch_tag, tag, extension);
            download_url = format!(
                "https://github.com/Genymobile/scrcpy/releases/download/{}/{}",
                tag, filename
            );
            release_tag = Some(tag.to_string());
            state.events.log(format!(
                "[SYSTEM] Discovered latest tag via fallback: {}",
                tag
            ));
        }
    }

    if download_url.is_empty() {
        return Err(format!(
            "Could not find {} binary. (API rate limit might be active)",
            arch_tag
        ));
    }
    if !is_expected_asset_name(&filename, extension) {
        return Err("Unexpected release asset name, aborting download".to_string());
    }
    state
        .events
        .log(format!("[SYSTEM] Found asset: {}", filename));

    let release_tag = release_tag
        .ok_or_else(|| format!("Could not determine the release tag for {}", filename))?;
    let sums_url = format!(
        "https://github.com/Genymobile/scrcpy/releases/download/{}/SHA256SUMS.txt",
        release_tag
    );
    let sums_resp = client
        .get(&sums_url)
        .timeout(Duration::from_secs(15))
        .send()
        .await
        .map_err(|e| format!("Failed to fetch SHA256SUMS.txt: {}", e))?;
    if !sums_resp.status().is_success() {
        return Err(format!(
            "Release {} does not publish SHA256SUMS.txt; aborting download",
            release_tag
        ));
    }
    let sums_text = sums_resp
        .text()
        .await
        .map_err(|e| format!("Failed to read SHA256SUMS.txt: {}", e))?;
    let expected_hash = download::parse_sha256sums(&sums_text, &filename)?;

    let install_path = match download::install_dir() {
        Some(dir) => dir.to_path_buf(),
        None => download::init_install_dir(Some(state.paths.app_data_dir.clone())),
    };
    let install_parent = install_path
        .parent()
        .ok_or_else(|| "Invalid install directory".to_string())?
        .to_path_buf();
    std::fs::create_dir_all(&install_parent)
        .map_err(|e| format!("Failed to create install directory: {}", e))?;

    let pid = std::process::id();
    let nonce = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    cleanup_stale_staging(&install_parent);
    let temp_archive_path = install_parent.join(format!("scrcpy-bin.tmp-{pid}-{nonce}{extension}"));
    let temp_extract_dir = install_parent.join(format!("scrcpy-bin.extract-{pid}-{nonce}"));
    let new_dir = install_path.with_file_name(format!("scrcpy-bin.new-{pid}-{nonce}"));
    let old_dir = install_path.with_file_name(format!("scrcpy-bin.old-{pid}-{nonce}"));
    let mut cleanup = download::TempCleanup::new(vec![
        temp_archive_path.clone(),
        temp_extract_dir.clone(),
        new_dir.clone(),
    ]);

    {
        use tokio::io::AsyncWriteExt as _;
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let std_file = options
            .open(&temp_archive_path)
            .map_err(|e| format!("Failed to create archive file: {}", e))?;
        let mut file = tokio::fs::File::from_std(std_file);
        let mut download_resp =
            tokio::time::timeout(Duration::from_secs(30), client.get(&download_url).send())
                .await
                .map_err(|_| "Timed out connecting to the download URL".to_string())?
                .map_err(|e| format!("Failed to connect to download URL: {}", e))?;
        if !download_resp.status().is_success() {
            return Err(format!(
                "Download failed with HTTP {}",
                download_resp.status()
            ));
        }
        let total_size = download_resp.content_length().unwrap_or(0);
        if total_size > MAX_SCRCPY_ARCHIVE_BYTES {
            return Err("Downloaded scrcpy archive exceeds the maximum allowed size".to_string());
        }
        state.events.log(format!(
            "[SYSTEM] Downloading: {} MB",
            total_size / 1024 / 1024
        ));
        let mut downloaded: u64 = 0;
        let mut last_percent: Option<u64> = None;
        loop {
            let chunk = tokio::time::timeout(Duration::from_secs(30), download_resp.chunk())
                .await
                .map_err(|_| "Download stalled for 30s".to_string())?
                .map_err(|e| e.to_string())?;
            let Some(chunk) = chunk else { break };
            file.write_all(&chunk)
                .await
                .map_err(|e| format!("Failed to write chunk: {}", e))?;
            downloaded += chunk.len() as u64;
            if downloaded > MAX_SCRCPY_ARCHIVE_BYTES {
                return Err(
                    "Downloaded scrcpy archive exceeds the maximum allowed size".to_string()
                );
            }
            if let Some(percent) = (downloaded * 100).checked_div(total_size)
                && last_percent != Some(percent)
            {
                last_percent = Some(percent);
                state
                    .events
                    .status(SessionStatusEvent::download_progress(percent));
            }
        }
        file.sync_all()
            .await
            .map_err(|e| format!("Failed to flush archive file: {}", e))?;
    }

    state
        .events
        .log("[SYSTEM] Download finished. Starting extraction...");
    state
        .events
        .status(SessionStatusEvent::downloading("Extracting binaries..."));
    state.events.log(format!(
        "[SYSTEM] Decompressing {} archive...",
        if extension == ".zip" { "ZIP" } else { "TAR.GZ" }
    ));
    let archive_path = temp_archive_path.clone();
    let extract_dir = temp_extract_dir.clone();
    let staged_dir = new_dir.clone();
    let expected_hash_for_task = expected_hash.clone();
    let filename_for_task = filename.clone();
    let extension_for_task = extension.to_string();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let actual_hash = download::sha256_file(&archive_path)?;
        if actual_hash != expected_hash_for_task {
            return Err(format!(
                "Checksum mismatch for {}: expected {}, got {}",
                filename_for_task, expected_hash_for_task, actual_hash
            ));
        }
        download::extract_archive(&archive_path, &extract_dir, &extension_for_task)?;
        let source_root = download::single_root(&extract_dir)?;
        let needs_adb = source_root.join(download::exe_name("adb")).is_file();
        if std::fs::rename(&source_root, &staged_dir).is_err() {
            download::copy_dir_all(&source_root, &staged_dir)
                .map_err(|e| format!("Failed to stage extracted files: {}", e))?;
        }
        download::validate_extracted(&staged_dir, needs_adb)?;
        Ok(())
    })
    .await
    .map_err(|error| format!("Binary extraction task failed: {error}"))??;

    let _swap_guard = state.binary_swap.lock().await;
    // Canonical lock order: starting_devices -> sessions -> stopping_devices.
    let busy = {
        let starting = state
            .starting_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let sessions = state.sessions.lock().unwrap_or_else(|e| e.into_inner());
        let stopping = state
            .stopping_devices
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        !starting.is_empty() || !sessions.is_empty() || !stopping.is_empty()
    };
    if busy {
        return Err("Stop all mirror sessions before updating the scrcpy core".to_string());
    }

    let mut adb_stop = create_command(get_binary_path("adb", None));
    adb_stop.arg("kill-server");
    if let Err(error) = output_with_timeout(adb_stop, Duration::from_secs(5)).await {
        state.events.log(format!(
            "[SYSTEM] Could not stop adb before installing: {}",
            error
        ));
    }

    if old_dir.exists() {
        std::fs::remove_dir_all(&old_dir)
            .map_err(|e| format!("Failed to clear previous backup: {}", e))?;
    }
    let backup = if install_path.exists() {
        std::fs::rename(&install_path, &old_dir)
            .map_err(|e| format!("Failed to move previous install aside: {}", e))?;
        true
    } else {
        false
    };
    if let Err(error) = std::fs::rename(&new_dir, &install_path) {
        let mut message = format!("Failed to install scrcpy binaries: {}", error);
        if backup && let Err(rollback) = std::fs::rename(&old_dir, &install_path) {
            message.push_str(&format!(
                "; rollback failed: {} (previous binaries remain at {})",
                rollback,
                old_dir.display()
            ));
        }
        return Err(message);
    }
    if backup && let Err(error) = std::fs::remove_dir_all(&old_dir) {
        state.events.log(format!(
            "[SYSTEM] Could not remove previous scrcpy backup {}: {}",
            old_dir.display(),
            error
        ));
    }
    let _ = std::fs::remove_file(&temp_archive_path);
    let _ = std::fs::remove_dir_all(&temp_extract_dir);
    cleanup.disarm();

    state.events.status(SessionStatusEvent::download_complete(
        install_path.to_string_lossy().to_string(),
    ));
    Ok(())
}

fn cleanup_stale_staging(install_parent: &Path) {
    let Ok(entries) = std::fs::read_dir(install_parent) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with("scrcpy-bin.tmp-")
            || name.starts_with("scrcpy-bin.extract-")
            || name.starts_with("scrcpy-bin.new-")
        {
            let path = entry.path();
            if path.is_dir() {
                let _ = std::fs::remove_dir_all(path);
            } else {
                let _ = std::fs::remove_file(path);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_comparison_handles_multi_digit_parts() {
        assert!(compare_versions("2.7", "2.10"));
        assert!(!compare_versions("3.0", "2.9"));
        assert!(!compare_versions("2.7", "2.7"));
        assert!(compare_versions("2.7.1", "2.7.2"));
        assert!(compare_versions("2.7", "3"));
        assert!(!compare_versions("2.7.0", "2.7.0-rc.1"));
        assert!(compare_versions("2.7.0-rc.1", "2.7.0"));
        assert!(compare_versions("2.7.0-rc.1", "2.7.0-rc.2"));
        assert!(!compare_versions("2.7.0", "2.7.0+build.5"));
        assert!(!compare_versions("2.7.0", "999999999999999999999999"));
    }

    #[test]
    fn custom_folder_takes_priority_when_it_contains_the_binary() {
        let dir = std::env::temp_dir().join(format!("openscrcpy-bin-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let binary = dir.join(binary_name("adb"));
        std::fs::write(&binary, b"#!/bin/sh\n").unwrap();
        let resolved = get_binary_path("adb", Some(dir.to_string_lossy().to_string()));
        let expected = dir.canonicalize().unwrap().join(binary_name("adb"));
        assert_eq!(resolved, expected.to_string_lossy());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn missing_custom_folder_falls_back_to_install_checks() {
        let resolved = get_binary_path(
            "nonexistent-openscrcpy-binary",
            Some("/no/such/folder".into()),
        );
        assert_eq!(resolved, "nonexistent-openscrcpy-binary");
    }

    #[test]
    fn save_report_creates_the_downloads_folder_when_missing() {
        use crate::paths::HostPaths;

        let base =
            std::env::temp_dir().join(format!("openscrcpy-report-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let downloads = base.join("Downloads");
        let state = ScrcpyState::new(HostPaths {
            app_data_dir: base.join("data"),
            video_dir: base.join("Videos"),
            download_dir: downloads.clone(),
            state_file: base.join("storage.json"),
        });
        let saved = save_report(&state, "{\"ok\":true}".into(), "report.json".into())
            .expect("report should be written");
        assert_eq!(std::fs::read_to_string(&saved).unwrap(), "{\"ok\":true}");
        assert_eq!(std::path::Path::new(&saved), downloads.join("report.json"));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn local_scrcpy_version_times_out_on_a_hung_binary() {
        use std::os::unix::fs::PermissionsExt;

        let dir = std::env::temp_dir().join(format!(
            "openscrcpy-version-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0)
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let fake = dir.join("scrcpy");
        std::fs::write(&fake, "#!/bin/sh\nsleep 30\n").expect("fake scrcpy");
        std::fs::set_permissions(&fake, std::fs::Permissions::from_mode(0o755)).expect("chmod");

        let started = std::time::Instant::now();
        let version = get_local_scrcpy_version(Some(dir.to_string_lossy().to_string())).await;
        let _ = std::fs::remove_dir_all(&dir);

        assert!(version.is_none());
        assert!(started.elapsed() < std::time::Duration::from_secs(10));
    }

    #[test]
    fn external_urls_are_allowlisted() {
        assert!(validate::external_url("https://github.com/Genymobile/scrcpy").is_ok());
        assert!(validate::external_url("https://evil.example/").is_err());
    }
}
