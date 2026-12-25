//! Persisted configuration shared by the core, platform and GPUI crates.
//!
//! The JSON shape is camelCase for compatibility with existing
//! `storage.json` files. Deserialization is lenient: persisted storage is a
//! trust boundary, so each invalid field falls back to its default instead of
//! rejecting the whole config.

use std::fmt;

use serde::de::{self, Deserializer};
use serde::ser::Serializer;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::validate;

pub const SESSION_MODES: &[&str] = &["mirror", "camera", "desktop", "mic"];

#[derive(Clone, PartialEq)]
pub struct ScrcpyConfig {
    pub device: String,
    pub session_mode: String,
    pub bitrate: Option<u32>,
    pub fps: Option<u32>,
    pub stay_awake: Option<bool>,
    pub turn_off: Option<bool>,
    pub audio_enabled: Option<bool>,
    pub audio_codec: Option<String>,
    /// Mirror mode: device audio captured by scrcpy. The default output mutes
    /// the phone while mirroring; playback captures app media audio.
    pub mirror_audio_source: Option<String>,
    /// Mirror + playback only: keep the audio playing on the phone.
    pub audio_dup: Option<bool>,
    /// Fail the session instead of silently mirroring video only when the
    /// device cannot capture audio.
    pub require_audio: Option<bool>,
    pub always_on_top: Option<bool>,
    pub fullscreen: Option<bool>,
    pub borderless: Option<bool>,
    pub record: Option<bool>,
    pub record_path: Option<String>,
    pub scrcpy_path: Option<String>,
    pub otg_pure: Option<bool>,
    pub camera_facing: Option<String>,
    pub camera_id: Option<String>,
    pub codec: Option<String>,
    pub camera_ar: Option<String>,
    pub camera_high_speed: Option<bool>,
    pub vd_width: Option<u32>,
    pub vd_height: Option<u32>,
    pub vd_dpi: Option<u32>,
    pub vd_name: Option<String>,
    pub vd_desktop_mode: Option<bool>,
    pub rotation: Option<String>,
    pub res: Option<String>,
    pub aspect_ratio_lock: Option<bool>,
    pub hid_keyboard: Option<bool>,
    pub hid_mouse: Option<bool>,
    pub render_driver: Option<String>,
    pub flex_display: Option<bool>,
    pub camera_torch: Option<bool>,
    pub camera_zoom: Option<f32>,
    pub camera_mic_sink: Option<bool>,
    pub background_color: Option<String>,
    pub keep_active: Option<bool>,
    pub vsync: Option<bool>,
    pub remember_window_position: Option<bool>,
    pub ignore_video_encoder_constraints: Option<bool>,
    pub window_x: Option<i32>,
    pub window_y: Option<i32>,
    pub mic_source: Option<String>,
    pub mic_codec: Option<String>,
    pub mic_bitrate: Option<u32>,
    pub mic_denoise: Option<bool>,
    pub mic_set_default_source: Option<bool>,
}

impl Default for ScrcpyConfig {
    fn default() -> Self {
        Self {
            device: String::new(),
            session_mode: "mirror".to_string(),
            bitrate: Some(8),
            fps: None,
            stay_awake: Some(false),
            turn_off: Some(false),
            audio_enabled: Some(true),
            audio_codec: Some("auto".to_string()),
            mirror_audio_source: Some("output".to_string()),
            audio_dup: Some(false),
            require_audio: Some(false),
            always_on_top: Some(false),
            fullscreen: None,
            borderless: None,
            record: None,
            record_path: Some(String::new()),
            scrcpy_path: None,
            otg_pure: Some(false),
            camera_facing: None,
            camera_id: None,
            codec: None,
            camera_ar: None,
            camera_high_speed: None,
            vd_width: Some(1920),
            vd_height: Some(1080),
            vd_dpi: Some(420),
            vd_name: Some(String::new()),
            vd_desktop_mode: Some(false),
            rotation: None,
            res: Some("0".to_string()),
            aspect_ratio_lock: Some(true),
            hid_keyboard: Some(false),
            hid_mouse: Some(false),
            render_driver: None,
            flex_display: Some(false),
            camera_torch: Some(false),
            camera_zoom: Some(1.0),
            camera_mic_sink: Some(false),
            background_color: Some(String::new()),
            keep_active: Some(false),
            vsync: Some(true),
            remember_window_position: Some(true),
            ignore_video_encoder_constraints: Some(false),
            window_x: None,
            window_y: None,
            mic_source: None,
            mic_codec: None,
            mic_bitrate: None,
            mic_denoise: None,
            mic_set_default_source: Some(false),
        }
    }
}

