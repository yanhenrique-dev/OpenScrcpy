//! GPUI integration tests and pure-helper unit tests.

use std::collections::HashMap;
use std::sync::Arc;

use gpui_kit::test::TestWindowExt;
use gpui_kit::{AppContext, Entity, TestAppContext, WindowOptions};
use openscrcpy_core::ColorMode;
use openscrcpy_core::capabilities::Capabilities;
use openscrcpy_core::device_caps::{CameraCapability, DeviceCapabilities, parse_camera_list};
use openscrcpy_core::i18n::Locale;
use openscrcpy_core::models::{CommandResult, MdnsDevice};
use openscrcpy_core::storage::KeyValueStore as _;
use openscrcpy_platform::storage::FileStore;
use openscrcpy_platform::{HostPaths, ScrcpyState};
use tokio::sync::mpsc::unbounded_channel;

use crate::app::{
    AlertState, AppView, UiMessage, device_groups, format_device_label, unique_unconnected_mdns,
    upgrade_pairing_target,
};

fn test_view(cx: &mut TestAppContext) -> (gpui_kit::AnyWindowHandle, Entity<AppView>) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let rt = Box::leak(Box::new(runtime)).handle().clone();
    let base = std::env::temp_dir().join(format!(
        "openscrcpy-gpui-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&base).unwrap();
    let paths = HostPaths {
        app_data_dir: base.clone(),
        video_dir: base.join("Videos"),
        download_dir: base.join("Downloads"),
        state_file: base.join("storage.json"),
    };
    let store = Arc::new(FileStore::open(&paths.state_file));
    let state = Arc::new(ScrcpyState::new(paths));
    let (tx, rx) = unbounded_channel();
    cx.update(gpui_kit::init);
    let mut content = None;
    let window = cx.add_window(|window, cx| {
        let view = cx.new(|cx| AppView::new(state, store, rt, tx, rx, window, cx));
        content = Some(view.clone());
        gpui_kit::base::Root::new(view, window, cx)
    });
    let view = content.expect("the test window ran its builder");
    (window.into(), view)
}

const HOST_FLAGS: &[&str] = &[
    "video-codec",
    "video-bit-rate",
    "max-size",
    "max-fps",
    "camera-fps",
    "orientation",
    "audio-codec",
    "audio-source",
    "audio-dup",
    "require-audio",
    "keyboard",
    "mouse",
    "otg",
    "no-video",
    "no-audio",
    "no-window",
    "always-on-top",
    "fullscreen",
    "window-borderless",
    "record",
    "stay-awake",
    "keep-active",
    "turn-screen-off",
    "render-driver",
    "new-display",
    "flex-display",
    "vd-name",
    "vd-desktop-mode",
    "background-color",
    "camera-torch",
    "camera-zoom",
    "camera-ar",
    "camera-id",
    "camera-facing",
    "camera-high-speed",
    "camera-size",
    "video-source",
    "list-cameras",
    "list-encoders",
    "ignore-video-encoder-constraints",
];

fn host_caps(options: &[&str], audio_sources: &[&str]) -> Capabilities {
    Capabilities::for_test(options, audio_sources)
}

#[gpui_kit::test]
fn device_capabilities_gate_modes_options_and_codecs(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["old".into(), "modern".into()];
            view.active_device = "old".into();
            view.config.device = "old".into();
            view.scrcpy_status.found = true;
            view.scrcpy_checked_once = true;
            view.scrcpy_capabilities = host_caps(HOST_FLAGS, &["output", "mic", "playback"]);
            view.device_capabilities.insert(
                "old".into(),
                DeviceCapabilities {
                    android_sdk: Some(29),
                    android_release: Some("10".into()),
                    video_codecs: Some(vec!["h264".into()]),
                    audio_codecs: Some(vec!["opus".into()]),
                    cameras: None,
                    encoders_probed: true,
                    cameras_probed: false,
                },
            );
            view.config.session_mode = "camera".into();
            view.reconcile_with_capabilities(cx);
            assert_eq!(view.config.session_mode, "mirror");
            assert!(!view.mode_available("camera"));
            assert!(!view.mode_available("mic"));
            assert!(view.mode_available("desktop"));
            assert!(!view.audio_available());
            assert!(!view.video_codec_available("h265"));
            assert!(view.video_codec_available("h264"));
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("audio-enabled").is_none());
        assert!(window.try_find("audio-unavailable-panel").is_some());
        window.within("capture-tabs").click(1, cx);
        assert_eq!(view.read(cx).config.session_mode, "mirror");
        window.within("capture-tabs").click(3, cx);
        assert_eq!(view.read(cx).config.session_mode, "mirror");
    })
    .unwrap();

    let mut limited_host = HOST_FLAGS.to_vec();
    limited_host.retain(|flag| {
        !matches!(
            *flag,
            "camera-torch"
                | "camera-zoom"
                | "ignore-video-encoder-constraints"
                | "audio-dup"
                | "flex-display"
                | "background-color"
                | "vd-name"
        )
    });
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.active_device = "modern".into();
            view.config.device = "modern".into();
            view.scrcpy_capabilities = host_caps(&limited_host, &["output", "mic", "playback"]);
            view.device_capabilities.insert(
                "modern".into(),
                DeviceCapabilities {
                    android_sdk: Some(31),
                    android_release: Some("12".into()),
                    video_codecs: Some(vec!["h264".into(), "h265".into()]),
                    audio_codecs: Some(vec!["opus".into(), "aac".into()]),
                    cameras: Some(vec![CameraCapability {
                        id: "0".into(),
                        label: "0: back · 4080x3060 · fps 15/24/30".into(),
                        facing: Some("back".into()),
                        width: Some(4080),
                        height: Some(3060),
                        fps: vec![15, 24, 30],
                        zoom_max: Some(1.0),
                    }]),
                    encoders_probed: true,
                    cameras_probed: true,
                },
            );
            view.config.session_mode = "camera".into();
            view.config.camera_id = Some("0".into());
            view.config.fps = Some(15);
            view.reconcile_with_capabilities(cx);
            assert_eq!(view.config.session_mode, "camera");
            assert!(view.mode_available("camera"));
            assert!(view.audio_available());
            assert!(!view.audio_source_available("playback"));
            assert!(view.audio_source_available("output"));
            assert!(view.video_codec_available("h264"));
            assert!(view.video_codec_available("h265"));
            assert!(!view.video_codec_available("av1"));
            assert!(view.mic_codec_available("aac"));
            assert!(!view.audio_dup_available());
            let fps_options = crate::combos::options_for(view, crate::combos::SelectField::Fps);
            let fps_values: Vec<&str> = fps_options.iter().map(|(v, _)| v.as_str()).collect();
            assert_eq!(fps_values, vec!["", "15", "24", "30"]);
            let codec_options = crate::combos::options_for(view, crate::combos::SelectField::Codec);
            let codec_values: Vec<&str> = codec_options.iter().map(|(v, _)| v.as_str()).collect();
            assert_eq!(codec_values, vec!["h264", "h265"]);
            view.config.fps = Some(120);
            view.reconcile_with_capabilities(cx);
            // The persisted preference is preserved; only the effective start
            // config strips the value the camera cannot use.
            assert_eq!(view.config.fps, Some(120));
            assert_eq!(view.effective_config().fps, None);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("camera-codec-select").is_some());
        assert!(
            window.try_find("codec-select").is_none(),
            "camera mode must not render a duplicate codec selector"
        );
        assert!(window.try_find("camera-torch").is_none());
        assert!(window.try_find("camera-zoom-help").is_none());
        assert!(window.try_find("ignore-constraints-switch").is_none());
    })
    .unwrap();

    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.config.session_mode = "desktop".into();
            view.config.flex_display = Some(true);
            view.config.background_color = Some("#123456".into());
            view.config.vd_name = Some("My Display".into());
            view.config.vd_desktop_mode = Some(true);
            view.config.ignore_video_encoder_constraints = Some(true);
            let effective = view.effective_config();
            assert_eq!(effective.session_mode, "desktop");
            assert_eq!(effective.flex_display, Some(false));
            assert_eq!(effective.background_color, Some(String::new()));
            assert_eq!(effective.vd_name, Some(String::new()));
            // Android 12 device cannot use Android 17 desktop-mode eligibility;
            // the persisted preference is preserved.
            assert_eq!(view.config.vd_desktop_mode, Some(true));
            assert_eq!(effective.vd_desktop_mode, Some(false));
            assert_eq!(effective.ignore_video_encoder_constraints, Some(false));
            let _ = cx;
        });
    });
}

