//! Searchable config selects backed by the GPUI Kit `Combobox`.
//!
//! Each config field owns one persistent `ComboboxState` stored in [`Combos`].
//! The app synchronises items and selection once per frame in
//! `AppView::sync_combos`, so locale changes, refreshed camera lists and
//! renderer capabilities are reflected without rebuilding the widget.

use gpui_kit::component::combobox::ComboboxState;
use gpui_kit::component::searchable_list::{SearchableListItem, SearchableVec};
use gpui_kit::*;

use crate::app::AppView;

/// One selectable option: the persisted value plus its localized label.
#[derive(Clone, Debug)]
pub struct SelectChoice {
    pub value: String,
    pub label: SharedString,
}

impl SelectChoice {
    pub fn new(value: impl Into<String>, label: impl Into<SharedString>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

impl SearchableListItem for SelectChoice {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &String {
        &self.value
    }

    fn matches(&self, query: &str) -> bool {
        let query = fold_search(query.trim());
        fold_search(&self.label).contains(&query) || fold_search(&self.value).contains(&query)
    }
}

pub type SelectState = Entity<ComboboxState<SearchableVec<SelectChoice>>>;

/// Case- and diacritic-insensitive search folding for the locales shipped by
/// OpenScrcpy (no extra Unicode dependency needed).
fn fold_search(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'á' | 'à' | 'â' | 'ã' | 'ä' | 'å' | 'ā' => 'a',
            'ç' => 'c',
            'é' | 'è' | 'ê' | 'ë' | 'ē' => 'e',
            'í' | 'ì' | 'î' | 'ï' | 'ī' => 'i',
            'ñ' => 'n',
            'ó' | 'ò' | 'ô' | 'õ' | 'ö' | 'ō' => 'o',
            'ú' | 'ù' | 'û' | 'ü' | 'ū' => 'u',
            'ý' | 'ÿ' => 'y',
            'æ' => 'a',
            'œ' => 'o',
            'ß' => 's',
            other => other,
        })
        .collect()
}

/// Every configuration field that is edited through a combobox.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SelectField {
    Resolution,
    Codec,
    Fps,
    Rotation,
    CameraId,
    CameraAspect,
    Renderer,
    MicSource,
    MicBitrate,
    MicCodec,
    VdPreset,
    AudioCodec,
    AudioSource,
}

impl SelectField {
    pub const ALL: [SelectField; 13] = [
        Self::Resolution,
        Self::Codec,
        Self::Fps,
        Self::Rotation,
        Self::CameraId,
        Self::CameraAspect,
        Self::Renderer,
        Self::MicSource,
        Self::MicBitrate,
        Self::MicCodec,
        Self::VdPreset,
        Self::AudioCodec,
        Self::AudioSource,
    ];

    /// Key understood by `AppView::apply_field_select`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Resolution => "res",
            Self::Codec => "codec",
            Self::Fps => "fps",
            Self::Rotation => "rotation",
            Self::CameraId => "cameraId",
            Self::CameraAspect => "cameraAr",
            Self::Renderer => "renderDriver",
            Self::MicSource => "micSource",
            Self::MicBitrate => "micBitrate",
            Self::MicCodec => "micCodec",
            Self::VdPreset => "vdPreset",
            Self::AudioCodec => "audioCodec",
            Self::AudioSource => "mirrorAudioSource",
        }
    }
}

pub struct ComboBinding {
    pub state: SelectState,
    signature: String,
}

impl ComboBinding {
    fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        let state = cx.new(|cx| {
            ComboboxState::new(
                SearchableVec::new(Vec::<SelectChoice>::new()),
                vec![],
                window,
                cx,
            )
            .searchable(true)
        });
        Self {
            state,
            signature: String::new(),
        }
    }
}

impl ComboBinding {
    pub fn signature(&self) -> &str {
        &self.signature
    }

    pub fn set_signature(&mut self, signature: String) {
        self.signature = signature;
    }
}

/// All combobox states. The fields are public so views can pass each state to
/// the shared `combo_row`/`combo_select` widgets.
pub struct Combos {
    pub language: ComboBinding,
    pub resolution: ComboBinding,
    pub codec: ComboBinding,
    pub fps: ComboBinding,
    pub rotation: ComboBinding,
    pub camera_id: ComboBinding,
    pub camera_aspect: ComboBinding,
    pub renderer: ComboBinding,
    pub mic_source: ComboBinding,
    pub mic_bitrate: ComboBinding,
    pub mic_codec: ComboBinding,
    pub vd_preset: ComboBinding,
    pub audio_codec: ComboBinding,
    pub audio_source: ComboBinding,
}

