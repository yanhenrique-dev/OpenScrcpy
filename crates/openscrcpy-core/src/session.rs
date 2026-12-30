//! Pure scrcpy session policy: argument construction, audio gates,
//! capability checks, window-position math and generation bookkeeping.
//!
//! Everything here is free of GPUI so the platform services and the UI shell
//! use the same validated scrcpy command lines.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use tokio::sync::oneshot;

use crate::capabilities::Capabilities;
use crate::config::ScrcpyConfig;
use crate::terminal::sanitize_filename_component;
use crate::validate;

pub const DISPLAY_POWER_QUERY_TIMEOUT_SECS: u64 = 3;
pub const ADB_WAKE_TIMEOUT_SECS: u64 = 5;
pub const DISPLAY_WAKE_SETTLE_TIMEOUT_SECS: u64 = 3;
pub const DISPLAY_WAKE_POLL_INTERVAL_MS: u64 = 150;
pub const MIN_AUDIO_ANDROID_SDK: u32 = crate::device_caps::MIN_AUDIO_ANDROID_SDK;
/// Extra client-side audio buffering for wireless sessions: Wi-Fi jitter at
/// scrcpy's 50 ms default causes audio underruns/glitches.
pub const WIRELESS_AUDIO_BUFFER_MS: u32 = 200;

/// Stop request sent to a session monitor. `position` is the fresh window
/// sample captured while the window still exists.
#[derive(Debug, Clone, Copy, Default)]
pub struct StopRequest {
    pub position: Option<(i32, i32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryOrigin {
    Running,
    Exited,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RetryGate {
    Proceed,
    Stale,
    Stop(Option<(i32, i32)>),
}

pub enum RetryOutcome {
    Retried,
    Stale,
    StopRequested(Option<(i32, i32)>),
    Failed(String),
}

pub fn check_retry_gate(
    generation_is_current: bool,
    stop_rx: &mut oneshot::Receiver<StopRequest>,
) -> RetryGate {
    if !generation_is_current {
        return RetryGate::Stale;
    }
    match stop_rx.try_recv() {
        Ok(request) => RetryGate::Stop(request.position),
        Err(oneshot::error::TryRecvError::Empty) => RetryGate::Proceed,
        Err(oneshot::error::TryRecvError::Closed) => RetryGate::Stop(None),
    }
}

pub fn retry_gate_outcome(gate: RetryGate) -> Option<RetryOutcome> {
    match gate {
        RetryGate::Proceed => None,
        RetryGate::Stale => Some(RetryOutcome::Stale),
        RetryGate::Stop(position) => Some(RetryOutcome::StopRequested(position)),
    }
}

/// Why the monitor loop is ending. The frontend uses this to distinguish a
/// deliberate stop from a crash or a user closing the scrcpy window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionEndReason {
    Stopped,
    Exited { success: bool },
    Error,
}

pub fn session_end_payload(device: &str, reason: SessionEndReason) -> Value {
    match reason {
        SessionEndReason::Stopped => {
            json!({ "device": device, "running": false, "reason": "stopped" })
        }
        SessionEndReason::Exited { success } => json!({
            "device": device,
            "running": false,
            "reason": "exited",
            "success": success
        }),
        SessionEndReason::Error => {
            json!({ "device": device, "running": false, "reason": "error" })
        }
    }
}

/// Window-position samples collected by the monitor for one session.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct WindowPositionSamples {
    pub requested: Option<(i32, i32)>,
    pub first: Option<(i32, i32)>,
    pub last: Option<(i32, i32)>,
}

/// Events emitted when spawning fails after a replacement already stopped the
/// old session. Without them the UI would stay stuck showing the device as
/// running with no registry handle left to stop it.
pub fn start_failure_payloads(device: &str, error: &str) -> [(&'static str, Value); 3] {
    [
        (
            "scrcpy-audio-status",
            json!({ "device": device, "status": "off" }),
        ),
        (
            "scrcpy-status",
            session_end_payload(device, SessionEndReason::Error),
        ),
        (
            "scrcpy-log",
            json!(format!("[SYSTEM] Failed to start scrcpy: {}", error)),
        ),
    ]
}

/// Combines the monitor's periodic samples with the fresh sample captured by
/// stop_scrcpy (or by a replacement before it stops the old session). The
/// fresh sample wins because it is the last guaranteed readable position.
pub fn stop_window_position_samples(
    requested: Option<(i32, i32)>,
    first: Option<(i32, i32)>,
    last: Option<(i32, i32)>,
    position: Option<(i32, i32)>,
) -> WindowPositionSamples {
    WindowPositionSamples {
        requested,
        first,
        last: position.or(last),
    }
}

/// Decoration offset between what scrcpy was asked for and the first observed
/// position is cancelled when plausible; a large jump means the window was
/// moved before the first sample, falling back to the raw last sample.
pub fn resolve_window_pos_to_persist(
    requested: Option<(i32, i32)>,
    first: Option<(i32, i32)>,
    last: (i32, i32),
) -> (i32, i32) {
    if let (Some((rx, ry)), Some((fx, fy))) = (requested, first) {
        let dx = fx as i64 - rx as i64;
        let dy = fy as i64 - ry as i64;
        if dx.abs() <= 80 && dy.abs() <= 120 {
            let clamp = |value: i64| value.clamp(i32::MIN as i64, i32::MAX as i64) as i32;
            return (clamp(last.0 as i64 - dx), clamp(last.1 as i64 - dy));
        }
    }
    last
}

/// True for mirror sessions that forward only OTG/UHID input and no video or
/// audio stream. They must not gate on audio support or persist a window.
pub fn is_pure_hid_mirror(config: &ScrcpyConfig) -> bool {
    config.session_mode == "mirror"
        && config.otg_pure.unwrap_or(false)
        && (config.hid_keyboard.unwrap_or(false) || config.hid_mouse.unwrap_or(false))
}

/// Only windowed mirror sessions with position memory enabled have a persisted
/// window position.
pub fn tracks_window_position(config: &ScrcpyConfig) -> bool {
    config.session_mode == "mirror"
        && !config.fullscreen.unwrap_or(false)
        && config.remember_window_position.unwrap_or(true)
        && !is_pure_hid_mirror(config)
}

pub fn session_mode_label(mode: &str) -> &'static str {
    match mode {
        "camera" => "Camera",
        "mic" => "Microphone bridge",
        "desktop" => "Desktop",
        _ => "Mirror",
    }
}

pub fn is_wireless_device(device: &str) -> bool {
    crate::models::is_wireless_serial(device)
}

fn has_camera_aspect_ratio(config: &ScrcpyConfig) -> bool {
    config
        .camera_ar
        .as_deref()
        .map(str::trim)
        .is_some_and(|ar| !ar.is_empty() && ar != "0")
}

pub fn parse_android_sdk(text: &str) -> Option<u32> {
    text.trim().parse::<u32>().ok().filter(|sdk| *sdk > 0)
}

pub fn android_supports_audio(sdk: u32) -> bool {
    sdk >= MIN_AUDIO_ANDROID_SDK
}

/// Single source of truth for whether a session actually forwards audio. The
/// microphone bridge is audio-only, so it always does even when the persisted
/// mirror-oriented `audio_enabled` toggle is false.
pub fn session_audio_enabled(config: &ScrcpyConfig) -> bool {
    if config.session_mode == "mic" {
        return true;
    }
    if is_pure_hid_mirror(config) {
        return false;
    }
    config.audio_enabled.unwrap_or(true)
}

/// Codec selection that drives automatic fallback.
pub fn audio_codec_selection(config: &ScrcpyConfig) -> &str {
    if config.session_mode == "mic" {
        config.mic_codec.as_deref().unwrap_or("")
    } else {
        config.audio_codec.as_deref().unwrap_or("auto")
    }
}

pub fn should_auto_fallback(config: &ScrcpyConfig) -> bool {
    if !session_audio_enabled(config) {
        return false;
    }
    let codec = audio_codec_selection(config).trim();
    codec.is_empty() || codec.eq_ignore_ascii_case("auto")
}

pub fn resolve_audio_codec_flag<'a>(
    config: &'a ScrcpyConfig,
    audio_codec_override: Option<&'a str>,
) -> Option<&'a str> {
    if let Some(c) = audio_codec_override {
        let trimmed = c.trim();
        if validate::AUDIO_CODECS.contains(&trimmed) && !trimmed.eq_ignore_ascii_case("auto") {
            return Some(trimmed);
        }
    }
    config.audio_codec.as_deref().and_then(|c| {
        let trimmed = c.trim();
        if trimmed.is_empty()
            || trimmed.eq_ignore_ascii_case("auto")
            || !validate::AUDIO_CODECS.contains(&trimmed)
        {
            None
        } else {
            Some(trimmed)
        }
    })
}