#[gpui_kit::test]
fn capture_mode_tabs_and_searchable_combobox_update_config(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.within("capture-tabs").click(3, cx);
        assert_eq!(view.read(cx).config.session_mode, "mic");
        window.render_frame(cx);
        assert!(window.try_find("mic-source-select").is_some());
        window.click("mic-bitrate-select", cx);
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.mic_bitrate.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(true)
        );
    })
    .unwrap();
    cx.simulate_input(handle, "256");
    cx.simulate_keystrokes(handle, "enter");
    assert_eq!(
        view.read_with(cx, |view, _| view.config.mic_bitrate),
        Some(256)
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.mic_bitrate.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(false)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn switches_and_settings_language_work(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let before = view.read(cx).config.hid_keyboard.unwrap_or(false);
        window.click("hid-keyboard", cx);
        assert_eq!(view.read(cx).config.hid_keyboard.unwrap_or(false), !before);
        window.render_frame(cx);
        window.click("settings-btn", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_some());
        window.click("language-select", cx);
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.language.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(true)
        );
    })
    .unwrap();
    cx.simulate_input(handle, "pt-BR");
    cx.simulate_keystrokes(handle, "enter");
    assert_eq!(cx.update(|cx| view.read(cx).i18n.locale()), Locale::PtBr);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_some());
        assert_eq!(
            window.find("log-terminal-input").placeholder(),
            Some("Digite um comando (ex.: adb shell, scrcpy --help)…")
        );
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_closes_language_picker_before_settings_menu(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-btn", cx);
        window.render_frame(cx);
        window.click("language-select", cx);
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.language.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(true)
        );
    })
    .unwrap();

    cx.simulate_input(handle, "fr");
    cx.simulate_keystrokes(handle, "escape");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.language.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(false),
            "Escape must close the language dropdown first"
        );
        assert!(
            window.try_find("settings-menu").is_some(),
            "closing the language dropdown must keep settings open"
        );
        assert_eq!(view.read(cx).i18n.locale(), Locale::En);
    })
    .unwrap();

    cx.simulate_keystrokes(handle, "escape");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("settings-menu").is_none(),
            "a second Escape must close the settings menu"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn log_copy_buttons_reveal_only_on_hover_or_keyboard_focus(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let ids = cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.logs.add("alpha entry", None);
            view.logs.add("beta entry", None);
            cx.notify();
        });
        view.read(cx)
            .visible_logs()
            .iter()
            .map(|entry| entry.id)
            .collect::<Vec<_>>()
    });
    assert_eq!(ids.len(), 2);

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        for id in &ids {
            assert!(
                !window.find(("log-copy-line", *id)).visible(),
                "per-line copy starts hidden"
            );
        }

        // Hovering one row reveals only that row's copy button.
        window.hover(("log-line-row", ids[0]), cx);
        window.render_frame(cx);
        assert!(window.find(("log-copy-line", ids[0])).visible());
        assert!(
            !window.find(("log-copy-line", ids[1])).visible(),
            "only the hovered row reveals its copy button"
        );

        // Move focus away from the pointer so keyboard focus is the only
        // reason a copy button can become visible.
        window.hover("log-copy-btn", cx);
        window.render_frame(cx);
        assert!(!window.find(("log-copy-line", ids[0])).visible());

        let mut focused_copy = None;
        for _ in 0..96 {
            window.focus_next(cx);
            window.render_frame(cx);
            if let Some(id) = ids
                .iter()
                .find(|id| window.find(("log-copy-line", **id)).visible())
            {
                focused_copy = Some(*id);
                break;
            }
        }
        let focused_copy = focused_copy.expect("tabbing reaches a per-line copy button");
        assert!(
            window.find(("log-copy-line", focused_copy)).visible(),
            "keyboard focus must reveal the focused copy button"
        );
        let other = ids
            .iter()
            .find(|id| **id != focused_copy)
            .expect("second log row");
        assert!(
            !window.find(("log-copy-line", *other)).visible(),
            "keyboard focus must not reveal other rows"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn alert_overlay_renders_and_closes(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.show_alert("Download Failed".into(), "reason".into(), "error");
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("alert-panel").label(), Some("Download Failed"));
        assert_eq!(
            window.find("alert-panel").role(),
            Some(gpui_kit::Role::AlertDialog)
        );
        assert!(window.try_find("alert-close").is_none());
        assert_eq!(window.find("alert-action").label(), Some("OK"));
    })
    .unwrap();
    cx.update(|cx| view.update(cx, |view, _| view.close_alert()));
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("alert-panel").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn sidebar_lists_devices_and_markup_switches_mode(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["emulator-5554".into()];
            view.device_models
                .insert("emulator-5554".into(), "Pixel 8".into());
            view.device_batteries.insert(
                "emulator-5554".into(),
                openscrcpy_core::adb::BatteryInfo {
                    percent: 85,
                    state: openscrcpy_core::adb::BatteryState::Charging,
                    ac_powered: false,
                    usb_powered: true,
                    wireless_powered: false,
                    dock_powered: false,
                },
            );
            view.active_device = "emulator-5554".into();
            view.config.device = "emulator-5554".into();
            view.running_devices = vec!["emulator-5554".into()];
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Header renders, sidebar shows the friendly model, battery and Live badge.
        assert_eq!(
            window.find("stop-session-btn").label(),
            Some("Stop session")
        );
        assert_eq!(
            window.find(("device-select", 0usize)).label(),
            Some("Pixel 8 — Live")
        );
        assert_eq!(
            window.find(("device-battery", 0usize)).label(),
            Some("Battery: 85% (Charging)")
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn transport_button_group_switches_between_usb_and_wireless(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let usb = "R5CT1234ABCD".to_string();
    let wireless = "adb-PhoneXYZ._adb-tls-connect._tcp".to_string();
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec![usb.clone(), wireless.clone()];
            view.device_models.insert(usb.clone(), "Pixel 7".into());
            view.device_models
                .insert(wireless.clone(), "Pixel 7".into());
            view.active_device = usb.clone();
            view.config.device = usb.clone();
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let wireless_id = gpui_kit::ElementId::Name(format!("transport-{wireless}").into());
        window.click(wireless_id, cx);
        assert_eq!(view.read(cx).active_device, wireless);
        assert_eq!(view.read(cx).config.device, wireless);
        window.render_frame(cx);
        window.click(
            gpui_kit::ElementId::Name(format!("transport-{usb}").into()),
            cx,
        );
        assert_eq!(view.read(cx).active_device, usb);
    })
    .unwrap();
}

#[gpui_kit::test]
fn timer_tick_schedules_battery_poll_and_prunes_removed_devices(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["device1".into()];
            view.timer_tick(cx);
            assert!(view.battery_in_flight.contains("device1"));
            assert!(view.battery_last_polled.contains_key("device1"));

            view.device_batteries.insert(
                "device1".into(),
                openscrcpy_core::adb::BatteryInfo {
                    percent: 50,
                    state: openscrcpy_core::adb::BatteryState::Discharging,
                    ac_powered: false,
                    usb_powered: false,
                    wireless_powered: false,
                    dock_powered: false,
                },
            );
            view.battery_last_polled
                .insert("device1".into(), std::time::Instant::now());
            view.handle_devices(
                DeviceListResult::default(),
                None,
                false,
                true,
                view.device_request_generation,
                cx,
            );
            assert!(view.device_batteries.is_empty());
            assert!(view.battery_last_polled.is_empty());
        });
    });
}

#[test]
fn cameras_parse_both_scrcpy_help_formats() {
    let output = "\
--camera-id=0 (Back camera)\n\
--camera-id=1 (Front camera)\n\
- [2] (1920x1080) Ultra-wide camera\n\
[3] (1280x720)\n";
    let cameras: Vec<(String, String)> = parse_camera_list(output, "Camera")
        .unwrap()
        .into_iter()
        .map(|camera| (camera.id, camera.label))
        .collect();
    assert_eq!(
        cameras,
        vec![
            ("0".to_string(), "0: Back camera".to_string()),
            ("1".to_string(), "1: Front camera".to_string()),
            (
                "2".to_string(),
                "2: Ultra-wide camera (1920x1080)".to_string()
            ),
            ("3".to_string(), "3: Camera (1280x720)".to_string()),
        ]
    );
}

#[test]
fn device_labels_and_groups_match_the_frontend() {
    assert_eq!(
        format_device_label("adb-SM-S911B._adb-tls-connect._tcp"),
        "SM-S911B"
    );
    assert_eq!(
        format_device_label("adb-Phone (2)._adb-tls-connect._udp"),
        "Phone (2)"
    );
    assert_eq!(format_device_label("emulator-5554"), "emulator-5554");

    let mut friendly = HashMap::new();
    friendly.insert("usb-serial".to_string(), "Phone".to_string());
    friendly.insert(
        "adb-Phone._adb-tls-connect._tcp".to_string(),
        "Phone".to_string(),
    );
    let groups = device_groups(
        &[
            "usb-serial".to_string(),
            "adb-Phone._adb-tls-connect._tcp".to_string(),
        ],
        &friendly,
        &HashMap::new(),
    );
    assert_eq!(groups.len(), 1);
    assert_eq!(
        groups[0].1,
        vec![
            "usb-serial".to_string(),
            "adb-Phone._adb-tls-connect._tcp".to_string()
        ]
    );
}

#[test]
fn mdns_helpers_prefer_pairing_services_and_hide_connected() {
    let mdns = vec![
        MdnsDevice {
            name: "adb-Phone".into(),
            service: "_adb-tls-connect._tcp".into(),
            address: "192.168.0.5:5555".into(),
        },
        MdnsDevice {
            name: "adb-Phone".into(),
            service: "_adb-tls-pairing._tcp".into(),
            address: "192.168.0.5:37099".into(),
        },
        MdnsDevice {
            name: "adb-Other".into(),
            service: "_adb-tls-connect._tcp".into(),
            address: "192.168.0.6:5555".into(),
        },
    ];
    let unconnected = unique_unconnected_mdns(&mdns, &["192.168.0.5:37099".to_string()]);
    assert_eq!(unconnected.len(), 1);
    assert_eq!(unconnected[0].name, "adb-Other");
}

#[gpui_kit::test]
fn config_changes_are_persisted_to_the_file_store(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("hid-keyboard", cx);
        view.update(cx, |view, _| view.persist_config());
        let stored = view.read_with(cx, |view, _| {
            view.store
                .get(openscrcpy_core::storage::CONFIG_KEY)
                .expect("persisted config")
        });
        let parsed: openscrcpy_core::ScrcpyConfig = serde_json::from_str(&stored).unwrap();
        assert_eq!(parsed.hid_keyboard, Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn desktop_panel_controls_and_all_capture_modes_render(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.config.session_mode = "desktop".into();
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("vd-preset-select").is_some());
        assert!(window.try_find("vd-desktop-mode").is_some());
        window.click("vd-desktop-mode", cx);
        assert_eq!(view.read(cx).config.vd_desktop_mode, Some(true));
        window.render_frame(cx);
        window.click("flex-display-btn", cx);
        assert_eq!(view.read(cx).config.flex_display, Some(true));
        window.render_frame(cx);
        window.click("ratio-lock-btn", cx);
        assert_eq!(view.read(cx).config.aspect_ratio_lock, Some(false));
        window.render_frame(cx);
        window.click("vd-preset-select", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.simulate_input(handle, "1440");
    cx.simulate_keystrokes(handle, "enter");
    assert_eq!(
        view.read_with(cx, |view, _| (view.config.vd_width, view.config.vd_height)),
        (Some(2560), Some(1440))
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.update(|cx| {
        view.update(cx, |view, _| view.persist_config());
    });
    for (mode, marker) in [
        ("camera", "refresh-lenses-btn"),
        ("mic", "mic-source-select"),
        ("mirror", "res-select"),
    ] {
        cx.update(|cx| {
            view.update(cx, |view, cx| {
                view.config.session_mode = mode.into();
                cx.notify();
            });
        });
        cx.update_window(handle, |_, window, cx| {
            window.render_frame(cx);
            assert!(
                window.try_find(marker).is_some(),
                "missing {marker} in {mode} mode"
            );
            if mode == "camera" {
                assert!(
                    window.try_find("res-select").is_some(),
                    "camera mode must expose the resolution selector"
                );
            }
        })
        .unwrap();
    }
}

#[gpui_kit::test]
fn config_tooltips_and_record_path_button_render(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("bitrate-help").is_some(),
            "mirror mode must render the bitrate help button"
        );
        assert!(
            window.try_find("record-path-change").is_some(),
            "record path change button must stay available"
        );
        assert!(window.try_find("vd-width-help").is_none());
        assert!(window.try_find("vd-height-help").is_none());
    })
    .unwrap();

    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.config.session_mode = "desktop".into();
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            window.try_find("bitrate-help").is_some(),
            "desktop mode must keep the bitrate help button"
        );
        assert!(
            window.try_find("vd-width-help").is_some(),
            "desktop mode must render the virtual display width help button"
        );
        assert!(
            window.try_find("vd-height-help").is_some(),
            "desktop mode must render the virtual display height help button"
        );
        assert!(
            window.try_find("record-path-change").is_some(),
            "desktop mode must keep the record path change button"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn saving_main_window_geometry_persists_bounds(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        let store = view.read(cx).store.clone();
        crate::save_main_window_geometry(store.as_ref(), window);
        let state = openscrcpy_core::storage::load_main_window_state(store.as_ref())
            .expect("persisted window geometry");
        assert!(state.width >= 960.0);
        assert!(state.height >= 640.0);
    })
    .unwrap();
}

