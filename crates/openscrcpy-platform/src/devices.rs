//! ADB discovery, wireless connect/pair, shell and file transfer operations.

use std::time::Duration;

use openscrcpy_core::adb::{
    BatteryInfo, find_wlan_ipv4, parse_adb_connect_result, parse_adb_devices,
    parse_dumpsys_battery, parse_mdns_services,
};
use openscrcpy_core::device_caps::{
    DeviceCapabilities, MIN_CAMERA_ANDROID_SDK, parse_android_props, parse_camera_list,
    parse_encoder_capabilities,
};
use openscrcpy_core::models::{CommandResult, DeviceListResult, MdnsDevicesResult};
use openscrcpy_core::process::{create_command, output_with_timeout, output_with_timeout_capped};
use openscrcpy_core::terminal::{MAX_TERMINAL_OUTPUT_BYTES, split_args, terminal_output};
use openscrcpy_core::validate;

use crate::binaries::get_binary_path;
use crate::events::EventBus;

const ADB_TRANSFER_TIMEOUT: Duration = Duration::from_secs(120);
const ADB_TRANSFER_OUTPUT_CAP: usize = 256 * 1024;

fn result(success: bool, message: impl Into<String>) -> CommandResult {
    CommandResult {
        success,
        message: Some(message.into()),
        ..CommandResult::default()
    }
}

/// Builds a non-empty failure message from an adb command's output, preferring
/// stderr, then stdout, and finally the exit status when both are empty.
fn failure_message(
    context: &str,
    stdout: &str,
    stderr: &str,
    status: std::process::ExitStatus,
) -> String {
    let stderr = stderr.trim();
    if !stderr.is_empty() {
        return format!("{context}: {stderr}");
    }
    let stdout = stdout.trim();
    if !stdout.is_empty() {
        return format!("{context}: {stdout}");
    }
    match status.code() {
        Some(code) => format!("{context} (exit code {code})"),
        None => format!("{context} (terminated by signal)"),
    }
}

pub async fn get_devices(custom_path: Option<String>) -> DeviceListResult {
    let adb_path = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb_path);
    cmd.arg("devices").arg("-l");
    match output_with_timeout(cmd, Duration::from_secs(10)).await {
        Ok(output) => {
            if output.status.success() {
                parse_adb_devices(&String::from_utf8_lossy(&output.stdout))
            } else {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                DeviceListResult {
                    error: true,
                    message: Some(failure_message(
                        "ADB returned error",
                        &stdout,
                        &stderr,
                        output.status,
                    )),
                    ..DeviceListResult::default()
                }
            }
        }
        Err(error) => DeviceListResult {
            error: true,
            message: Some(error),
            ..DeviceListResult::default()
        },
    }
}

pub async fn get_mdns_devices(custom_path: Option<String>) -> MdnsDevicesResult {
    let adb_path = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb_path);
    cmd.arg("mdns").arg("services");
    match output_with_timeout(cmd, Duration::from_secs(10)).await {
        Ok(output) => {
            if output.status.success() {
                MdnsDevicesResult {
                    error: false,
                    message: None,
                    services: parse_mdns_services(&String::from_utf8_lossy(&output.stdout)),
                }
            } else {
                let stdout = String::from_utf8_lossy(&output.stdout);
                let stderr = String::from_utf8_lossy(&output.stderr);
                MdnsDevicesResult {
                    error: true,
                    message: Some(failure_message(
                        "ADB mdns returned error",
                        &stdout,
                        &stderr,
                        output.status,
                    )),
                    services: Vec::new(),
                }
            }
        }
        Err(error) => MdnsDevicesResult {
            error: true,
            message: Some(error),
            services: Vec::new(),
        },
    }
}

