//! Capability policy shared by the GPUI views.
//!
//! Keeps the device/scrcpy capability rules out of the large app orchestration
//! module: which modes are available, which audio/codec options are valid, how
//! persisted config is reconciled and which effective config is sent to the
//! backend.

use std::time::{Duration, Instant};

use gpui_kit::Context;
use openscrcpy_core::config::ScrcpyConfig;
use openscrcpy_core::device_caps::{CameraCapability, DeviceCapabilities, MIN_CAMERA_ANDROID_SDK};
use openscrcpy_core::models::is_wireless_serial;
use openscrcpy_core::validate;
use openscrcpy_platform::devices;

use crate::app::{AppView, UiMessage};

impl AppView {
    pub(crate) fn handle_device_capabilities(
        &mut self,
        device: String,
        generation: u64,
        capabilities: DeviceCapabilities,
        cx: &mut Context<Self>,
    ) {
        if generation != self.capability_generation {
            return;
        }
        self.capabilities_in_flight.remove(&device);
        if !self.devices.contains(&device) {
            // The device disappeared while the probe was in flight; apply a
            // backoff so a stale selection cannot trigger a probe storm.
            self.capabilities_attempts.remove(&device);
            self.capabilities_next_at
                .insert(device, Instant::now() + Duration::from_secs(15));
            return;
        }
        let existing = self
            .device_capabilities
            .get(&device)
            .cloned()
            .unwrap_or_default();
        let merged = DeviceCapabilities {
            android_sdk: capabilities.android_sdk.or(existing.android_sdk),
            android_release: capabilities.android_release.or(existing.android_release),
            video_codecs: capabilities.video_codecs.or(existing.video_codecs),
            audio_codecs: capabilities.audio_codecs.or(existing.audio_codecs),
            cameras: capabilities.cameras.or(existing.cameras),
            encoders_probed: existing.encoders_probed || capabilities.encoders_probed,
            cameras_probed: existing.cameras_probed || capabilities.cameras_probed,
        };
        let host_supports_encoders =
            self.scrcpy_status.found && self.scrcpy_capabilities.supports("list-encoders");
        let host_supports_cameras =
            self.scrcpy_status.found && self.scrcpy_capabilities.supports("list-cameras");
        let needs_retry = merged.android_sdk.is_none()
            || (host_supports_encoders && !merged.encoders_probed)
            || (host_supports_cameras
                && merged
                    .android_sdk
                    .is_none_or(|sdk| sdk >= MIN_CAMERA_ANDROID_SDK)
                && !merged.cameras_probed);
        self.device_capabilities.insert(device.clone(), merged);
        if needs_retry {
            let attempts = self
                .capabilities_attempts
                .entry(device.clone())
                .or_insert(0);
            *attempts = attempts.saturating_add(1);
            let shift = (*attempts - 1).min(4);
            let delay = Duration::from_secs(15 * (1u64 << shift));
            self.capabilities_next_at
                .insert(device, Instant::now() + delay);
        } else {
            self.capabilities_attempts.remove(&device);
            self.capabilities_next_at.remove(&device);
        }
        self.combos_dirty = true;
        self.list_options_generation = self.list_options_generation.wrapping_add(1);
        self.camera_refresh_in_flight = false;
        self.reconcile_with_capabilities(cx);
        cx.notify();
    }

    pub fn background_color_invalid(&self) -> bool {
        self.config.session_mode == "desktop"
            && self
                .config
                .background_color
                .as_deref()
                .map(str::trim)
                .is_some_and(|value| {
                    !value.is_empty() && !validate::is_valid_background_color(value)
                })
    }

    pub fn active_capabilities(&self) -> Option<&DeviceCapabilities> {
        self.device_capabilities.get(&self.active_device)
    }

    pub fn active_camera_caps(&self) -> Option<&Vec<CameraCapability>> {
        self.active_capabilities()?.cameras.as_ref()
    }