/// Applies the Android 11+ audio requirement before capability validation and
/// audio-source normalization, so an old device on an old scrcpy can still
/// start video-only. Microphone mode cannot run without audio and is rejected.
pub fn apply_android_audio_gate(
    config: &mut ScrcpyConfig,
    sdk: Option<u32>,
) -> Result<Option<String>, String> {
    let Some(sdk) = sdk else {
        return Ok(None);
    };
    if !android_supports_audio(sdk) {
        if !session_audio_enabled(config) {
            return Ok(None);
        }
        if config.session_mode == "mic" {
            return Err(format!(
                "Microphone bridge requires Android 11 or newer (device reports SDK {}).",
                sdk
            ));
        }
        if config.require_audio.unwrap_or(false) {
            return Err(format!(
                "Audio is required but Android SDK {} does not support audio forwarding (Android 11+ required).",
                sdk
            ));
        }
        config.audio_enabled = Some(false);
        return Ok(Some(format!(
            "[AUDIO] Android SDK {} does not support audio forwarding (Android 11+ required); starting without audio.",
            sdk
        )));
    }
    if !session_audio_enabled(config) || config.session_mode != "mirror" {
        return Ok(None);
    }
    let source = config
        .mirror_audio_source
        .as_deref()
        .unwrap_or("output")
        .trim()
        .to_string();
    if source == "playback" && sdk < crate::device_caps::MIN_PLAYBACK_AUDIO_ANDROID_SDK {
        config.mirror_audio_source = Some("output".to_string());
        config.audio_dup = Some(false);
        return Ok(Some(format!(
            "[AUDIO] Android SDK {} does not support playback audio capture (Android 13+ required); using device output instead.",
            sdk
        )));
    }
    if sdk < crate::device_caps::MIN_PLAYBACK_AUDIO_ANDROID_SDK && config.audio_dup.unwrap_or(false)
    {
        config.audio_dup = Some(false);
    }
    Ok(None)
}

/// Enforces the Android version floors required by scrcpy modes before
/// spawning. Mirrors the checks in the scrcpy server so the GPUI shell and a
/// stale configuration cannot ask an old phone for an impossible mode.
pub fn apply_android_mode_gate(config: &ScrcpyConfig, sdk: Option<u32>) -> Result<(), String> {
    let Some(sdk) = sdk else {
        return Ok(());
    };
    match config.session_mode.as_str() {
        "camera" if sdk < crate::device_caps::MIN_CAMERA_ANDROID_SDK => Err(format!(
            "Camera mode requires Android 12 or newer (device reports SDK {}).",
            sdk
        )),
        "desktop" if sdk < crate::device_caps::MIN_VIRTUAL_DISPLAY_ANDROID_SDK => Err(format!(
            "Virtual display requires Android 10 or newer (device reports SDK {}).",
            sdk
        )),
        "mic" if sdk < crate::device_caps::MIN_AUDIO_ANDROID_SDK => Err(format!(
            "Microphone bridge requires Android 11 or newer (device reports SDK {}).",
            sdk
        )),
        _ => Ok(()),
    }
}

/// `--vd-desktop-mode` is only honored by scrcpy on Android 17+ (API 37). On
/// older devices the flag is dropped with a warning so desktop mode still
/// starts normally (matching the scrcpy server behavior).
pub fn apply_android_desktop_mode_gate(
    config: &mut ScrcpyConfig,
    sdk: Option<u32>,
) -> Option<String> {
    if config.session_mode != "desktop" || !config.vd_desktop_mode.unwrap_or(false) {
        return None;
    }
    let sdk = sdk?;
    if sdk >= crate::device_caps::MIN_VIRTUAL_DISPLAY_DESKTOP_MODE_ANDROID_SDK {
        return None;
    }
    config.vd_desktop_mode = Some(false);
    Some(format!(
        "[SYSTEM] --vd-desktop-mode requires Android 17+ (device reports SDK {sdk}); starting desktop mode without it."
    ))
}

/// Fails before spawning when the selected mode needs a flag this scrcpy build
/// does not have. Cosmetic flags are filtered separately with a warning.
pub fn ensure_mode_supported(config: &ScrcpyConfig, caps: &Capabilities) -> Result<(), String> {
    let mut required: Vec<&str> = match config.session_mode.as_str() {
        "camera" => {
            let mut flags = vec!["video-source"];
            if has_camera_aspect_ratio(config) {
                flags.push("camera-ar");
            } else {
                flags.push("camera-size");
            }
            flags
        }
        "mic" => vec!["no-window", "no-video", "audio-source"],
        "desktop" => vec!["new-display"],
        _ => Vec::new(),
    };
    if session_audio_enabled(config) && config.session_mode == "camera" {
        required.push("audio-source");
    }

    let hid = config.session_mode != "mic"
        && (config.hid_keyboard.unwrap_or(false) || config.hid_mouse.unwrap_or(false));
    let otg_pure = config.otg_pure.unwrap_or(false);
    let tcp = is_wireless_device(&config.device);
    if config.session_mode == "mirror" && hid && otg_pure {
        if tcp {
            required.extend(["no-video", "no-audio", "keyboard", "mouse"]);
        } else {
            required.push("otg");
            required.extend(["keyboard", "mouse"]);
        }
    } else if hid {
        if config.hid_keyboard.unwrap_or(false) {
            required.push("keyboard");
        }
        if config.hid_mouse.unwrap_or(false) {
            required.push("mouse");
        }
    }

    let missing: Vec<String> = required
        .iter()
        .filter(|flag| !caps.supports(flag))
        .map(|flag| format!("--{flag}"))
        .collect();
    if !missing.is_empty() {
        let hint = if config.session_mode == "mirror" {
            "Update scrcpy to enable these options."
        } else {
            "Update scrcpy or use Mirror mode."
        };
        return Err(format!(
            "{} mode requires options missing from scrcpy {}: {}. {hint}",
            session_mode_label(&config.session_mode),
            caps.version(),
            missing.join(", ")
        ));
    }

    if session_audio_enabled(config) && !caps.supports("audio-codec") {
        return Err(format!(
            "Audio forwarding is not supported by scrcpy {} (missing --audio-codec). Disable audio or update scrcpy.",
            caps.version()
        ));
    }
    if config.session_mode != "mic"
        && config.require_audio.unwrap_or(false)
        && session_audio_enabled(config)
        && !caps.supports("require-audio")
    {
        return Err(format!(
            "Require audio is not supported by scrcpy {} (missing --require-audio). Disable it or update scrcpy.",
            caps.version()
        ));
    }
    Ok(())
}

/// Replaces the denoised microphone source when the detected build does not
/// offer it, so an old custom binary keeps recording instead of failing.
pub fn normalize_mic_source(config: &mut ScrcpyConfig, caps: &Capabilities) -> Option<String> {
    if config.session_mode != "mic" {
        return None;
    }
    let source = validate::normalize_mic_source(config.mic_source.as_deref().unwrap_or("mic"));
    if source == "mic-voice-communication" && !caps.supports_audio_source(source) {
        config.mic_source = Some("mic".to_string());
        return Some(format!(
            "[SYSTEM] scrcpy {} does not support the denoised microphone source; using the raw microphone.",
            caps.version()
        ));
    }
    None
}

/// Falls back to the device output when the selected mirror audio source is
/// not offered by this scrcpy build. `--audio-dup` is only meaningful with
/// `--audio-source=playback`, so it is disabled when the source falls back or
/// the binary does not support the flag.
pub fn normalize_mirror_audio(config: &mut ScrcpyConfig, caps: &Capabilities) -> Option<String> {
    if config.session_mode != "mirror" || !session_audio_enabled(config) {
        return None;
    }
    let source = config
        .mirror_audio_source
        .as_deref()
        .unwrap_or("output")
        .trim()
        .to_string();
    if source != "output" && !caps.supports_audio_source(&source) {
        config.mirror_audio_source = Some("output".to_string());
        config.audio_dup = Some(false);
        return Some(format!(
            "[AUDIO] scrcpy {} does not support audio source '{}'; using the device output instead.",
            caps.version(),
            source
        ));
    }
    if source == "playback" && config.audio_dup.unwrap_or(false) && !caps.supports("audio-dup") {
        config.audio_dup = Some(false);
        return Some(format!(
            "[AUDIO] scrcpy {} does not support --audio-dup; playback will mute the device while mirroring.",
            caps.version()
        ));
    }
    None
}

