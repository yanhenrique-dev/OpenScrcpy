#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use openscrcpy_core::device_tools::{EmulatorAction, NavKey, ToolToggle};
use openscrcpy_platform::device_tools;

fn temp_dir(name: &str) -> PathBuf {
    let base = std::env::temp_dir().join(format!(
        "openscrcpy-tools-{name}-{}-{}",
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

#[tokio::test]
async fn runs_test_lab_commands_screenshots_and_accessibility_audit() {
    let base = temp_dir("mock");
    let log = base.join("adb.log");
    let png = base.join("shot.bin");
    fs::write(&png, b"\x89PNG\r\n\x1a\nfake-png").unwrap();
    let xml = base.join("ui.xml");
    fs::write(
        &xml,
        r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>
<hierarchy rotation="0">
  <node index="0" text="" resource-id="" class="android.widget.FrameLayout" content-desc="" clickable="false" enabled="true" focusable="false" scrollable="false" bounds="[0,0][1080,2400]">
    <node index="1" text="Title" resource-id="com.example:id/title" class="android.widget.TextView" content-desc="" clickable="false" enabled="true" focusable="false" scrollable="false" bounds="[40,80][600,180]" />
    <node index="2" text="" resource-id="com.example:id/save" class="android.widget.Button" content-desc="" clickable="true" enabled="true" focusable="true" scrollable="false" bounds="[800,300][860,360]" />
  </node>
</hierarchy>"#,
    )
    .unwrap();

    let body = format!(
        r#"#!/bin/sh
printf '%s\n' "$*" >> "{log}"
case "$*" in
  *"@@OPENSCRCPY_TOOLS@@"*)
    printf 'Night mode: yes@@OPENSCRCPY_TOOLS@@com.google.android.marvin.talkback.TalkBackService@@OPENSCRCPY_TOOLS@@300@@OPENSCRCPY_TOOLS@@1@@OPENSCRCPY_TOOLS@@0@@OPENSCRCPY_TOOLS@@true@@OPENSCRCPY_TOOLS@@1@@OPENSCRCPY_TOOLS@@0@@OPENSCRCPY_TOOLS@@enabled@@OPENSCRCPY_TOOLS@@2@@OPENSCRCPY_TOOLS@@1@@OPENSCRCPY_TOOLS@@1.30@@OPENSCRCPY_TOOLS@@Physical density: 420\nOverride density: 504\n'
    ;;
  *"shell uiautomator dump"*)
    cat "{xml}"
    ;;
  *"shell wm density"*)
    printf 'Physical density: 420\nOverride density: 504\n'
    ;;
  *"exec-out screencap -p"*)
    printf 'WARNING: multiple displays\n'
    cat "{png}"
    ;;
  *" emu "*)
    printf 'OK\n'
    ;;
  *)
    printf 'ok\n'
    ;;
esac
"#,
        log = log.display(),
        xml = xml.display(),
        png = png.display(),
    );
    write_script(&base, "adb", &body);
    let custom = Some(base.to_string_lossy().to_string());

    let state = device_tools::read_state("device1", custom.clone())
        .await
        .expect("state");
    assert!(state.dark_mode);
    assert!(state.talkback);
    assert!(state.layout_bounds);
    assert_eq!(state.font_scale, 1.3);
    assert_eq!(state.density, 504);

    device_tools::apply_toggle("device1", ToolToggle::DarkMode, true, custom.clone())
        .await
        .unwrap();
    device_tools::set_font_scale("device1", 1.5, custom.clone())
        .await
        .unwrap();
    device_tools::set_display_scale("device1", 1.2, custom.clone())
        .await
        .unwrap();
    device_tools::run_nav_key("device1", NavKey::Home, custom.clone())
        .await
        .unwrap();
    device_tools::type_text("device1", "hello world", custom.clone())
        .await
        .unwrap();
    device_tools::open_deep_link("device1", "myapp://path", custom.clone())
        .await
        .unwrap();

    let emulator = "emulator-5554";
    device_tools::run_emulator_action(
        emulator,
        &EmulatorAction::Gps {
            lat: 59.3293,
            lon: 18.0686,
        },
        custom.clone(),
    )
    .await
    .unwrap();
    device_tools::run_emulator_action(emulator, &EmulatorAction::Fingerprint, custom.clone())
        .await
        .unwrap();
    device_tools::set_network_profile(emulator, "lte", custom.clone())
        .await
        .unwrap();

    let downloads = base.join("Downloads");
    let saved = device_tools::capture_screenshot("device1", &downloads, custom.clone())
        .await
        .expect("screenshot");
    assert!(saved.starts_with(downloads.join("Android Captures")));
    assert_eq!(fs::read(&saved).unwrap(), b"\x89PNG\r\n\x1a\nfake-png");

    let report = device_tools::run_accessibility_audit("device1", custom)
        .await
        .expect("audit");
    assert!(report.contains("TalkBack stops"));
    assert!(report.contains("No label"));
    assert!(report.contains("Touch target"));

    let invocations = fs::read_to_string(&log).unwrap();
    for expected in [
        "cmd uimode night yes",
        "settings put system font_scale 1.50",
        "wm density 504",
        "input keyevent 3",
        "input text 'hello%sworld'",
        "am start -W -a android.intent.action.VIEW -d 'myapp://path'",
        "emu geo fix 18.06860 59.32930",
        "emu finger touch 1",
        "emu network speed lte",
        "emu network delay 30:60",
    ] {
        assert!(
            invocations.lines().any(|line| line.contains(expected)),
            "missing `{expected}` in:\n{invocations}"
        );
    }
    let _ = fs::remove_dir_all(&base);
}
