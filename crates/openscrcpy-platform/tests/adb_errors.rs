//! Regression tests for ADB failure diagnostics in device discovery and APK
//! installation. Each test plants a fake `adb` executable in a temporary
//! folder, following the same pattern as `mock_sessions.rs`.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use openscrcpy_platform::devices;

fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "openscrcpy-adb-errors-{name}-{}-{}",
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|duration| duration.as_nanos())
            .unwrap_or(0)
    ));
    fs::create_dir_all(&base).unwrap();
    base
}

fn write_script(dir: &Path, name: &str, body: &str) {
    let path = dir.join(name);
    fs::write(&path, body).unwrap();
    let mut permissions = fs::metadata(&path).unwrap().permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).unwrap();
}

fn custom_path(base: &Path) -> Option<String> {
    Some(base.to_string_lossy().to_string())
}

#[tokio::test]
async fn get_devices_includes_stderr_detail_when_adb_fails() {
    let base = temp_dir("devices-stderr");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'error: cannot connect to daemon at tcp:5037\\n' >&2\nexit 1\n",
    );

    let result = devices::get_devices(custom_path(&base)).await;

    assert!(result.error);
    let message = result.message.expect("failure message");
    assert!(message.contains("cannot connect to daemon"), "{message}");
    assert_ne!(message, "ADB returned error", "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn get_devices_uses_stdout_when_stderr_is_empty() {
    let base = temp_dir("devices-stdout");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'error: device offline\\n'\nexit 1\n",
    );

    let result = devices::get_devices(custom_path(&base)).await;

    assert!(result.error);
    let message = result.message.expect("failure message");
    assert!(message.contains("device offline"), "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn get_devices_falls_back_to_exit_code_when_adb_fails_silently() {
    let base = temp_dir("devices-silent");
    write_script(&base, "adb", "#!/bin/sh\nexit 1\n");

    let result = devices::get_devices(custom_path(&base)).await;

    assert!(result.error);
    let message = result.message.expect("failure message");
    assert!(!message.is_empty(), "message must not be empty");
    assert!(message.contains("exit code 1"), "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn get_mdns_devices_includes_stderr_detail_when_adb_fails() {
    let base = temp_dir("mdns-stderr");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'mdns discovery failed: daemon not running\\n' >&2\nexit 1\n",
    );

    let result = devices::get_mdns_devices(custom_path(&base)).await;

    assert!(result.error);
    let message = result.message.expect("failure message");
    assert!(message.contains("mdns discovery failed"), "{message}");
    assert!(message.contains("daemon not running"), "{message}");
    assert_ne!(message, "ADB mdns returned error", "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn get_mdns_devices_falls_back_to_exit_code_when_adb_fails_silently() {
    let base = temp_dir("mdns-silent");
    write_script(&base, "adb", "#!/bin/sh\nexit 1\n");

    let result = devices::get_mdns_devices(custom_path(&base)).await;

    assert!(result.error);
    let message = result.message.expect("failure message");
    assert!(!message.is_empty(), "message must not be empty");
    assert!(message.contains("exit code 1"), "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn install_apk_includes_stdout_detail_when_stderr_is_empty() {
    let base = temp_dir("install-stdout");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'Failure [INSTALL_FAILED_UPDATE_INCOMPATIBLE]\\n'\nexit 1\n",
    );

    let result =
        devices::install_apk("device1".into(), "/tmp/app.apk".into(), custom_path(&base)).await;

    assert!(!result.success);
    let message = result.message.expect("failure message");
    assert!(
        message.contains("INSTALL_FAILED_UPDATE_INCOMPATIBLE"),
        "{message}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn install_apk_includes_stderr_detail_when_failure_is_only_on_stderr() {
    let base = temp_dir("install-stderr");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'adb: failed to install /tmp/app.apk: Failure [INSTALL_FAILED_INVALID_APK]\\n' >&2\nexit 1\n",
    );

    let result =
        devices::install_apk("device1".into(), "/tmp/app.apk".into(), custom_path(&base)).await;

    assert!(!result.success);
    let message = result.message.expect("failure message");
    assert!(message.contains("INSTALL_FAILED_INVALID_APK"), "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn install_apk_prefers_stderr_detail_when_both_streams_report_errors() {
    let base = temp_dir("install-both");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'stdout diagnostic\\n'\nprintf 'stderr diagnostic\\n' >&2\nexit 1\n",
    );

    let result =
        devices::install_apk("device1".into(), "/tmp/app.apk".into(), custom_path(&base)).await;

    assert!(!result.success);
    let message = result.message.expect("failure message");
    assert!(message.contains("stderr diagnostic"), "{message}");
    assert!(!message.contains("stdout diagnostic"), "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn install_apk_falls_back_to_exit_code_when_adb_fails_silently() {
    let base = temp_dir("install-silent");
    write_script(&base, "adb", "#!/bin/sh\nexit 1\n");

    let result =
        devices::install_apk("device1".into(), "/tmp/app.apk".into(), custom_path(&base)).await;

    assert!(!result.success);
    let message = result.message.expect("failure message");
    assert!(!message.is_empty(), "message must not be empty");
    assert!(message.contains("exit code 1"), "{message}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn install_apk_reports_non_empty_message_when_adb_succeeds_silently() {
    let base = temp_dir("install-empty-success");
    write_script(&base, "adb", "#!/bin/sh\nexit 0\n");

    let result =
        devices::install_apk("device1".into(), "/tmp/app.apk".into(), custom_path(&base)).await;

    assert!(result.success);
    assert_eq!(result.message.as_deref(), Some("APK installed"));
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn install_apk_preserves_stdout_message_on_success() {
    let base = temp_dir("install-success");
    write_script(&base, "adb", "#!/bin/sh\nprintf 'Success\\n'\nexit 0\n");

    let result =
        devices::install_apk("device1".into(), "/tmp/app.apk".into(), custom_path(&base)).await;

    assert!(result.success);
    assert_eq!(result.message.as_deref(), Some("Success"));
    let _ = fs::remove_dir_all(&base);
}