impl fmt::Debug for ScrcpyConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ScrcpyConfig")
            .field("device", &self.device)
            .field("session_mode", &self.session_mode)
            .finish_non_exhaustive()
    }
}

fn bool_at(obj: &serde_json::Map<String, Value>, key: &str, default: Option<bool>) -> Option<bool> {
    match obj.get(key) {
        None => default,
        Some(Value::Bool(value)) => Some(*value),
        Some(_) => default,
    }
}

fn u32_at(obj: &serde_json::Map<String, Value>, key: &str, default: Option<u32>) -> Option<u32> {
    match obj.get(key) {
        None => default,
        Some(value) => {
            let parsed = value
                .as_u64()
                .and_then(|v| u32::try_from(v).ok())
                .or_else(|| {
                    value.as_f64().and_then(|f| {
                        (f.is_finite() && f.fract() == 0.0 && f >= 0.0 && f <= u32::MAX as f64)
                            .then_some(f as u32)
                    })
                });
            parsed.or(default)
        }
    }
}

fn i32_at(obj: &serde_json::Map<String, Value>, key: &str, default: Option<i32>) -> Option<i32> {
    match obj.get(key) {
        None => default,
        Some(value) => {
            let parsed = value
                .as_i64()
                .and_then(|v| i32::try_from(v).ok())
                .or_else(|| {
                    value.as_f64().and_then(|f| {
                        (f.is_finite()
                            && f.fract() == 0.0
                            && f >= i32::MIN as f64
                            && f <= i32::MAX as f64)
                            .then_some(f as i32)
                    })
                });
            parsed.or(default)
        }
    }
}

fn f32_at(obj: &serde_json::Map<String, Value>, key: &str, default: Option<f32>) -> Option<f32> {
    match obj.get(key) {
        None => default,
        Some(value) => value
            .as_f64()
            .map(|v| v as f32)
            .filter(|v| v.is_finite())
            .or(default),
    }
}

fn string_at(
    obj: &serde_json::Map<String, Value>,
    key: &str,
    default: Option<String>,
) -> Option<String> {
    match obj.get(key) {
        None => default,
        Some(Value::String(value)) => Some(value.clone()),
        Some(_) => default,
    }
}

