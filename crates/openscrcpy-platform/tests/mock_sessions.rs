//! Process-level integration tests for the platform services.
//!
//! They plant fake `adb`/`scrcpy` executables in a temporary folder and drive
//! the real session/device plumbing end to end (spawn, event bus, audio codec
//! fallback, start failure and stop), mirroring the automated mock
//! environment used to verify the platform services without a physical phone.

#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use openscrcpy_core::ScrcpyConfig;
use openscrcpy_core::models::SessionStatusEvent;
use openscrcpy_platform::events::AppEvent;
use openscrcpy_platform::session::{run_scrcpy, stop_scrcpy};
use openscrcpy_platform::{HostPaths, ScrcpyState};

fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "openscrcpy-it-{}-{}-{}",
        name,
        std::process::id(),
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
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

fn plant_adb(dir: &Path, log: &Path) -> String {
    let connected = dir.join(".wireless-connected");
    let script = format!(
        r#"#!/bin/sh
printf '%s\n' "$*" >> "{log}"
case "$*" in
  *"devices -l"*)
    printf 'List of devices attached\n'
    printf 'device1 device usb:1-1 product:test model:Pixel_8 transport_id:1\n'
    if [ -f "{connected}" ]; then
      printf '192.168.1.20:5555 device product:test model:Pixel_8 transport_id:2\n'
    fi
    ;;
  *"mdns services"*)
    printf 'List of discovered mdns services\n'
    printf 'adb-Pixel\t_adb-tls-connect._tcp\t192.168.1.20:5555\n'
    ;;
  *"pair "*)
    printf 'Successfully paired to 192.168.1.20:37099 [guid=adb-test]\n'
    ;;
  *"connect "*)
    : > "{connected}"
    printf 'connected to 192.168.1.20:5555\n'
    ;;
  *"shell getprop ro.build.version.sdk"*)
    printf '34\n'
    ;;
  *"shell dumpsys battery"*)
    printf 'Current Battery Service state:\n'
    printf 'AC powered: false\n'
    printf 'USB powered: true\n'
    printf 'Wireless powered: false\n'
    printf 'status: 2\n'
    printf 'level: 85\n'
    printf 'scale: 100\n'
    ;;
  *"shell dumpsys power"*)
    printf 'Display Power: state=ON\n'
    ;;
  *"shell ip -f inet addr show wlan0"*)
    printf '    inet 192.168.1.20/24 brd 192.168.1.255 scope global wlan0\n'
    ;;
  *"shell "*)
    printf 'shell output\n'
    ;;
  *"push "*)
    printf '1 file pushed\n'
    ;;
  *"install "*)
    printf 'Success\n'
    ;;
  *)
    printf 'ok\n'
    ;;
esac
"#,
        log = log.display(),
        connected = connected.display()
    );
    write_script(dir, "adb", &script);
    dir.join("adb").to_string_lossy().to_string()
}

fn plant_scrcpy(dir: &Path, log: &Path, body: &str) -> String {
    let script = format!(
        r#"#!/bin/sh
case "$1" in
  --help|--version)
    printf 'scrcpy 5.1\n'
    exit 0
    ;;
esac
printf '%s|%s\n' "$*" "${{ADB:-unset}}" >> "{log}"
{body}
"#,
        log = log.display(),
        body = body
    );
    write_script(dir, "scrcpy", &script);
    dir.join("scrcpy").to_string_lossy().to_string()
}

fn collect_events(state: &ScrcpyState) -> Arc<Mutex<Vec<AppEvent>>> {
    let events = Arc::new(Mutex::new(Vec::new()));
    let sink = events.clone();
    let mut rx = state.events.subscribe();
    tokio::spawn(async move {
        while let Ok(event) = rx.recv().await {
            sink.lock().unwrap().push(event);
        }
    });
    events
}

fn has_log(events: &Arc<Mutex<Vec<AppEvent>>>, needle: &str) -> bool {
    events
        .lock()
        .unwrap()
        .iter()
        .any(|event| matches!(event, AppEvent::Log(line) if line.contains(needle)))
}