pub async fn adb_connect(
    events: &EventBus,
    ip: String,
    custom_path: Option<String>,
    silent: bool,
) -> Result<CommandResult, String> {
    validate::adb_address(&ip)?;
    let adb_path = get_binary_path("adb", custom_path);
    if !silent {
        events.log(format!(
            "[SYSTEM] Attempting wireless connection to {}...",
            ip
        ));
    }

    let mut cmd = create_command(&adb_path);
    cmd.arg("connect").arg(&ip);
    match output_with_timeout(cmd, Duration::from_secs(5)).await {
        Ok(output) => {
            let out_text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            let err_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
            if !silent {
                if !out_text.is_empty() {
                    events.log(format!("[ADB] {}", out_text));
                }
                if !err_text.is_empty() {
                    events.log(format!("[ADB ERROR] {}", err_text));
                }
            }
            match parse_adb_connect_result(output.status.success(), &out_text, &err_text) {
                Ok(detail) => match verify_adb_target_online(&adb_path, &ip).await {
                    Ok(()) => Ok(result(true, detail)),
                    Err(error) => Ok(result(false, error)),
                },
                Err(detail) => Ok(result(false, detail)),
            }
        }
        Err(error) => {
            if !silent {
                events.log(format!("[SYSTEM] Connection to {} failed: {}.", ip, error));
            }
            Ok(result(false, error))
        }
    }
}

async fn verify_adb_target_online(adb_path: &str, target: &str) -> Result<(), String> {
    let mut last_state = None;
    for attempt in 0..10 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(250)).await;
        }
        let mut cmd = create_command(adb_path);
        cmd.arg("devices").arg("-l");
        let Ok(output) = output_with_timeout(cmd, Duration::from_secs(3)).await else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let list = parse_adb_devices(&String::from_utf8_lossy(&output.stdout));
        if list.devices.iter().any(|serial| serial == target) {
            return Ok(());
        }
        if let Some(unavailable) = list
            .unavailable
            .iter()
            .find(|unavailable| unavailable.serial == target)
        {
            last_state = Some(unavailable.state.clone());
            if unavailable.state == "unauthorized" {
                break;
            }
        }
    }
    Err(match last_state {
        Some(state) => format!("{target} is {state}"),
        None => format!("{target} did not come online"),
    })
}

fn is_usable_wifi_ipv4(value: &str) -> bool {
    value.parse::<std::net::Ipv4Addr>().is_ok_and(|ip| {
        !ip.is_unspecified()
            && !ip.is_loopback()
            && !ip.is_link_local()
            && !ip.is_multicast()
            && !ip.is_broadcast()
    })
}

pub async fn adb_pair(
    events: &EventBus,
    ip: String,
    code: String,
    custom_path: Option<String>,
) -> Result<CommandResult, String> {
    validate::adb_address(&ip)?;
    validate::pairing_code(&code)?;
    let adb_path = get_binary_path("adb", custom_path);
    events.log(format!("[SYSTEM] Pairing with {}...", ip));

    let mut cmd = create_command(&adb_path);
    cmd.arg("pair").arg(&ip).arg(&code);
    let output = output_with_timeout(cmd, Duration::from_secs(10)).await?;

    let out_text = String::from_utf8_lossy(&output.stdout).trim().to_string();
    let err_text = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !out_text.is_empty() {
        events.log(format!("[ADB] {}", out_text));
    }
    if !err_text.is_empty() {
        events.log(format!("[ADB ERROR] {}", err_text));
    }
    let success = output.status.success()
        && (out_text.contains("Successfully paired") || err_text.contains("Successfully paired"));
    Ok(result(
        success,
        if out_text.is_empty() {
            err_text
        } else {
            out_text
        },
    ))
}

/// Reads the laptop-style battery summary from `dumpsys battery`. Best effort:
/// diagnostics-only output or adb failures simply hide the indicator.
pub async fn get_battery_info(device: String, custom_path: Option<String>) -> Option<BatteryInfo> {
    if validate::device(&device).is_err() {
        return None;
    }
    let adb_path = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb_path);
    cmd.args(["-s", &device, "shell", "dumpsys", "battery"]);
    match output_with_timeout(cmd, Duration::from_secs(5)).await {
        Ok(output) if output.status.success() => {
            parse_dumpsys_battery(&String::from_utf8_lossy(&output.stdout))
        }
        _ => None,
    }
}