#[gpui_kit::test]
fn overlay_keyboard_navigation_drives_combobox_and_settings_menu(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("res-select", cx);
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.resolution.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(true)
        );
    })
    .unwrap();
    cx.simulate_input(handle, "3840");
    cx.simulate_keystrokes(handle, "enter");
    assert_eq!(
        view.read_with(cx, |view, _| view.config.res.clone()),
        Some("3840".to_string())
    );
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.resolution.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(false)
        );
        window.click("settings-btn", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_some());
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_none());
        window.click("res-select", cx);
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.resolution.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(true)
        );
    })
    .unwrap();
    cx.simulate_keystrokes(handle, "escape");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let combo_id = view.read(cx).combos.resolution.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).expanded(),
            Some(false)
        );
        assert_eq!(view.read(cx).config.res.clone(), Some("3840".to_string()));
    })
    .unwrap();
}

#[gpui_kit::test]
fn render_panic_shows_error_boundary_and_exports_diagnostics(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, _| {
            view.trigger_render_panic = true;
            std::fs::create_dir_all(&view.state.paths.download_dir).unwrap();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("error-boundary").is_some());
        assert_eq!(
            window.find("error-boundary").role(),
            Some(gpui_kit::Role::Dialog)
        );
        assert!(window.try_find("error-reboot-btn").is_some());
        assert!(window.try_find("error-export-btn").is_some());
        let boundary = view.read_with(cx, |view, _| view.error_boundary.clone());
        assert!(
            boundary
                .as_deref()
                .is_some_and(|message| message.contains("simulated render panic"))
        );
        window.click("error-export-btn", cx);
        window.render_frame(cx);
        let status = view.read_with(cx, |view, _| view.error_diagnostic_status.clone());
        assert!(status.is_some());
        let saved =
            std::fs::read_dir(view.read_with(cx, |view, _| view.state.paths.download_dir.clone()))
                .unwrap()
                .count();
        assert_eq!(saved, 1);
    })
    .unwrap();
}

#[gpui_kit::test]
fn stale_update_check_results_are_ignored_and_checks_wait_for_install(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "2.4.0".into(),
        notes: "- Notes".into(),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v2.4.0".into(),
        download_url: None,
        signature: None,
        asset_name: None,
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.app_update_check_generation = 1;
            view.check_app_update(cx, false);
            assert_eq!(view.app_update_check_generation, 2);
            assert!(view.app_update_checking);
            view.handle_app_update(Ok(Some(update.clone())), true, 1, cx);
            assert!(view.app_update.is_none());
            assert!(view.app_update_checking);
            view.handle_app_update(Ok(Some(update)), true, 2, cx);
            assert_eq!(
                view.app_update.as_ref().map(|info| info.latest.as_str()),
                Some("2.4.0")
            );
            assert!(!view.app_update_checking);

            view.is_updating_app = true;
            let generation = view.app_update_check_generation;
            view.check_app_update(cx, false);
            assert_eq!(view.app_update_check_generation, generation);
            assert!(!view.app_update_checking);
        });
    });
}

#[gpui_kit::test]
fn manual_platform_update_renders_inline_in_about_modal(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let download_url =
        "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.4.0/OpenScrcpy_2.4.0_macos-universal.dmg"
            .to_string();
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "2.4.0".into(),
        notes: "### Highlights\n\n- Faster updates".into(),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v2.4.0".into(),
        download_url: Some(download_url),
        signature: None,
        asset_name: Some("OpenScrcpy_2.4.0_macos-universal.dmg".into()),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.open_app_update_view();
            view.app_update = Some(update);
            view.app_update_checking = true;
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let button = window.find("about-check-update");
        assert_eq!(button.disabled(), Some(true));
        assert_eq!(
            button.label(),
            Some(view.read(cx).tr("header.checkingAppUpdate").as_str())
        );
        assert!(window.try_find("about-update-panel").is_some());
        assert!(window.try_find("alert-panel").is_none());
        let action = window.find("about-update-action");
        assert_eq!(
            action.label(),
            Some(view.read(cx).tr("alerts.updateDownloadBtn").as_str())
        );
        assert!(window.try_find("about-update-github").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn update_progress_handles_unknown_size_and_cancel_action(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.show_about = true;
            view.app_update = Some(openscrcpy_platform::updater::AppUpdate {
                latest: "9.9.9".into(),
                notes: String::new(),
                url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
                download_url: None,
                signature: None,
                asset_name: None,
            });
            view.is_updating_app = true;
            view.app_update_install_generation = 4;
            view.app_update_cancel = Some(cancel.clone());
            view.handle_app_update_progress(2 * 1024 * 1024, None, 4, cx);
            assert_eq!(view.app_update_downloaded, 2 * 1024 * 1024);
            assert_eq!(view.app_update_total, None);
            view.handle_app_update_progress(1024 * 1024, Some(4 * 1024 * 1024), 4, cx);
            assert_eq!(view.app_update_downloaded, 1024 * 1024);
            assert_eq!(view.app_update_total, Some(4 * 1024 * 1024));
            // Stale generations are ignored.
            view.handle_app_update_progress(3 * 1024 * 1024, None, 3, cx);
            assert_eq!(view.app_update_downloaded, 1024 * 1024);
            assert_eq!(view.app_update_total, Some(4 * 1024 * 1024));
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-update-progress").is_some());
        assert!(window.try_find("about-update-cancel").is_some());
        window.click("about-update-cancel", cx);
        window.render_frame(cx);
    })
    .unwrap();
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            assert!(cancel.load(std::sync::atomic::Ordering::Relaxed));
            assert!(!view.is_updating_app);
            assert_eq!(view.app_update_downloaded, 0);
            assert_eq!(view.app_update_total, None);
            assert!(view.app_update_cancel.is_none());
            view.handle_app_update_installed(Ok(Some("/tmp/ignored".into())), 4, cx);
            assert!(view.pending_restart_at.is_none());
            assert!(!view.alert.open);
        });
    });
}

#[gpui_kit::test]
fn installed_update_remembers_restart_program(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.is_updating_app = true;
            view.app_update_install_generation = 9;
            view.handle_app_update_installed(
                Ok(Some(
                    "/home/user/Downloads/OpenScrcpy_2.5.1_amd64.AppImage".into(),
                )),
                9,
                cx,
            );
            assert_eq!(
                view.pending_restart_program.as_deref(),
                Some(std::path::Path::new(
                    "/home/user/Downloads/OpenScrcpy_2.5.1_amd64.AppImage"
                ))
            );
            assert!(view.pending_restart_at.is_some());
            assert!(!view.is_updating_app);
            assert!(!view.alert.open);
            cx.notify();
        });
    });
}

#[gpui_kit::test]
fn installable_update_renders_inline_actions_in_about_modal(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let release_url =
        "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v2.1.0".to_string();
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "2.1.0".into(),
        notes: "### Highlights\n\n- Fixes".into(),
        url: release_url,
        download_url: Some(
            "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v2.1.0/OpenScrcpy_2.1.0_amd64.AppImage"
                .into(),
        ),
        signature: Some("c2ln".into()),
        asset_name: Some("OpenScrcpy_2.1.0_amd64.AppImage".into()),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.open_app_update_view();
            view.app_update = Some(update);
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("alert-panel").is_none());
        assert!(window.try_find("about-update-panel").is_some());
        assert_eq!(
            window.find("about-update-action").label(),
            Some(view.read(cx).tr("alerts.updateInstallBtn").as_str())
        );
        assert_eq!(
            window.find("about-update-github").label(),
            Some(view.read(cx).tr("alerts.updateOpenBtn").as_str())
        );
    })
    .unwrap();
}

#[test]
fn pairing_target_upgrades_when_pairing_service_appears() {
    let connect = MdnsDevice {
        name: "adb-phone-1".into(),
        service: "_adb-tls-connect._tcp".into(),
        address: "192.168.0.10:37000".into(),
    };
    let pairing = MdnsDevice {
        name: "adb-phone-2".into(),
        service: "_adb-tls-pairing._tcp".into(),
        address: "192.168.0.10:37123".into(),
    };
    let other = MdnsDevice {
        name: "adb-other".into(),
        service: "_adb-tls-pairing._tcp".into(),
        address: "192.168.0.20:37200".into(),
    };
    assert_eq!(
        upgrade_pairing_target(Some(connect.clone()), &[other.clone(), pairing.clone()]),
        Some(pairing.clone())
    );
    assert_eq!(
        upgrade_pairing_target(Some(connect.clone()), std::slice::from_ref(&other)),
        Some(connect)
    );
    assert_eq!(upgrade_pairing_target(None, &[pairing]), None);
}

#[gpui_kit::test]
fn progress_alert_blocks_escape_until_install_finishes(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.alert = AlertState {
                open: true,
                title: "Updating".into(),
                message: "Downloading".into(),
                progress: Some(0.5),
                ..AlertState::default()
            };
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(view.read(cx).alert.open);
        view.update(cx, |view, cx| {
            view.alert.progress = None;
            cx.notify();
        });
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(!view.read(cx).alert.open);
    })
    .unwrap();
}

#[gpui_kit::test]
fn escape_closes_onboarding(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.onboarding_open = true;
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(!view.read(cx).onboarding_open);
    })
    .unwrap();
}

