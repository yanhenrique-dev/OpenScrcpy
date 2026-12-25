//! Async ADB execution for the Test Lab device actions and UI audit.
//!
//! Command validation and parsing live in `openscrcpy_core::device_tools`;
//! this module shells out to `adb` with OpenScrcpy's normal binary resolution
//! and timeout rules.

use std::path::{Path, PathBuf};
use std::time::Duration;

use openscrcpy_core::device_tools::{
    DeviceToolState, EmulatorAction, NavKey, ToolToggle, check_am_start, deep_link_command,
    extract_png, format_accessibility_audit, network_profile, parse_tool_state, parse_ui_hierarchy,
    parse_wm_density, read_state_script, set_display_scale_command, set_font_scale_command,
    type_text_command,
};
use openscrcpy_core::process::{create_command, output_with_timeout_capped};
use openscrcpy_core::validate;

use crate::binaries::get_binary_path;

const TOOL_TIMEOUT: Duration = Duration::from_secs(15);
const LINK_TIMEOUT: Duration = Duration::from_secs(20);
const UI_DUMP_TIMEOUT: Duration = Duration::from_secs(25);
const EMULATOR_TIMEOUT: Duration = Duration::from_secs(30);
const SNAPSHOT_TIMEOUT: Duration = Duration::from_secs(300);
const SCREENSHOT_TIMEOUT: Duration = Duration::from_secs(20);
const MAX_SHELL_OUTPUT_BYTES: usize = 2 * 1024 * 1024;
const MAX_EMULATOR_OUTPUT_BYTES: usize = 1024 * 1024;
const MAX_SCREENSHOT_BYTES: usize = 32 * 1024 * 1024;

async fn output_bounded(
    cmd: tokio::process::Command,
    timeout: Duration,
    cap: usize,
) -> Result<std::process::Output, String> {
    let (output, stdout_truncated, stderr_truncated) =
        output_with_timeout_capped(cmd, timeout, cap).await?;
    if stdout_truncated || stderr_truncated {
        return Err(format!(
            "Command output exceeded the {} byte safety limit.",
            cap
        ));
    }
    Ok(output)
}

fn output_detail(stdout: &[u8], stderr: &[u8], fallback: String) -> String {
    let stderr = String::from_utf8_lossy(stderr).trim().to_string();
    let stdout = String::from_utf8_lossy(stdout).trim().to_string();
    if !stderr.is_empty() {
        stderr
    } else if !stdout.is_empty() {
        stdout
    } else {
        fallback
    }
}

async fn run_shell_timeout(
    device: &str,
    command: &str,
    custom_path: Option<String>,
    timeout: Duration,
) -> Result<String, String> {
    validate::device(device)?;
    let adb = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb);
    cmd.arg("-s").arg(device).arg("shell").arg(command);
    let output = output_bounded(cmd, timeout, MAX_SHELL_OUTPUT_BYTES).await?;
    if !output.status.success() {
        return Err(output_detail(
            &output.stdout,
            &output.stderr,
            format!("adb shell exited with {}", output.status),
        ));
    }
    Ok(String::from_utf8_lossy(&output.stdout).to_string())
}

pub async fn run_shell(
    device: &str,
    command: &str,
    custom_path: Option<String>,
) -> Result<String, String> {
    run_shell_timeout(device, command, custom_path, TOOL_TIMEOUT).await
}

pub async fn read_state(
    device: &str,
    custom_path: Option<String>,
) -> Result<DeviceToolState, String> {
    let output = run_shell_timeout(device, &read_state_script(), custom_path, TOOL_TIMEOUT).await?;
    parse_tool_state(&output)
}

pub async fn apply_toggle(
    device: &str,
    toggle: ToolToggle,
    enabled: bool,
    custom_path: Option<String>,
) -> Result<String, String> {
    run_shell(device, &toggle.set_command(enabled), custom_path).await
}

pub async fn set_font_scale(
    device: &str,
    scale: f32,
    custom_path: Option<String>,
) -> Result<String, String> {
    let command = set_font_scale_command(scale)?;
    run_shell(device, &command, custom_path).await
}

pub async fn set_display_scale(
    device: &str,
    scale: f32,
    custom_path: Option<String>,
) -> Result<String, String> {
    let wm = run_shell(device, "wm density", custom_path.clone()).await?;
    let command = set_display_scale_command(scale, &wm)?;
    run_shell(device, &command, custom_path).await
}

pub async fn run_nav_key(
    device: &str,
    key: NavKey,
    custom_path: Option<String>,
) -> Result<String, String> {
    run_shell(device, key.command(), custom_path).await
}

pub async fn type_text(
    device: &str,
    text: &str,
    custom_path: Option<String>,
) -> Result<String, String> {
    let command = type_text_command(text)?;
    run_shell(device, &command, custom_path).await
}

pub async fn open_deep_link(
    device: &str,
    url: &str,
    custom_path: Option<String>,
) -> Result<String, String> {
    let command = deep_link_command(url)?;
    let output = run_shell_timeout(device, &command, custom_path, LINK_TIMEOUT).await?;
    check_am_start(&output)?;
    Ok(output)
}