/// Probes a connected device for the capabilities that gate UI options:
/// Android SDK/release, declared video/audio encoders and (on Android 12+)
/// cameras with their declared frame rates/zoom range. Individual probes
/// degrade gracefully and stay permissive when they fail.
pub async fn probe_device_capabilities(
    device: String,
    custom_path: Option<String>,
    probe_encoders: bool,
    probe_cameras: bool,
    camera_fallback_label: String,
) -> DeviceCapabilities {
    if validate::device(&device).is_err() {
        return DeviceCapabilities::default();
    }
    let adb_path = get_binary_path("adb", custom_path.clone());
    let mut caps = DeviceCapabilities::default();

    let mut props = create_command(&adb_path);
    props.args([
        "-s",
        &device,
        "shell",
        "echo sdk=$(getprop ro.build.version.sdk); echo release=$(getprop ro.build.version.release)",
    ]);
    if let Ok(output) = output_with_timeout(props, Duration::from_secs(5)).await
        && output.status.success()
    {
        let (sdk, release) = parse_android_props(&String::from_utf8_lossy(&output.stdout));
        caps.android_sdk = sdk;
        caps.android_release = release;
    }

    let probe_cameras = probe_cameras
        && caps
            .android_sdk
            .is_none_or(|sdk| sdk >= MIN_CAMERA_ANDROID_SDK);
    let mut flags: Vec<&str> = Vec::new();
    if probe_encoders {
        flags.push("--list-encoders");
    }
    if probe_cameras {
        flags.push("--list-cameras");
    }
    if flags.is_empty() {
        return caps;
    }

    let scrcpy_path = get_binary_path("scrcpy", custom_path);
    let mut command = create_command(&scrcpy_path);
    command.arg("-s").arg(&device);
    command.args(&flags);
    if let Ok(output) = output_with_timeout(command, Duration::from_secs(20)).await
        && output.status.success()
    {
        let text = format!(
            "{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        if probe_encoders {
            let (video, audio) = parse_encoder_capabilities(&text);
            if video.is_some() || audio.is_some() {
                caps.video_codecs = video;
                caps.audio_codecs = audio;
                caps.encoders_probed = true;
            }
        }
        if probe_cameras && let Some(cameras) = parse_camera_list(&text, &camera_fallback_label) {
            caps.cameras = Some(cameras);
            caps.cameras_probed = true;
        }
    }
    caps
}

pub async fn adb_shell(
    device: String,
    command: String,
    custom_path: Option<String>,
) -> CommandResult {
    if let Err(error) = validate::device(&device) {
        return result(false, error);
    }
    let adb_path = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb_path);
    cmd.arg("-s").arg(&device).arg("shell").arg(&command);
    match output_with_timeout_capped(cmd, Duration::from_secs(10), MAX_TERMINAL_OUTPUT_BYTES).await
    {
        Ok((output, stdout_truncated, _)) => CommandResult {
            success: output.status.success(),
            output: Some(terminal_output(&output.stdout, stdout_truncated)),
            ..CommandResult::default()
        },
        Err(error) => result(false, error),
    }
}

pub async fn run_terminal_command(
    device: Option<String>,
    command_line: String,
    custom_path: Option<String>,
) -> CommandResult {
    let mut parts = match split_args(&command_line) {
        Ok(parts) => parts,
        Err(error) => return result(false, error),
    };
    if parts.is_empty() {
        return result(false, "No command provided");
    }

    let first_part = parts[0].to_lowercase();
    let is_scrcpy = first_part == "scrcpy";
    let is_adb = first_part == "adb";
    let binary_name = if is_scrcpy { "scrcpy" } else { "adb" };
    let exe_path = get_binary_path(binary_name, custom_path);
    if is_adb || is_scrcpy {
        parts.remove(0);
    }

    let mut args = Vec::new();
    let has_serial_flag =
        parts.contains(&"-s".to_string()) || parts.contains(&"--serial".to_string());
    if !has_serial_flag
        && let Some(d) = device
        && !d.is_empty()
    {
        if let Err(error) = validate::device(&d) {
            return result(false, error);
        }
        let is_global_adb = binary_name == "adb"
            && !parts.is_empty()
            && (parts[0] == "devices" || parts[0] == "connect" || parts[0] == "pair");
        if !is_global_adb {
            args.push("-s".to_string());
            args.push(d);
        }
    }
    args.extend(parts);

    let mut command = create_command(&exe_path);
    command.args(&args);
    match output_with_timeout_capped(command, Duration::from_secs(30), MAX_TERMINAL_OUTPUT_BYTES)
        .await
    {
        Ok((output, stdout_truncated, stderr_truncated)) => CommandResult {
            success: output.status.success(),
            binary: Some(binary_name.to_string()),
            stdout: Some(terminal_output(&output.stdout, stdout_truncated)),
            stderr: Some(terminal_output(&output.stderr, stderr_truncated)),
            ..CommandResult::default()
        },
        Err(error) => result(false, error),
    }
}