/// Normalize an arbitrary JSON value into a valid `ScrcpyConfig`.
pub fn normalize_config_value(value: &Value) -> ScrcpyConfig {
    let d = ScrcpyConfig::default();
    let empty = serde_json::Map::new();
    let obj = value.as_object().unwrap_or(&empty);

    let mut config = ScrcpyConfig {
        device: string_at(obj, "device", Some(d.device.clone())).unwrap_or_default(),
        session_mode: string_at(obj, "sessionMode", Some(d.session_mode.clone()))
            .unwrap_or_else(|| "mirror".to_string()),
        bitrate: u32_at(obj, "bitrate", d.bitrate),
        fps: u32_at(obj, "fps", d.fps),
        stay_awake: bool_at(obj, "stayAwake", d.stay_awake),
        turn_off: bool_at(obj, "turnOff", d.turn_off),
        audio_enabled: bool_at(obj, "audioEnabled", d.audio_enabled),
        audio_codec: string_at(obj, "audioCodec", d.audio_codec.clone())
            .or_else(|| Some("auto".to_string())),
        mirror_audio_source: string_at(obj, "mirrorAudioSource", d.mirror_audio_source.clone())
            .or_else(|| Some("output".to_string())),
        audio_dup: bool_at(obj, "audioDup", d.audio_dup),
        require_audio: bool_at(obj, "requireAudio", d.require_audio),
        always_on_top: bool_at(obj, "alwaysOnTop", d.always_on_top),
        fullscreen: bool_at(obj, "fullscreen", d.fullscreen),
        borderless: bool_at(obj, "borderless", d.borderless),
        record: bool_at(obj, "record", d.record),
        record_path: string_at(obj, "recordPath", d.record_path.clone())
            .or_else(|| Some(String::new())),
        scrcpy_path: string_at(obj, "scrcpyPath", d.scrcpy_path.clone()),
        otg_pure: bool_at(obj, "otgPure", d.otg_pure),
        camera_facing: string_at(obj, "cameraFacing", d.camera_facing.clone()),
        camera_id: string_at(obj, "cameraId", d.camera_id.clone()),
        codec: string_at(obj, "codec", d.codec.clone()),
        camera_ar: string_at(obj, "cameraAr", d.camera_ar.clone()),
        camera_high_speed: bool_at(obj, "cameraHighSpeed", d.camera_high_speed),
        vd_width: u32_at(obj, "vdWidth", d.vd_width),
        vd_height: u32_at(obj, "vdHeight", d.vd_height),
        vd_dpi: u32_at(obj, "vdDpi", d.vd_dpi),
        vd_name: string_at(obj, "vdName", d.vd_name.clone()),
        vd_desktop_mode: bool_at(obj, "vdDesktopMode", d.vd_desktop_mode),
        rotation: string_at(obj, "rotation", d.rotation.clone()),
        res: string_at(obj, "res", d.res.clone()).or_else(|| Some("0".to_string())),
        aspect_ratio_lock: bool_at(obj, "aspectRatioLock", d.aspect_ratio_lock),
        hid_keyboard: bool_at(obj, "hidKeyboard", d.hid_keyboard),
        hid_mouse: bool_at(obj, "hidMouse", d.hid_mouse),
        render_driver: string_at(obj, "renderDriver", d.render_driver.clone()),
        flex_display: bool_at(obj, "flexDisplay", d.flex_display),
        camera_torch: bool_at(obj, "cameraTorch", d.camera_torch),
        camera_zoom: f32_at(obj, "cameraZoom", d.camera_zoom),
        camera_mic_sink: bool_at(obj, "cameraMicSink", d.camera_mic_sink),
        background_color: string_at(obj, "backgroundColor", d.background_color.clone()),
        keep_active: bool_at(obj, "keepActive", d.keep_active),
        vsync: bool_at(obj, "vsync", d.vsync),
        remember_window_position: bool_at(
            obj,
            "rememberWindowPosition",
            d.remember_window_position,
        ),
        ignore_video_encoder_constraints: bool_at(
            obj,
            "ignoreVideoEncoderConstraints",
            d.ignore_video_encoder_constraints,
        ),
        window_x: i32_at(obj, "windowX", d.window_x),
        window_y: i32_at(obj, "windowY", d.window_y),
        mic_source: match obj.get("micSource") {
            None => d.mic_source,
            Some(Value::String(value)) if value == "voice-communication" => {
                Some("mic-voice-communication".to_string())
            }
            Some(Value::String(value)) if validate::MIC_SOURCES.contains(&value.as_str()) => {
                Some(value.clone())
            }
            Some(_) => Some("mic".to_string()),
        },
        mic_codec: match obj.get("micCodec") {
            None => d.mic_codec,
            Some(Value::String(value)) if validate::MIC_CODECS.contains(&value.as_str()) => {
                Some(value.clone())
            }
            Some(_) => Some("opus".to_string()),
        },
        mic_bitrate: u32_at(obj, "micBitrate", d.mic_bitrate),
        mic_denoise: bool_at(obj, "micDenoise", d.mic_denoise),
        mic_set_default_source: bool_at(obj, "micSetDefaultSource", d.mic_set_default_source),
    };

    if !SESSION_MODES.contains(&config.session_mode.as_str()) {
        config.session_mode = "mirror".to_string();
    }
    if !config.device.is_empty() && validate::device(&config.device).is_err() {
        config.device.clear();
    }
    if let Some(path) = config.record_path.as_deref() {
        let trimmed = path.trim();
        config.record_path = Some(if validate::record_path(Some(trimmed)).is_ok() {
            trimmed.to_string()
        } else {
            String::new()
        });
    }
    if validate::window_coordinate(config.window_x).is_err() {
        config.window_x = None;
    }
    if validate::window_coordinate(config.window_y).is_err() {
        config.window_y = None;
    }
    if !config
        .audio_codec
        .as_deref()
        .is_some_and(|codec| validate::AUDIO_CODECS.contains(&codec))
    {
        config.audio_codec = Some("auto".to_string());
    }
    if !config
        .mirror_audio_source
        .as_deref()
        .is_some_and(|source| validate::MIRROR_AUDIO_SOURCES.contains(&source))
    {
        config.mirror_audio_source = Some("output".to_string());
    }
    if config.mirror_audio_source.as_deref() != Some("playback") {
        config.audio_dup = Some(false);
    }
    if let Some(rotation) = config.rotation.as_deref()
        && !validate::ROTATIONS.contains(&rotation)
    {
        config.rotation = Some("0".to_string());
    }
    if let Some(codec) = config.codec.as_deref()
        && !validate::VIDEO_CODECS.contains(&codec)
    {
        config.codec = None;
    }
    if let Some(facing) = config.camera_facing.as_deref()
        && !validate::CAMERA_FACINGS.contains(&facing)
    {
        config.camera_facing = None;
    }
    if let Some(ar) = config.camera_ar.as_deref() {
        let trimmed = ar.trim();
        if validate::camera_aspect_ratio(Some(trimmed)).is_err() {
            config.camera_ar = None;
        } else {
            config.camera_ar = Some(trimmed.to_string());
        }
    }
    if let Some(id) = config.camera_id.as_deref() {
        let trimmed = id.trim();
        if trimmed.is_empty() {
            config.camera_id = Some(String::new());
        } else if validate::camera_id(Some(trimmed)).is_ok() {
            config.camera_id = Some(trimmed.to_string());
        } else {
            config.camera_id = None;
        }
    }
    if !config
        .res
        .as_deref()
        .is_some_and(|res| validate::RESOLUTIONS.contains(&res))
    {
        config.res = Some("0".to_string());
    }
    config.background_color = Some(validate::normalize_background_color(
        config.background_color.as_deref(),
    ));
    config.scrcpy_path = match config.scrcpy_path.as_deref() {
        Some(path) if !path.trim().is_empty() && validate::scrcpy_path(Some(path)).is_ok() => {
            Some(path.trim().to_string())
        }
        _ => None,
    };
    if let Some(driver) = config.render_driver.as_deref() {
        let trimmed = driver.trim();
        if trimmed.is_empty()
            || trimmed == "auto"
            || validate::render_driver(Some(trimmed)).is_err()
        {
            config.render_driver = None;
        } else {
            config.render_driver = Some(trimmed.to_string());
        }
    }
    config.vd_name = Some(validate::normalize_virtual_display_name(
        config.vd_name.as_deref(),
    ));
    if config.otg_pure.unwrap_or(false)
        && !config.hid_keyboard.unwrap_or(false)
        && !config.hid_mouse.unwrap_or(false)
    {
        config.otg_pure = Some(false);
    }
    if !validate::VD_WIDTH_RANGE.contains(&config.vd_width.unwrap_or(0)) {
        config.vd_width = Some(1920);
    }
    if !validate::VD_HEIGHT_RANGE.contains(&config.vd_height.unwrap_or(0)) {
        config.vd_height = Some(1080);
    }
    if !validate::VD_DPI_RANGE.contains(&config.vd_dpi.unwrap_or(0)) {
        config.vd_dpi = Some(420);
    }
    if let Some(bitrate) = config.bitrate
        && !validate::BITRATE_RANGE.contains(&bitrate)
    {
        config.bitrate = d.bitrate;
    }
    if let Some(fps) = config.fps
        && !validate::FPS_RANGE.contains(&fps)
    {
        config.fps = d.fps;
    }
    if let Some(bitrate) = config.mic_bitrate
        && !validate::MIC_BITRATE_RANGE.contains(&bitrate)
    {
        config.mic_bitrate = None;
    }
    if let Some(zoom) = config.camera_zoom
        && (!zoom.is_finite() || !validate::CAMERA_ZOOM_RANGE.contains(&zoom))
    {
        config.camera_zoom = Some(1.0);
    }
    config
}