/// True when this session should send audio into the shared virtual sink.
pub fn wants_virtual_mic(config: &ScrcpyConfig) -> bool {
    config.session_mode == "mic"
        || (config.session_mode == "camera"
            && config.camera_mic_sink.unwrap_or(false)
            && session_audio_enabled(config))
}

pub fn validate_scrcpy_config(config: &ScrcpyConfig) -> Result<(), String> {
    if !crate::config::SESSION_MODES.contains(&config.session_mode.as_str()) {
        return Err(format!("Invalid session mode: {:?}", config.session_mode));
    }
    validate::device(&config.device)?;
    validate::record_path(config.record_path.as_deref())?;
    validate::window_coordinate(config.window_x)?;
    validate::window_coordinate(config.window_y)?;
    validate::scrcpy_path(config.scrcpy_path.as_deref())?;
    validate::video_codec(config.codec.as_deref())?;
    validate::audio_codec(config.audio_codec.as_deref())?;
    validate::mirror_audio_source(config.mirror_audio_source.as_deref())?;
    validate::mic_source(config.mic_source.as_deref())?;
    validate::mic_codec(config.mic_codec.as_deref())?;
    validate::rotation(config.rotation.as_deref())?;
    validate::fps(config.fps)?;
    validate::bitrate(config.bitrate)?;
    validate::camera_facing(config.camera_facing.as_deref())?;
    validate::camera_id(config.camera_id.as_deref())?;
    validate::camera_aspect_ratio(config.camera_ar.as_deref())?;
    validate::resolution(config.res.as_deref())?;
    validate::render_driver(config.render_driver.as_deref())?;
    validate::background_color(config.background_color.as_deref())?;
    validate::virtual_display_name(config.vd_name.as_deref())?;
    validate::virtual_display(config.vd_width, config.vd_height, config.vd_dpi)?;
    validate::mic_bitrate(config.mic_bitrate)?;
    validate::camera_zoom(config.camera_zoom)?;
    Ok(())
}

/// Builds the scrcpy argument vector from the config. Mirrors
/// the scrcpy argument format consumed by the platform session runner.
pub fn build_scrcpy_args(
    config: &ScrcpyConfig,
    video_dir_fallback: Option<String>,
    audio_codec_override: Option<&str>,
) -> Vec<String> {
    let mut args = Vec::new();

    if !config.device.is_empty() {
        args.push("-s".to_string());
        args.push(config.device.clone());
    }

    let codec = config.codec.as_deref().unwrap_or("h264");
    args.push(format!("--video-codec={}", codec));

    let otg_pure = config.otg_pure.unwrap_or(false);
    let hid_keyboard = config.hid_keyboard.unwrap_or(false);
    let hid_mouse = config.hid_mouse.unwrap_or(false);

    if config.session_mode == "mirror" && (hid_keyboard || hid_mouse) && otg_pure {
        if is_wireless_device(&config.device) {
            // UHID works over TCP, but scrcpy needs video/audio explicitly
            // off and each unselected input explicitly disabled.
            args.push("--no-video".to_string());
            args.push("--no-audio".to_string());
            args.push(if hid_keyboard {
                "--keyboard=uhid".to_string()
            } else {
                "--keyboard=disabled".to_string()
            });
            args.push(if hid_mouse {
                "--mouse=uhid".to_string()
            } else {
                "--mouse=disabled".to_string()
            });
        } else {
            // AOA/OTG is USB-only; disable the input the user did not pick.
            args.push("--otg".to_string());
            if !hid_keyboard {
                args.push("--keyboard=disabled".to_string());
            }
            if !hid_mouse {
                args.push("--mouse=disabled".to_string());
            }
        }
    } else {
        if config.session_mode == "mic" {
            // Audio-only bridge: minimal set with no window and no video.
            args.push("--no-window".to_string());
            args.push("--no-video".to_string());
            let source = config.mic_source.as_deref().unwrap_or("").trim();
            let source = if source.is_empty() { "mic" } else { source };
            let source = validate::normalize_mic_source(source);
            args.push(format!("--audio-source={}", source));
            let codec = audio_codec_override
                .map(str::trim)
                .filter(|c| validate::MIC_CODECS.contains(c))
                .or_else(|| {
                    config
                        .mic_codec
                        .as_deref()
                        .map(str::trim)
                        .filter(|c| validate::MIC_CODECS.contains(c))
                })
                .unwrap_or("opus");
            args.push(format!("--audio-codec={}", codec));
            if codec == "opus" || codec == "aac" {
                let kbps = config.mic_bitrate.unwrap_or(128).clamp(32, 256);
                args.push(format!("--audio-bit-rate={}k", kbps));
            }
            if is_wireless_device(&config.device) {
                args.push(format!("--audio-buffer={}", WIRELESS_AUDIO_BUFFER_MS));
            }
            // The microphone bridge stays open for long periods and may run
            // without a window; honour the device-awake options here too so a
            // Wi-Fi bridge is not dropped when the phone goes idle.
            if config.stay_awake.unwrap_or(false) {
                args.push("--stay-awake".to_string());
            }
            if config.keep_active.unwrap_or(false) {
                args.push("--keep-active".to_string());
            }
            return args;
        }
        if hid_keyboard {
            args.push("--keyboard=uhid".to_string());
        }
        if hid_mouse {
            args.push("--mouse=uhid".to_string());
        }

        if let Some(render_driver) = &config.render_driver {
            let selected_driver = render_driver.trim();
            if !selected_driver.is_empty() && selected_driver != "auto" {
                args.push("--render-driver".to_string());
                args.push(selected_driver.to_string());
            }
        }

        if let Some(bitrate) = config.bitrate {
            args.push("--video-bit-rate".to_string());
            args.push(format!("{}M", bitrate));
        }

        let audio_enabled = session_audio_enabled(config);
        if !audio_enabled {
            args.push("--no-audio".to_string());
        }
        if audio_enabled {
            if config.session_mode == "camera" {
                args.push("--audio-source=mic".to_string());
            }
            if config.session_mode == "mirror" {
                let source = config
                    .mirror_audio_source
                    .as_deref()
                    .unwrap_or("output")
                    .trim();
                if source != "output" && validate::MIRROR_AUDIO_SOURCES.contains(&source) {
                    args.push(format!("--audio-source={}", source));
                }
                if source == "playback" && config.audio_dup.unwrap_or(false) {
                    args.push("--audio-dup".to_string());
                }
            }
            if let Some(codec) = resolve_audio_codec_flag(config, audio_codec_override) {
                args.push(format!("--audio-codec={}", codec));
            }
            if config.require_audio.unwrap_or(false) {
                args.push("--require-audio".to_string());
            }
            if is_wireless_device(&config.device) {
                args.push(format!("--audio-buffer={}", WIRELESS_AUDIO_BUFFER_MS));
            }
        }
        if let Some(aot) = config.always_on_top
            && aot
        {
            args.push("--always-on-top".to_string());
        }
        if let Some(fs) = config.fullscreen
            && fs
        {
            args.push("--fullscreen".to_string());
        }
        if let Some(bl) = config.borderless
            && bl
        {
            args.push("--window-borderless".to_string());
        }

        if config.session_mode == "mirror" && !config.fullscreen.unwrap_or(false) {
            if let Some(wx) = config.window_x {
                args.push(format!("--window-x={}", wx));
            }
            if let Some(wy) = config.window_y {
                args.push(format!("--window-y={}", wy));
            }
        }

        if let Some(rot) = &config.rotation
            && rot != "0"
        {
            args.push("--orientation".to_string());
            args.push(rot.clone());
        }

        let can_control = config.session_mode != "camera";
        if can_control {
            if let Some(sa) = config.stay_awake
                && sa
            {
                args.push("--stay-awake".to_string());
            }
            if let Some(ka) = config.keep_active
                && ka
            {
                args.push("--keep-active".to_string());
            }
            if let Some(to) = config.turn_off
                && to
            {
                args.push("--turn-screen-off".to_string());
            }
        }

        if config.session_mode == "camera" {
            args.push("--video-source=camera".to_string());
            if let Some(cid) = &config.camera_id {
                if !cid.is_empty() {
                    args.push(format!("--camera-id={}", cid));
                } else if let Some(facing) = &config.camera_facing {
                    args.push(format!("--camera-facing={}", facing));
                }
            } else if let Some(facing) = &config.camera_facing {
                args.push(format!("--camera-facing={}", facing));
            }

            let camera_ar = config
                .camera_ar
                .as_deref()
                .map(str::trim)
                .filter(|ar| !ar.is_empty() && *ar != "0");
            if let Some(ar) = camera_ar {
                // scrcpy rejects --camera-size together with --camera-ar.
                args.push(format!("--camera-ar={}", ar));
            } else if let Some(res) = &config.res {
                if res != "0" {
                    let camera_size = match res.as_str() {
                        "3840" => "3840x2160",
                        "2560" => "2560x1440",
                        "1920" => "1920x1080",
                        "1600" => "1600x900",
                        "1280" => "1280x720",
                        "1024" => "1024x576",
                        "800" => "800x480",
                        _ => "1920x1080",
                    };
                    args.push(format!("--camera-size={}", camera_size));
                } else {
                    args.push("--camera-size=1920x1080".to_string());
                }
            } else {
                args.push("--camera-size=1920x1080".to_string());
            }
            if let Some(chs) = config.camera_high_speed
                && chs
            {
                args.push("--camera-high-speed".to_string());
            }
            if let Some(true) = config.camera_torch {
                args.push("--camera-torch".to_string());
            }
            if let Some(zoom) = config.camera_zoom
                && zoom > 1.005
            {
                args.push(format!("--camera-zoom={zoom}"));
            }
        } else if config.session_mode == "desktop" {
            let w = config.vd_width.unwrap_or(1920);
            let h = config.vd_height.unwrap_or(1080);
            let dpi = config.vd_dpi.unwrap_or(420);
            args.push(format!("--new-display={}x{}/{}", w, h, dpi));
            if config.vd_desktop_mode.unwrap_or(false) {
                args.push("--vd-desktop-mode".to_string());
            }
            if let Some(name) = config
                .vd_name
                .as_deref()
                .map(str::trim)
                .filter(|name| !name.is_empty())
            {
                args.push(format!("--vd-name={}", name));
            }
            args.push("--video-buffer=100".to_string());
            if let Some(true) = config.flex_display {
                args.push("--flex-display".to_string());
            }
        }

        if let Some(fps) = config.fps {
            if fps > 0 {
                if config.session_mode == "camera" {
                    args.push("--camera-fps".to_string());
                } else {
                    args.push("--max-fps".to_string());
                }
                args.push(fps.to_string());
            }
        } else if config.session_mode == "camera" && config.camera_high_speed.unwrap_or(false) {
            args.push("--camera-fps".to_string());
            args.push("60".to_string());
        }

        if config.session_mode != "camera"
            && let Some(res) = &config.res
            && res != "0"
        {
            args.push("--max-size".to_string());
            args.push(res.clone());
        }

        if let Some(rec) = config.record
            && rec
        {
            let mut path = config.record_path.clone().unwrap_or_default();
            let trimmed_path = path.trim();
            path = if trimmed_path.is_empty() {
                video_dir_fallback.unwrap_or_else(|| ".".to_string())
            } else {
                trimmed_path.to_string()
            };
            // Keep room for the timestamp/extension and avoid NAME_MAX on
            // long device serials accepted by validation.
            let safe_device: String = sanitize_filename_component(&config.device)
                .chars()
                .take(80)
                .collect();
            let filename = format!(
                "scrcpy_{}_{}.mkv",
                safe_device,
                chrono::Local::now().format("%Y%m%d_%H%M%S")
            );
            let full_path = std::path::Path::new(&path).join(filename);
            args.push(format!("--record={}", full_path.to_string_lossy()));
        }

        if let Some(ref color) = config.background_color {
            let trimmed = color.trim();
            if !trimmed.is_empty() {
                args.push(format!("--background-color={}", trimmed));
            }
        }

        if let Some(true) = config.ignore_video_encoder_constraints {
            args.push("--ignore-video-encoder-constraints".to_string());
        }
    }

    args
}