async fn run_emulator(
    device: &str,
    args: &[&str],
    custom_path: Option<String>,
    timeout: Duration,
) -> Result<String, String> {
    validate::device(device)?;
    if args
        .iter()
        .any(|arg| arg.chars().any(|character| character.is_control()))
    {
        return Err(
            "Emulator console text cannot contain line breaks or other control characters."
                .to_string(),
        );
    }
    let adb = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb);
    cmd.arg("-s").arg(device).arg("emu").args(args);
    let output = output_bounded(cmd, timeout, MAX_EMULATOR_OUTPUT_BYTES).await?;
    let stdout = String::from_utf8_lossy(&output.stdout).to_string();
    let stderr = String::from_utf8_lossy(&output.stderr).to_string();
    if !output.status.success() {
        return Err(output_detail(
            &output.stdout,
            &output.stderr,
            format!("adb emu exited with {}", output.status),
        ));
    }
    let combined = format!("{stdout}{stderr}");
    if combined.contains("KO:") {
        return Err(combined.trim().to_string());
    }
    Ok(combined.trim().to_string())
}

pub async fn set_network_profile(
    device: &str,
    profile_id: &str,
    custom_path: Option<String>,
) -> Result<String, String> {
    let profile =
        network_profile(profile_id).ok_or_else(|| "Unknown network profile.".to_string())?;
    run_emulator(
        device,
        &["network", "speed", profile.id],
        custom_path.clone(),
        EMULATOR_TIMEOUT,
    )
    .await?;
    run_emulator(
        device,
        &["network", "delay", profile.delay],
        custom_path,
        EMULATOR_TIMEOUT,
    )
    .await?;
    Ok(format!("{} / {}", profile.id, profile.delay))
}

pub async fn run_emulator_action(
    device: &str,
    action: &EmulatorAction,
    custom_path: Option<String>,
) -> Result<String, String> {
    let commands = action.console_commands()?;
    let timeout = match action {
        EmulatorAction::SaveSnapshot(_) | EmulatorAction::LoadSnapshot(_) => SNAPSHOT_TIMEOUT,
        _ => EMULATOR_TIMEOUT,
    };
    for args in commands {
        let refs: Vec<&str> = args.iter().map(String::as_str).collect();
        run_emulator(device, &refs, custom_path.clone(), timeout).await?;
    }
    Ok(String::new())
}

pub async fn capture_screenshot(
    device: &str,
    download_dir: &Path,
    custom_path: Option<String>,
) -> Result<PathBuf, String> {
    validate::device(device)?;
    let adb = get_binary_path("adb", custom_path);
    let mut cmd = create_command(&adb);
    cmd.arg("-s")
        .arg(device)
        .arg("exec-out")
        .arg("screencap")
        .arg("-p");
    let output = output_bounded(cmd, SCREENSHOT_TIMEOUT, MAX_SCREENSHOT_BYTES).await?;
    if !output.status.success() {
        return Err(output_detail(
            &output.stdout,
            &output.stderr,
            format!("screencap exited with {}", output.status),
        ));
    }
    let png =
        extract_png(&output.stdout).ok_or_else(|| "screencap returned no image.".to_string())?;
    let directory = download_dir.join("Android Captures");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create {}: {error}", directory.display()))?;
    let stamp = chrono::Local::now().format("%Y-%m-%d at %H.%M.%S");
    let base = format!("Screenshot {stamp}");
    let mut counter = 1;
    loop {
        let name = if counter == 1 {
            format!("{base}.png")
        } else {
            format!("{base} {counter}.png")
        };
        let path = directory.join(name);
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut file) => {
                use std::io::Write as _;
                file.write_all(png)
                    .map_err(|error| format!("Could not save {}: {error}", path.display()))?;
                return Ok(path);
            }
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                counter += 1;
            }
            Err(error) => {
                return Err(format!("Could not save {}: {error}", path.display()));
            }
        }
    }
}

pub async fn run_accessibility_audit(
    device: &str,
    custom_path: Option<String>,
) -> Result<String, String> {
    validate::device(device)?;
    let remote = format!("/data/local/tmp/openscrcpy_ui_{}.xml", std::process::id());
    let command =
        format!("uiautomator dump {remote} >/dev/null 2>&1 && cat {remote}; rm -f {remote}");
    let mut xml = String::new();
    for attempt in 0..2 {
        let output =
            run_shell_timeout(device, &command, custom_path.clone(), UI_DUMP_TIMEOUT).await?;
        if output.len() > 100 {
            xml = output;
            break;
        }
        if attempt == 0 {
            tokio::time::sleep(Duration::from_millis(600)).await;
        }
    }
    if xml.is_empty() {
        return Err(
            "uiautomator returned nothing. Wait for animations to finish and retry.".to_string(),
        );
    }
    let wm = run_shell(device, "wm density", custom_path)
        .await
        .unwrap_or_default();
    let density = parse_wm_density(&wm)
        .and_then(|density| density.override_density.or(density.physical))
        .unwrap_or(160) as f32;
    let hierarchy = parse_ui_hierarchy(&xml, density)?;
    Ok(format_accessibility_audit(&hierarchy))
}