/// Normalize an already typed config (used by callers that mutated fields).
pub fn normalize_config(config: ScrcpyConfig) -> ScrcpyConfig {
    let original = config.clone();
    let value = serde_json::to_value(&config).unwrap_or(Value::Null);
    let mut normalized = normalize_config_value(&value);
    // Serialization omits `None` fields, while `normalize_config_value`
    // applies defaults to missing keys. Restore explicit `None` values so a
    // caller clearing an optional flag does not get a default injected.
    macro_rules! preserve_none {
        ($($field:ident),* $(,)?) => {
            $(if original.$field.is_none() { normalized.$field = None; })*
        };
    }
    preserve_none!(
        bitrate,
        fps,
        stay_awake,
        turn_off,
        audio_enabled,
        audio_codec,
        mirror_audio_source,
        audio_dup,
        require_audio,
        always_on_top,
        fullscreen,
        borderless,
        record,
        record_path,
        scrcpy_path,
        otg_pure,
        camera_facing,
        camera_id,
        codec,
        camera_ar,
        camera_high_speed,
        vd_width,
        vd_height,
        vd_dpi,
        vd_name,
        vd_desktop_mode,
        rotation,
        res,
        aspect_ratio_lock,
        hid_keyboard,
        hid_mouse,
        render_driver,
        flex_display,
        camera_torch,
        camera_zoom,
        camera_mic_sink,
        background_color,
        keep_active,
        vsync,
        remember_window_position,
        ignore_video_encoder_constraints,
        window_x,
        window_y,
        mic_source,
        mic_codec,
        mic_bitrate,
        mic_denoise,
        mic_set_default_source
    );
    normalized
}