#[gpui_kit::test]
fn stale_device_responses_are_ignored_and_models_replaced(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.device_request_generation = 2;
            let stale = DeviceListResult {
                devices: vec!["stale-device".into()],
                ..Default::default()
            };
            view.handle_devices(stale, None, false, true, 1, cx);
            assert!(view.devices.is_empty());

            let mut fresh = DeviceListResult {
                devices: vec!["fresh-device".into()],
                ..Default::default()
            };
            fresh
                .device_models
                .insert("fresh-device".into(), "Pixel 8".into());
            view.handle_devices(fresh, None, false, true, 2, cx);
            assert_eq!(view.devices, vec!["fresh-device".to_string()]);
            assert_eq!(
                view.device_models.get("fresh-device").map(String::as_str),
                Some("Pixel 8")
            );

            let next = DeviceListResult {
                devices: vec!["fresh-device".into()],
                ..Default::default()
            };
            view.handle_devices(next, None, false, true, 2, cx);
            assert!(
                view.device_models.is_empty(),
                "unplugged models must be pruned on the next fetch"
            );
        });
    });
}

#[gpui_kit::test]
fn log_console_and_comboboxes_expose_semantic_roles(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("log-scroll").role(), Some(gpui_kit::Role::Log));
        let combo_id = view.read(cx).combos.resolution.state.entity_id();
        assert_eq!(
            window.find(("multi-combo-box", combo_id)).role(),
            Some(gpui_kit::Role::ComboBox)
        );
        assert!(window.try_find("res-select").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn modal_focus_traps_tab_and_restores_previous_focus(cx: &mut TestAppContext) {
    use crate::app::ModalKind;

    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        view.update(cx, |view, cx| {
            view.show_alert("Title".into(), "Message".into(), "info");
            cx.notify();
        });
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .modal_focus_handle(ModalKind::Alert)
                .contains_focused(window, cx),
            "opening a modal moves focus into its focus-trap container"
        );
        assert!(
            view.read(cx).alert_action_focus.is_focused(window),
            "the primary alert action receives initial focus"
        );
    })
    .unwrap();

    cx.simulate_keystrokes(handle, "tab");

    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            view.read(cx)
                .modal_focus_handle(ModalKind::Alert)
                .contains_focused(window, cx),
            "Tab must stay inside the modal while it is open"
        );
        view.update(cx, |view, cx| {
            view.close_alert();
            cx.notify();
        });
        window.render_frame(cx);
        assert!(
            view.read(cx).focus_handle.is_focused(window),
            "closing the modal restores the previously focused control"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn color_mode_switch_toggles_theme_and_persists(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("theme-switch").is_none());
        assert!(window.try_find("color-mode-system").is_none());
        window.click("settings-btn", cx);
        window.render_frame(cx);
        assert!(window.try_find("color-tabs").is_none());
        assert!(window.try_find("color-mode-system").is_none());
        assert_eq!(
            window.find("theme-switch").role(),
            Some(gpui_kit::Role::Switch)
        );

        window.click("theme-switch", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).color_mode, ColorMode::Dark);
        assert_eq!(
            view.read(cx)
                .store
                .get(openscrcpy_core::storage::COLOR_MODE_KEY)
                .as_deref(),
            Some("dark")
        );

        window.click("theme-switch", cx);
        window.render_frame(cx);
        assert_eq!(view.read(cx).color_mode, ColorMode::Light);
        assert_eq!(
            view.read(cx)
                .store
                .get(openscrcpy_core::storage::COLOR_MODE_KEY)
                .as_deref(),
            Some("light")
        );
        assert!(window.try_find("theme-switch").is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn header_update_badge_opens_about_with_inline_update(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "9.9.9".into(),
        notes: "- Notes".into(),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
        download_url: None,
        signature: None,
        asset_name: None,
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.app_update = Some(update);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("header-update-badge").is_some());
        window.click("header-update-badge", cx);
        window.render_frame(cx);
        assert!(window.try_find("about-panel").is_some());
        assert!(window.try_find("about-update-panel").is_some());
        assert!(!view.read(cx).alert.open);
    })
    .unwrap();
}

#[gpui_kit::test]
fn settings_menu_actions_open_about_modal_without_manual_guide(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-btn", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_some());
        for id in ["engine-select-folder", "engine-reset-path", "engine-about"] {
            assert!(
                window.try_find(id).is_some(),
                "missing {id} in settings menu"
            );
        }
        assert!(
            window.try_find("engine-help").is_none(),
            "manual setup guide trigger must be removed"
        );
        window.click("engine-about", cx);
        window.render_frame(cx);
        assert!(window.try_find("settings-menu").is_none());
        assert!(window.try_find("about-panel").is_some());
        assert!(window.try_find("help-panel").is_none());
        window.click("about-close", cx);
        window.render_frame(cx);
        assert!(window.try_find("about-panel").is_none());
        assert!(
            view.read(cx).settings_button_focus.is_focused(window),
            "closing About opened from settings must restore the gear button focus"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn original_theme_palette_is_preserved(cx: &mut TestAppContext) {
    use gpui_kit::component::ActiveTheme as _;

    let (_handle, _view) = test_view(cx);
    cx.update(|cx| {
        let primary: gpui_kit::Hsla = gpui_kit::rgb(0x3B5CF6).into();
        let on_primary: gpui_kit::Hsla = gpui_kit::rgb(0xFAFAFA).into();

        crate::theme::apply_color_mode(ColorMode::Light, cx);
        let light = crate::theme::tokens(cx);
        assert_eq!(light.primary, primary);
        assert_eq!(light.on_primary, on_primary);
        assert_eq!(light.status_info, primary);
        assert_eq!(
            light.status_ok,
            gpui_kit::Hsla::from(gpui_kit::rgb(0x1E7F3C))
        );
        assert_eq!(cx.theme().colors.border, light.border_base);
        assert_eq!(cx.theme().colors.input, light.border_base);
        assert_eq!(cx.theme().colors.link, light.accent_text);
        assert_eq!(cx.theme().colors.primary, light.primary);

        crate::theme::apply_color_mode(ColorMode::Dark, cx);
        let dark = crate::theme::tokens(cx);
        assert_eq!(dark.primary, primary);
        assert_eq!(dark.on_primary, on_primary);
        assert_eq!(
            dark.status_info,
            gpui_kit::Hsla::from(gpui_kit::rgb(0x8FA6FF))
        );
        assert_eq!(cx.theme().colors.border, dark.border_base);
        assert_eq!(cx.theme().colors.input, dark.border_base);
        assert_eq!(cx.theme().colors.link, dark.accent_text);
        assert_eq!(cx.theme().colors.info, dark.status_info);
    });
}

#[gpui_kit::test]
fn semantic_button_colors_meet_wcag_aa_contrast(cx: &mut TestAppContext) {
    use gpui_kit::component::ActiveTheme as _;

    fn relative_luminance(color: gpui_kit::Hsla) -> f32 {
        let rgb = color.to_rgb();
        let linear = |channel: f32| {
            if channel <= 0.04045 {
                channel / 12.92
            } else {
                ((channel + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(rgb.r) + 0.7152 * linear(rgb.g) + 0.0722 * linear(rgb.b)
    }
    fn contrast(a: gpui_kit::Hsla, b: gpui_kit::Hsla) -> f32 {
        let (lighter, darker) = {
            let (la, lb) = (relative_luminance(a), relative_luminance(b));
            if la >= lb { (la, lb) } else { (lb, la) }
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    let (_handle, _view) = test_view(cx);
    cx.update(|cx| {
        for mode in [ColorMode::Dark, ColorMode::Light] {
            crate::theme::apply_color_mode(mode, cx);
            let colors = cx.theme().colors;
            let variants = [
                (
                    "danger",
                    colors.button_danger,
                    colors.button_danger_foreground,
                ),
                (
                    "danger hover",
                    colors.button_danger_hover,
                    colors.button_danger_foreground,
                ),
                (
                    "danger active",
                    colors.button_danger_active,
                    colors.button_danger_foreground,
                ),
                (
                    "success",
                    colors.button_success,
                    colors.button_success_foreground,
                ),
                (
                    "success hover",
                    colors.button_success_hover,
                    colors.button_success_foreground,
                ),
                (
                    "success active",
                    colors.button_success_active,
                    colors.button_success_foreground,
                ),
                (
                    "warning",
                    colors.button_warning,
                    colors.button_warning_foreground,
                ),
                (
                    "warning hover",
                    colors.button_warning_hover,
                    colors.button_warning_foreground,
                ),
                (
                    "warning active",
                    colors.button_warning_active,
                    colors.button_warning_foreground,
                ),
                ("info", colors.button_info, colors.button_info_foreground),
                (
                    "info hover",
                    colors.button_info_hover,
                    colors.button_info_foreground,
                ),
                (
                    "info active",
                    colors.button_info_active,
                    colors.button_info_foreground,
                ),
                (
                    "primary",
                    colors.button_primary,
                    colors.button_primary_foreground,
                ),
                (
                    "primary hover",
                    colors.button_primary_hover,
                    colors.button_primary_foreground,
                ),
                (
                    "primary active",
                    colors.button_primary_active,
                    colors.button_primary_foreground,
                ),
            ];
            for (name, background, foreground) in variants {
                let ratio = contrast(background, foreground);
                assert!(
                    ratio >= 4.5,
                    "{mode:?} {name} button contrast {ratio:.2} is below WCAG AA"
                );
            }
        }
    });
}

#[gpui_kit::test]
fn inline_connect_and_pair_errors_render_as_alerts(cx: &mut TestAppContext) {
    use crate::app::SidebarTab;

    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.connect_error = Some("Could not connect: refused".into());
            view.pair_error = Some("Could not pair: bad code".into());
            view.sidebar_tab = SidebarTab::Wireless;
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("connect-error").is_some());
        assert!(window.try_find("pair-error").is_some());
    })
    .unwrap();
}

#[test]
fn connection_failure_classifier_maps_raw_adb_messages() {
    use crate::app::{ConnectionFailureKind, classify_connection_failure};

    assert_eq!(
        classify_connection_failure("failed to authenticate to 192.168.0.10:5555"),
        ConnectionFailureKind::Auth
    );
    assert_eq!(
        classify_connection_failure("device unauthorized"),
        ConnectionFailureKind::Auth
    );
    assert_eq!(
        classify_connection_failure(
            "adb: failed to connect to 192.168.0.10:5555: Connection refused"
        ),
        ConnectionFailureKind::Network
    );
    assert_eq!(
        classify_connection_failure("192.168.0.10:5555 did not come online"),
        ConnectionFailureKind::Network
    );
    assert_eq!(
        classify_connection_failure("Failed: Wrong password or pairing code"),
        ConnectionFailureKind::PairingCode
    );
    assert_eq!(
        classify_connection_failure("error: protocol fault (couldn't read status)"),
        ConnectionFailureKind::ProtocolFault
    );
    assert_eq!(
        classify_connection_failure("unexpected modem glitch"),
        ConnectionFailureKind::Generic
    );
}

#[gpui_kit::test]
fn connect_auth_failure_shows_localized_hint(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.handle_messages(
                vec![UiMessage::AdbConnect {
                    ip: "192.168.0.10:5555".into(),
                    result: Ok(CommandResult {
                        success: false,
                        message: Some("failed to authenticate to 192.168.0.10:5555".into()),
                        ..Default::default()
                    }),
                    retried: false,
                }],
                cx,
            );
            let error = view.connect_error.as_deref().expect("connect error");
            let hint = view.tr("sidebar.connectHintAuth");
            assert!(error.contains(&hint), "connect_error missing hint: {error}");
            assert!(
                error.contains("failed to authenticate"),
                "connect_error lost cause: {error}"
            );
            let log_hint = view.tr("logs.connectionAuthTip");
            let logs: Vec<String> = view
                .logs
                .logs()
                .iter()
                .map(|entry| entry.text.clone())
                .collect();
            assert!(logs.contains(&log_hint), "{logs:?}");
        });
    });
}

#[gpui_kit::test]
fn connect_network_failure_shows_localized_connection_hint(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.handle_messages(
                vec![UiMessage::AdbConnect {
                    ip: "192.168.0.10:5555".into(),
                    result: Ok(CommandResult {
                        success: false,
                        message: Some(
                            "adb: failed to connect to 192.168.0.10:5555: Connection refused"
                                .into(),
                        ),
                        ..Default::default()
                    }),
                    retried: false,
                }],
                cx,
            );
            let error = view.connect_error.as_deref().expect("connect error");
            let hint = view.tr("sidebar.connectHintNetwork");
            assert!(error.contains(&hint), "connect_error missing hint: {error}");
            assert!(error.contains("Connection refused"), "{error}");
            let log_hint = view.tr("logs.connectionStaleTip");
            let logs: Vec<String> = view
                .logs
                .logs()
                .iter()
                .map(|entry| entry.text.clone())
                .collect();
            assert!(logs.contains(&log_hint), "{logs:?}");
        });
    });
}