    pub fn active_cameras(&self) -> Vec<(String, String)> {
        self.active_camera_caps()
            .map(|cameras| {
                cameras
                    .iter()
                    .map(|camera| (camera.id.clone(), camera.label.clone()))
                    .collect()
            })
            .unwrap_or_default()
    }

    pub fn active_camera_fps(&self) -> Option<Vec<u32>> {
        let caps = self.active_capabilities()?;
        let camera_id = self.config.camera_id.as_deref().filter(|id| {
            id.is_empty()
                || caps
                    .cameras
                    .as_ref()
                    .is_some_and(|cameras| cameras.iter().any(|camera| camera.id == *id))
        });
        caps.camera_fps(camera_id)
    }

    pub fn active_camera_zoom_max(&self) -> Option<f32> {
        let caps = self.active_capabilities()?;
        let camera_id = self.config.camera_id.as_deref().filter(|id| {
            id.is_empty()
                || caps
                    .cameras
                    .as_ref()
                    .is_some_and(|cameras| cameras.iter().any(|camera| camera.id == *id))
        });
        caps.camera_zoom_max(camera_id)
    }

    pub fn host_supports(&self, flag: &str) -> bool {
        self.scrcpy_capabilities.supports(flag)
    }

    /// True when the installed scrcpy advertises `--vd-desktop-mode` and the
    /// selected phone is known to support Android 17+ desktop mode.
    pub fn vd_desktop_mode_available(&self) -> bool {
        self.host_supports("vd-desktop-mode")
            && self
                .active_capabilities()
                .is_none_or(DeviceCapabilities::supports_virtual_display_desktop_mode)
    }

    fn device_supports_audio(&self) -> bool {
        self.active_capabilities()
            .is_none_or(DeviceCapabilities::supports_audio)
    }

    /// True when the selected device and the configured scrcpy binary can
    /// forward audio for the current mode. Unknown probes stay permissive.
    pub fn audio_available(&self) -> bool {
        let mode = self.config.session_mode.as_str();
        let host_ok = self.host_supports("audio-codec")
            && (mode != "camera" || self.host_supports("audio-source"))
            && (mode != "mic"
                || (self.host_supports("no-window")
                    && self.host_supports("no-video")
                    && self.host_supports("audio-source")));
        self.device_supports_audio() && host_ok
    }

    /// Localized reason shown instead of the audio controls when the device
    /// or the scrcpy build cannot forward audio.
    pub fn audio_unavailable_reason(&self) -> String {
        if self
            .active_capabilities()
            .is_some_and(|caps| !caps.supports_audio())
        {
            self.tr("controlPanel.audioRequiresAndroid11")
        } else {
            self.tr("controlPanel.unsupportedByEngine")
        }
    }

    pub fn audio_source_available(&self, source: &str) -> bool {
        if source == "output" {
            return true;
        }
        if !self.audio_available() {
            return false;
        }
        if source == "playback"
            && !self
                .active_capabilities()
                .is_none_or(DeviceCapabilities::supports_playback_audio)
        {
            return false;
        }
        self.scrcpy_capabilities.supports_audio_source(source)
    }

    pub fn audio_dup_available(&self) -> bool {
        self.audio_available()
            && self.host_supports("audio-dup")
            && self.config.mirror_audio_source.as_deref() == Some("playback")
            && self.audio_source_available("playback")
            && self
                .active_capabilities()
                .is_none_or(DeviceCapabilities::supports_playback_audio)
    }

    pub fn audio_codec_available(&self, codec: &str) -> bool {
        if codec == "auto" {
            return true;
        }
        self.audio_available()
            && self.scrcpy_capabilities.supports_audio_codec(codec)
            && self
                .active_capabilities()
                .is_none_or(|caps| caps.supports_audio_codec(codec))
    }

    pub fn mic_codec_available(&self, codec: &str) -> bool {
        self.audio_available()
            && self.scrcpy_capabilities.supports_audio_codec(codec)
            && self
                .active_capabilities()
                .is_none_or(|caps| caps.supports_audio_codec(codec))
    }