async fn wait_until(timeout: Duration, condition: impl Fn() -> bool) {
    let deadline = tokio::time::Instant::now() + timeout;
    while tokio::time::Instant::now() < deadline {
        if condition() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    assert!(condition(), "condition not reached within {timeout:?}");
}

fn has_status(events: &Arc<Mutex<Vec<AppEvent>>>, device: &str, running: bool) -> bool {
    events.lock().unwrap().iter().any(|event| {
        matches!(
            event,
            AppEvent::Status(SessionStatusEvent {
                device: Some(d),
                running: Some(r),
                ..
            }) if d == device && *r == running
        )
    })
}

fn has_audio_status(events: &Arc<Mutex<Vec<AppEvent>>>, device: &str, status: &str) -> bool {
    events.lock().unwrap().iter().any(|event| {
        matches!(
            event,
            AppEvent::AudioStatus { device: d, status: s } if d == device && s == status
        )
    })
}

fn lines(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(String::from)
        .collect()
}

#[tokio::test]
async fn mock_mirror_session_spawns_with_adb_and_stops_cleanly() {
    let base = temp_dir("mirror");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let adb_log = log_dir.join("adb.log");
    let scrcpy_log = log_dir.join("scrcpy.log");
    plant_adb(&base, &adb_log);
    plant_scrcpy(
        &base,
        &scrcpy_log,
        r#"printf 'INFO: fake scrcpy started\n'
exec sleep 30"#,
    );
    let state = state_for(&base);
    let events = collect_events(&state);
    let config = ScrcpyConfig {
        device: "device1".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };

    run_scrcpy(&state, config).await.expect("session starts");
    wait_until(Duration::from_secs(5), || !lines(&scrcpy_log).is_empty()).await;
    wait_until(Duration::from_secs(5), || {
        has_status(&events, "device1", true)
    })
    .await;
    wait_until(Duration::from_secs(5), || {
        has_audio_status(&events, "device1", "ok")
    })
    .await;

    let launches = lines(&scrcpy_log);
    assert_eq!(launches.len(), 1, "one scrcpy process");
    assert!(launches[0].contains("-s device1"), "{}", launches[0]);
    assert!(
        launches[0].contains("--video-codec=h264"),
        "{}",
        launches[0]
    );
    let canonical_base = base.canonicalize().unwrap();
    assert!(
        launches[0].contains(&format!("|{}", canonical_base.join("adb").display())),
        "ADB env points to the configured fake adb: {}",
        launches[0]
    );
    assert!(
        state.sessions.lock().unwrap().contains_key("device1"),
        "session is registered"
    );

    stop_scrcpy(&state, "device1").await.expect("stop succeeds");
    assert!(state.sessions.lock().unwrap().is_empty());
    wait_until(Duration::from_secs(5), || {
        has_status(&events, "device1", false)
    })
    .await;
    wait_until(Duration::from_secs(5), || {
        has_audio_status(&events, "device1", "off")
    })
    .await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mock_audio_codec_error_falls_back_to_aac_and_recovers() {
    let base = temp_dir("codec");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let adb_log = log_dir.join("adb.log");
    let scrcpy_log = log_dir.join("scrcpy.log");
    let marker = base.join("first-launch");
    plant_adb(&base, &adb_log);
    let body = format!(
        r#"if [ ! -f "{marker}" ]; then
  : > "{marker}"
  printf 'ERROR: Could not create default audio encoder for opus\n' >&2
  exit 1
fi
printf 'INFO: fake scrcpy started with fallback codec\n'
exec sleep 30"#,
        marker = marker.display()
    );
    plant_scrcpy(&base, &scrcpy_log, &body);
    let state = state_for(&base);
    let events = collect_events(&state);
    let config = ScrcpyConfig {
        device: "device1".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };

    run_scrcpy(&state, config).await.expect("session starts");
    // The monitor checks the child every two seconds; allow the first attempt
    // to fail, the log reader to classify it and the retry to spawn.
    wait_until(Duration::from_secs(10), || lines(&scrcpy_log).len() >= 2).await;
    let launches = lines(&scrcpy_log);
    assert!(launches.len() >= 2);
    assert!(
        !launches[0].contains("--audio-codec=aac"),
        "first launch uses the automatic codec: {}",
        launches[0]
    );
    assert!(
        launches[1].contains("--audio-codec=aac"),
        "fallback retries with AAC: {}",
        launches[1]
    );
    wait_until(Duration::from_secs(5), || {
        has_audio_status(&events, "device1", "warning")
    })
    .await;
    wait_until(Duration::from_secs(5), || {
        has_audio_status(&events, "device1", "ok")
    })
    .await;
    assert!(state.sessions.lock().unwrap().contains_key("device1"));

    stop_scrcpy(&state, "device1").await.expect("stop succeeds");
    assert!(state.sessions.lock().unwrap().is_empty());
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mock_missing_scrcpy_binary_reports_start_failure_without_session() {
    let base = temp_dir("missing");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    plant_adb(&base, &log_dir.join("adb.log"));
    // Make the custom folder hermetic even on hosts where a real scrcpy is
    // installed in PATH: the non-executable placeholder makes the spawn fail.
    fs::write(base.join("scrcpy"), b"not an executable").unwrap();
    let state = state_for(&base);
    let events = collect_events(&state);
    let config = ScrcpyConfig {
        device: "device1".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };

    let error = run_scrcpy(&state, config)
        .await
        .expect_err("spawn failure is returned to the caller");
    assert!(
        error.contains("No such file")
            || error.contains("Permission denied")
            || error.contains("scrcpy"),
        "diagnostic error: {error}"
    );
    wait_until(Duration::from_secs(5), || {
        has_status(&events, "device1", false)
    })
    .await;
    assert!(state.sessions.lock().unwrap().is_empty());
    assert!(state.starting_devices.lock().unwrap().is_empty());
    let logs: Vec<String> = events
        .lock()
        .unwrap()
        .iter()
        .filter_map(|event| match event {
            AppEvent::Log(line) => Some(line.clone()),
            _ => None,
        })
        .collect();
    assert!(
        logs.iter()
            .any(|line| line.contains("Failed to start") || line.contains("scrcpy")),
        "a diagnostic is logged: {logs:?}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mock_adb_devices_connect_pair_shell_and_transfers() {
    use openscrcpy_platform::devices;

    let base = temp_dir("devices");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let adb_log = log_dir.join("adb.log");
    plant_adb(&base, &adb_log);
    let custom = Some(base.to_string_lossy().to_string());
    let bus = openscrcpy_platform::EventBus::new();

    let list = devices::get_devices(custom.clone()).await;
    assert!(!list.error);
    assert_eq!(list.devices, vec!["device1".to_string()]);
    assert_eq!(
        list.device_models.get("device1").map(String::as_str),
        Some("Pixel 8")
    );

    let mdns = devices::get_mdns_devices(custom.clone()).await;
    assert!(!mdns.error);
    assert_eq!(mdns.services.len(), 1);
    assert_eq!(mdns.services[0].address, "192.168.1.20:5555");

    let battery = devices::get_battery_info("device1".into(), custom.clone())
        .await
        .expect("battery info");
    assert_eq!(battery.percent, 85);
    assert!(battery.is_charging());
    assert!(battery.usb_powered);

    let connected = devices::adb_connect(&bus, "192.168.1.20:5555".into(), custom.clone(), true)
        .await
        .expect("valid address");
    assert!(connected.success);

    let paired = devices::adb_pair(
        &bus,
        "192.168.1.20:37099".into(),
        "123456".into(),
        custom.clone(),
    )
    .await
    .expect("valid address");
    assert!(paired.success);

    let shell = devices::adb_shell("device1".into(), "echo hi".into(), custom.clone()).await;
    assert!(shell.success);
    assert!(shell.output.unwrap_or_default().contains("shell output"));

    let push = devices::push_file("device1".into(), "/tmp/sample.txt".into(), custom.clone()).await;
    assert!(push.success);
    assert!(push.message.unwrap_or_default().contains("File pushed"));

    let install =
        devices::install_apk("device1".into(), "/tmp/sample.apk".into(), custom.clone()).await;
    assert!(install.success);
    assert!(install.message.unwrap_or_default().contains("Success"));

    let terminal =
        devices::run_terminal_command(Some("device1".into()), "adb shell echo hi".into(), custom)
            .await;
    assert!(terminal.success);
    assert_eq!(terminal.binary.as_deref(), Some("adb"));
    assert!(terminal.stdout.unwrap_or_default().contains("shell output"));

    let invocations = lines(&adb_log);
    assert!(
        invocations
            .iter()
            .any(|line| line == "connect 192.168.1.20:5555"),
        "{invocations:?}"
    );
    assert!(
        invocations
            .iter()
            .any(|line| line.contains("pair 192.168.1.20:37099 123456")),
        "{invocations:?}"
    );
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mock_server_connection_failure_retries_and_recovers() {
    let base = temp_dir("server-retry");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let adb_log = log_dir.join("adb.log");
    let scrcpy_log = log_dir.join("scrcpy.log");
    let marker = base.join("first-launch");
    plant_adb(&base, &adb_log);
    let body = format!(
        r#"if [ ! -f "{marker}" ]; then
  : > "{marker}"
  printf 'Aborted\n' >&2
  printf 'ERROR: Server connection failed\n' >&2
  exit 1
fi
printf '[server] INFO: Device: [samsung] SM-A055M (Android 15)\n'
printf 'INFO: fake scrcpy started after retry\n'
exec sleep 30"#,
        marker = marker.display()
    );
    plant_scrcpy(&base, &scrcpy_log, &body);
    let state = state_for(&base);
    let events = collect_events(&state);
    let config = ScrcpyConfig {
        device: "device1".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };

    run_scrcpy(&state, config).await.expect("session starts");
    wait_until(Duration::from_secs(12), || lines(&scrcpy_log).len() >= 2).await;
    wait_until(Duration::from_secs(5), || {
        has_log(
            &events,
            "scrcpy could not connect to the device server; retrying (1/2)",
        )
    })
    .await;
    let launches = lines(&scrcpy_log);
    assert_eq!(launches.len(), 2, "one initial launch and one retry");
    assert!(state.sessions.lock().unwrap().contains_key("device1"));
    let ended_early = events.lock().unwrap().iter().any(|event| {
        matches!(
            event,
            AppEvent::Status(SessionStatusEvent {
                device: Some(device),
                running: Some(false),
                ..
            }) if device == "device1"
        )
    });
    assert!(
        !ended_early,
        "the transient failure must not end the session"
    );

    stop_scrcpy(&state, "device1").await.expect("stop succeeds");
    wait_until(Duration::from_secs(5), || {
        has_status(&events, "device1", false)
    })
    .await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mock_server_connection_failure_stops_after_retry_limit() {
    let base = temp_dir("server-retry-limit");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let adb_log = log_dir.join("adb.log");
    let scrcpy_log = log_dir.join("scrcpy.log");
    plant_adb(&base, &adb_log);
    plant_scrcpy(
        &base,
        &scrcpy_log,
        r#"printf 'Aborted\n' >&2
printf 'ERROR: Server connection failed\n' >&2
exit 1"#,
    );
    let state = state_for(&base);
    let events = collect_events(&state);
    let config = ScrcpyConfig {
        device: "device1".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };

    run_scrcpy(&state, config).await.expect("session starts");
    wait_until(Duration::from_secs(20), || {
        state.sessions.lock().unwrap().is_empty()
    })
    .await;
    assert_eq!(
        lines(&scrcpy_log).len(),
        3,
        "initial attempt plus two retries"
    );
    wait_until(Duration::from_secs(5), || {
        has_status(&events, "device1", false)
    })
    .await;
    wait_until(Duration::from_secs(5), || {
        has_log(
            &events,
            "could not connect to the device server after 3 attempts",
        )
    })
    .await;
    let _ = fs::remove_dir_all(&base);
}

#[tokio::test]
async fn mock_server_connection_retry_keeps_audio_fallback_codec() {
    let base = temp_dir("server-retry-codec");
    let log_dir = base.join("logs");
    fs::create_dir_all(&log_dir).unwrap();
    let adb_log = log_dir.join("adb.log");
    let scrcpy_log = log_dir.join("scrcpy.log");
    let first = base.join("first");
    let second = base.join("second");
    plant_adb(&base, &adb_log);
    let body = format!(
        r#"if [ ! -f "{first}" ]; then
  : > "{first}"
  printf 'ERROR: Could not create default audio encoder for opus\n' >&2
  exit 1
fi
if [ ! -f "{second}" ]; then
  : > "{second}"
  printf 'ERROR: Server connection failed\n' >&2
  exit 1
fi
printf 'INFO: fake scrcpy started with fallback codec after startup retry\n'
exec sleep 30"#,
        first = first.display(),
        second = second.display()
    );
    plant_scrcpy(&base, &scrcpy_log, &body);
    let state = state_for(&base);
    let events = collect_events(&state);
    let config = ScrcpyConfig {
        device: "device1".into(),
        scrcpy_path: Some(base.to_string_lossy().to_string()),
        ..ScrcpyConfig::default()
    };

    run_scrcpy(&state, config).await.expect("session starts");
    wait_until(Duration::from_secs(15), || lines(&scrcpy_log).len() >= 3).await;
    let launches = lines(&scrcpy_log);
    assert!(
        !launches[0].contains("--audio-codec=aac"),
        "first launch uses the automatic codec: {}",
        launches[0]
    );
    assert!(
        launches[1].contains("--audio-codec=aac"),
        "codec fallback retries with AAC: {}",
        launches[1]
    );
    assert!(
        launches[2].contains("--audio-codec=aac"),
        "startup retry preserves the fallback codec: {}",
        launches[2]
    );
    wait_until(Duration::from_secs(5), || {
        has_log(
            &events,
            "scrcpy could not connect to the device server; retrying (1/2)",
        )
    })
    .await;
    assert!(state.sessions.lock().unwrap().contains_key("device1"));

    stop_scrcpy(&state, "device1").await.expect("stop succeeds");
    let _ = fs::remove_dir_all(&base);
}