#[gpui_kit::test]
fn inline_pair_failure_with_wrong_code_shows_code_hint(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.handle_messages(
                vec![UiMessage::AdbPair {
                    ip: "192.168.0.10:37123".into(),
                    result: Ok(CommandResult {
                        success: false,
                        message: Some("Failed: Wrong password or pairing code".into()),
                        ..Default::default()
                    }),
                    request_generation: 0,
                }],
                cx,
            );
            let error = view.pair_error.as_deref().expect("pair error");
            let hint = view.tr("sidebar.connectHintPairing");
            assert!(error.contains(&hint), "pair_error missing hint: {error}");
            assert!(error.contains("Wrong password or pairing code"), "{error}");
        });
    });
}

#[gpui_kit::test]
fn pairing_modal_protocol_fault_shows_kill_adb_hint(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    let target = MdnsDevice {
        name: "adb-phone".into(),
        service: "_adb-tls-pairing._tcp".into(),
        address: "192.168.0.10:37123".into(),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.pairing_target = Some(target.clone());
            view.modal_pair_request = Some((target.address.clone(), 7));
            view.handle_messages(
                vec![UiMessage::AdbPair {
                    ip: target.address.clone(),
                    result: Ok(CommandResult {
                        success: false,
                        message: Some("error: protocol fault (couldn't read status)".into()),
                        ..Default::default()
                    }),
                    request_generation: 7,
                }],
                cx,
            );
            assert!(view.modal_code_error);
            let message = view
                .modal_code_error_message
                .as_deref()
                .expect("modal error message");
            let hint = view.tr("sidebar.connectHintProtocol");
            assert!(
                message.contains(&hint),
                "modal_error missing hint: {message}"
            );
            assert!(message.contains("protocol fault"), "{message}");

            view.open_pairing(target, cx);
            assert!(!view.modal_code_error);
            assert!(view.modal_code_error_message.is_none());
        });
    });
}

#[gpui_kit::test]
fn invalid_connect_address_shows_localized_validation_error(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.connect_device("not a valid address".into(), cx);
            let error = view.connect_error.as_deref().expect("connect error");
            let expected = view.tr("sidebar.invalidAddress");
            assert_eq!(error, expected);
            assert!(!error.contains("Invalid ADB address"), "{error}");
        });
    });
}

#[gpui_kit::test]
fn pair_validation_errors_are_localized(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.pair_device("192.168.0.10:37123".into(), "123".into(), cx);
            let expected_code = view.tr("sidebar.invalidPairingCode");
            assert_eq!(view.pair_error.as_deref(), Some(expected_code.as_str()));

            view.pair_device("bad address".into(), "123456".into(), cx);
            let expected_address = view.tr("sidebar.invalidAddress");
            assert_eq!(view.pair_error.as_deref(), Some(expected_address.as_str()));
        });
    });
}

#[gpui_kit::test]
fn generic_connect_failure_keeps_cause_and_localized_fallback_hint(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.handle_messages(
                vec![UiMessage::AdbConnect {
                    ip: "192.168.0.10:5555".into(),
                    result: Ok(CommandResult {
                        success: false,
                        message: Some("unexpected modem glitch".into()),
                        ..Default::default()
                    }),
                    retried: false,
                }],
                cx,
            );
            let error = view.connect_error.as_deref().expect("connect error");
            let hint = view.tr("sidebar.connectHintGeneric");
            assert!(error.contains(&hint), "connect_error missing hint: {error}");
            assert!(error.contains("unexpected modem glitch"), "{error}");

            view.handle_messages(
                vec![UiMessage::AdbConnect {
                    ip: "192.168.0.10:5555".into(),
                    result: Err("adb binary crashed".into()),
                    retried: false,
                }],
                cx,
            );
            let error = view.connect_error.as_deref().expect("connect error");
            assert!(error.contains(&hint), "connect_error missing hint: {error}");
            assert!(error.contains("adb binary crashed"), "{error}");
        });
    });
}

#[gpui_kit::test]
fn superseded_manual_refresh_never_sticks_the_busy_state(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.refresh_devices(cx, true, false);
            assert!(view.is_refreshing);
            let manual_generation = view.manual_refresh_generation.expect("manual lease");
            // A competing request supersedes the manual response.
            view.device_request_generation += 1;
            view.handle_devices(
                DeviceListResult::default(),
                None,
                true,
                false,
                manual_generation,
                cx,
            );
            assert!(!view.is_refreshing);
            assert!(view.manual_refresh_generation.is_none());
        });
    });
}

#[gpui_kit::test]
fn settled_refresh_owns_busy_state_until_its_completion_message(cx: &mut TestAppContext) {
    use crate::app::UiMessage;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.refresh_devices_until_settled(cx, std::time::Duration::ZERO);
            let generation = view.settle_generation.expect("settle lease");
            assert!(view.is_refreshing);
            // Manual/background refreshes are ignored while a lease is held.
            view.refresh_devices(cx, true, false);
            assert_eq!(view.manual_refresh_generation, None);
            view.handle_messages(vec![UiMessage::RefreshSettled { generation }], cx);
            assert!(!view.is_refreshing);
            assert!(view.settle_generation.is_none());
        });
    });
}

#[gpui_kit::test]
fn timer_tick_persists_config_without_rendering(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("hid-keyboard", cx);
    })
    .unwrap();
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            assert!(view.config_dirty);
            view.config_change_at =
                Some(std::time::Instant::now() - std::time::Duration::from_secs(1));
            view.timer_tick(cx);
            assert!(!view.config_dirty);
            let stored = view
                .store
                .get(openscrcpy_core::storage::CONFIG_KEY)
                .expect("config persisted by timer");
            let parsed: openscrcpy_core::ScrcpyConfig = serde_json::from_str(&stored).unwrap();
            assert_eq!(parsed.hid_keyboard, Some(true));
        });
    });
}

#[gpui_kit::test]
fn waiting_pairing_poll_only_runs_while_window_is_visible(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    let target = MdnsDevice {
        name: "adb-phone".into(),
        service: "_adb-tls-connect._tcp".into(),
        address: "192.168.0.10:37000".into(),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.pairing_target = Some(target);
            view.window_visible = false;
            view.last_pair_poll = std::time::Instant::now() - std::time::Duration::from_secs(10);
            view.timer_tick(cx);
            let paused = view.last_pair_poll;

            view.window_visible = true;
            view.last_pair_poll = std::time::Instant::now() - std::time::Duration::from_secs(10);
            view.timer_tick(cx);
            assert!(view.last_pair_poll > paused);
        });
    });
}

