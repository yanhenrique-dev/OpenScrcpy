//! Android device capabilities used to filter UI options before connecting.
//!
//! The values come from the connected device (`getprop`), from
//! `scrcpy --list-encoders` (declared video/audio codecs) and from
//! `scrcpy --list-cameras` (declared cameras, frame rates and zoom range).
//! Unknown values are treated permissively so an adb/scrcpy probe failure never
//! hides a working feature; known unsupported values remove obsolete options.

use crate::session::parse_android_sdk;

/// Android 10 (API 29): scrcpy's `--new-display` server check.
pub const MIN_VIRTUAL_DISPLAY_ANDROID_SDK: u32 = 29;
/// Android 11 (API 30): audio forwarding and microphone sources.
pub const MIN_AUDIO_ANDROID_SDK: u32 = 30;
/// Android 12 (API 31): camera mirroring.
pub const MIN_CAMERA_ANDROID_SDK: u32 = 31;
/// Android 13 (API 33): playback audio capture and `--audio-dup`.
pub const MIN_PLAYBACK_AUDIO_ANDROID_SDK: u32 = 33;
/// Android 17 (API 37): `--vd-desktop-mode` eligibility for virtual displays.
pub const MIN_VIRTUAL_DISPLAY_DESKTOP_MODE_ANDROID_SDK: u32 = 37;

/// One camera returned by `scrcpy --list-cameras`.
#[derive(Debug, Clone, PartialEq)]
pub struct CameraCapability {
    pub id: String,
    /// Ready-to-display label (id + friendly metadata).
    pub label: String,
    pub facing: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Vec<u32>,
    pub zoom_max: Option<f32>,
}

/// Capabilities detected for one connected Android device.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct DeviceCapabilities {
    pub android_sdk: Option<u32>,
    pub android_release: Option<String>,
    /// Video codecs reported by `scrcpy --list-encoders`; `None` means unknown.
    pub video_codecs: Option<Vec<String>>,
    /// Audio codecs reported by `scrcpy --list-encoders`; `None` means unknown.
    pub audio_codecs: Option<Vec<String>>,
    /// Cameras reported by `scrcpy --list-cameras`; `None` means not probed,
    /// `Some(empty)` means the probe explicitly found no usable cameras.
    pub cameras: Option<Vec<CameraCapability>>,
    pub encoders_probed: bool,
    pub cameras_probed: bool,
}

impl DeviceCapabilities {
    /// Short human-readable Android label for HUD cards, e.g. `Android 14`.
    pub fn short_android_label(&self) -> Option<String> {
        if let Some(release) = self
            .android_release
            .as_deref()
            .map(str::trim)
            .filter(|release| !release.is_empty())
        {
            return Some(format!("Android {release}"));
        }
        self.android_sdk.map(|sdk| format!("API {sdk}"))
    }

    /// Full label used in tooltips/headers, e.g. `Android 14 (API 34)`.
    pub fn android_label(&self) -> Option<String> {
        match (
            self.android_release
                .as_deref()
                .map(str::trim)
                .filter(|release| !release.is_empty()),
            self.android_sdk,
        ) {
            (Some(release), Some(sdk)) => Some(format!("Android {release} · API {sdk}")),
            (Some(release), None) => Some(format!("Android {release}")),
            (None, Some(sdk)) => Some(format!("Android API {sdk}")),
            (None, None) => None,
        }
    }

    pub fn supports_audio(&self) -> bool {
        self.android_sdk
            .is_none_or(|sdk| sdk >= MIN_AUDIO_ANDROID_SDK)
    }

    pub fn supports_microphone(&self) -> bool {
        self.supports_audio()
    }

    pub fn supports_camera_mode(&self) -> bool {
        self.android_sdk
            .is_none_or(|sdk| sdk >= MIN_CAMERA_ANDROID_SDK)
            && self
                .cameras
                .as_ref()
                .is_none_or(|cameras| !cameras.is_empty())
    }