/// Screen-off sessions are the only ones where scrcpy must power the device
/// on and then off again.
pub fn wakes_before_screen_off(config: &ScrcpyConfig) -> bool {
    let pure_hid = config.session_mode == "mirror"
        && config.otg_pure.unwrap_or(false)
        && (config.hid_keyboard.unwrap_or(false) || config.hid_mouse.unwrap_or(false));
    config.turn_off.unwrap_or(false)
        && !config.device.is_empty()
        && !pure_hid
        && matches!(config.session_mode.as_str(), "mirror" | "desktop")
}

/// Reads the display state from a `dumpsys power` snapshot.
pub fn display_power_is_on(dumpsys_power: &str) -> bool {
    if let Some(state) = dumpsys_power.split("Display Power: state=").nth(1) {
        return state.trim_start().starts_with("ON");
    }
    if let Some(state) = dumpsys_power.split("mScreenOn=").nth(1) {
        return state.trim_start().starts_with("true");
    }
    if let Some(state) = dumpsys_power.split("mWakefulness=").nth(1) {
        return state.trim_start().starts_with("Awake");
    }
    false
}

/// Bump the logical session generation for a device.
pub fn bump_session_generation(generations: &mut HashMap<String, u64>, device: &str) -> u64 {
    let generation = generations.entry(device.to_string()).or_insert(0);
    *generation += 1;
    *generation
}

pub fn session_generation_is_current(
    generations: &HashMap<String, u64>,
    device: &str,
    generation: u64,
) -> bool {
    generations.get(device) == Some(&generation)
}

/// Runs `action` only while `generation` is the current one for `device`,
/// holding the generation lock across check and action.
pub fn with_current_generation(
    generations: &Mutex<HashMap<String, u64>>,
    device: &str,
    generation: u64,
    action: impl FnOnce(),
) -> bool {
    let generations = generations.lock().unwrap_or_else(|e| e.into_inner());
    if !session_generation_is_current(&generations, device, generation) {
        return false;
    }
    action();
    true
}

pub fn reserve_mic_sink_user(users: &AtomicUsize) {
    users.fetch_add(1, Ordering::Relaxed);
}

/// Releases one user. Returns true when the caller must unload the sink
/// because this was the last one; never underflows on a stray release.
pub fn release_mic_sink_user(users: &AtomicUsize) -> bool {
    let mut current = users.load(Ordering::Acquire);
    loop {
        if current == 0 {
            return false;
        }
        match users.compare_exchange_weak(current, current - 1, Ordering::AcqRel, Ordering::Acquire)
        {
            Ok(_) => return current == 1,
            Err(observed) => current = observed,
        }
    }
}