#[gpui_kit::test]
fn pairing_modal_caps_code_to_six_digits_and_disables_empty_ok(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let target = MdnsDevice {
        name: "adb-phone".into(),
        service: "_adb-tls-pairing._tcp".into(),
        address: "192.168.0.10:37123".into(),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.pairing_target = Some(target);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("pair-modal-confirm").disabled(), Some(true));
    })
    .unwrap();
    cx.simulate_input(handle, "1234567");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).modal_code_input.read(cx).value().as_ref(),
            "123456"
        );
        assert_ne!(window.find("pair-modal-confirm").disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn log_console_does_not_yank_scrollback_when_user_scrolled_up(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            for i in 0..80 {
                view.logs.add(format!("line {i}"), None);
            }
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        // Let prepaint apply the initial scroll-to-bottom, then render once more
        // so the stick flag reflects the bottom offset.
        window.render_frame(cx);
        assert!(view.read(cx).log_stick);
        let max = view.read(cx).log_scroll.max_offset().y;
        assert!(max > gpui_kit::px(0.));

        view.update(cx, |view, cx| {
            view.log_scroll
                .set_offset(gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)));
            cx.notify();
        });
        window.render_frame(cx);
        assert!(!view.read(cx).log_stick, "scrolled-up console unsticks");

        view.update(cx, |view, cx| {
            view.logs.add("new line while reading", None);
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).log_scroll.offset().y,
            gpui_kit::px(0.),
            "new logs must not jump the console to the bottom"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn desktop_display_name_input_caps_at_64_chars(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.config.session_mode = "desktop".into();
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("cp-vd-name").placeholder(), Some("scrcpy"));
        window.click("cp-vd-name", cx);
    })
    .unwrap();
    let long = "a".repeat(70);
    cx.simulate_input(handle, &long);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).vd_name_input.read(cx).value().to_string(),
            "a".repeat(64)
        );
        assert_eq!(
            view.read(cx).config.vd_name.clone().unwrap(),
            "a".repeat(64)
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_update_check_status_and_highlights_render_inline(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "9.9.9".into(),
        notes: "## OpenScrcpy 9.9.9\n\n### Downloads\n\n| Platform | Assets |\n| --- | --- |\n| Linux | AppImage |\n\n### Highlights\n\n- **Clean** update card\n- Compact notes\n\n### Validation\n\n- tests".into(),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
        download_url: None,
        signature: None,
        asset_name: None,
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.show_about = true;
            view.app_update_check_generation = 3;
            view.handle_app_update(Ok(Some(update.clone())), false, 3, cx);
            assert_eq!(
                view.app_update.as_ref().map(|info| info.latest.as_str()),
                Some("9.9.9")
            );
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-update-panel").is_some());
        assert!(
            window.try_find("about-update-notes").is_none(),
            "release notes stay collapsed by default"
        );
        assert!(window.try_find("alert-panel").is_none());
        window.click("about-update-notes-toggle", cx);
        window.render_frame(cx);
        assert!(window.try_find("about-update-notes").is_some());
        window.click("about-update-notes-toggle", cx);
        window.render_frame(cx);
        assert!(window.try_find("about-update-notes").is_none());
    })
    .unwrap();

    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.app_update_check_generation = 4;
            view.handle_app_update(Ok(None), false, 4, cx);
            assert!(view.app_update.is_none());
            assert_eq!(
                view.app_update_feedback,
                crate::app::AppUpdateFeedback::UpToDate
            );
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-update-status").is_some());
        assert!(window.try_find("about-update-panel").is_none());
        assert!(window.try_find("alert-panel").is_none());
    })
    .unwrap();

    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.app_update_check_generation = 5;
            view.handle_app_update(Err("offline".into()), false, 5, cx);
            assert_eq!(
                view.app_update_feedback,
                crate::app::AppUpdateFeedback::Failed("offline".into())
            );
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-update-status").is_some());
        assert!(window.try_find("alert-panel").is_none());
    })
    .unwrap();

    // A failed manual re-check with a known update stays visible beside the card.
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.app_update_check_generation = 6;
            view.handle_app_update(Ok(Some(update)), false, 6, cx);
            view.app_update_check_generation = 7;
            view.handle_app_update(Err("rate limited".into()), false, 7, cx);
            assert_eq!(
                view.app_update_feedback,
                crate::app::AppUpdateFeedback::Failed("rate limited".into())
            );
            assert!(view.app_update.is_some());
            assert!(!view.alert.open);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-update-panel").is_some());
        assert!(window.try_find("about-update-status").is_some());
        assert!(window.try_find("alert-panel").is_none());
    })
    .unwrap();

    // A successful silent check clears stale feedback.
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.app_update_check_generation = 8;
            view.handle_app_update(Ok(None), true, 8, cx);
            assert_eq!(
                view.app_update_feedback,
                crate::app::AppUpdateFeedback::None
            );
            assert!(view.app_update.is_none());
        });
    });
}

#[gpui_kit::test]
fn about_update_notes_support_keyboard_scrolling(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let notes = (1..=24)
        .map(|index| format!("- Long release note line number {index}"))
        .collect::<Vec<_>>()
        .join("\n");
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "9.9.9".into(),
        notes: format!("### Highlights\n\n{notes}"),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
        download_url: None,
        signature: None,
        asset_name: None,
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.open_app_update_view();
            view.app_update = Some(update);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("about-update-notes").is_none());
        window.click("about-update-notes-toggle", cx);
        window.render_frame(cx);
        window.click("about-update-notes", cx);
        window.render_frame(cx);
        assert!(
            view.read(cx).about_update_notes_focus.is_focused(window),
            "clicking the notes focuses the scrollable preview"
        );
        window.press("down", cx);
        window.render_frame(cx);
        assert!(
            view.read(cx).about_update_notes_scroll.offset().y < gpui_kit::px(0.),
            "Down scrolls the focused release-notes preview"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_update_transitions_focus_and_blocks_closing_while_busy(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "9.9.9".into(),
        notes: "### Highlights\n\n- Faster updates".into(),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
        download_url: Some(
            "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v9.9.9/OpenScrcpy_9.9.9_amd64.AppImage"
                .into(),
        ),
        signature: Some("c2ln".into()),
        asset_name: Some("OpenScrcpy_9.9.9_amd64.AppImage".into()),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.open_app_update_view();
            view.app_update = Some(update);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            view.read(cx).about_update_action_focus.is_focused(window),
            "opening About with an available update focuses its primary action"
        );
        assert_eq!(
            window.find("about-close").label(),
            Some(view.read(cx).tr("header.gotIt").as_str())
        );
        view.update(cx, |view, cx| view.install_app_update(cx));
        window.render_frame(cx);
        assert_eq!(window.find("about-close").disabled(), Some(true));
        assert!(window.try_find("about-update-progress").is_some());
        assert!(window.try_find("about-update-cancel").is_some());
        assert!(
            view.read(cx).about_update_cancel_focus.is_focused(window),
            "installing moves focus to Cancel"
        );
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(view.read(cx).show_about);
        window.click("about-update-cancel", cx);
        window.render_frame(cx);
        assert!(!view.read(cx).is_updating_app);
        assert!(
            view.read(cx).about_update_action_focus.is_focused(window),
            "cancelling returns focus to the update action"
        );
        assert!(window.try_find("about-update-progress").is_none());

        view.update(cx, |view, cx| {
            view.pending_restart_at =
                Some(std::time::Instant::now() + std::time::Duration::from_millis(1200));
            cx.notify();
        });
        window.render_frame(cx);
        assert_eq!(window.find("about-close").disabled(), Some(true));
        assert!(window.try_find("about-update-status").is_some());
        assert!(window.try_find("about-update-progress").is_none());
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(view.read(cx).show_about);
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_update_install_error_renders_as_status_and_restores_actions(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.open_app_update_view();
            view.app_update = Some(openscrcpy_platform::updater::AppUpdate {
                latest: "9.9.9".into(),
                notes: "### Highlights\n\n- Faster updates".into(),
                url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
                download_url: Some(
                    "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v9.9.9/OpenScrcpy_9.9.9_amd64.AppImage"
                        .into(),
                ),
                signature: Some("c2ln".into()),
                asset_name: Some("OpenScrcpy_9.9.9_amd64.AppImage".into()),
            });
            view.is_updating_app = true;
            view.app_update_install_generation = 3;
            view.handle_app_update_installed(Err("disk full".into()), 3, cx);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let error = window.find("about-update-error");
        assert_eq!(error.role(), Some(gpui_kit::Role::Status));
        assert!(window.try_find("about-update-action").is_some());
        assert_ne!(window.find("about-close").disabled(), Some(true));
        assert!(
            view.read(cx).about_update_action_focus.is_focused(window),
            "an install error returns focus to the retry action"
        );
        assert!(!view.read(cx).alert.open);
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_update_focus_waits_while_an_alert_is_on_top(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let update = openscrcpy_platform::updater::AppUpdate {
        latest: "9.9.9".into(),
        notes: String::new(),
        url: "https://github.com/yanhenrique-dev/OpenScrcpy/releases/tag/v9.9.9".into(),
        download_url: Some(
            "https://github.com/yanhenrique-dev/OpenScrcpy/releases/download/v9.9.9/OpenScrcpy_9.9.9_amd64.AppImage"
                .into(),
        ),
        signature: Some("c2ln".into()),
        asset_name: Some("OpenScrcpy_9.9.9_amd64.AppImage".into()),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.open_app_update_view();
            view.app_update = Some(update);
            view.alert = AlertState {
                open: true,
                title: "Attention".into(),
                message: "Message".into(),
                kind: "info".into(),
                action_label: Some("OK".into()),
                ..AlertState::default()
            };
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(
            view.read(cx).alert_action_focus.is_focused(window),
            "the alert keeps keyboard focus while it covers About"
        );
        assert!(
            !view.read(cx).about_update_action_focus.is_focused(window),
            "About must not steal focus from the alert"
        );
        view.update(cx, |view, cx| {
            view.close_alert();
            cx.notify();
        });
        window.render_frame(cx);
        assert!(
            view.read(cx).about_update_action_focus.is_focused(window),
            "focus returns to the About update action after the alert closes"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn alerts_stack_above_other_modals_and_own_escape(cx: &mut TestAppContext) {
    use crate::app::ModalKind;

    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.show_about = true;
            view.show_alert("Update".into(), "Message".into(), "info");
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(view.read(cx).active_modal(), Some(ModalKind::Alert));
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(!view.read(cx).alert.open);
        assert!(view.read(cx).show_about);
        let handled = view.update(cx, |view, cx| view.handle_overlay_key("escape", window, cx));
        assert!(handled);
        assert!(!view.read(cx).show_about);
    })
    .unwrap();
}

#[gpui_kit::test]
fn start_failure_notifies_the_device_that_failed(cx: &mut TestAppContext) {
    use crate::app::UiMessage;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.running_devices = vec!["other".into()];
            view.active_device = "other".into();
            view.is_starting = true;
            let generation = view.start_request_generation;
            view.handle_messages(
                vec![UiMessage::StartFinished {
                    device: "phone-serial".into(),
                    result: Err("boom".into()),
                    generation,
                }],
                cx,
            );
            assert!(!view.is_starting);
            assert!(view.alert.open);
            assert_eq!(view.alert.kind, "error");
        });
    });
}