impl Combos {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>) -> Self {
        Self {
            language: ComboBinding::new(window, cx),
            resolution: ComboBinding::new(window, cx),
            codec: ComboBinding::new(window, cx),
            fps: ComboBinding::new(window, cx),
            rotation: ComboBinding::new(window, cx),
            camera_id: ComboBinding::new(window, cx),
            camera_aspect: ComboBinding::new(window, cx),
            renderer: ComboBinding::new(window, cx),
            mic_source: ComboBinding::new(window, cx),
            mic_bitrate: ComboBinding::new(window, cx),
            mic_codec: ComboBinding::new(window, cx),
            vd_preset: ComboBinding::new(window, cx),
            audio_codec: ComboBinding::new(window, cx),
            audio_source: ComboBinding::new(window, cx),
        }
    }

    pub fn binding(&self, field: SelectField) -> &ComboBinding {
        match field {
            SelectField::Resolution => &self.resolution,
            SelectField::Codec => &self.codec,
            SelectField::Fps => &self.fps,
            SelectField::Rotation => &self.rotation,
            SelectField::CameraId => &self.camera_id,
            SelectField::CameraAspect => &self.camera_aspect,
            SelectField::Renderer => &self.renderer,
            SelectField::MicSource => &self.mic_source,
            SelectField::MicBitrate => &self.mic_bitrate,
            SelectField::MicCodec => &self.mic_codec,
            SelectField::VdPreset => &self.vd_preset,
            SelectField::AudioCodec => &self.audio_codec,
            SelectField::AudioSource => &self.audio_source,
        }
    }

    pub fn binding_mut(&mut self, field: SelectField) -> &mut ComboBinding {
        match field {
            SelectField::Resolution => &mut self.resolution,
            SelectField::Codec => &mut self.codec,
            SelectField::Fps => &mut self.fps,
            SelectField::Rotation => &mut self.rotation,
            SelectField::CameraId => &mut self.camera_id,
            SelectField::CameraAspect => &mut self.camera_aspect,
            SelectField::Renderer => &mut self.renderer,
            SelectField::MicSource => &mut self.mic_source,
            SelectField::MicBitrate => &mut self.mic_bitrate,
            SelectField::MicCodec => &mut self.mic_codec,
            SelectField::VdPreset => &mut self.vd_preset,
            SelectField::AudioCodec => &mut self.audio_codec,
            SelectField::AudioSource => &mut self.audio_source,
        }
    }
}

/// Device preset derived from the current virtual-display dimensions.
pub fn vd_preset(view: &AppView) -> &'static str {
    match (
        view.config.vd_width.unwrap_or(1920),
        view.config.vd_height.unwrap_or(1080),
    ) {
        (1920, 1080) => "1080p",
        (2560, 1440) => "1440p",
        (3840, 2160) => "4k",
        (2560, 1080) => "ultrawide",
        _ => "custom",
    }
}

/// Current persisted value for a select field.
pub fn value_for(view: &AppView, field: SelectField) -> String {
    match field {
        SelectField::Resolution => view.config.res.clone().unwrap_or_else(|| "0".into()),
        SelectField::Codec => view.config.codec.clone().unwrap_or_else(|| "h264".into()),
        SelectField::Fps => view
            .config
            .fps
            .map(|value| value.to_string())
            .unwrap_or_default(),
        SelectField::Rotation => view.config.rotation.clone().unwrap_or_else(|| "0".into()),
        SelectField::CameraId => view.config.camera_id.clone().unwrap_or_default(),
        SelectField::CameraAspect => view.config.camera_ar.clone().unwrap_or_else(|| "0".into()),
        SelectField::Renderer => view
            .config
            .render_driver
            .clone()
            .unwrap_or_else(|| "auto".into()),
        SelectField::MicSource => view
            .config
            .mic_source
            .clone()
            .unwrap_or_else(|| "mic".into()),
        SelectField::MicBitrate => view.config.mic_bitrate.unwrap_or(128).to_string(),
        SelectField::MicCodec => view
            .config
            .mic_codec
            .clone()
            .unwrap_or_else(|| "opus".into()),
        SelectField::VdPreset => vd_preset(view).to_string(),
        SelectField::AudioCodec => view
            .config
            .audio_codec
            .clone()
            .unwrap_or_else(|| "auto".into()),
        SelectField::AudioSource => view
            .config
            .mirror_audio_source
            .clone()
            .unwrap_or_else(|| "output".into()),
    }
}