    pub fn supports_virtual_display(&self) -> bool {
        self.android_sdk
            .is_none_or(|sdk| sdk >= MIN_VIRTUAL_DISPLAY_ANDROID_SDK)
    }

    pub fn supports_virtual_display_desktop_mode(&self) -> bool {
        self.android_sdk
            .is_none_or(|sdk| sdk >= MIN_VIRTUAL_DISPLAY_DESKTOP_MODE_ANDROID_SDK)
    }

    pub fn supports_playback_audio(&self) -> bool {
        self.android_sdk
            .is_none_or(|sdk| sdk >= MIN_PLAYBACK_AUDIO_ANDROID_SDK)
    }

    pub fn supports_video_codec(&self, codec: &str) -> bool {
        self.video_codecs.as_ref().is_none_or(|codecs| {
            codecs
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(codec))
        })
    }

    pub fn supports_audio_codec(&self, codec: &str) -> bool {
        if codec.eq_ignore_ascii_case("auto") {
            return true;
        }
        // Raw PCM has no MediaCodec encoder; it is always available once the
        // device supports audio capture at all.
        if codec.eq_ignore_ascii_case("raw") {
            return self.supports_audio();
        }
        self.audio_codecs.as_ref().is_none_or(|codecs| {
            codecs
                .iter()
                .any(|candidate| candidate.eq_ignore_ascii_case(codec))
        })
    }

    pub fn camera(&self, id: &str) -> Option<&CameraCapability> {
        self.cameras.as_ref()?.iter().find(|camera| camera.id == id)
    }

    /// Declared frame rates for the selected camera (or the union of all
    /// cameras when `camera_id` is empty/auto). `None` when the device did not
    /// report frame rates.
    pub fn camera_fps(&self, camera_id: Option<&str>) -> Option<Vec<u32>> {
        let cameras = self.cameras.as_ref()?;
        let mut values = Vec::new();
        if let Some(id) = camera_id.filter(|id| !id.is_empty()) {
            if let Some(camera) = cameras.iter().find(|camera| camera.id == id) {
                values.extend(camera.fps.iter().copied());
            }
        } else {
            for camera in cameras {
                values.extend(camera.fps.iter().copied());
            }
        }
        values.sort_unstable();
        values.dedup();
        (!values.is_empty()).then_some(values)
    }

    pub fn camera_zoom_max(&self, camera_id: Option<&str>) -> Option<f32> {
        if let Some(id) = camera_id.filter(|id| !id.is_empty()) {
            return self.camera(id).and_then(|camera| camera.zoom_max);
        }
        self.cameras
            .as_ref()?
            .iter()
            .filter_map(|camera| camera.zoom_max)
            .fold(None, |max, value| {
                Some(max.map_or(value, |m: f32| m.max(value)))
            })
    }
}

/// Parses the output of:
/// `adb shell "getprop ro.build.version.sdk; getprop ro.build.version.release"`.
pub fn parse_android_props(output: &str) -> (Option<u32>, Option<String>) {
    let lines: Vec<&str> = output
        .lines()
        .map(|line| line.trim().trim_end_matches('\r'))
        .filter(|line| !line.is_empty())
        .collect();
    // New probes print explicit labels so an empty SDK field can never be
    // confused with a numeric Android release.
    let labeled = lines
        .iter()
        .any(|line| line.starts_with("sdk=") || line.starts_with("release="));
    if labeled {
        let mut sdk = None;
        let mut release = None;
        for line in &lines {
            if let Some(value) = line.strip_prefix("sdk=") {
                sdk = parse_android_sdk(value.trim());
            } else if let Some(value) = line.strip_prefix("release=") {
                let trimmed = value.trim().trim_start_matches("Android ").trim();
                release = (!trimmed.is_empty()).then(|| trimmed.to_string());
            }
        }
        return (sdk, release);
    }
    let sdk_index = lines
        .iter()
        .position(|line| parse_android_sdk(line).is_some());
    let sdk = sdk_index.and_then(|index| parse_android_sdk(lines[index]));
    let release = sdk_index
        .and_then(|index| lines.get(index + 1).copied())
        .map(|line| {
            line.strip_prefix("Android ")
                .unwrap_or(line)
                .trim()
                .to_string()
        })
        .filter(|line| !line.is_empty());
    (sdk, release)
}