#[gpui_kit::test]
fn persisted_preferences_survive_startup_and_device_capabilities(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, _cx| {
            view.config.render_driver = Some("opengl".into());
            view.config.audio_codec = Some("aac".into());
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        assert_eq!(view.config.render_driver.as_deref(), Some("opengl"));
        assert_eq!(view.config.audio_codec.as_deref(), Some("aac"));
    })
    .unwrap();

    cx.update(|cx| {
        view.update(cx, |view, cx| {
            let flags: Vec<&str> = HOST_FLAGS
                .iter()
                .copied()
                .filter(|flag| *flag != "render-driver")
                .collect();
            view.devices = vec!["old".into()];
            view.active_device = "old".into();
            view.config.device = "old".into();
            view.scrcpy_status.found = true;
            view.scrcpy_checked_once = true;
            view.scrcpy_capabilities = host_caps(&flags, &["output"]);
            view.device_capabilities.insert(
                "old".into(),
                DeviceCapabilities {
                    android_sdk: Some(29),
                    android_release: Some("10".into()),
                    ..Default::default()
                },
            );
            view.reconcile_with_capabilities(cx);
            assert_eq!(view.config.render_driver.as_deref(), Some("opengl"));
            assert_eq!(view.config.audio_codec.as_deref(), Some("aac"));
            let effective = view.effective_config();
            assert_eq!(effective.render_driver, None);
            assert_eq!(effective.audio_codec.as_deref(), Some("auto"));
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let view = view.read(cx);
        assert_eq!(view.config.render_driver.as_deref(), Some("opengl"));
        assert_eq!(view.config.audio_codec.as_deref(), Some("aac"));
    })
    .unwrap();
}

#[gpui_kit::test]
fn device_list_error_clears_selection_and_probe_storm(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["device1".into()];
            view.active_device = "device1".into();
            view.config.device = "device1".into();
            view.capabilities_in_flight.insert("device1".into());
            let generation = view.device_request_generation;
            view.handle_devices(
                DeviceListResult {
                    error: true,
                    message: Some("adb missing".into()),
                    ..Default::default()
                },
                None,
                false,
                true,
                generation,
                cx,
            );
            assert!(view.devices.is_empty());
            assert!(view.active_device.is_empty());
            // Preserve the persisted preference so reconnecting the device
            // restores it, but never keep a stale active selection.
            assert_eq!(view.config.device, "device1");
            view.scrcpy_checked_once = true;
            view.ensure_device_capabilities();
            assert!(view.capabilities_in_flight.is_empty());
        });
    });
}

#[gpui_kit::test]
fn automatic_device_poll_coalesces_in_flight_requests(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.refresh_devices(cx, false, true);
            let generation = view
                .auto_refresh_generation
                .expect("automatic request generation");
            assert_eq!(view.device_request_generation, generation);
            view.refresh_devices(cx, false, true);
            assert_eq!(view.auto_refresh_generation, Some(generation));
            assert_eq!(view.device_request_generation, generation);
            view.handle_devices(
                DeviceListResult::default(),
                None,
                false,
                true,
                generation,
                cx,
            );
            assert!(view.auto_refresh_generation.is_none());
        });
    });
}

#[gpui_kit::test]
fn platform_logs_are_localized_and_environment_noise_is_filtered(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;
    use openscrcpy_core::i18n::Locale;
    use openscrcpy_platform::AppEvent;

    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
    })
    .unwrap();
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.handle_event(
                AppEvent::Log(
                    "[SYSTEM] Switching to wireless...\n\
                     [SYSTEM] adbd restarting in TCP mode (Wi-Fi IP 192.168.1.6).\n\
                     [OK] Wireless ready at 192.168.1.6:5555 — you can unplug the cable.\n\
                     [SYSTEM] Starting Microphone Bridge session for 192.168.1.6:5555...\n\
                     WARN: Could not set app name\n\
                     xkbcommon: ERROR: /usr/share/X11/locale/en_US.UTF-8/Compose:1661:1: unrecognized keysym \"dead_hamza\" on left-hand side\n\
                     [MIC] Level meter started (parec on openscrcpy_mic.monitor).\n\
                     [MIC] Audio stream moved into the virtual sink.\n"
                        .into(),
                ),
                cx,
            );
            let lines: Vec<String> = view
                .logs
                .logs()
                .iter()
                .map(|entry| entry.text.clone())
                .collect();
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("Alternando para Wi-Fi")),
                "{lines:?}"
            );
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("Wi-Fi pronto em 192.168.1.6:5555")),
                "{lines:?}"
            );
            assert!(
                lines.iter().any(|line| line
                    .contains("Iniciando sessão de Microfone para 192.168.1.6:5555")),
                "{lines:?}"
            );
            assert!(
                lines
                    .iter()
                    .any(|line| line.contains("Áudio da sessão roteado para o sink virtual")),
                "{lines:?}"
            );
            assert!(lines.iter().all(|line| !line.contains("xkbcommon")));
            assert!(lines.iter().all(|line| !line.contains("Could not set app name")));
            assert!(lines.iter().all(|line| !line.contains("Level meter started")));
        });
    });
}

#[gpui_kit::test]
fn wireless_handoff_logs_usb_transition_instead_of_disconnect(cx: &mut TestAppContext) {
    use openscrcpy_core::i18n::I18n;
    use openscrcpy_core::i18n::Locale;
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.i18n = I18n::new(Locale::PtBr);
            view.prev_devices = vec!["R9XX6058NJM".into(), "192.168.1.6:5555".into()];
            view.devices = view.prev_devices.clone();
            view.has_device_baseline = true;
            view.wireless_handoff = Some((
                "R9XX6058NJM".into(),
                "192.168.1.6:5555".into(),
                std::time::Instant::now(),
            ));
            let generation = view.device_request_generation;
            view.handle_devices(
                DeviceListResult {
                    devices: vec!["192.168.1.6:5555".into()],
                    ..Default::default()
                },
                None,
                false,
                true,
                generation,
                cx,
            );
            assert!(view.wireless_handoff.is_none());
            let lines: Vec<String> = view
                .logs
                .logs()
                .iter()
                .map(|entry| entry.text.clone())
                .collect();
            assert!(
                lines.iter().any(|line| line.contains(
                    "Conexão USB encerrada: R9XX6058NJM (Wi-Fi 192.168.1.6:5555 conectado)"
                )),
                "{lines:?}"
            );
            assert!(
                lines
                    .iter()
                    .all(|line| !line.contains("Dispositivo desconectado"))
            );
        });
    });
}

#[gpui_kit::test]
fn clicking_inside_pairing_modal_does_not_dismiss_it(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let target = MdnsDevice {
        name: "adb-phone".into(),
        service: "_adb-tls-pairing._tcp".into(),
        address: "192.168.0.10:37123".into(),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.pairing_target = Some(target);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("sidebar-modal-code", cx);
        window.render_frame(cx);
        assert!(view.read(cx).pairing_target.is_some());
    })
    .unwrap();
}

#[gpui_kit::test]
fn pairing_modal_filters_non_digits_and_requires_six_digits(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    let target = MdnsDevice {
        name: "adb-phone".into(),
        service: "_adb-tls-pairing._tcp".into(),
        address: "192.168.0.10:37123".into(),
    };
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.pairing_target = Some(target);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("sidebar-modal-code", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "12ab34");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).modal_code_input.read(cx).value().as_ref(),
            "1234"
        );
        assert_eq!(window.find("pair-modal-confirm").disabled(), Some(true));
    })
    .unwrap();
    cx.simulate_input(handle, "56");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).modal_code_input.read(cx).value().as_ref(),
            "123456"
        );
        assert_ne!(window.find("pair-modal-confirm").disabled(), Some(true));
    })
    .unwrap();
}

#[gpui_kit::test]
fn invalid_background_color_is_normalized_before_persist_and_start(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.config.session_mode = "desktop".into();
            view.config.background_color = Some("#12".into());
            assert!(view.background_color_invalid());
            assert_eq!(
                view.effective_config().background_color,
                Some(String::new())
            );
            view.persist_config();
            let stored = view
                .store
                .get(openscrcpy_core::storage::CONFIG_KEY)
                .expect("persisted config");
            let parsed: openscrcpy_core::ScrcpyConfig = serde_json::from_str(&stored).unwrap();
            assert_eq!(parsed.background_color, Some(String::new()));
            let _ = cx;
        });
    });
}

#[gpui_kit::test]
fn desktop_display_name_preserves_spaces_while_typing(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.config.session_mode = "desktop".into();
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("cp-vd-name", cx);
    })
    .unwrap();
    cx.simulate_input(handle, "My Display");
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(
            view.read(cx).vd_name_input.read(cx).value().as_ref(),
            "My Display"
        );
    })
    .unwrap();
}

#[gpui_kit::test]
fn pure_hid_hides_ignored_session_behavior_controls(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.scrcpy_capabilities = host_caps(HOST_FLAGS, &["output", "mic", "playback"]);
            view.config.hid_keyboard = Some(true);
            view.config.otg_pure = Some(true);
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(view.read(cx).pure_hid_active());
        assert!(window.try_find("audio-enabled").is_none());
        assert!(window.try_find("record-switch").is_none());
    })
    .unwrap();
}

#[gpui_kit::test]
fn stale_capability_results_do_not_clear_a_newer_in_flight_probe(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["phone".into()];
            view.capabilities_in_flight.insert("phone".into());
            view.capability_generation = 2;
            view.handle_device_capabilities("phone".into(), 1, DeviceCapabilities::default(), cx);
            assert!(view.capabilities_in_flight.contains("phone"));
            assert!(view.device_capabilities.is_empty());
        });
    });
}

#[gpui_kit::test]
fn event_bus_lag_resyncs_running_devices_from_state(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.running_devices = vec!["stale".into()];
            view.handle_messages(vec![crate::app::UiMessage::EventBusLagged], cx);
            assert!(view.running_devices.is_empty());
        });
    });
}

fn ready_task<T: 'static>(task: gpui_kit::Task<T>) -> T {
    use std::future::Future as _;
    let mut task = std::pin::pin!(task);
    match task
        .as_mut()
        .poll(&mut std::task::Context::from_waker(std::task::Waker::noop()))
    {
        std::task::Poll::Ready(output) => output,
        std::task::Poll::Pending => panic!("task has not finished after run_until_parked"),
    }
}

#[gpui_kit::test]
fn production_open_window_wraps_the_app_view_in_root(cx: &mut TestAppContext) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("runtime");
    let rt = Box::leak(Box::new(runtime)).handle().clone();
    let base = std::env::temp_dir().join(format!(
        "openscrcpy-gpui-open-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    std::fs::create_dir_all(&base).unwrap();
    let paths = HostPaths {
        app_data_dir: base.clone(),
        video_dir: base.join("Videos"),
        download_dir: base.join("Downloads"),
        state_file: base.join("storage.json"),
    };
    let store = Arc::new(FileStore::open(&paths.state_file));
    let state = Arc::new(ScrcpyState::new(paths));
    let (tx, rx) = unbounded_channel();
    cx.update(gpui_kit::init);
    let opening = cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
            cx.new(|cx| AppView::new(state, store, rt, tx, rx, window, cx))
        })
    });
    cx.run_until_parked();
    let (handle, view) = ready_task(opening).expect("open_window");
    let root = handle
        .downcast::<gpui_kit::base::Root>()
        .expect("the production helper wraps the app view in Root");
    let root_view = root.read_with(cx, |root, _| root.view().clone()).unwrap();
    assert_eq!(root_view.entity_id(), view.entity_id());
}