/// Localized options for a select field in display order.
pub fn options_for(view: &AppView, field: SelectField) -> Vec<(String, String)> {
    match field {
        SelectField::Resolution => vec![
            ("0".into(), view.tr("controlPanel.resolutionOriginal")),
            ("3840".into(), "4K".into()),
            ("2560".into(), "2K".into()),
            ("1920".into(), "1080p".into()),
            ("1600".into(), "900p".into()),
            ("1280".into(), "720p".into()),
            ("1024".into(), "576p".into()),
            ("800".into(), "480p".into()),
        ],
        SelectField::Codec => {
            let mut options: Vec<(String, String)> =
                [("h264", "H.264"), ("h265", "H.265"), ("av1", "AV1")]
                    .into_iter()
                    .filter(|(value, _)| view.video_codec_available(value))
                    .map(|(value, label)| (value.to_string(), label.to_string()))
                    .collect();
            if options.is_empty() {
                options.push(("h264".into(), "H.264".into()));
            }
            options
        }
        SelectField::Fps => {
            let mut options = vec![("".into(), view.tr("controlPanel.rendererAuto"))];
            if view.config.session_mode == "camera"
                && let Some(fps_values) = view.active_camera_fps()
            {
                for value in fps_values {
                    options.push((value.to_string(), value.to_string()));
                }
            } else {
                for value in ["30", "60", "90", "120"] {
                    options.push((value.into(), value.into()));
                }
            }
            options
        }
        SelectField::Rotation => vec![
            ("0".into(), "0°".into()),
            ("270".into(), "-90°".into()),
            ("90".into(), "+90°".into()),
            ("180".into(), "180°".into()),
        ],
        SelectField::CameraId => {
            let mut options = vec![("".into(), view.tr("controlPanel.autoSelect"))];
            options.extend(view.active_cameras());
            options
        }
        SelectField::CameraAspect => vec![
            ("0".into(), view.tr("controlPanel.aspectDefault")),
            ("16:9".into(), "16:9".into()),
            ("4:3".into(), "4:3".into()),
        ],
        SelectField::Renderer => {
            let mut options = vec![("auto".into(), view.tr("controlPanel.rendererAuto"))];
            if view.render_driver_support.supports_render_driver {
                for driver in &view.render_driver_support.supported_drivers {
                    options.push((driver.id.clone(), driver.label.clone()));
                }
            }
            options
        }
        SelectField::MicSource => {
            let mut options = Vec::new();
            if view.mic_source_available("mic") {
                options.push(("mic".into(), view.tr("controlPanel.micSourceMic")));
            }
            if view.mic_source_available("mic-voice-communication") {
                options.push((
                    "mic-voice-communication".into(),
                    view.tr("controlPanel.micSourceVoiceComm"),
                ));
            }
            if options.is_empty() {
                options.push(("mic".into(), view.tr("controlPanel.micSourceMic")));
            }
            options
        }
        SelectField::MicBitrate => vec![
            ("64".into(), "64 kbps".into()),
            ("128".into(), "128 kbps".into()),
            ("192".into(), "192 kbps".into()),
            ("256".into(), "256 kbps".into()),
        ],
        SelectField::MicCodec => {
            let mut options: Vec<(String, String)> = [("opus", "Opus"), ("aac", "AAC")]
                .into_iter()
                .filter(|(value, _)| view.mic_codec_available(value))
                .map(|(value, label)| (value.to_string(), label.to_string()))
                .collect();
            if options.is_empty() {
                options.push(("opus".into(), "Opus".into()));
            }
            options
        }
        SelectField::VdPreset => vec![
            ("1080p".into(), view.tr("controlPanel.preset1080p")),
            ("1440p".into(), view.tr("controlPanel.preset1440p")),
            ("4k".into(), view.tr("controlPanel.preset4k")),
            ("ultrawide".into(), view.tr("controlPanel.presetUltrawide")),
        ],
        SelectField::AudioCodec => {
            let mut options = vec![("auto".into(), view.tr("sessionBehavior.audioCodecAuto"))];
            for (value, key) in [
                ("opus", "sessionBehavior.audioCodecOpus"),
                ("aac", "sessionBehavior.audioCodecAac"),
                ("flac", "sessionBehavior.audioCodecFlac"),
                ("raw", "sessionBehavior.audioCodecRaw"),
            ] {
                if view.audio_codec_available(value) {
                    options.push((value.into(), view.tr(key)));
                }
            }
            options
        }
        SelectField::AudioSource => {
            let mut options = vec![(
                "output".into(),
                view.tr("sessionBehavior.audioSourceOutput"),
            )];
            for (value, key) in [
                ("playback", "sessionBehavior.audioSourcePlayback"),
                ("mic", "sessionBehavior.audioSourceMic"),
                ("voice-call", "sessionBehavior.audioSourceVoiceCall"),
                (
                    "voice-performance",
                    "sessionBehavior.audioSourceVoicePerformance",
                ),
            ] {
                if view.audio_source_available(value) {
                    options.push((value.into(), view.tr(key)));
                }
            }
            options
        }
    }
}

/// Label used when a persisted value is not part of the list (for example a
/// custom virtual-display size or a disconnected camera id).
pub fn fallback_label(view: &AppView, field: SelectField, value: &str) -> String {
    match field {
        SelectField::VdPreset if value == "custom" => view.tr("controlPanel.custom"),
        SelectField::MicBitrate => format!("{value} kbps"),
        _ => value.to_string(),
    }
}