    pub fn mic_source_available(&self, source: &str) -> bool {
        self.scrcpy_capabilities.supports_audio_source(source)
    }

    pub fn video_codec_available(&self, codec: &str) -> bool {
        self.host_supports("video-codec")
            && self
                .active_capabilities()
                .is_none_or(|caps| caps.supports_video_codec(codec))
    }

    pub fn pure_hid_active(&self) -> bool {
        self.config.session_mode == "mirror"
            && (self.config.hid_keyboard.unwrap_or(false) || self.config.hid_mouse.unwrap_or(false))
            && self.config.otg_pure.unwrap_or(false)
            && self.pure_hid_supported()
    }

    pub fn pure_hid_supported(&self) -> bool {
        if is_wireless_serial(&self.active_device) {
            self.host_supports("no-video")
                && self.host_supports("no-audio")
                && self.host_supports("keyboard")
                && self.host_supports("mouse")
        } else {
            self.host_supports("otg")
                && self.host_supports("keyboard")
                && self.host_supports("mouse")
        }
    }

    pub fn mode_available(&self, mode: &str) -> bool {
        match mode {
            "mirror" => true,
            "camera" => {
                self.active_capabilities()
                    .is_none_or(DeviceCapabilities::supports_camera_mode)
                    && self.host_supports("video-source")
                    && self.host_supports("camera-size")
            }
            "desktop" => {
                self.active_capabilities()
                    .is_none_or(DeviceCapabilities::supports_virtual_display)
                    && self.host_supports("new-display")
            }
            "mic" => {
                self.active_capabilities()
                    .is_none_or(DeviceCapabilities::supports_microphone)
                    && self.host_supports("no-window")
                    && self.host_supports("no-video")
                    && self.host_supports("audio-source")
                    && self.host_supports("audio-codec")
            }
            _ => false,
        }
    }

    pub fn mode_unavailable_reason(&self, mode: &str) -> Option<String> {
        if self.mode_available(mode) {
            return None;
        }
        let caps = self.active_capabilities();
        match mode {
            "camera" => {
                if caps.is_some_and(|caps| !caps.supports_camera_mode()) {
                    if caps.is_some_and(|caps| {
                        caps.android_sdk
                            .is_some_and(|sdk| sdk < MIN_CAMERA_ANDROID_SDK)
                    }) {
                        Some(self.trf("controlPanel.requiresAndroid", &[("version", "12")]))
                    } else {
                        Some(self.tr("controlPanel.noCamerasDetected"))
                    }
                } else {
                    Some(self.tr("controlPanel.unsupportedByEngine"))
                }
            }
            "desktop" => {
                if caps.is_some_and(|caps| !caps.supports_virtual_display()) {
                    Some(self.trf("controlPanel.requiresAndroid", &[("version", "10")]))
                } else {
                    Some(self.tr("controlPanel.unsupportedByEngine"))
                }
            }
            "mic" => {
                if caps.is_some_and(|caps| !caps.supports_microphone()) {
                    Some(self.trf("controlPanel.requiresAndroid", &[("version", "11")]))
                } else {
                    Some(self.tr("controlPanel.unsupportedByEngine"))
                }
            }
            _ => None,
        }
    }