impl Serialize for ScrcpyConfig {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;

        let mut state = serializer.serialize_struct("ScrcpyConfig", 50)?;
        state.serialize_field("device", &self.device)?;
        state.serialize_field("sessionMode", &self.session_mode)?;
        if self.bitrate.is_some() {
            state.serialize_field("bitrate", &self.bitrate)?;
        }
        if self.fps.is_some() {
            state.serialize_field("fps", &self.fps)?;
        }
        if self.stay_awake.is_some() {
            state.serialize_field("stayAwake", &self.stay_awake)?;
        }
        if self.turn_off.is_some() {
            state.serialize_field("turnOff", &self.turn_off)?;
        }
        if self.audio_enabled.is_some() {
            state.serialize_field("audioEnabled", &self.audio_enabled)?;
        }
        if self.audio_codec.is_some() {
            state.serialize_field("audioCodec", &self.audio_codec)?;
        }
        if self.mirror_audio_source.is_some() {
            state.serialize_field("mirrorAudioSource", &self.mirror_audio_source)?;
        }
        if self.audio_dup.is_some() {
            state.serialize_field("audioDup", &self.audio_dup)?;
        }
        if self.require_audio.is_some() {
            state.serialize_field("requireAudio", &self.require_audio)?;
        }
        if self.always_on_top.is_some() {
            state.serialize_field("alwaysOnTop", &self.always_on_top)?;
        }
        if self.fullscreen.is_some() {
            state.serialize_field("fullscreen", &self.fullscreen)?;
        }
        if self.borderless.is_some() {
            state.serialize_field("borderless", &self.borderless)?;
        }
        if self.record.is_some() {
            state.serialize_field("record", &self.record)?;
        }
        if self.record_path.is_some() {
            state.serialize_field("recordPath", &self.record_path)?;
        }
        if self.scrcpy_path.is_some() {
            state.serialize_field("scrcpyPath", &self.scrcpy_path)?;
        }
        if self.otg_pure.is_some() {
            state.serialize_field("otgPure", &self.otg_pure)?;
        }
        if self.camera_facing.is_some() {
            state.serialize_field("cameraFacing", &self.camera_facing)?;
        }
        if self.camera_id.is_some() {
            state.serialize_field("cameraId", &self.camera_id)?;
        }
        if self.codec.is_some() {
            state.serialize_field("codec", &self.codec)?;
        }
        if self.camera_ar.is_some() {
            state.serialize_field("cameraAr", &self.camera_ar)?;
        }
        if self.camera_high_speed.is_some() {
            state.serialize_field("cameraHighSpeed", &self.camera_high_speed)?;
        }
        if self.vd_width.is_some() {
            state.serialize_field("vdWidth", &self.vd_width)?;
        }
        if self.vd_height.is_some() {
            state.serialize_field("vdHeight", &self.vd_height)?;
        }
        if self.vd_dpi.is_some() {
            state.serialize_field("vdDpi", &self.vd_dpi)?;
        }
        if self.vd_name.is_some() {
            state.serialize_field("vdName", &self.vd_name)?;
        }
        if self.vd_desktop_mode.is_some() {
            state.serialize_field("vdDesktopMode", &self.vd_desktop_mode)?;
        }
        if self.rotation.is_some() {
            state.serialize_field("rotation", &self.rotation)?;
        }
        if self.res.is_some() {
            state.serialize_field("res", &self.res)?;
        }
        if self.aspect_ratio_lock.is_some() {
            state.serialize_field("aspectRatioLock", &self.aspect_ratio_lock)?;
        }
        if self.hid_keyboard.is_some() {
            state.serialize_field("hidKeyboard", &self.hid_keyboard)?;
        }
        if self.hid_mouse.is_some() {
            state.serialize_field("hidMouse", &self.hid_mouse)?;
        }
        if self.render_driver.is_some() {
            state.serialize_field("renderDriver", &self.render_driver)?;
        }
        if self.flex_display.is_some() {
            state.serialize_field("flexDisplay", &self.flex_display)?;
        }
        if self.camera_torch.is_some() {
            state.serialize_field("cameraTorch", &self.camera_torch)?;
        }
        if self.camera_zoom.is_some() {
            state.serialize_field("cameraZoom", &self.camera_zoom)?;
        }
        if self.camera_mic_sink.is_some() {
            state.serialize_field("cameraMicSink", &self.camera_mic_sink)?;
        }
        if self.background_color.is_some() {
            state.serialize_field("backgroundColor", &self.background_color)?;
        }
        if self.keep_active.is_some() {
            state.serialize_field("keepActive", &self.keep_active)?;
        }
        if self.vsync.is_some() {
            state.serialize_field("vsync", &self.vsync)?;
        }
        if self.remember_window_position.is_some() {
            state.serialize_field("rememberWindowPosition", &self.remember_window_position)?;
        }
        if self.ignore_video_encoder_constraints.is_some() {
            state.serialize_field(
                "ignoreVideoEncoderConstraints",
                &self.ignore_video_encoder_constraints,
            )?;
        }
        if self.window_x.is_some() {
            state.serialize_field("windowX", &self.window_x)?;
        }
        if self.window_y.is_some() {
            state.serialize_field("windowY", &self.window_y)?;
        }
        if self.mic_source.is_some() {
            state.serialize_field("micSource", &self.mic_source)?;
        }
        if self.mic_codec.is_some() {
            state.serialize_field("micCodec", &self.mic_codec)?;
        }
        if self.mic_bitrate.is_some() {
            state.serialize_field("micBitrate", &self.mic_bitrate)?;
        }
        if self.mic_denoise.is_some() {
            state.serialize_field("micDenoise", &self.mic_denoise)?;
        }
        if self.mic_set_default_source.is_some() {
            state.serialize_field("micSetDefaultSource", &self.mic_set_default_source)?;
        }
        state.end()
    }
}