pub async fn push_file(
    device: String,
    file_path: String,
    custom_path: Option<String>,
) -> CommandResult {
    if let Err(error) = validate::device(&device) {
        return result(false, error);
    }
    let adb_path = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb_path);
    cmd.arg("-s")
        .arg(&device)
        .arg("push")
        .arg(&file_path)
        .arg("/sdcard/Download/");
    match output_with_timeout_capped(cmd, ADB_TRANSFER_TIMEOUT, ADB_TRANSFER_OUTPUT_CAP).await {
        Ok((output, stdout_truncated, stderr_truncated)) => {
            if output.status.success() {
                result(true, "File pushed to Downloads")
            } else {
                let stderr = terminal_output(&output.stderr, stderr_truncated);
                let stdout = terminal_output(&output.stdout, stdout_truncated);
                let detail = if stderr.trim().is_empty() {
                    stdout.trim().to_string()
                } else {
                    stderr.trim().to_string()
                };
                let message = if detail.is_empty() {
                    format!("Transfer failed (exit code {:?})", output.status.code())
                } else {
                    format!("Transfer failed: {}", detail)
                };
                result(false, message)
            }
        }
        Err(error) => result(false, error),
    }
}

pub async fn install_apk(
    device: String,
    file_path: String,
    custom_path: Option<String>,
) -> CommandResult {
    if let Err(error) = validate::device(&device) {
        return result(false, error);
    }
    let adb_path = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb_path);
    cmd.arg("-s").arg(&device).arg("install").arg(&file_path);
    match output_with_timeout_capped(cmd, ADB_TRANSFER_TIMEOUT, ADB_TRANSFER_OUTPUT_CAP).await {
        Ok((output, stdout_truncated, stderr_truncated)) => {
            let out_text = terminal_output(&output.stdout, stdout_truncated);
            let err_text = terminal_output(&output.stderr, stderr_truncated);
            if output.status.success() {
                let stdout = out_text.trim();
                let stderr = err_text.trim();
                let message = if !stdout.is_empty() {
                    stdout
                } else if !stderr.is_empty() {
                    stderr
                } else {
                    "APK installed"
                };
                result(true, message)
            } else {
                result(
                    false,
                    failure_message("APK install failed", &out_text, &err_text, output.status),
                )
            }
        }
        Err(error) => result(false, error),
    }
}

pub async fn kill_adb(
    events: &EventBus,
    custom_path: Option<String>,
) -> Result<CommandResult, String> {
    let adb_path = get_binary_path("adb", custom_path);
    events.log("[SYSTEM] Terminating ADB stack...");
    let mut cmd = create_command(&adb_path);
    cmd.arg("kill-server");
    match output_with_timeout(cmd, Duration::from_secs(5)).await {
        Ok(output) if output.status.success() => {
            events.log("[SYSTEM] ADB Stack Terminated.");
            Ok(result(true, "ADB Stack Terminated"))
        }
        Ok(output) => {
            let err = String::from_utf8_lossy(&output.stderr).trim().to_string();
            let message = if err.is_empty() {
                "adb kill-server failed".to_string()
            } else {
                err
            };
            events.log(format!("[ADB ERROR] {message}"));
            Ok(result(false, message))
        }
        Err(error) => Ok(result(false, error)),
    }
}