/// True when a `pactl list sink-inputs` block belongs to the scrcpy process
/// that owns the mic bridge (libpulse `application.process.id` or SDL3's
/// PipeWire `pipewire.sec.pid`).
pub fn sink_input_is_scrcpy_pid(block: &str, pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let process = format!("application.process.id = \"{}\"", pid);
    let pipewire_pid = format!("pipewire.sec.pid = \"{}\"", pid);
    block
        .lines()
        .any(|line| matches!(line.trim(), p if p == process || p == pipewire_pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn base_config(session_mode: &str) -> ScrcpyConfig {
        ScrcpyConfig {
            device: "device1".to_string(),
            session_mode: session_mode.to_string(),
            bitrate: None,
            fps: None,
            stay_awake: None,
            turn_off: None,
            audio_enabled: None,
            audio_codec: None,
            mirror_audio_source: None,
            audio_dup: None,
            require_audio: None,
            always_on_top: None,
            fullscreen: None,
            borderless: None,
            record: None,
            record_path: None,
            scrcpy_path: None,
            otg_pure: None,
            camera_facing: None,
            camera_id: None,
            codec: None,
            camera_ar: None,
            aspect_ratio_lock: None,
            remember_window_position: None,
            camera_high_speed: None,
            vd_width: None,
            vd_height: None,
            vd_dpi: None,
            vd_name: None,
            vd_desktop_mode: None,
            rotation: None,
            res: None,
            hid_keyboard: None,
            hid_mouse: None,
            render_driver: None,
            flex_display: None,
            camera_torch: None,
            camera_zoom: None,
            camera_mic_sink: None,
            background_color: None,
            keep_active: None,
            vsync: None,
            mic_source: None,
            mic_codec: None,
            mic_bitrate: None,
            mic_denoise: None,
            mic_set_default_source: None,
            window_x: None,
            window_y: None,
            ignore_video_encoder_constraints: None,
        }
    }

    #[test]
    fn session_end_payload_distinguishes_stop_exit_and_error() {
        let stopped = session_end_payload("device1", SessionEndReason::Stopped);
        assert_eq!(stopped["device"], "device1");
        assert_eq!(stopped["running"], false);
        assert_eq!(stopped["reason"], "stopped");
        assert!(stopped.get("success").is_none());

        let crashed = session_end_payload("device1", SessionEndReason::Exited { success: false });
        assert_eq!(crashed["reason"], "exited");
        assert_eq!(crashed["success"], false);

        let closed = session_end_payload("device1", SessionEndReason::Exited { success: true });
        assert_eq!(closed["success"], true);

        let error = session_end_payload("device1", SessionEndReason::Error);
        assert_eq!(error["reason"], "error");
        assert!(error.get("success").is_none());
    }

    #[test]
    fn session_generation_bumps_per_run_and_rejects_stale_sidecars() {
        let mut generations = HashMap::new();
        let first = bump_session_generation(&mut generations, "device1");
        assert_eq!(first, 1);
        assert!(session_generation_is_current(
            &generations,
            "device1",
            first
        ));
        let second = bump_session_generation(&mut generations, "device1");
        assert_eq!(second, 2);
        assert!(!session_generation_is_current(
            &generations,
            "device1",
            first
        ));
        assert!(session_generation_is_current(
            &generations,
            "device1",
            second
        ));
    }

    #[test]
    fn session_generation_rejects_unknown_devices() {
        let generations = HashMap::new();
        assert!(!session_generation_is_current(&generations, "unknown", 1));
        let mut generations = HashMap::new();
        let generation = bump_session_generation(&mut generations, "device1");
        assert!(!session_generation_is_current(
            &generations,
            "device2",
            generation
        ));
    }

    #[test]
    fn with_current_generation_runs_action_only_while_current() {
        let mut generations = HashMap::new();
        let first = bump_session_generation(&mut generations, "device1");
        let generations = Mutex::new(generations);
        let mut ran = 0;
        assert!(with_current_generation(
            &generations,
            "device1",
            first,
            || ran += 1
        ));
        assert_eq!(ran, 1);

        let second = bump_session_generation(&mut generations.lock().unwrap(), "device1");
        assert!(!with_current_generation(
            &generations,
            "device1",
            first,
            || ran += 1
        ));
        assert_eq!(ran, 1);
        assert!(with_current_generation(
            &generations,
            "device1",
            second,
            || ran += 1
        ));
        assert_eq!(ran, 2);
    }

    #[test]
    fn with_current_generation_recovers_from_poisoned_lock() {
        let mut generations = HashMap::new();
        let current = bump_session_generation(&mut generations, "device1");
        let generations = std::sync::Arc::new(Mutex::new(generations));

        let poisoner = std::sync::Arc::clone(&generations);
        let handle = std::thread::spawn(move || {
            let _guard = poisoner.lock().expect("lock starts unpoisoned");
            panic!("intentional panic to poison session generation lock");
        });
        assert!(handle.join().is_err());
        assert!(generations.is_poisoned());

        let mut ran = 0;
        assert!(!with_current_generation(
            &generations,
            "device1",
            current + 1,
            || ran += 1
        ));
        assert_eq!(ran, 0);
        assert!(with_current_generation(
            &generations,
            "device1",
            current,
            || ran += 1
        ));
        assert_eq!(ran, 1);
    }

    #[test]
    fn sink_input_filter_requires_the_scrcpy_pid() {
        let block = "Sink Input #42\n\tapplication.process.id = \"1234\"\n";
        assert!(sink_input_is_scrcpy_pid(block, 1234));
        assert!(!sink_input_is_scrcpy_pid(block, 1235));
        assert!(!sink_input_is_scrcpy_pid(block, 0));
        let pipewire = "\tpipewire.sec.pid = \"99\"\n";
        assert!(sink_input_is_scrcpy_pid(pipewire, 99));
    }

    #[test]
    fn camera_can_route_its_microphone_into_the_virtual_sink() {
        let mut camera = base_config("camera");
        assert!(!wants_virtual_mic(&camera));
        camera.camera_mic_sink = Some(true);
        assert!(wants_virtual_mic(&camera));
        camera.audio_enabled = Some(false);
        assert!(!wants_virtual_mic(&camera));
        assert!(!wants_virtual_mic(&base_config("mirror")));
        assert!(wants_virtual_mic(&base_config("mic")));
    }

    #[test]
    fn virtual_sink_unloads_only_after_the_last_user_releases_it() {
        let users = AtomicUsize::new(0);
        assert!(!release_mic_sink_user(&users));
        assert_eq!(users.load(Ordering::Relaxed), 0);

        reserve_mic_sink_user(&users);
        reserve_mic_sink_user(&users);
        assert!(!release_mic_sink_user(&users));
        assert_eq!(users.load(Ordering::Relaxed), 1);
        assert!(release_mic_sink_user(&users));
        assert_eq!(users.load(Ordering::Relaxed), 0);
    }

    #[test]
    fn validate_scrcpy_config_accepts_defaults_and_rejects_bad_values() {
        assert!(validate_scrcpy_config(&base_config("mirror")).is_ok());

        let mut config = base_config("mirror");
        config.vd_name = Some("x".repeat(65));
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.background_color = Some("red".to_string());
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.codec = Some("vp9".to_string());
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.device = "-s".to_string();
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mic");
        config.mic_codec = Some("flac".to_string());
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.fps = Some(0);
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("speaker".to_string());
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.session_mode = "bogus".to_string();
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.record_path = Some("bad\npath".to_string());
        assert!(validate_scrcpy_config(&config).is_err());

        let mut config = base_config("mirror");
        config.window_x = Some(i32::MAX);
        assert!(validate_scrcpy_config(&config).is_err());
    }

    #[test]
    fn build_scrcpy_args_mirror_defaults_and_turn_off() {
        let config = base_config("mirror");
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"-s".to_string()));
        assert!(args.contains(&"device1".to_string()));
        assert!(args.contains(&"--video-codec=h264".to_string()));

        let mut config = base_config("mirror");
        config.turn_off = Some(true);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--turn-screen-off".to_string()));
        assert!(!args.contains(&"--no-power-on".to_string()));
    }

    #[test]
    fn wakes_before_screen_off_only_for_windowed_control_sessions() {
        let mut config = base_config("mirror");
        assert!(!wakes_before_screen_off(&config));
        config.turn_off = Some(true);
        assert!(wakes_before_screen_off(&config));
        config.device.clear();
        assert!(!wakes_before_screen_off(&config));
        config.device = "device1".to_string();
        for mode in ["camera", "mic"] {
            config.session_mode = mode.to_string();
            assert!(!wakes_before_screen_off(&config), "{mode}");
        }
        config.session_mode = "desktop".to_string();
        assert!(wakes_before_screen_off(&config));
        let mut pure = base_config("mirror");
        pure.turn_off = Some(true);
        pure.otg_pure = Some(true);
        pure.hid_keyboard = Some(true);
        assert!(!wakes_before_screen_off(&pure));
    }

    #[test]
    fn display_power_is_on_parses_dumpsys_variants() {
        assert!(display_power_is_on("Display Power: state=ON\n"));
        assert!(!display_power_is_on("Display Power: state=OFF\n"));
        assert!(!display_power_is_on(
            "mWakefulness=Awake\nDisplay Power: state=OFF\n"
        ));
        assert!(display_power_is_on("mScreenOn=true\nmWakefulness=Awake\n"));
        assert!(!display_power_is_on("mScreenOn=false\n"));
        assert!(display_power_is_on("mWakefulness=Awake\n"));
        assert!(!display_power_is_on("mWakefulness=Dozing\n"));
        assert!(!display_power_is_on("unrecognized dump"));
    }

    #[test]
    fn build_scrcpy_args_camera_mode_and_audio_source() {
        let mut config = base_config("camera");
        config.fps = Some(30);
        config.camera_facing = Some("front".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--video-source=camera".to_string()));
        assert!(args.contains(&"--camera-facing=front".to_string()));
        assert!(args.contains(&"--camera-fps".to_string()));
        assert!(args.contains(&"30".to_string()));

        let config = base_config("camera");
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-source=mic".to_string()));

        let mut muted = base_config("camera");
        muted.audio_enabled = Some(false);
        let args = build_scrcpy_args(&muted, None, None);
        assert!(args.contains(&"--no-audio".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--audio-source")));

        let mirror = base_config("mirror");
        let args = build_scrcpy_args(&mirror, None, None);
        assert!(!args.iter().any(|a| a.starts_with("--audio-source")));
    }

    #[test]
    fn mirror_audio_source_and_dup_flags() {
        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("playback".to_string());
        config.audio_dup = Some(true);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-source=playback".to_string()));
        assert!(args.contains(&"--audio-dup".to_string()));

        config.mirror_audio_source = Some("mic".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-source=mic".to_string()));
        assert!(!args.contains(&"--audio-dup".to_string()));

        config.mirror_audio_source = Some("output".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(!args.iter().any(|a| a.starts_with("--audio-source")));
        assert!(!args.contains(&"--audio-dup".to_string()));

        config.mirror_audio_source = Some("voice-performance".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-source=voice-performance".to_string()));

        config.mirror_audio_source = Some("playback".to_string());
        config.audio_dup = Some(true);
        config.audio_enabled = Some(false);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--no-audio".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--audio-source")));
        assert!(!args.contains(&"--audio-dup".to_string()));
    }

    #[test]
    fn normalize_mirror_audio_falls_back_on_unsupported_values() {
        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("voice-call".to_string());
        let caps = Capabilities::for_test(&["audio-source"], &["output", "playback", "mic"]);
        assert!(normalize_mirror_audio(&mut config, &caps).is_some());
        assert_eq!(config.mirror_audio_source.as_deref(), Some("output"));

        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("playback".to_string());
        config.audio_dup = Some(true);
        let caps = Capabilities::for_test(&["audio-source"], &["output", "playback"]);
        assert!(normalize_mirror_audio(&mut config, &caps).is_some());
        assert_eq!(config.audio_dup, Some(false));

        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("playback".to_string());
        config.audio_dup = Some(true);
        let caps = Capabilities::for_test(&["audio-source", "audio-dup"], &["output", "playback"]);
        assert!(normalize_mirror_audio(&mut config, &caps).is_none());
        assert_eq!(config.audio_dup, Some(true));
    }

    #[test]
    fn bitrate_fps_and_audio_codec_selection() {
        let mut config = base_config("mirror");
        config.bitrate = Some(8);
        config.fps = Some(60);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--video-bit-rate".to_string()));
        assert!(args.contains(&"8M".to_string()));
        assert!(args.contains(&"--max-fps".to_string()));
        assert!(args.contains(&"60".to_string()));

        let mut config = base_config("mirror");
        config.audio_codec = Some("auto".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(!args.iter().any(|a| a.starts_with("--audio-codec")));

        let mut config = base_config("mirror");
        config.audio_codec = Some("aac".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-codec=aac".to_string()));

        let mut config = base_config("mirror");
        config.audio_codec = Some("auto".to_string());
        let args = build_scrcpy_args(&config, None, Some("flac"));
        assert!(args.contains(&"--audio-codec=flac".to_string()));

        let mut config = base_config("mirror");
        config.audio_codec = Some("auto".to_string());
        let args = build_scrcpy_args(&config, None, Some("bogus"));
        assert!(!args.iter().any(|a| a.starts_with("--audio-codec")));

        let mut mic = base_config("mic");
        let args = build_scrcpy_args(&mic, None, Some("flac"));
        assert!(args.contains(&"--audio-codec=opus".to_string()));
        assert!(!args.contains(&"--audio-codec=flac".to_string()));
        mic.mic_codec = Some("aac".to_string());
        let args = build_scrcpy_args(&mic, None, Some("raw"));
        assert!(args.contains(&"--audio-codec=aac".to_string()));

        let mut config = base_config("mirror");
        config.audio_enabled = Some(false);
        config.audio_codec = Some("aac".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--no-audio".to_string()));
        assert!(!args.iter().any(|a| a.starts_with("--audio-codec")));
    }

    #[test]
    fn require_audio_flag_is_opt_in_and_only_with_audio() {
        let config = base_config("mirror");
        let args = build_scrcpy_args(&config, None, None);
        assert!(!args.iter().any(|a| a == "--require-audio"));

        let mut config = base_config("mirror");
        config.require_audio = Some(true);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.iter().any(|a| a == "--require-audio"));

        let mut config = base_config("mirror");
        config.audio_enabled = Some(false);
        config.require_audio = Some(true);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--no-audio".to_string()));
        assert!(!args.iter().any(|a| a == "--require-audio"));

        let mut config = base_config("mic");
        config.require_audio = Some(true);
        let args = build_scrcpy_args(&config, None, None);
        assert!(!args.iter().any(|a| a == "--require-audio"));
    }

    #[test]
    fn android_mode_gate_checks_camera_desktop_and_mic_floors() {
        assert!(apply_android_mode_gate(&base_config("mirror"), Some(21)).is_ok());
        assert!(apply_android_mode_gate(&base_config("camera"), Some(31)).is_ok());
        assert!(
            apply_android_mode_gate(&base_config("camera"), Some(30))
                .unwrap_err()
                .contains("Android 12")
        );
        assert!(apply_android_mode_gate(&base_config("desktop"), Some(29)).is_ok());
        assert!(
            apply_android_mode_gate(&base_config("desktop"), Some(28))
                .unwrap_err()
                .contains("Android 10")
        );
        assert!(apply_android_mode_gate(&base_config("mic"), Some(30)).is_ok());
        assert!(
            apply_android_mode_gate(&base_config("mic"), Some(29))
                .unwrap_err()
                .contains("Android 11")
        );
        assert!(apply_android_mode_gate(&base_config("camera"), None).is_ok());
    }

    #[test]
    fn pure_hid_disables_unselected_inputs() {
        // USB OTG: AOA only for the selected device, the other disabled.
        let mut usb = base_config("mirror");
        usb.device = "usb-serial".to_string();
        usb.hid_keyboard = Some(true);
        usb.hid_mouse = Some(false);
        usb.otg_pure = Some(true);
        let args = build_scrcpy_args(&usb, None, None);
        assert!(args.contains(&"--otg".to_string()));
        assert!(args.contains(&"--mouse=disabled".to_string()));
        assert!(!args.contains(&"--keyboard=disabled".to_string()));

        // TCP pure HID: UHID plus both no-video/no-audio, selected input only.
        let mut tcp = base_config("mirror");
        tcp.device = "192.168.0.42:5555".to_string();
        tcp.hid_keyboard = Some(false);
        tcp.hid_mouse = Some(true);
        tcp.otg_pure = Some(true);
        let args = build_scrcpy_args(&tcp, None, None);
        assert!(args.contains(&"--no-video".to_string()));
        assert!(args.contains(&"--no-audio".to_string()));
        assert!(args.contains(&"--keyboard=disabled".to_string()));
        assert!(args.contains(&"--mouse=uhid".to_string()));
        assert!(!args.contains(&"--keyboard=uhid".to_string()));
    }

    #[test]
    fn capability_guard_protects_modes_and_audio() {
        let caps = Capabilities::for_test(
            &[
                "video-codec",
                "audio-codec",
                "video-source",
                "camera-size",
                "audio-source",
                "no-window",
                "no-video",
                "new-display",
                "require-audio",
            ],
            &["mic", "mic-voice-communication"],
        );
        for mode in ["mirror", "camera", "mic", "desktop"] {
            assert!(
                ensure_mode_supported(&base_config(mode), &caps).is_ok(),
                "{mode}"
            );
        }

        let old = Capabilities::for_test(&["video-codec", "audio-codec", "audio-source"], &["mic"]);
        let camera = ensure_mode_supported(&base_config("camera"), &old).unwrap_err();
        assert!(camera.contains("Camera mode"));
        assert!(camera.contains("--video-source"));
        let mic = ensure_mode_supported(&base_config("mic"), &old).unwrap_err();
        assert!(mic.contains("--no-window"));
        let desktop = ensure_mode_supported(&base_config("desktop"), &old).unwrap_err();
        assert!(desktop.contains("--new-display"));
        assert!(ensure_mode_supported(&base_config("mirror"), &old).is_ok());

        let no_audio = Capabilities::for_test(&["video-codec"], &[]);
        let audio = ensure_mode_supported(&base_config("mirror"), &no_audio).unwrap_err();
        assert!(audio.contains("Audio forwarding"));

        let mut require = base_config("mirror");
        require.require_audio = Some(true);
        let audio_only = Capabilities::for_test(&["video-codec", "audio-codec"], &[]);
        let require_err = ensure_mode_supported(&require, &audio_only).unwrap_err();
        assert!(require_err.contains("Require audio"));

        let mut hid = base_config("mirror");
        hid.hid_keyboard = Some(true);
        let no_hid = Capabilities::for_test(&["video-codec", "audio-codec"], &[]);
        let hid_err = ensure_mode_supported(&hid, &no_hid).unwrap_err();
        assert!(hid_err.contains("--keyboard"));

        let mut mic_hid = base_config("mic");
        mic_hid.hid_keyboard = Some(true);
        assert!(ensure_mode_supported(&mic_hid, &caps).is_ok());
    }

    #[test]
    fn mic_source_falls_back_when_denoise_is_unsupported() {
        let mut config = base_config("mic");
        config.mic_source = Some("mic-voice-communication".to_string());
        let old = Capabilities::for_test(&["audio-source"], &["mic"]);
        assert!(normalize_mic_source(&mut config, &old).is_some());
        assert_eq!(config.mic_source.as_deref(), Some("mic"));

        let mut config = base_config("mic");
        config.mic_source = Some("mic-voice-communication".to_string());
        let new = Capabilities::for_test(&["audio-source"], &["mic", "mic-voice-communication"]);
        assert!(normalize_mic_source(&mut config, &new).is_none());
        assert_eq!(
            config.mic_source.as_deref(),
            Some("mic-voice-communication")
        );
    }

    #[test]
    fn build_scrcpy_args_mic_mode() {
        let config = base_config("mic");
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--no-window".to_string()));
        assert!(args.contains(&"--no-video".to_string()));
        assert!(args.contains(&"--audio-source=mic".to_string()));
        assert!(args.contains(&"--audio-codec=opus".to_string()));
        assert!(args.contains(&"--audio-bit-rate=128k".to_string()));

        let mut config = base_config("mic");
        config.mic_source = Some("mic-voice-communication".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-source=mic-voice-communication".to_string()));

        let mut config = base_config("mic");
        config.mic_source = Some("voice-communication".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-source=mic-voice-communication".to_string()));
        assert!(!args.contains(&"--audio-source=voice-communication".to_string()));

        let mut config = base_config("mic");
        config.mic_codec = Some("aac".to_string());
        let args = build_scrcpy_args(&config, None, Some("opus"));
        assert!(args.contains(&"--audio-codec=opus".to_string()));
        assert!(!args.contains(&"--audio-codec=aac".to_string()));

        let mut awake = base_config("mic");
        awake.stay_awake = Some(true);
        awake.keep_active = Some(true);
        let args = build_scrcpy_args(&awake, None, None);
        assert!(args.contains(&"--stay-awake".to_string()));
        assert!(args.contains(&"--keep-active".to_string()));
        let defaults = build_scrcpy_args(&base_config("mic"), None, None);
        assert!(!defaults.contains(&"--stay-awake".to_string()));
        assert!(!defaults.contains(&"--keep-active".to_string()));
    }

    #[test]
    fn camera_zoom_preserves_sub_tenth_values() {
        let mut config = base_config("camera");
        config.camera_zoom = Some(1.04);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--camera-zoom=1.04".to_string()));
        config.camera_zoom = Some(1.25);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--camera-zoom=1.25".to_string()));
    }

    #[test]
    fn window_position_args_and_tracking() {
        let mut config = base_config("mirror");
        config.window_x = Some(100);
        config.window_y = Some(200);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--window-x=100".to_string()));
        assert!(args.contains(&"--window-y=200".to_string()));

        config.window_x = Some(-1920);
        config.window_y = Some(0);
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--window-x=-1920".to_string()));
        assert!(args.contains(&"--window-y=0".to_string()));

        config.fullscreen = Some(true);
        let args = build_scrcpy_args(&config, None, None);
        assert!(!args.iter().any(|a| a.starts_with("--window-x")));
        assert!(!args.iter().any(|a| a.starts_with("--window-y")));

        let mut camera = base_config("camera");
        camera.window_x = Some(100);
        camera.window_y = Some(200);
        let args = build_scrcpy_args(&camera, None, None);
        assert!(!args.iter().any(|a| a.starts_with("--window-x")));
        assert!(!args.iter().any(|a| a.starts_with("--window-y")));

        assert!(tracks_window_position(&base_config("mirror")));
        let mut fullscreen = base_config("mirror");
        fullscreen.fullscreen = Some(true);
        assert!(!tracks_window_position(&fullscreen));
        let mut no_memory = base_config("mirror");
        no_memory.remember_window_position = Some(false);
        assert!(!tracks_window_position(&no_memory));
        let mut pure_hid = base_config("mirror");
        pure_hid.otg_pure = Some(true);
        pure_hid.hid_keyboard = Some(true);
        assert!(!tracks_window_position(&pure_hid));
        assert!(!session_audio_enabled(&pure_hid));
        for mode in ["camera", "desktop", "mic"] {
            assert!(!tracks_window_position(&base_config(mode)));
        }
    }

    #[test]
    fn resolve_window_pos_cases() {
        assert_eq!(
            resolve_window_pos_to_persist(None, Some((100, 72)), (300, 222)),
            (300, 222)
        );
        assert_eq!(
            resolve_window_pos_to_persist(None, None, (300, 222)),
            (300, 222)
        );
        assert_eq!(
            resolve_window_pos_to_persist(Some((100, 100)), Some((100, 100)), (640, 480)),
            (640, 480)
        );
        assert_eq!(
            resolve_window_pos_to_persist(Some((100, 100)), Some((100, 72)), (300, 222)),
            (300, 250)
        );
        assert_eq!(
            resolve_window_pos_to_persist(Some((100, 100)), Some((92, 69)), (292, 219)),
            (300, 250)
        );
        assert_eq!(
            resolve_window_pos_to_persist(Some((100, 100)), Some((900, 700)), (950, 760)),
            (950, 760)
        );
    }

    #[test]
    fn desktop_mode_uses_virtual_display_name_and_flex_display() {
        let mut config = base_config("desktop");
        config.vd_name = Some("  Desktop  ".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--vd-name=Desktop".to_string()));

        config.vd_name = Some("   ".to_string());
        let args = build_scrcpy_args(&config, None, None);
        assert!(!args.iter().any(|arg| arg.starts_with("--vd-name")));

        let mut flex = base_config("desktop");
        flex.flex_display = Some(true);
        let args = build_scrcpy_args(&flex, None, None);
        assert!(args.contains(&"--flex-display".to_string()));
        assert!(args.contains(&"--video-buffer=100".to_string()));

        let mut mirror = base_config("mirror");
        mirror.vd_name = Some("Desktop".to_string());
        let args = build_scrcpy_args(&mirror, None, None);
        assert!(!args.iter().any(|arg| arg.starts_with("--vd-name")));

        let mut desktop_mode = base_config("desktop");
        desktop_mode.vd_desktop_mode = Some(true);
        let args = build_scrcpy_args(&desktop_mode, None, None);
        assert!(args.contains(&"--vd-desktop-mode".to_string()));
        let mut mirror_mode = base_config("mirror");
        mirror_mode.vd_desktop_mode = Some(true);
        let args = build_scrcpy_args(&mirror_mode, None, None);
        assert!(!args.contains(&"--vd-desktop-mode".to_string()));
    }

    #[test]
    fn desktop_mode_flag_requires_android_17() {
        let mut config = base_config("desktop");
        config.vd_desktop_mode = Some(true);
        assert!(apply_android_desktop_mode_gate(&mut config, None).is_none());
        assert_eq!(config.vd_desktop_mode, Some(true));
        assert!(apply_android_desktop_mode_gate(&mut config, Some(37)).is_none());
        assert_eq!(config.vd_desktop_mode, Some(true));

        let warning = apply_android_desktop_mode_gate(&mut config, Some(36))
            .expect("Android 16 must drop the desktop-mode flag");
        assert!(warning.contains("Android 17"));
        assert_eq!(config.vd_desktop_mode, Some(false));

        let mut mirror = base_config("mirror");
        mirror.vd_desktop_mode = Some(true);
        assert!(apply_android_desktop_mode_gate(&mut mirror, Some(30)).is_none());
        assert_eq!(mirror.vd_desktop_mode, Some(true));
    }

    #[test]
    fn wireless_sessions_add_audio_buffer() {
        let mut config = base_config("mirror");
        config.device = "192.168.1.50:5555".to_string();
        let args = build_scrcpy_args(&config, None, None);
        assert!(args.contains(&"--audio-buffer=200".to_string()));

        let usb = base_config("mirror");
        let args = build_scrcpy_args(&usb, None, None);
        assert!(!args.iter().any(|arg| arg.starts_with("--audio-buffer")));

        let mut muted = base_config("mirror");
        muted.device = "192.168.1.50:5555".to_string();
        muted.audio_enabled = Some(false);
        let args = build_scrcpy_args(&muted, None, None);
        assert!(!args.iter().any(|arg| arg.starts_with("--audio-buffer")));

        let mut mic = base_config("mic");
        mic.device = "adb-device._adb-tls-connect._tcp".to_string();
        let args = build_scrcpy_args(&mic, None, None);
        assert!(args.contains(&"--audio-buffer=200".to_string()));
    }

    #[test]
    fn android_sdk_audio_gate_and_mic_mode_audio() {
        assert_eq!(parse_android_sdk("29\r\n"), Some(29));
        assert_eq!(parse_android_sdk("30\n"), Some(30));
        assert_eq!(parse_android_sdk(""), None);
        assert_eq!(parse_android_sdk("not-a-number"), None);
        assert!(!android_supports_audio(29));
        assert!(!android_supports_audio(30 - 1));
        assert!(android_supports_audio(30));
        assert!(android_supports_audio(34));

        let mut mic = base_config("mic");
        assert!(session_audio_enabled(&mic));
        assert!(should_auto_fallback(&mic));
        mic.audio_enabled = Some(false);
        assert!(session_audio_enabled(&mic));
        assert!(should_auto_fallback(&mic));
        mic.audio_codec = Some("aac".to_string());
        assert!(should_auto_fallback(&mic));
        mic.mic_codec = Some("auto".to_string());
        assert!(should_auto_fallback(&mic));
        mic.mic_codec = Some("opus".to_string());
        assert!(!should_auto_fallback(&mic));
        mic.mic_codec = Some("aac".to_string());
        assert!(!should_auto_fallback(&mic));
        mic.mic_codec = None;
        assert!(should_auto_fallback(&mic));

        let mut mirror = base_config("mirror");
        mirror.audio_enabled = Some(false);
        assert!(!session_audio_enabled(&mirror));
        assert!(!should_auto_fallback(&mirror));
        mirror.audio_enabled = None;
        assert!(session_audio_enabled(&mirror));
        assert!(should_auto_fallback(&mirror));
        mirror.audio_codec = Some("opus".to_string());
        assert!(!should_auto_fallback(&mirror));
        mirror.audio_codec = Some("auto".to_string());
        assert!(should_auto_fallback(&mirror));
    }

    #[test]
    fn mic_mode_with_audio_toggle_off_still_builds_audio_bridge() {
        let mut mic = base_config("mic");
        mic.audio_enabled = Some(false);
        mic.mic_codec = Some("aac".to_string());
        let args = build_scrcpy_args(&mic, None, None);
        assert!(!args.contains(&"--no-audio".to_string()));
        assert!(args.contains(&"--no-video".to_string()));
        assert!(args.contains(&"--audio-codec=aac".to_string()));

        let mut mirror = base_config("mirror");
        mirror.audio_enabled = Some(false);
        let args = build_scrcpy_args(&mirror, None, None);
        assert!(args.contains(&"--no-audio".to_string()));
        assert!(!args.iter().any(|arg| arg.starts_with("--audio-codec")));
    }

    #[test]
    fn android_playback_audio_and_dup_require_android_13() {
        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("playback".to_string());
        config.audio_dup = Some(true);
        config.require_audio = Some(true);

        let message = apply_android_audio_gate(&mut config, Some(32))
            .unwrap()
            .expect("Android 12 should fall back from playback");
        assert!(message.contains("Android 13"));
        assert_eq!(config.mirror_audio_source.as_deref(), Some("output"));
        assert_eq!(config.audio_dup, Some(false));
        assert!(config.require_audio.unwrap_or(false));

        let mut config = base_config("mirror");
        config.mirror_audio_source = Some("playback".to_string());
        config.audio_dup = Some(true);
        assert_eq!(
            apply_android_audio_gate(&mut config, Some(33)).unwrap(),
            None
        );
        assert_eq!(config.mirror_audio_source.as_deref(), Some("playback"));
        assert_eq!(config.audio_dup, Some(true));
    }

    #[test]
    fn android_audio_gate_runs_before_capability_and_audio_normalization() {
        let caps = Capabilities::for_test(
            &[
                "no-window",
                "no-video",
                "audio-source",
                "video-source",
                "camera-size",
            ],
            &["mic"],
        );

        let mut mirror = base_config("mirror");
        mirror.mirror_audio_source = Some("mic".to_string());
        assert!(ensure_mode_supported(&mirror, &caps).is_err());
        assert!(normalize_mirror_audio(&mut mirror, &caps).is_none());

        let mut mirror = base_config("mirror");
        mirror.mirror_audio_source = Some("mic".to_string());
        let message = apply_android_audio_gate(&mut mirror, Some(29))
            .expect("mirror gate must not fail")
            .expect("mirror gate must explain audio was disabled");
        assert!(message.contains("SDK 29"));
        assert_eq!(mirror.audio_enabled, Some(false));
        assert!(!session_audio_enabled(&mirror));
        assert!(!should_auto_fallback(&mirror));
        assert!(ensure_mode_supported(&mirror, &caps).is_ok());
        assert!(normalize_mirror_audio(&mut mirror, &caps).is_none());
        assert!(build_scrcpy_args(&mirror, None, None).contains(&"--no-audio".to_string()));

        let mut mic = base_config("mic");
        mic.audio_enabled = Some(false);
        let error = apply_android_audio_gate(&mut mic, Some(29))
            .expect_err("mic gate must reject Android < 30");
        assert!(error.contains("Android 11"));
        assert_eq!(mic.audio_enabled, Some(false));

        let mut modern = base_config("mirror");
        assert_eq!(
            apply_android_audio_gate(&mut modern, Some(30)).unwrap(),
            None
        );
        assert_eq!(modern.audio_enabled, None);
        let mut unknown = base_config("mic");
        assert_eq!(apply_android_audio_gate(&mut unknown, None).unwrap(), None);
        assert!(session_audio_enabled(&unknown));
    }

    #[test]
    fn retry_gate_checks_generation_and_stop_before_any_side_effect() {
        let (tx, mut rx) = oneshot::channel::<StopRequest>();
        assert_eq!(check_retry_gate(true, &mut rx), RetryGate::Proceed);
        assert_eq!(check_retry_gate(false, &mut rx), RetryGate::Stale);

        tx.send(StopRequest {
            position: Some((10, 20)),
        })
        .unwrap();
        assert_eq!(check_retry_gate(false, &mut rx), RetryGate::Stale);
        assert_eq!(
            check_retry_gate(true, &mut rx),
            RetryGate::Stop(Some((10, 20)))
        );

        let (tx_closed, mut rx_closed) = oneshot::channel::<StopRequest>();
        drop(tx_closed);
        assert_eq!(
            check_retry_gate(true, &mut rx_closed),
            RetryGate::Stop(None)
        );
    }

    #[test]
    fn stop_position_prefers_fresh_capture_and_skips_untracked_sessions() {
        let samples = stop_window_position_samples(
            Some((100, 100)),
            Some((100, 72)),
            Some((200, 172)),
            Some((300, 272)),
        );
        assert_eq!(samples.last, Some((300, 272)));
        let (x, y) =
            resolve_window_pos_to_persist(samples.requested, samples.first, samples.last.unwrap());
        assert_eq!((x, y), (300, 300));

        let samples = stop_window_position_samples(None, None, Some((10, 20)), None);
        assert_eq!(samples.last, Some((10, 20)));
    }

    #[test]
    fn start_failure_publishes_off_status_error_and_log() {
        let payloads = start_failure_payloads("device1", "boom");
        assert_eq!(payloads[0].0, "scrcpy-audio-status");
        assert_eq!(payloads[0].1["status"], "off");
        assert_eq!(payloads[1].0, "scrcpy-status");
        assert_eq!(payloads[1].1["reason"], "error");
        assert_eq!(payloads[2].0, "scrcpy-log");
        assert_eq!(payloads[2].1, "[SYSTEM] Failed to start scrcpy: boom");
    }
    #[test]
    fn window_position_math_saturates_instead_of_overflowing() {
        assert_eq!(
            resolve_window_pos_to_persist(Some((i32::MIN, i32::MIN)), Some((0, 0)), (10, 20)),
            (10, 20)
        );
        assert_eq!(
            resolve_window_pos_to_persist(
                Some((i32::MAX - 10, i32::MAX - 10)),
                Some((i32::MAX, i32::MAX)),
                (i32::MAX, i32::MAX)
            ),
            (i32::MAX - 10, i32::MAX - 10)
        );
    }
}