    pub(crate) fn ensure_device_capabilities(&mut self) {
        if !self.scrcpy_checked_once {
            return;
        }
        let device = self.active_device.clone();
        if device.is_empty() || !self.devices.contains(&device) {
            return;
        }
        let probe_encoders = self.scrcpy_status.found && self.host_supports("list-encoders");
        let probe_cameras = self.scrcpy_status.found
            && self.host_supports("list-cameras")
            && self
                .device_capabilities
                .get(&device)
                .and_then(|caps| caps.android_sdk)
                .is_none_or(|sdk| sdk >= MIN_CAMERA_ANDROID_SDK);
        let needed = match self.device_capabilities.get(&device) {
            None => true,
            Some(caps) => {
                caps.android_sdk.is_none()
                    || (probe_encoders && !caps.encoders_probed)
                    || (probe_cameras && !caps.cameras_probed)
            }
        };
        if !needed || self.capabilities_in_flight.contains(&device) {
            return;
        }
        if self
            .capabilities_next_at
            .get(&device)
            .is_some_and(|at| *at > Instant::now())
        {
            return;
        }
        self.capabilities_in_flight.insert(device.clone());
        let generation = self.capability_generation;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        let label = self.tr("controlPanel.camera");
        rt.spawn(async move {
            let capabilities = devices::probe_device_capabilities(
                device.clone(),
                path,
                probe_encoders,
                probe_cameras,
                label,
            )
            .await;
            let _ = tx.send(UiMessage::DeviceCapabilities {
                device,
                generation,
                capabilities,
            });
        });
    }

    pub(crate) fn reconcile_with_capabilities(&mut self, cx: &mut Context<Self>) {
        if self.reconcile_config_fields() {
            self.mark_config_dirty();
            cx.notify();
        }
    }

    pub(crate) fn reconcile_with_capabilities_quiet(&mut self) {
        if self.reconcile_config_fields() {
            self.mark_config_dirty();
        }
    }

    /// Capability reconciliation only changes values that are impossible to
    /// keep active (an incompatible capture mode falls back to Mirror).
    /// User preferences for individual options stay persisted so switching to
    /// another phone or scrcpy build restores them; `effective_config` strips
    /// unsupported values only for the start request.
    fn reconcile_config_fields(&mut self) -> bool {
        if !self.mode_available(&self.config.session_mode) && self.config.session_mode != "mirror" {
            self.config.session_mode = "mirror".to_string();
            return true;
        }
        false
    }