/// One-click USB -> wireless switch: read the phone's Wi-Fi IP from its own
/// routing table, lift adbd into TCPIP mode, then point the daemon back at
/// the phone over the network.
pub async fn goto_wireless(
    events: &EventBus,
    device: String,
    custom_path: Option<String>,
) -> Result<serde_json::Value, String> {
    validate::device(&device)?;
    let adb_path = get_binary_path("adb", custom_path);
    events.log("[SYSTEM] Switching to wireless...");

    let mut ip = String::new();
    for (probe, require_wlan) in [
        ("ip -f inet addr show wlan0", false),
        ("ip route get 1.1.1.1", true),
    ] {
        let mut cmd = create_command(&adb_path);
        cmd.args(["-s", &device, "shell", probe]);
        let Ok(output) = output_with_timeout(cmd, Duration::from_secs(5)).await else {
            continue;
        };
        let text = String::from_utf8_lossy(&output.stdout);
        if !output.status.success() || (require_wlan && !text.contains(" dev wlan0")) {
            continue;
        }
        if let Some(found) = find_wlan_ipv4(&text)
            && is_usable_wifi_ipv4(&found)
        {
            ip = found;
            break;
        }
    }
    if ip.is_empty() {
        events.log(
            "[SYSTEM] Could not read the Wi-Fi IP — is the phone actually on a Wi-Fi network?",
        );
        return Ok(
            serde_json::json!({ "success": false, "message": "could not read the device Wi-Fi IPv4" }),
        );
    }

    let target = format!("{}:5555", ip);
    validate::adb_address(&target)?;
    events.log(format!(
        "[SYSTEM] adbd restarting in TCP mode (Wi-Fi IP {}).",
        ip
    ));
    let mut cmd = create_command(&adb_path);
    cmd.args(["-s", &device, "tcpip", "5555"]);
    let output = output_with_timeout(cmd, Duration::from_secs(5)).await?;
    if !output.status.success() {
        let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        let err = if !stderr.is_empty() { stderr } else { stdout };
        events.log(format!("[ADB ERROR] {}", err));
        return Ok(serde_json::json!({
            "success": false,
            "message": if err.is_empty() { "adb tcpip failed".to_string() } else { err }
        }));
    }

    // adbd needs a moment to restart in TCP mode; connecting only once
    // immediately after `adb tcpip` made the first USB -> Wi-Fi switch fail on
    // phones that take longer to reopen port 5555.
    tokio::time::sleep(Duration::from_millis(1200)).await;

    let mut last_error = String::new();
    let mut connected = false;
    let mut last_logged = String::new();
    for attempt in 0..4 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(700)).await;
        }
        let mut cmd = create_command(&adb_path);
        cmd.args(["connect", &target]);
        let output = output_with_timeout(cmd, Duration::from_secs(7)).await;
        let (success_exit, out_text, err_text) = match output {
            Ok(output) => (
                output.status.success(),
                String::from_utf8_lossy(&output.stdout).trim().to_string(),
                String::from_utf8_lossy(&output.stderr).trim().to_string(),
            ),
            Err(error) => {
                last_error = error;
                continue;
            }
        };
        let detail = [out_text.as_str(), err_text.as_str()]
            .into_iter()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
            .join("\n");
        if !detail.is_empty() && detail != last_logged {
            events.log(format!("[ADB] {}", detail));
            last_logged = detail;
        }
        match parse_adb_connect_result(success_exit, &out_text, &err_text) {
            Ok(_) => {
                connected = true;
                break;
            }
            Err(error) => last_error = error,
        }
    }
    if !connected {
        if last_error.is_empty() {
            last_error = "adb connect failed".to_string();
        }
        events.log(format!("[ADB ERROR] {}", last_error));
        return Ok(serde_json::json!({
            "success": false,
            "ip": ip,
            "port": 5555,
            "message": last_error
        }));
    }

    // `adb connect` can report success while the device is still offline or
    // waiting for the on-device authorization prompt. Verify the final state
    // before telling the UI the handoff succeeded.
    let mut state_error = None;
    let mut online = false;
    for attempt in 0..10 {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(300)).await;
        }
        let mut cmd = create_command(&adb_path);
        cmd.arg("devices").arg("-l");
        let Ok(output) = output_with_timeout(cmd, Duration::from_secs(3)).await else {
            continue;
        };
        if !output.status.success() {
            continue;
        }
        let list = parse_adb_devices(&String::from_utf8_lossy(&output.stdout));
        if list.devices.iter().any(|serial| serial == &target) {
            online = true;
            break;
        }
        if let Some(unavailable) = list
            .unavailable
            .iter()
            .find(|unavailable| unavailable.serial == target)
        {
            state_error = Some(format!("{} is {}", target, unavailable.state));
            if unavailable.state == "unauthorized" {
                break;
            }
        }
    }
    if !online {
        let message = state_error.unwrap_or_else(|| format!("{} did not come online", target));
        events.log(format!("[ADB ERROR] {}", message));
        return Ok(serde_json::json!({
            "success": false,
            "ip": ip,
            "port": 5555,
            "message": message
        }));
    }

    events.log(format!(
        "[OK] Wireless ready at {} — you can unplug the cable.",
        target
    ));
    Ok(serde_json::json!({
        "success": true,
        "ip": ip,
        "port": 5555,
        "message": format!("connected to {}", target)
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn rejects_invalid_wireless_addresses() {
        let bus = EventBus::new();
        assert!(adb_connect(&bus, "-s".into(), None, true).await.is_err());
        assert!(
            adb_pair(&bus, "192.168.0.5:0".into(), "123456".into(), None)
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn validates_device_before_shell_or_file_ops() {
        assert!(!adb_shell("-s".into(), "getprop".into(), None).await.success);
        assert!(!push_file("-s".into(), "/tmp/a".into(), None).await.success);
        assert!(
            !install_apk("-s".into(), "/tmp/a.apk".into(), None)
                .await
                .success
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn probe_device_capabilities_reads_sdk_encoders_and_cameras() {
        use std::os::unix::fs::PermissionsExt;
        let dir =
            std::env::temp_dir().join(format!("openscrcpy-probe-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let adb = dir.join("adb");
        std::fs::write(&adb, "#!/bin/sh\nprintf '34\\n14\\n'\n").unwrap();
        std::fs::set_permissions(&adb, std::fs::Permissions::from_mode(0o755)).unwrap();
        let scrcpy = dir.join("scrcpy");
        std::fs::write(
            &scrcpy,
            "#!/bin/sh\nprintf 'List of video encoders:\\n    --video-codec=h264 --video-encoder=x (hw)\\nList of audio encoders:\\n    --audio-codec=opus --audio-encoder=y (hw)\\nList of cameras:\\n    --camera-id=0    (back, 4080x3060, fps={15, 24, 30}, zoom-range=[1.0, 8.0])\\n'\n",
        )
        .unwrap();
        std::fs::set_permissions(&scrcpy, std::fs::Permissions::from_mode(0o755)).unwrap();

        let caps = probe_device_capabilities(
            "device1".into(),
            Some(dir.to_string_lossy().to_string()),
            true,
            true,
            "Camera".into(),
        )
        .await;
        assert_eq!(caps.android_sdk, Some(34));
        assert_eq!(caps.android_release.as_deref(), Some("14"));
        assert_eq!(caps.video_codecs, Some(vec!["h264".to_string()]));
        assert_eq!(caps.audio_codecs, Some(vec!["opus".to_string()]));
        assert!(caps.encoders_probed);
        assert!(caps.cameras_probed);
        let cameras = caps.cameras.expect("cameras");
        assert_eq!(cameras.len(), 1);
        assert_eq!(cameras[0].id, "0");
        assert_eq!(cameras[0].fps, vec![15, 24, 30]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn terminal_command_rejects_unclosed_quotes() {
        let res = run_terminal_command(None, "push 'oops".into(), None).await;
        assert!(!res.success);
        assert!(res.message.unwrap().contains("Unclosed"));
    }
    #[test]
    fn wifi_ipv4_filter_rejects_non_routable_addresses() {
        assert!(is_usable_wifi_ipv4("192.168.1.20"));
        assert!(!is_usable_wifi_ipv4("127.0.0.1"));
        assert!(!is_usable_wifi_ipv4("169.254.1.2"));
        assert!(!is_usable_wifi_ipv4("0.0.0.0"));
        assert!(!is_usable_wifi_ipv4("224.0.0.1"));
        assert!(!is_usable_wifi_ipv4("255.255.255.255"));
    }
}