impl<'de> Deserialize<'de> for ScrcpyConfig {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        if !value.is_object() && !value.is_null() {
            return Err(de::Error::custom("config must be a JSON object"));
        }
        Ok(normalize_config_value(&value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn object(value: Value) -> serde_json::Map<String, Value> {
        value.as_object().unwrap().clone()
    }

    #[test]
    fn defaults_match_the_typescript_defaults() {
        let config = ScrcpyConfig::default();
        assert_eq!(config.session_mode, "mirror");
        assert_eq!(config.bitrate, Some(8));
        assert_eq!(config.fps, None);
        assert_eq!(config.audio_codec.as_deref(), Some("auto"));
        assert_eq!(config.mirror_audio_source.as_deref(), Some("output"));
        assert_eq!(config.vd_width, Some(1920));
        assert_eq!(config.vd_height, Some(1080));
        assert_eq!(config.vd_dpi, Some(420));
        assert_eq!(config.camera_zoom, Some(1.0));
        assert_eq!(config.remember_window_position, Some(true));
        let normalized = normalize_config_value(&json!({}));
        assert_eq!(normalized, config);
    }

    #[test]
    fn invalid_fields_reset_to_defaults_independently() {
        let config = normalize_config_value(&json!({
            "sessionMode": "bogus",
            "bitrate": "eight",
            "fps": 60,
            "audioCodec": "mp3",
            "mirrorAudioSource": "playback",
            "audioDup": true,
            "res": "9999",
            "renderDriver": "auto",
            "vdWidth": 5,
            "vdHeight": 9000,
            "vdDpi": 420,
            "cameraZoom": 99,
            "micBitrate": 10,
            "micSource": "voice-communication",
            "micCodec": "flac",
            "rotation": "45",
            "codec": "vp9",
            "cameraFacing": "side",
            "cameraAr": "not-a-ratio",
            "cameraId": "bad id",
            "backgroundColor": "red",
            "vdName": "  My\u{0007} Display  ",
            "otgPure": true,
            "hidKeyboard": false,
            "hidMouse": false
        }));
        assert_eq!(config.session_mode, "mirror");
        assert_eq!(config.bitrate, Some(8));
        assert_eq!(config.fps, Some(60));
        assert_eq!(config.audio_codec.as_deref(), Some("auto"));
        assert_eq!(config.mirror_audio_source.as_deref(), Some("playback"));
        assert_eq!(config.audio_dup, Some(true));
        assert_eq!(config.res.as_deref(), Some("0"));
        assert_eq!(config.render_driver, None);
        assert_eq!(config.vd_width, Some(1920));
        assert_eq!(config.vd_height, Some(1080));
        assert_eq!(config.vd_dpi, Some(420));
        assert_eq!(config.camera_zoom, Some(1.0));
        assert_eq!(config.mic_bitrate, None);
        assert_eq!(
            config.mic_source.as_deref(),
            Some("mic-voice-communication")
        );
        assert_eq!(config.mic_codec.as_deref(), Some("opus"));
        assert_eq!(config.rotation.as_deref(), Some("0"));
        assert_eq!(config.codec, None);
        assert_eq!(config.camera_facing, None);
        assert_eq!(config.camera_ar, None);
        assert_eq!(config.camera_id, None);
        assert_eq!(config.background_color.as_deref(), Some(""));
        assert_eq!(config.vd_name.as_deref(), Some("My Display"));
        assert_eq!(config.otg_pure, Some(false));
    }

    #[test]
    fn bitrate_and_fps_out_of_range_fall_back_to_defaults() {
        let config = normalize_config_value(&json!({ "bitrate": 0, "fps": 999 }));
        assert_eq!(config.bitrate, Some(8));
        assert_eq!(config.fps, None);
        let config = normalize_config_value(&json!({ "bitrate": 999, "fps": 0 }));
        assert_eq!(config.bitrate, Some(8));
        assert_eq!(config.fps, None);
    }

    #[test]
    fn audio_dup_is_cleared_unless_playback_is_selected() {
        let mut value = object(json!({ "mirrorAudioSource": "mic", "audioDup": true }));
        assert_eq!(
            normalize_config_value(&Value::Object(value.clone())).audio_dup,
            Some(false)
        );
        value.insert("mirrorAudioSource".into(), json!("playback"));
        assert_eq!(
            normalize_config_value(&Value::Object(value)).audio_dup,
            Some(true)
        );
    }

    #[test]
    fn legacy_mic_source_is_normalized_and_unknown_becomes_mic() {
        assert_eq!(
            normalize_config_value(&json!({ "micSource": "voice-communication" }))
                .mic_source
                .as_deref(),
            Some("mic-voice-communication")
        );
        assert_eq!(
            normalize_config_value(&json!({ "micSource": "speaker" }))
                .mic_source
                .as_deref(),
            Some("mic")
        );
        assert_eq!(
            normalize_config_value(&json!({ "micSource": null }))
                .mic_source
                .as_deref(),
            Some("mic")
        );
        assert_eq!(normalize_config_value(&json!({})).mic_source, None);
    }

    #[test]
    fn render_driver_normalizes_auto_and_whitespace() {
        assert_eq!(
            normalize_config_value(&json!({ "renderDriver": " opengl " }))
                .render_driver
                .as_deref(),
            Some("opengl")
        );
        assert_eq!(
            normalize_config_value(&json!({ "renderDriver": "" })).render_driver,
            None
        );
        assert_eq!(
            normalize_config_value(&json!({ "renderDriver": "auto" })).render_driver,
            None
        );
    }

    #[test]
    fn serde_round_trip_preserves_the_camel_case_shape() {
        let config = ScrcpyConfig {
            device: "emulator-5554".into(),
            session_mode: "mirror".into(),
            codec: Some("h265".into()),
            camera_facing: Some("back".into()),
            mic_source: Some("mic".into()),
            ..Default::default()
        };
        let value = serde_json::to_value(&config).unwrap();
        assert_eq!(value["device"], "emulator-5554");
        assert_eq!(value["sessionMode"], "mirror");
        assert_eq!(value["audioEnabled"], true);
        assert_eq!(value["vdName"], "");
        assert_eq!(value["vdDesktopMode"], false);
        let parsed: ScrcpyConfig = serde_json::from_value(value).unwrap();
        assert_eq!(parsed, config);
    }

    #[test]
    fn vd_desktop_mode_defaults_false_and_round_trips() {
        let default = ScrcpyConfig::default();
        assert_eq!(default.vd_desktop_mode, Some(false));

        let enabled = normalize_config_value(&json!({ "vdDesktopMode": true }));
        assert_eq!(enabled.vd_desktop_mode, Some(true));
        let value = serde_json::to_value(&enabled).unwrap();
        assert_eq!(value["vdDesktopMode"], true);

        let invalid = normalize_config_value(&json!({ "vdDesktopMode": "true" }));
        assert_eq!(invalid.vd_desktop_mode, Some(false));
    }

    #[test]
    fn camera_ratio_and_id_rules_match_the_frontend() {
        assert_eq!(
            normalize_config_value(&json!({ "cameraAr": " 16:9 " }))
                .camera_ar
                .as_deref(),
            Some("16:9")
        );
        assert_eq!(
            normalize_config_value(&json!({ "cameraAr": "sensor" }))
                .camera_ar
                .as_deref(),
            Some("sensor")
        );
        assert_eq!(
            normalize_config_value(&json!({ "cameraId": " 0 " }))
                .camera_id
                .as_deref(),
            Some("0")
        );
        assert_eq!(
            normalize_config_value(&json!({ "cameraId": "bad/id" })).camera_id,
            None
        );
    }

    #[test]
    fn normalize_config_preserves_explicit_none_fields() {
        let config = ScrcpyConfig {
            bitrate: None,
            audio_codec: None,
            mic_codec: None,
            ..ScrcpyConfig::default()
        };
        let normalized = normalize_config(config);
        assert_eq!(normalized.bitrate, None);
        assert_eq!(normalized.audio_codec, None);
        assert_eq!(normalized.mic_codec, None);
    }
}