/// Parses `scrcpy --list-cameras` / `--list-camera-sizes` output.
/// Returns `None` when the text does not look like a camera list at all.
pub fn parse_camera_list(output: &str, fallback_label: &str) -> Option<Vec<CameraCapability>> {
    let has_header = output.contains("List of cameras:");
    if output
        .lines()
        .any(|line| line.trim().eq_ignore_ascii_case("(access denied)"))
    {
        // scrcpy reports `(access denied)` when the server lacks camera
        // permission; that is an unknown/failed probe, not "no cameras".
        return None;
    }
    let mut cameras = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("--camera-id=") {
            if let Some(open) = rest.find(" (")
                && let Some(close) = rest.rfind(')')
                && close > open + 2
            {
                let id = rest[..open].trim().to_string();
                let inner = &rest[open + 2..close];
                if !id.is_empty() {
                    cameras.push(new_camera_capability(id, inner));
                }
            }
            continue;
        }
        if let Some(rest) = trimmed.strip_prefix("- ")
            && let Some(camera) = parse_old_camera(rest, fallback_label)
        {
            cameras.push(camera);
        } else if trimmed.starts_with('[')
            && let Some(camera) = parse_old_camera(trimmed, fallback_label)
        {
            cameras.push(camera);
        }
    }
    if !cameras.is_empty() {
        Some(cameras)
    } else {
        let explicit_none = output.lines().any(|line| {
            let line = line.trim().to_ascii_lowercase();
            line == "(none)" || line.contains("no cameras")
        });
        (has_header && explicit_none).then_some(cameras)
    }
}

fn split_metadata(inner: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let mut depth = 0usize;
    let mut start = 0usize;
    for (index, character) in inner.char_indices() {
        match character {
            '[' | '{' => depth += 1,
            ']' | '}' => depth = depth.saturating_sub(1),
            ',' if depth == 0 => {
                parts.push(inner[start..index].trim());
                start = index + 1;
            }
            _ => {}
        }
    }
    parts.push(inner[start..].trim());
    parts
}

fn new_camera_capability(id: String, inner: &str) -> CameraCapability {
    let parts = split_metadata(inner);
    let mut facing = None;
    let mut width = None;
    let mut height = None;
    let mut fps = Vec::new();
    let mut zoom_max = None;
    let mut recognized = false;

    for part in &parts {
        let lower = part.to_ascii_lowercase();
        if matches!(lower.as_str(), "back" | "front" | "external" | "unknown") {
            facing = Some(lower);
            recognized = true;
        } else if let Some((w, h)) = parse_size_token(part) {
            width = Some(w);
            height = Some(h);
            recognized = true;
        } else if let Some(value) = part.strip_prefix("fps=") {
            fps = parse_u32_values(value);
            recognized = true;
        } else if let Some(value) = part.strip_prefix("zoom-range=")
            && let Some((_min, max)) = parse_f32_pair(value)
        {
            zoom_max = Some(max);
            recognized = true;
        }
    }

    if !recognized {
        // Legacy/simple new-style line: `--camera-id=0 (Back camera)`.
        return CameraCapability {
            id: id.clone(),
            label: format!("{id}: {inner}"),
            facing: None,
            width: None,
            height: None,
            fps: Vec::new(),
            zoom_max: None,
        };
    }

    let mut details = Vec::new();
    if let Some(facing) = &facing {
        details.push(facing.clone());
    }
    if let (Some(w), Some(h)) = (width, height) {
        details.push(format!("{w}x{h}"));
    }
    if !fps.is_empty() {
        let fps_list = fps.iter().map(u32::to_string).collect::<Vec<_>>().join("/");
        details.push(format!("fps {fps_list}"));
    }
    let label = if details.is_empty() {
        format!("{id}: camera")
    } else {
        format!("{id}: {}", details.join(" · "))
    };
    CameraCapability {
        id: id.clone(),
        label,
        facing,
        width,
        height,
        fps,
        zoom_max,
    }
}