#[gpui_kit::test]
fn test_lab_modal_opens_requires_a_device_and_closes(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("test-lab-btn", cx);
        window.render_frame(cx);
        assert!(window.try_find("test-lab-panel").is_some());
        assert!(window.try_find("test-lab-no-device").is_some());
        assert!(view.read(cx).test_lab.open);
        assert!(view.read(cx).active_modal().is_some());
        window.click("test-lab-close", cx);
        window.render_frame(cx);
        assert!(window.try_find("test-lab-panel").is_none());
        assert!(!view.read(cx).test_lab.open);
    })
    .unwrap();
}

#[gpui_kit::test]
fn test_lab_renders_actions_and_consumes_backend_messages(cx: &mut TestAppContext) {
    use openscrcpy_core::device_tools::DeviceToolState;

    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, _| {
            view.devices = vec!["emulator-5554".into()];
            view.active_device = "emulator-5554".into();
            view.config.device = "emulator-5554".into();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("test-lab-btn", cx);
        window.render_frame(cx);
        assert!(view.read(cx).test_lab.loading);

        view.update(cx, |view, cx| {
            let generation = view.test_lab.generation;
            view.handle_messages(
                vec![UiMessage::TestLabState {
                    device: "emulator-5554".into(),
                    result: Ok(DeviceToolState {
                        dark_mode: true,
                        font_scale: 1.3,
                        ..DeviceToolState::default()
                    }),
                    generation,
                }],
                cx,
            );
            assert!(!view.test_lab.loading);
            assert!(view.test_lab.loaded);
            assert!(view.test_lab.state.dark_mode);
        });
        window.render_frame(cx);
        assert!(window.try_find("test-lab-toggle-dark").is_some());

        window.click("test-lab-toggle-dark", cx);
        window.render_frame(cx);
        assert!(view.read(cx).test_lab.busy);

        view.update(cx, |view, cx| {
            let generation = view.test_lab.generation;
            view.handle_messages(
                vec![UiMessage::TestLabDone {
                    device: "emulator-5554".into(),
                    action: "Dark mode".into(),
                    result: Ok(String::new()),
                    refresh: false,
                    generation,
                }],
                cx,
            );
            assert!(!view.test_lab.busy);
            assert!(view.test_lab.status.as_ref().is_some_and(|s| s.ok));
            view.test_lab.tab = crate::views::test_lab::TestLabTab::Emulator;
        });
        window.render_frame(cx);
        for id in [
            "test-lab-network-lte",
            "test-lab-rotate",
            "test-lab-fingerprint",
            "test-lab-call",
            "test-lab-gps-input",
            "test-lab-battery-input",
            "test-lab-sms-input",
            "test-lab-snapshot-input",
        ] {
            assert!(window.try_find(id).is_some(), "missing {id}");
        }

        view.update(cx, |view, cx| {
            view.test_lab.tab = crate::views::test_lab::TestLabTab::Accessibility;
            let generation = view.test_lab.generation;
            view.handle_messages(
                vec![UiMessage::TestLabAudit {
                    device: "emulator-5554".into(),
                    result: Ok(
                        "Screen 411x914 dp @ 420 dpi: 2 TalkBack stops, 1 with problems.\n1. (silent) [1] 23x23 @ Button\n   ! No label"
                            .into(),
                    ),
                    generation,
                }],
                cx,
            );
            assert!(view.test_lab.report.is_some());
        });
        window.render_frame(cx);
        assert!(window.try_find("test-lab-report").is_some());

        view.update(cx, |view, _| {
            view.test_lab.tab = crate::views::test_lab::TestLabTab::Input;
        });
        window.render_frame(cx);
        for id in [
            "test-lab-type-input",
            "test-lab-deep-link-input",
            "test-lab-screenshot-btn",
            "test-lab-nav-back",
        ] {
            assert!(window.try_find(id).is_some(), "missing {id}");
        }
    })
    .unwrap();
}

#[gpui_kit::test]
fn test_lab_rejects_emulator_actions_on_physical_devices(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["device1".into()];
            view.active_device = "device1".into();
            view.test_lab.open = true;
            view.test_lab.reset_for_device("device1");
            view.test_lab_emulator_action(
                openscrcpy_core::device_tools::EmulatorAction::Fingerprint,
                "testLab.fingerprint",
                cx,
            );
            assert!(!view.test_lab.busy);
            let status = view.test_lab.status.as_ref().expect("status");
            assert!(!status.ok);
            assert_eq!(status.text, view.tr("testLab.emulatorOnly"));
        });
    });
}

#[gpui_kit::test]
fn wireless_connect_selects_new_wifi_serial_when_discovered(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.prev_devices = vec!["R9XX6058NJM".into()];
            view.devices = vec!["R9XX6058NJM".into()];
            view.set_active_device("R9XX6058NJM".into(), cx);
            assert_eq!(view.active_device, "R9XX6058NJM");
            view.pending_wireless_device =
                Some(("192.168.1.6:5555".into(), std::time::Instant::now()));
            let generation = view.device_request_generation;
            view.handle_devices(
                DeviceListResult {
                    devices: vec!["R9XX6058NJM".into(), "192.168.1.6:5555".into()],
                    ..Default::default()
                },
                None,
                false,
                true,
                generation,
                cx,
            );
            assert_eq!(view.active_device, "192.168.1.6:5555");
            assert!(view.pending_wireless_device.is_none());
        });
    });
}

#[gpui_kit::test]
fn wireless_handoff_success_selects_wifi_immediately(cx: &mut TestAppContext) {
    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.handle_messages(
                vec![UiMessage::Wireless(Ok(serde_json::json!({
                    "success": true,
                    "ip": "192.168.1.6"
                })))],
                cx,
            );
            assert_eq!(view.active_device, "192.168.1.6:5555");
            assert!(
                view.devices
                    .iter()
                    .any(|device| device == "192.168.1.6:5555")
            );
            assert!(view.pending_wireless_device.is_none());
            assert!(
                view.history_devices
                    .iter()
                    .any(|device| device == "192.168.1.6:5555")
            );
            assert!(view.alert.open);
        });
    });
}

#[gpui_kit::test]
fn explicit_device_selection_cancels_pending_wireless_selection(cx: &mut TestAppContext) {
    use openscrcpy_core::models::DeviceListResult;

    let (_handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.devices = vec!["R9XX6058NJM".into(), "192.168.1.6:5555".into()];
            view.prev_devices = view.devices.clone();
            view.set_active_device("R9XX6058NJM".into(), cx);
            view.pending_wireless_device =
                Some(("192.168.1.6:5555".into(), std::time::Instant::now()));
            view.select_device("R9XX6058NJM".into(), cx);
            assert!(view.pending_wireless_device.is_none());
            let generation = view.device_request_generation;
            view.handle_devices(
                DeviceListResult {
                    devices: view.devices.clone(),
                    ..Default::default()
                },
                None,
                false,
                true,
                generation,
                cx,
            );
            assert_eq!(view.active_device, "R9XX6058NJM");
        });
    });
}

#[gpui_kit::test]
fn settings_menu_engine_status_aligns_with_section_title(cx: &mut TestAppContext) {
    let (handle, _view) = test_view(cx);
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("settings-btn", cx);
        window.render_frame(cx);
        let title = window.find("settings-engine-title").bounds();
        let status = window.find("settings-engine-status").bounds();
        assert_eq!(status.origin.x, title.origin.x);
        assert_eq!(status.left(), title.left());
    })
    .unwrap();
}

#[gpui_kit::test]
fn log_filter_limits_visible_lines_and_per_line_copy_updates_state(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.logs.add("alpha entry", None);
            view.logs.add("beta entry", None);
            view.log_filter = "beta".into();
            cx.notify();
        });
    });
    let copied_id = cx.update(|cx| {
        let view = view.read(cx);
        let visible = view.visible_logs();
        assert_eq!(visible.len(), 1);
        assert_eq!(visible[0].text, "beta entry");
        let copy_summary: Vec<String> = visible.iter().map(|e| e.text.clone()).collect();
        assert_eq!(copy_summary, vec!["beta entry"]);
        visible[0].id
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("log-filter-input").is_some());
        // Per-line copy is revealed on hover; move the pointer to the row
        // before activating it.
        window.hover(("log-line-row", copied_id), cx);
        window.render_frame(cx);
        window.click(("log-copy-line", copied_id), cx);
        window.render_frame(cx);
        assert!(view.read(cx).log_copied);
    })
    .unwrap();
}

#[gpui_kit::test]
fn about_modal_centers_brand_content_and_exposes_app_icon(cx: &mut TestAppContext) {
    let (handle, view) = test_view(cx);
    cx.update(|cx| {
        view.update(cx, |view, cx| {
            view.show_about = true;
            view.app_update_checking = false;
            cx.notify();
        });
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        let panel = window.find("about-panel").bounds();
        let icon = window.find("about-app-icon");
        assert_eq!(icon.role(), Some(gpui_kit::Role::Image));
        assert_eq!(icon.label(), Some("OpenScrcpy"));
        let icon_bounds = icon.bounds();
        assert_eq!(icon_bounds.size.width, gpui_kit::px(72.));
        assert_eq!(icon_bounds.size.height, gpui_kit::px(72.));
        let panel_center = panel.center().x;
        let icon_center = icon_bounds.center().x;
        assert!(
            (panel_center - icon_center).abs() <= gpui_kit::px(1.),
            "app icon must be horizontally centered in the modal ({panel_center:?} vs {icon_center:?})"
        );

        let repository = window.find("about-repository").bounds();
        let releases = window.find("about-releases").bounds();
        let donate = window.find("about-donate").bounds();
        let row_center = (repository.left().min(releases.left()).min(donate.left())
            + repository.right().max(releases.right()).max(donate.right()))
            / 2.0;
        assert!(
            (panel_center - row_center).abs() <= gpui_kit::px(1.),
            "link actions must be centered in the modal ({panel_center:?} vs {row_center:?})"
        );
        assert_eq!(repository.center().y, releases.center().y);
        assert_eq!(releases.center().y, donate.center().y);

        let close = window.find("about-close").bounds();
        assert!(close.right() <= panel.right());
        assert!(close.bottom() <= panel.bottom());
        window.click("about-close", cx);
        window.render_frame(cx);
        assert!(window.try_find("about-panel").is_none());
    })
    .unwrap();
}
