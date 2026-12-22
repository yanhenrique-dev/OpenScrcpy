#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use openscrcpy_core::ScrcpyConfig;
use openscrcpy_platform::devices;
use openscrcpy_platform::session::run_scrcpy;
use openscrcpy_platform::{EventBus, HostPaths, ScrcpyState};

fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "openscrcpy-wireless-{name}-{}-{}",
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

fn state_for(base: &Path) -> Arc<ScrcpyState> {
    let paths = HostPaths {
        app_data_dir: base.join("data"),
        video_dir: base.join("Videos"),
        download_dir: base.join("Downloads"),
        state_file: base.join("data/storage.json"),
    };
    fs::create_dir_all(&paths.app_data_dir).unwrap();
    fs::create_dir_all(&paths.video_dir).unwrap();
    fs::create_dir_all(&paths.download_dir).unwrap();
    Arc::new(ScrcpyState::new(paths))
}

#[tokio::test]
async fn adb_connect_rejects_authentication_failure_reported_on_stderr() {
    let base = temp_dir("auth");
    write_script(
        &base,
        "adb",
        "#!/bin/sh\nprintf 'failed to authenticate to 192.168.1.20:5555\\n' >&2\nexit 0\n",
    );
    let bus = EventBus::new();
    let result = devices::adb_connect(
        &bus,
        "192.168.1.20:5555".into(),
        Some(base.to_string_lossy().to_string()),
        true,
    )
    .await
    .expect("valid address");
    assert!(!result.success);
    assert!(
        result
            .message
            .as_deref()
            .is_some_and(|message| message.contains("failed to authenticate"))
    );
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn goto_wireless_retries_connect_until_device_is_online() {
    let base = temp_dir("switch");
    let count = base.join("connects");
    let connected = base.join("connected");
    let script = format!(
        r#"#!/bin/sh
case "$*" in
  *"shell ip -f inet addr show wlan0"*)
    printf '    inet 192.168.1.20/24 brd 192.168.1.255 scope global wlan0\n'
    ;;
  *"shell ip route get 1.1.1.1"*)
    printf '1.1.1.1 via 192.168.1.1 dev wlan0 src 192.168.1.20\n'
    ;;
  *" tcpip 5555"*)
    touch "{connected}"
    printf 'restarting in TCP mode port: 5555\n'
    ;;
  "connect 192.168.1.20:5555")
    n=0
    [ -f "{count}" ] && n=$(cat "{count}")
    n=$((n + 1))
    printf '%s\n' "$n" > "{count}"
    if [ "$n" -lt 2 ]; then
      printf "failed to connect to '192.168.1.20:5555': Connection refused\n" >&2
      exit 1
    fi
    printf 'connected to 192.168.1.20:5555\n'
    ;;
  "devices -l")
    printf 'List of devices attached\n'
    printf 'device1 device usb:1-1 product:test model:Pixel_8 transport_id:1\n'
    if [ -f "{connected}" ]; then
      printf '192.168.1.20:5555 device product:test model:Pixel_8 transport_id:2\n'
    fi
    ;;
  *)
    printf 'ok\n'
    ;;
esac
"#,
        count = count.display(),
        connected = connected.display()
    );
    write_script(&base, "adb", &script);
    let bus = EventBus::new();
    let result = devices::goto_wireless(
        &bus,
        "device1".into(),
        Some(base.to_string_lossy().to_string()),
    )
    .await
    .expect("valid device");
    assert_eq!(result["success"], true, "{result}");
    assert_eq!(result["ip"], "192.168.1.20");
    let attempts: u32 = fs::read_to_string(&count)
        .unwrap_or_default()
        .trim()
        .parse()
        .unwrap_or(0);
    assert!(attempts >= 2, "expected a connect retry, got {attempts}");
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn goto_wireless_rejects_unauthorized_device_after_connect() {
    let base = temp_dir("unauthorized");
    write_script(
        &base,
        "adb",
        r#"#!/bin/sh
case "$*" in
  *"shell ip -f inet addr show wlan0"*)
    printf '    inet 192.168.1.20/24 brd 192.168.1.255 scope global wlan0\n'
    ;;
  *" tcpip 5555"*)
    printf 'restarting in TCP mode port: 5555\n'
    ;;
  "connect 192.168.1.20:5555")
    printf 'connected to 192.168.1.20:5555\n'
    ;;
  "devices -l")
    printf 'List of devices attached\n'
    printf '192.168.1.20:5555 unauthorized usb:1-1 transport_id:1\n'
    ;;
  *)
    printf 'ok\n'
    ;;
esac
"#,
    );
    let bus = EventBus::new();
    let result = devices::goto_wireless(
        &bus,
        "device1".into(),
        Some(base.to_string_lossy().to_string()),
    )
    .await
    .expect("valid device");
    assert_eq!(result["success"], false, "{result}");
    assert!(
        result["message"]
            .as_str()
            .is_some_and(|message| message.contains("unauthorized")),
        "{result}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn run_scrcpy_rejects_unauthorized_device_before_spawning() {
    let base = temp_dir("preflight");
    write_script(
        &base,
        "adb",
        r#"#!/bin/sh
if [ "$1" = "devices" ] && [ "$2" = "-l" ]; then
  printf 'List of devices attached\n'
  printf '192.168.1.20:5555 unauthorized usb:1-1 transport_id:1\n'
  exit 0
fi
printf 'ok\n'
"#,
    );
    let state = state_for(&base);
    let config = ScrcpyConfig {
        device: "192.168.1.20:5555".into(),
        session_mode: "mic".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };
    let error = run_scrcpy(&state, config)
        .await
        .expect_err("unauthorized device must fail before spawning scrcpy");
    assert!(error.contains("unauthorized"), "{error}");
    assert!(state.sessions.lock().unwrap().is_empty());
    assert!(state.starting_devices.lock().unwrap().is_empty());
    let _ = fs::remove_dir_all(&base);
}