fn parse_old_camera(line: &str, fallback_label: &str) -> Option<CameraCapability> {
    let rest = line.strip_prefix('[')?;
    let close = rest.find(']')?;
    let id = rest[..close].trim().to_string();
    // Legacy camera ids are integer indices; bracketed log prefixes such as
    // `[server]` or `[ERROR]` must not be mistaken for cameras.
    if id.is_empty() || !id.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let after = rest[close + 1..].trim_start();
    let mut resolution = None;
    let metadata = if let Some(after_paren) = after.strip_prefix('(') {
        let close_paren = after_paren.find(')')?;
        resolution = parse_size_token(&after_paren[..close_paren]);
        after_paren[close_paren + 1..].trim_end_matches('\r').trim()
    } else {
        after.trim()
    };
    let suffix = resolution
        .map(|(w, h)| format!(" ({w}x{h})"))
        .unwrap_or_default();
    let label = if metadata.is_empty() {
        format!("{id}: {fallback_label}{suffix}")
    } else {
        format!("{id}: {metadata}{suffix}")
    };
    let lower = metadata.to_ascii_lowercase();
    let facing = if lower.contains("front") {
        Some("front".to_string())
    } else if lower.contains("back") {
        Some("back".to_string())
    } else if lower.contains("external") {
        Some("external".to_string())
    } else {
        None
    };
    Some(CameraCapability {
        id,
        label,
        facing,
        width: resolution.map(|(w, _)| w),
        height: resolution.map(|(_, h)| h),
        fps: Vec::new(),
        zoom_max: None,
    })
}

fn parse_size_token(value: &str) -> Option<(u32, u32)> {
    let (w, h) = value.trim().split_once('x')?;
    let width = w.trim().parse::<u32>().ok().filter(|v| *v > 0)?;
    let height = h.trim().parse::<u32>().ok().filter(|v| *v > 0)?;
    Some((width, height))
}

fn parse_u32_values(value: &str) -> Vec<u32> {
    let inner = value
        .trim()
        .trim_start_matches(['[', '{'])
        .trim_end_matches([']', '}']);
    let mut values: Vec<u32> = inner
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|token| token.parse::<u32>().ok())
        .filter(|value| *value > 0)
        .collect();
    values.sort_unstable();
    values.dedup();
    values
}

fn parse_f32_pair(value: &str) -> Option<(f32, f32)> {
    let inner = value
        .trim()
        .trim_start_matches(['[', '{'])
        .trim_end_matches([']', '}']);
    let mut parts = inner.split(',').map(|part| part.trim().parse::<f32>().ok());
    let min = parts.next()??;
    let max = parts.next()??;
    (min.is_finite() && max.is_finite() && min > 0.0 && max > 0.0).then_some((min, max))
}

/// Parses the codec sections printed by `scrcpy --list-encoders`.
/// Each returned list is `None` when no line for that media type was seen
/// (probe unsupported/failed), keeping the UI permissive in that case.
pub fn parse_encoder_capabilities(output: &str) -> (Option<Vec<String>>, Option<Vec<String>>) {
    let mut video = Vec::new();
    let mut audio = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("--video-codec=") {
            if let Some(codec) = rest.split_whitespace().next() {
                push_unique_lower(&mut video, codec);
            }
        } else if let Some(rest) = trimmed.strip_prefix("--audio-codec=")
            && let Some(codec) = rest.split_whitespace().next()
        {
            push_unique_lower(&mut audio, codec);
        }
    }
    (
        (!video.is_empty()).then_some(video),
        (!audio.is_empty()).then_some(audio),
    )
}