    /// Effective config handed to the backend: strips persisted options whose
    /// capability flag is unavailable so the UI can preserve user preferences
    /// across phones/scrcpy versions while never sending useless flags.
    pub fn effective_config(&self) -> ScrcpyConfig {
        let mut config = self.config.clone();
        if !self.mode_available(&config.session_mode) {
            config.session_mode = "mirror".to_string();
        }
        let mirror = config.session_mode == "mirror";
        if !mirror || !self.host_supports("keyboard") {
            config.hid_keyboard = Some(false);
        }
        if !mirror || !self.host_supports("mouse") {
            config.hid_mouse = Some(false);
        }
        if !mirror
            || !self.host_supports("keyboard")
            || !self.host_supports("mouse")
            || !self.pure_hid_supported()
        {
            config.otg_pure = Some(false);
        }
        if !self.host_supports("video-bit-rate") {
            config.bitrate = None;
        }
        if !self.host_supports("render-driver") {
            config.render_driver = None;
        }
        if !self.host_supports("orientation") {
            config.rotation = Some("0".to_string());
        }
        if !self.host_supports("max-fps") && config.session_mode != "camera" {
            config.fps = None;
        }
        if !self.host_supports("camera-fps") && config.session_mode == "camera" {
            config.fps = None;
        }
        if !self.host_supports("stay-awake") {
            config.stay_awake = Some(false);
        }
        if !self.host_supports("keep-active") {
            config.keep_active = Some(false);
        }
        if !self.host_supports("turn-screen-off") {
            config.turn_off = Some(false);
        }
        if !self.host_supports("always-on-top") {
            config.always_on_top = Some(false);
        }
        if !self.host_supports("fullscreen") {
            config.fullscreen = Some(false);
        }
        if !self.host_supports("window-borderless") {
            config.borderless = Some(false);
        }
        if !self.host_supports("record") {
            config.record = Some(false);
        }
        if !self.host_supports("flex-display") {
            config.flex_display = Some(false);
        }
        if !self.host_supports("vd-name") {
            config.vd_name = Some(String::new());
        }
        if !self.vd_desktop_mode_available() {
            config.vd_desktop_mode = Some(false);
        }
        config.background_color = Some(validate::normalize_background_color(
            config.background_color.as_deref(),
        ));
        if !self.host_supports("background-color") || config.session_mode != "desktop" {
            config.background_color = Some(String::new());
        }
        config.vd_name = Some(validate::normalize_virtual_display_name(
            config.vd_name.as_deref(),
        ));
        if matches!(config.session_mode.as_str(), "desktop" | "mic") {
            config.res = Some("0".to_string());
        }
        if !self.host_supports("camera-torch") {
            config.camera_torch = Some(false);
        }
        if !self.host_supports("camera-zoom") {
            config.camera_zoom = Some(1.0);
        }
        if !self.host_supports("camera-ar") {
            config.camera_ar = None;
        }
        if !self.host_supports("camera-id") {
            config.camera_id = Some(String::new());
        }
        if !self.host_supports("camera-facing") {
            config.camera_facing = None;
        }
        if !self.host_supports("camera-high-speed") {
            config.camera_high_speed = Some(false);
        }
        if config.session_mode != "camera" && !self.host_supports("max-size") {
            config.res = Some("0".to_string());
        }
        #[cfg(not(target_os = "linux"))]
        {
            config.mic_denoise = Some(false);
            config.mic_set_default_source = Some(false);
            config.camera_mic_sink = Some(false);
        }
        if !self.host_supports("ignore-video-encoder-constraints") {
            config.ignore_video_encoder_constraints = Some(false);
        }
        if !self.audio_available() {
            config.audio_enabled = Some(false);
            config.audio_dup = Some(false);
            config.require_audio = Some(false);
        } else if !self.host_supports("require-audio") {
            config.require_audio = Some(false);
        }
        if config.session_mode == "mirror" {
            let source = config
                .mirror_audio_source
                .as_deref()
                .unwrap_or("output")
                .to_string();
            if !self.audio_source_available(&source) {
                config.mirror_audio_source = Some("output".to_string());
                config.audio_dup = Some(false);
            } else if !self.audio_dup_available() {
                config.audio_dup = Some(false);
            }
        }
        if !self.audio_codec_available(&config.audio_codec.clone().unwrap_or_else(|| "auto".into()))
        {
            config.audio_codec = Some("auto".to_string());
        }
        if !self.video_codec_available(config.codec.as_deref().unwrap_or("h264")) {
            config.codec = validate::VIDEO_CODECS
                .iter()
                .find(|codec| self.video_codec_available(codec))
                .map(|codec| (*codec).to_string());
        }
        if config.session_mode == "mic" {
            let source = config.mic_source.as_deref().unwrap_or("mic");
            if !self.mic_source_available(source) {
                config.mic_source = Some("mic".to_string());
            }
            if !self.mic_codec_available(config.mic_codec.as_deref().unwrap_or("opus")) {
                config.mic_codec = validate::MIC_CODECS
                    .iter()
                    .find(|codec| self.mic_codec_available(codec))
                    .map(|codec| (*codec).to_string());
            }
        }
        if config.session_mode == "camera" {
            if let Some(cameras) = self
                .active_capabilities()
                .and_then(|caps| caps.cameras.as_ref())
                && let Some(id) = config.camera_id.as_deref()
                && !id.is_empty()
                && !cameras.iter().any(|camera| camera.id == id)
            {
                config.camera_id = Some(String::new());
            }
            if let Some(fps) = config.fps
                && let Some(supported) = self.active_camera_fps()
                && !supported.contains(&fps)
            {
                config.fps = None;
            }
            if let Some(max_zoom) = self.active_camera_zoom_max() {
                let allowed = ((max_zoom.max(1.0) * 10.0).floor() / 10.0).max(1.0);
                if let Some(zoom) = config.camera_zoom {
                    config.camera_zoom = Some(zoom.min(allowed).clamp(1.0, allowed));
                }
            }
        }
        config
    }
}