fn push_unique_lower(list: &mut Vec<String>, value: &str) {
    let value = value.trim().to_ascii_lowercase();
    if !value.is_empty() && !list.iter().any(|existing| existing == &value) {
        list.push(value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_android_props_and_versions() {
        assert_eq!(
            parse_android_props("34\r\n14\r\n"),
            (Some(34), Some("14".to_string()))
        );
        assert_eq!(
            parse_android_props("30\nAndroid 11\n"),
            (Some(30), Some("11".to_string()))
        );
        assert_eq!(
            parse_android_props("\n34\n14\n"),
            (Some(34), Some("14".into()))
        );
        assert_eq!(
            parse_android_props("warning: adb\n34\nAndroid 14\n"),
            (Some(34), Some("14".into()))
        );
        assert_eq!(parse_android_props("not-a-number\n"), (None, None));
        assert_eq!(parse_android_props(""), (None, None));
    }

    #[test]
    fn capability_thresholds_follow_android_versions() {
        let old = DeviceCapabilities {
            android_sdk: Some(28),
            ..Default::default()
        };
        assert!(!old.supports_audio());
        assert!(!old.supports_camera_mode());
        assert!(!old.supports_microphone());
        assert!(!old.supports_virtual_display());
        assert!(!old.supports_playback_audio());

        let android_10 = DeviceCapabilities {
            android_sdk: Some(29),
            ..Default::default()
        };
        assert!(!android_10.supports_audio());
        assert!(android_10.supports_virtual_display());
        assert!(!android_10.supports_camera_mode());

        let android_11 = DeviceCapabilities {
            android_sdk: Some(30),
            ..Default::default()
        };
        assert!(android_11.supports_audio());
        assert!(android_11.supports_microphone());
        assert!(!android_11.supports_camera_mode());
        assert!(!android_11.supports_playback_audio());

        let android_12 = DeviceCapabilities {
            android_sdk: Some(31),
            ..Default::default()
        };
        assert!(android_12.supports_camera_mode());

        let android_13 = DeviceCapabilities {
            android_sdk: Some(33),
            ..Default::default()
        };
        assert!(android_13.supports_playback_audio());
        assert!(!android_13.supports_virtual_display_desktop_mode());

        let android_17 = DeviceCapabilities {
            android_sdk: Some(37),
            ..Default::default()
        };
        assert!(android_17.supports_virtual_display_desktop_mode());

        let unknown = DeviceCapabilities::default();
        assert!(unknown.supports_audio());
        assert!(unknown.supports_camera_mode());
        assert!(unknown.supports_virtual_display());
        assert!(unknown.supports_virtual_display_desktop_mode());
        assert!(unknown.supports_playback_audio());
    }

    #[test]
    fn camera_mode_requires_at_least_one_detected_camera() {
        let no_cameras = DeviceCapabilities {
            android_sdk: Some(34),
            cameras: Some(Vec::new()),
            ..Default::default()
        };
        assert!(!no_cameras.supports_camera_mode());

        let with_camera = DeviceCapabilities {
            android_sdk: Some(34),
            cameras: Some(vec![CameraCapability {
                id: "0".into(),
                label: "0: back".into(),
                facing: Some("back".into()),
                width: Some(4080),
                height: Some(3060),
                fps: vec![15, 24, 30],
                zoom_max: Some(8.0),
            }]),
            ..Default::default()
        };
        assert!(with_camera.supports_camera_mode());
        assert_eq!(with_camera.camera_fps(None), Some(vec![15, 24, 30]));
        assert_eq!(with_camera.camera_fps(Some("0")), Some(vec![15, 24, 30]));
        assert_eq!(with_camera.camera_zoom_max(Some("0")), Some(8.0));
    }

    #[test]
    fn parses_camera_lists_including_fps_and_zoom() {
        let output = "\
List of cameras:
    --camera-id=0    (back, 4080x3060, fps={15, 24, 30}, zoom-range=[1.0, 8.0])
    --camera-id=1    (front, 3264x2448, fps={30})
";
        let cameras = parse_camera_list(output, "Camera").expect("camera list");
        assert_eq!(cameras.len(), 2);
        assert_eq!(cameras[0].id, "0");
        assert_eq!(cameras[0].facing.as_deref(), Some("back"));
        assert_eq!(
            (cameras[0].width, cameras[0].height),
            (Some(4080), Some(3060))
        );
        assert_eq!(cameras[0].fps, vec![15, 24, 30]);
        assert_eq!(cameras[0].zoom_max, Some(8.0));
        assert_eq!(cameras[1].fps, vec![30]);

        let legacy = "\
--camera-id=0 (Back camera)
- [2] (1920x1080) Ultra-wide camera
[3] (1280x720)
";
        let cameras = parse_camera_list(legacy, "Camera").expect("legacy camera list");
        let labels: Vec<&str> = cameras.iter().map(|camera| camera.label.as_str()).collect();
        assert_eq!(
            labels,
            vec![
                "0: Back camera",
                "2: Ultra-wide camera (1920x1080)",
                "3: Camera (1280x720)",
            ]
        );
        assert_eq!(cameras[1].width, Some(1920));
        assert_eq!(cameras[1].height, Some(1080));
    }

    #[test]
    fn camera_list_returns_none_for_unrelated_output() {
        assert!(parse_camera_list("scrcpy: command not found", "Camera").is_none());
        assert_eq!(
            parse_camera_list("List of cameras:\n    (none)\n", "Camera"),
            Some(Vec::new())
        );
        assert_eq!(
            parse_camera_list("List of cameras:\n    (access denied)\n", "Camera"),
            None
        );
        assert_eq!(
            parse_camera_list("[server] ERROR: device offline\n[ERROR] failed\n", "Camera"),
            None
        );
    }

    #[test]
    fn parses_legacy_bracket_fps_format_too() {
        let output = "List of cameras:\n    --camera-id=0 (back, 4080x3060, fps=[15, 24, 30], zoom-range=[1.0, 8.0])\n";
        let cameras = parse_camera_list(output, "Camera").expect("camera list");
        assert_eq!(cameras[0].fps, vec![15, 24, 30]);
        assert_eq!(cameras[0].zoom_max, Some(8.0));
    }

    #[test]
    fn parses_encoder_lists_and_ignores_unrelated_text() {
        let output = "\
List of video encoders:
    --video-codec=h264 --video-encoder=c2.android.avc.encoder                  (hw)
    --video-codec=h264 --video-encoder=OMX.google.h264.encoder                  (sw)
    --video-codec=h265 --video-encoder=c2.android.hevc.encoder                  (hw)
List of audio encoders:
    --audio-codec=opus --audio-encoder=c2.android.opus.encoder                  (hw)
    --audio-codec=aac --audio-encoder=c2.android.aac.encoder                    (hw)
";
        let (video, audio) = parse_encoder_capabilities(output);
        assert_eq!(video, Some(vec!["h264".into(), "h265".into()]));
        assert_eq!(audio, Some(vec!["opus".into(), "aac".into()]));
        assert_eq!(parse_encoder_capabilities("nothing"), (None, None));
    }

    #[test]
    fn codec_checks_use_probed_lists_or_stay_permissive() {
        let caps = DeviceCapabilities {
            android_sdk: Some(34),
            video_codecs: Some(vec!["h264".into()]),
            audio_codecs: Some(vec!["opus".into()]),
            ..Default::default()
        };
        assert!(caps.supports_video_codec("h264"));
        assert!(!caps.supports_video_codec("av1"));
        assert!(caps.supports_audio_codec("opus"));
        assert!(!caps.supports_audio_codec("aac"));
        assert!(caps.supports_audio_codec("raw"));

        let unknown = DeviceCapabilities::default();
        assert!(unknown.supports_video_codec("av1"));
        assert!(unknown.supports_audio_codec("aac"));
        assert!(unknown.supports_audio_codec("raw"));
    }
    #[test]
    fn labeled_props_and_unparsed_camera_headers_are_safe() {
        assert_eq!(
            parse_android_props("sdk=\nrelease=14\n"),
            (None, Some("14".to_string()))
        );
        assert_eq!(
            parse_android_props("sdk=34\nrelease=14\n"),
            (Some(34), Some("14".to_string()))
        );
        assert_eq!(
            parse_camera_list("List of cameras:\n  unexpected format\n", "Camera"),
            None
        );
    }
}
