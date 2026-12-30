//! Application state and backend orchestration for the GPUI shell.
//!
//! One GPUI entity owns UI state and backend orchestration. Backend work runs
//! on a tokio runtime and reports back through a channel drained by a
//! foreground polling task.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use gpui_kit::component::combobox::ComboboxEvent;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableVec;
use gpui_kit::component::slider::{SliderEvent, SliderState, SliderValue};
use gpui_kit::*;
use openscrcpy_core::ColorMode;
use openscrcpy_core::adb::BatteryInfo;
use openscrcpy_core::capabilities::Capabilities;
use openscrcpy_core::config::{SESSION_MODES, ScrcpyConfig, normalize_config};
use openscrcpy_core::device_caps::{DeviceCapabilities, parse_camera_list};
use openscrcpy_core::device_tools::DeviceToolState;
use openscrcpy_core::i18n::{I18n, Locale, detect_locale};
use openscrcpy_core::logs::LogStore;
use openscrcpy_core::models::{
    CommandResult, DeviceListResult, DownloadStatus, MdnsDevice, MdnsDevicesResult,
    RenderDriverOption, RenderDriverSupport, SessionStatusEvent, UnavailableDevice, WindowPosition,
    WindowPositions, is_mdns_device_connected, is_wireless_serial, mdns_host_ip,
};
use openscrcpy_core::notifications::{
    Notification as CoreNotification, NotificationService, NotifyContext,
};
use openscrcpy_core::storage::{
    BACKGROUND_MODE_KEY, COLOR_MODE_KEY, CONFIG_KEY, HISTORY_KEY, KeyValueStore, LOCALE_KEY,
    NOTIFICATIONS_KEY, WINDOW_POSITIONS_KEY, load_stored_json, load_stored_string_array,
    redact_diagnostic_text, sanitize_window_positions, storage_snapshot,
};
use openscrcpy_core::validate;
use openscrcpy_platform::binaries;
use openscrcpy_platform::devices;
use openscrcpy_platform::notifications::DesktopNotifications;
use openscrcpy_platform::session;
use openscrcpy_platform::single_instance::SingleInstance;
use openscrcpy_platform::storage::FileStore;
use openscrcpy_platform::tray::{TrayController, TrayEvent, TrayLabels};
use openscrcpy_platform::updater::{self, AppUpdate};
use openscrcpy_platform::{AppEvent, ScrcpyState};
use tokio::sync::mpsc::{UnboundedReceiver, UnboundedSender, unbounded_channel};

use crate::combos::{self, Combos, SelectChoice, SelectField};
use crate::theme;
use crate::views::test_lab::TestLabUi;

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub const CONFIG_KEYS: &[&str] = &[
    "scrcpy_config",
    "scrcpy_color_mode",
    "scrcpy_onboarding_done",
    "scrcpy_locale",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarTab {
    Usb,
    Wireless,
}

enum LogLocalization {
    Keep,
    Drop,
    Text(String),
}

/// Top-most modal surface, used to route focus trapping and focus restore.
/// Ordered by overlay render stacking (alert > about > test lab > pairing >
/// onboarding).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModalKind {
    Alert,
    Onboarding,
    Pairing,
    TestLab,
    About,
}

pub struct ModalFocus {
    alert: FocusHandle,
    onboarding: FocusHandle,
    pairing: FocusHandle,
    test_lab: FocusHandle,
    about: FocusHandle,
}

impl ModalFocus {
    fn new(cx: &mut Context<AppView>) -> Self {
        Self {
            alert: cx.focus_handle(),
            onboarding: cx.focus_handle(),
            pairing: cx.focus_handle(),
            test_lab: cx.focus_handle(),
            about: cx.focus_handle(),
        }
    }

    pub fn handle(&self, kind: ModalKind) -> &FocusHandle {
        match kind {
            ModalKind::Alert => &self.alert,
            ModalKind::Onboarding => &self.onboarding,
            ModalKind::Pairing => &self.pairing,
            ModalKind::TestLab => &self.test_lab,
            ModalKind::About => &self.about,
        }
    }
}

#[derive(Debug)]
pub enum UiMessage {
    Event(AppEvent),
    EventBusLagged,
    Tray(TrayEvent),
    Devices {
        list: DeviceListResult,
        mdns: Option<MdnsDevicesResult>,
        manual: bool,
        silent: bool,
        generation: u64,
    },
    FriendlyName {
        serial: String,
        output: Option<String>,
        is_emulator: bool,
    },
    Battery {
        device: String,
        info: Option<BatteryInfo>,
    },
    ScrcpyChecked {
        status: DownloadStatus,
        drivers: Option<RenderDriverSupport>,
        capabilities: Option<Capabilities>,
        generation: u64,
    },
    DeviceCapabilities {
        device: String,
        generation: u64,
        capabilities: DeviceCapabilities,
    },
    DownloadDone {
        result: Result<(), String>,
        generation: u64,
    },
    ScrcpyUpdate {
        value: serde_json::Value,
        generation: u64,
    },
    AppUpdate {
        result: Result<Option<AppUpdate>, String>,
        silent: bool,
        generation: u64,
    },
    AppUpdateInstallProgress {
        downloaded: u64,
        total: Option<u64>,
        generation: u64,
    },
    AppUpdateInstalled {
        result: Result<Option<String>, String>,
        generation: u64,
    },
    StartFinished {
        device: String,
        result: Result<(), String>,
        generation: u64,
    },
    StopFinished {
        device: String,
        result: Result<(), String>,
        generation: u64,
    },
    RefreshSettled {
        generation: u64,
    },
    AdbConnect {
        ip: String,
        result: Result<CommandResult, String>,
        retried: bool,
    },
    AdbPair {
        ip: String,
        result: Result<CommandResult, String>,
        request_generation: u64,
    },
    Wireless(Result<serde_json::Value, String>),
    DeviceOp(CommandResult),
    ListOptions {
        device: String,
        arg: String,
        result: CommandResult,
        generation: u64,
    },
    TerminalResult(CommandResult),
    TestLabState {
        device: String,
        result: Result<DeviceToolState, String>,
        generation: u64,
    },
    TestLabDone {
        device: String,
        action: String,
        result: Result<String, String>,
        refresh: bool,
        generation: u64,
    },
    TestLabScreenshot {
        device: String,
        result: Result<PathBuf, String>,
        generation: u64,
    },
    TestLabAudit {
        device: String,
        result: Result<String, String>,
        generation: u64,
    },
    Reconnect {
        ip: String,
        success: bool,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertAction {
    StartSession,
    UpdateScrcpy,
}

#[derive(Debug, Clone)]
pub struct AlertState {
    pub open: bool,
    pub title: String,
    pub message: String,
    pub kind: String,
    pub action_label: Option<String>,
    pub action: Option<AlertAction>,
    pub show_cancel: bool,
    pub cancel_label: Option<String>,
    pub cancel_action: Option<AlertAction>,
    pub secondary_label: Option<String>,
    pub secondary_action: Option<AlertAction>,
    pub progress: Option<f32>,
    pub progress_indeterminate: bool,
    pub progress_detail: Option<String>,
}

impl Default for AlertState {
    fn default() -> Self {
        Self {
            open: false,
            title: String::new(),
            message: String::new(),
            kind: "info".into(),
            action_label: None,
            action: None,
            show_cancel: false,
            cancel_label: None,
            cancel_action: None,
            secondary_label: None,
            secondary_action: None,
            progress: None,
            progress_indeterminate: false,
            progress_detail: None,
        }
    }
}

/// Inline feedback for an explicit update check in the About modal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum AppUpdateFeedback {
    #[default]
    None,
    UpToDate,
    Failed(String),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum AboutFocusTarget {
    #[default]
    None,
    AboutAction,
    UpdateAction,
    CancelUpdate,
    Modal,
}

pub struct AppView {
    pub state: Arc<ScrcpyState>,
    pub store: Arc<FileStore>,
    pub rt: tokio::runtime::Handle,
    pub ui_tx: UnboundedSender<UiMessage>,
    pub i18n: I18n,
    pub config: ScrcpyConfig,
    pub color_mode: ColorMode,
    pub background_mode: bool,
    pub notifications_enabled: bool,
    pub notifications: NotificationService,
    pub history_devices: Vec<String>,
    pub window_positions: WindowPositions,
    pub logs: LogStore,
    pub devices: Vec<String>,
    pub device_models: HashMap<String, String>,
    pub device_friendly_names: HashMap<String, String>,
    pub device_batteries: HashMap<String, BatteryInfo>,
    pub battery_in_flight: HashSet<String>,
    pub battery_last_polled: HashMap<String, Instant>,
    pub unavailable_devices: Vec<UnavailableDevice>,
    pub mdns_devices: Vec<MdnsDevice>,
    pub active_device: String,
    pub is_refreshing: bool,
    pub wireless_switching: Option<String>,
    pub wireless_handoff: Option<(String, String, Instant)>,
    /// Wi-Fi serial that should become the active device as soon as the next
    /// discovery poll shows it in `device` state.
    pub pending_wireless_device: Option<(String, Instant)>,
    pub has_device_baseline: bool,
    pub prev_devices: Vec<String>,
    pub friendly_name_in_flight: HashSet<String>,
    pub fetched_friendly_names: HashSet<String>,
    pub friendly_name_attempts: HashMap<String, u32>,
    pub friendly_name_next_at: HashMap<String, Instant>,
    pub reconnect_in_flight: HashSet<String>,
    pub reconnect_backoff: HashMap<String, (u32, Instant)>,
    pub running_devices: Vec<String>,
    pub is_starting: bool,
    pub start_request_generation: u64,
    pub stop_request_generations: HashMap<String, u64>,
    pub combos_dirty: bool,
    pub last_mic_notify: Instant,
    pub scrcpy_update_retry_at: Option<Instant>,
    pub camera_refresh_in_flight: bool,
    pub clear_test_lab_type_input: bool,
    pub queued_alert: Option<(String, String, String)>,
    pub audio_status: HashMap<String, String>,
    pub scrcpy_capabilities: Capabilities,
    pub device_capabilities: HashMap<String, DeviceCapabilities>,
    pub capabilities_in_flight: HashSet<String>,
    pub capabilities_next_at: HashMap<String, Instant>,
    pub capabilities_attempts: HashMap<String, u32>,
    pub capability_generation: u64,
    pub scrcpy_checked_once: bool,
    pub started_mode_by_device: HashMap<String, String>,
    pub download_progress: u64,
    pub download_error: Option<String>,
    pub download_generation: u64,
    pub is_downloading: bool,
    pub download_completed: bool,
    pub scrcpy_status: DownloadStatus,
    pub render_driver_support: RenderDriverSupport,
    pub onboarding_open: bool,
    pub onboarding_done: bool,
    pub error_boundary: Option<String>,
    pub error_boundary_focus: FocusHandle,
    pub error_boundary_focused: bool,
    pub error_boundary_stack: Option<String>,
    pub error_diagnostic_status: Option<String>,
    #[cfg(test)]
    pub trigger_render_panic: bool,
    pub app_version: String,
    pub app_update: Option<AppUpdate>,
    pub app_update_checking: bool,
    pub app_update_check_generation: u64,
    pub app_update_install_generation: u64,
    pub app_update_cancel: Option<Arc<AtomicBool>>,
    pub is_updating_app: bool,
    pub app_update_feedback: AppUpdateFeedback,
    pub app_update_downloaded: u64,
    pub app_update_total: Option<u64>,
    pub app_update_install_error: Option<String>,
    pub pending_restart_at: Option<Instant>,
    pub pending_restart_program: Option<PathBuf>,
    pub scrcpy_update_checked: Option<String>,
    pub pending_update_restore_path: Option<String>,
    pub manual_refresh_generation: Option<u64>,
    pub settle_generation: Option<u64>,
    pub window_bounds_dirty: bool,
    pub window_bounds_change_at: Option<Instant>,
    pub sidebar_tab: SidebarTab,
    pub combos: Combos,
    /// Focus handle of the closed language combobox trigger. While its popup is
    /// open the state's focus handle points to the popup search input instead.
    language_trigger_focus: FocusHandle,
    pub alert: AlertState,
    pub show_about: bool,
    pub show_settings_menu: bool,
    pub test_lab: TestLabUi,
    pub pairing_target: Option<MdnsDevice>,
    pub modal_pair_request: Option<(String, u64)>,
    pub pair_request_generation: u64,
    pub modal_code_error: bool,
    pub modal_code_error_message: Option<String>,
    pub modal_submitting: bool,
    pub connecting: bool,
    pub pairing: bool,
    pub connect_error: Option<String>,
    pub pair_error: Option<String>,
    pub mic_routes: HashMap<String, (String, bool)>,
    pub mic_levels: HashMap<String, i32>,
    pub log_expanded: bool,
    pub log_copied: bool,
    pub log_stick: bool,
    pub log_filter: String,
    pub log_filter_input: Entity<InputState>,
    pub terminal_input: Entity<InputState>,
    pub connect_ip_input: Entity<InputState>,
    pub pair_ip_input: Entity<InputState>,
    pub pair_code_input: Entity<InputState>,
    pub modal_code_input: Entity<InputState>,
    pub vd_name_input: Entity<InputState>,
    pub background_color_input: Entity<InputState>,
    pub bitrate_slider: Entity<SliderState>,
    pub zoom_slider: Entity<SliderState>,
    pub vd_width_slider: Entity<SliderState>,
    pub vd_height_slider: Entity<SliderState>,
    pub vd_dpi_slider: Entity<SliderState>,
    pub focus_handle: FocusHandle,
    pub settings_focus: FocusHandle,
    pub settings_button_focus: FocusHandle,
    pub modals: ModalFocus,
    pub alert_action_focus: FocusHandle,
    pub about_action_focus: FocusHandle,
    pub about_update_action_focus: FocusHandle,
    pub about_update_cancel_focus: FocusHandle,
    pub about_update_notes_focus: FocusHandle,
    pub about_update_notes_scroll: ScrollHandle,
    pub about_update_notes_expanded: bool,
    about_focus_target: AboutFocusTarget,
    pub onboarding_action_focus: FocusHandle,
    pub active_modal: Option<ModalKind>,
    pub focus_before_modal: Option<FocusHandle>,
    pub pairing_input_focused: bool,
    pub window_handle: Option<AnyWindowHandle>,
    pub window_active: bool,
    pub window_visible: bool,
    pub tray: TrayController,
    pub tray_tx: UnboundedSender<TrayEvent>,
    pub single_instance: Option<SingleInstance>,
    pub config_dirty: bool,
    pub config_change_at: Option<Instant>,
    pub last_poll: Instant,
    pub last_reconnect: Instant,
    pub last_pair_poll: Instant,
    pub last_update_check: Instant,
    pub device_request_generation: u64,
    pub auto_refresh_generation: Option<u64>,
    pub scrcpy_check_generation: u64,
    pub list_options_generation: u64,
    pub scrcpy_update_generation: u64,
    pub last_notified_update: Option<String>,
    pub last_log_id: u64,
    pub log_live_until: Option<Instant>,
    pub log_copied_at: Option<Instant>,
    pub log_scroll: ScrollHandle,
    pub clear_terminal_input: bool,
    pub clear_modal_code: bool,
    pub clear_pair_code_input: bool,
    pub initialized: bool,
    pub ui_rx: Option<UnboundedReceiver<UiMessage>>,
    _subs: Vec<Subscription>,
}

/// Normalizes the wireless connect input the same way the backend does:
/// append the default adb TCP port when the user omitted one.
pub fn connect_target(value: &str) -> String {
    let value = value.trim();
    if value.contains(':') {
        value.to_string()
    } else {
        format!("{value}:5555")
    }
}

/// Groups raw `adb connect`/`adb pair` failures into actionable user-facing
/// categories. Kept pure so classification can be unit-tested without a UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectionFailureKind {
    Auth,
    Network,
    PairingCode,
    ProtocolFault,
    Generic,
}

impl ConnectionFailureKind {
    pub fn hint_key(self) -> &'static str {
        match self {
            Self::Auth => "sidebar.connectHintAuth",
            Self::Network => "sidebar.connectHintNetwork",
            Self::PairingCode => "sidebar.connectHintPairing",
            Self::ProtocolFault => "sidebar.connectHintProtocol",
            Self::Generic => "sidebar.connectHintGeneric",
        }
    }

    fn log_tip_key(self) -> Option<&'static str> {
        match self {
            Self::Auth => Some("logs.connectionAuthTip"),
            Self::Network => Some("logs.connectionStaleTip"),
            Self::PairingCode => Some("logs.pairingCodeTip"),
            Self::ProtocolFault => Some("logs.pairingProtocolFault"),
            Self::Generic => None,
        }
    }
}

/// Classifies a raw ADB connection or pairing failure into an actionable
/// category. Protocol faults and auth prompts are checked first because ADB
/// sometimes combines them with pairing or connection wording.
pub fn classify_connection_failure(message: &str) -> ConnectionFailureKind {
    let lower = message.to_ascii_lowercase();
    if lower.contains("protocol fault") {
        return ConnectionFailureKind::ProtocolFault;
    }
    if lower.contains("failed to authenticate")
        || lower.contains("unauthorized")
        || lower.contains("allow usb debugging")
    {
        return ConnectionFailureKind::Auth;
    }
    if lower.contains("wrong")
        || lower.contains("bad code")
        || lower.contains("failed to pair")
        || lower.contains("pairing failed")
        || lower.contains("authentication")
        || lower.contains("pairing code")
    {
        return ConnectionFailureKind::PairingCode;
    }
    if lower.contains("failed to connect")
        || lower.contains("cannot connect")
        || lower.contains("unable to connect")
        || lower.contains("could not connect")
        || lower.contains("connection refused")
        || lower.contains("refused")
        || lower.contains("no route to host")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("did not come online")
        || lower.contains("offline")
        || lower.contains("not connected")
    {
        return ConnectionFailureKind::Network;
    }
    ConnectionFailureKind::Generic
}

fn system_locale_tags() -> Vec<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .filter_map(|key| std::env::var(key).ok())
        .map(|value| value.split('.').next().unwrap_or(&value).replace('_', "-"))
        .filter(|value| !value.is_empty())
        .collect()
}

impl AppView {
    #[cfg(test)]
    pub fn new(
        state: Arc<ScrcpyState>,
        store: Arc<FileStore>,
        rt: tokio::runtime::Handle,
        ui_tx: UnboundedSender<UiMessage>,
        ui_rx: UnboundedReceiver<UiMessage>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        Self::new_with_single_instance(state, store, rt, ui_tx, ui_rx, None, window, cx)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn new_with_single_instance(
        state: Arc<ScrcpyState>,
        store: Arc<FileStore>,
        rt: tokio::runtime::Handle,
        ui_tx: UnboundedSender<UiMessage>,
        ui_rx: UnboundedReceiver<UiMessage>,
        single_instance: Option<SingleInstance>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        // ── Settings load ────────────────────────────────────────────────
        let mut config = load_stored_json(store.as_ref(), CONFIG_KEY)
            .and_then(|value| serde_json::from_value::<ScrcpyConfig>(value).ok())
            .map(normalize_config)
            .unwrap_or_default();
        // Match the legacy `loadDefaultRecordPath`: seed an empty recording
        // path with the resolved Videos directory at startup.
        if config
            .record_path
            .as_deref()
            .is_none_or(|path| path.trim().is_empty())
        {
            config.record_path = Some(state.paths.video_dir.to_string_lossy().to_string());
        }
        let color_mode = store
            .get(COLOR_MODE_KEY)
            .and_then(|value| ColorMode::parse(&value))
            .unwrap_or(ColorMode::System);
        let history_devices: Vec<String> =
            load_stored_string_array(store.as_ref(), HISTORY_KEY, &[])
                .into_iter()
                .take(10)
                .collect();
        let window_positions = sanitize_window_positions(
            &load_stored_json(store.as_ref(), WINDOW_POSITIONS_KEY)
                .unwrap_or(serde_json::Value::Null),
        );
        let background_mode = store.get(BACKGROUND_MODE_KEY).as_deref() == Some("true");
        let notifications_enabled = store.get(NOTIFICATIONS_KEY).as_deref() == Some("true");
        let locale = detect_locale(store.get(LOCALE_KEY).as_deref(), &system_locale_tags());
        let onboarding_done = store.get("scrcpy_onboarding_done").as_deref() == Some("true");
        let i18n = I18n::new(locale);
        let loading_message = i18n.t("common.loading");

        // Apply locale direction + theme early.
        gpui_kit::base::LayoutDirection::from_locale(locale.code()).set_global(cx);
        theme::apply_color_mode(color_mode, cx);

        // ── Inputs and sliders ───────────────────────────────────────────
        let terminal_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.t("logPanel.terminalPlaceholder"))
        });
        let log_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.t("common.search")));
        let connect_ip_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(i18n.t("sidebar.ipPlaceholder")));
        let pair_ip_input = cx
            .new(|cx| InputState::new(window, cx).placeholder(i18n.t("sidebar.ipPortPlaceholder")));
        let pair_code_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.t("sidebar.pairingCodePlaceholder"))
        });
        let modal_code_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder(i18n.t("sidebar.pairingCodePlaceholder"))
        });
        let vd_name_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.vd_name.clone().unwrap_or_default())
                .placeholder("scrcpy")
        });
        let background_color_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(config.background_color.clone().unwrap_or_default())
                .placeholder("#1a1a1a")
        });
        let bitrate_slider = cx.new(|_| {
            SliderState::new()
                .min(1.)
                .max(50.)
                .step(1.)
                .default_value(config.bitrate.unwrap_or(8).clamp(1, 50) as f32)
        });
        let zoom_slider = cx.new(|_| {
            SliderState::new()
                .min(1.)
                .max(10.)
                .step(0.1)
                .default_value(config.camera_zoom.unwrap_or(1.0).clamp(1.0, 10.0))
        });
        let vd_width_slider = cx.new(|_| {
            SliderState::new()
                .min(480.)
                .max(3840.)
                .step(1.)
                .default_value(config.vd_width.unwrap_or(1920).clamp(480, 3840) as f32)
        });
        let vd_height_slider = cx.new(|_| {
            SliderState::new()
                .min(360.)
                .max(2160.)
                .step(1.)
                .default_value(config.vd_height.unwrap_or(1080).clamp(360, 2160) as f32)
        });
        let vd_dpi_slider = cx.new(|_| {
            SliderState::new()
                .min(120.)
                .max(640.)
                .step(1.)
                .default_value(config.vd_dpi.unwrap_or(420).clamp(120, 640) as f32)
        });

        let (tray_tx, mut tray_rx) = unbounded_channel::<TrayEvent>();
        {
            let ui_tx = ui_tx.clone();
            rt.spawn(async move {
                while let Some(event) = tray_rx.recv().await {
                    if ui_tx.send(UiMessage::Tray(event)).is_err() {
                        break;
                    }
                }
            });
        }
        {
            let ui_tx = ui_tx.clone();
            let events = state.events.clone();
            rt.spawn(async move {
                let mut rx = events.subscribe();
                loop {
                    match rx.recv().await {
                        Ok(event) => {
                            if ui_tx.send(UiMessage::Event(event)).is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Lagged(_)) => {
                            if ui_tx.send(UiMessage::EventBusLagged).is_err() {
                                break;
                            }
                        }
                        Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                    }
                }
            });
        }

        let test_lab = TestLabUi::new(window, cx, &i18n);
        let notifications = NotificationService::new(Arc::new(DesktopNotifications));
        let focus_handle = cx.focus_handle();
        let settings_focus = cx.focus_handle();
        let settings_button_focus = cx.focus_handle();
        let error_boundary_focus = cx.focus_handle();
        let error_boundary_focused = false;
        let modals = ModalFocus::new(cx);
        let alert_action_focus = cx.focus_handle();
        let about_action_focus = cx.focus_handle();
        let about_update_action_focus = cx.focus_handle();
        let about_update_cancel_focus = cx.focus_handle();
        let about_update_notes_focus = cx.focus_handle();
        let onboarding_action_focus = cx.focus_handle();
        let combos = Combos::new(window, cx);
        let language_trigger_focus = combos
            .language
            .state
            .read_with(cx, |state, cx| state.focus_handle(cx).clone());

        let initial_active_device = config.device.clone();
        let mut view = Self {
            state,
            store,
            rt,
            ui_tx,
            i18n,
            config,
            color_mode,
            background_mode,
            notifications_enabled,
            notifications,
            history_devices,
            window_positions,
            logs: LogStore::new(),
            devices: Vec::new(),
            device_models: HashMap::new(),
            device_friendly_names: HashMap::new(),
            device_batteries: HashMap::new(),
            battery_in_flight: HashSet::new(),
            battery_last_polled: HashMap::new(),
            unavailable_devices: Vec::new(),
            mdns_devices: Vec::new(),
            active_device: initial_active_device,
            is_refreshing: false,
            wireless_switching: None,
            wireless_handoff: None,
            pending_wireless_device: None,
            has_device_baseline: false,
            prev_devices: Vec::new(),
            friendly_name_in_flight: HashSet::new(),
            fetched_friendly_names: HashSet::new(),
            friendly_name_attempts: HashMap::new(),
            friendly_name_next_at: HashMap::new(),
            reconnect_in_flight: HashSet::new(),
            reconnect_backoff: HashMap::new(),
            running_devices: Vec::new(),
            is_starting: false,
            start_request_generation: 0,
            stop_request_generations: HashMap::new(),
            combos_dirty: true,
            last_mic_notify: Instant::now(),
            scrcpy_update_retry_at: None,
            camera_refresh_in_flight: false,
            clear_test_lab_type_input: false,
            queued_alert: None,
            audio_status: HashMap::new(),
            scrcpy_capabilities: Capabilities::default(),
            device_capabilities: HashMap::new(),
            capabilities_in_flight: HashSet::new(),
            capabilities_next_at: HashMap::new(),
            capabilities_attempts: HashMap::new(),
            capability_generation: 0,
            scrcpy_checked_once: false,
            started_mode_by_device: HashMap::new(),
            download_progress: 0,
            download_error: None,
            download_generation: 0,
            is_downloading: false,
            download_completed: false,
            scrcpy_status: DownloadStatus {
                found: false,
                message: loading_message,
            },
            render_driver_support: RenderDriverSupport {
                host_os: "unknown".into(),
                supports_render_driver: false,
                supported_drivers: Vec::new(),
            },
            onboarding_open: false,
            onboarding_done,
            error_boundary: None,
            error_boundary_focus,
            error_boundary_focused,
            error_boundary_stack: None,
            error_diagnostic_status: None,
            #[cfg(test)]
            trigger_render_panic: false,
            app_version: APP_VERSION.to_string(),
            app_update: None,
            app_update_checking: false,
            app_update_check_generation: 0,
            app_update_install_generation: 0,
            app_update_cancel: None,
            is_updating_app: false,
            app_update_feedback: AppUpdateFeedback::None,
            app_update_downloaded: 0,
            app_update_total: None,
            app_update_install_error: None,
            pending_restart_at: None,
            pending_restart_program: None,
            scrcpy_update_checked: None,
            pending_update_restore_path: None,
            manual_refresh_generation: None,
            settle_generation: None,
            window_bounds_dirty: false,
            window_bounds_change_at: None,
            sidebar_tab: SidebarTab::Usb,
            combos,
            language_trigger_focus,
            alert: AlertState::default(),
            show_about: false,
            show_settings_menu: false,
            test_lab,
            pairing_target: None,
            modal_pair_request: None,
            pair_request_generation: 0,
            modal_code_error: false,
            modal_code_error_message: None,
            modal_submitting: false,
            connecting: false,
            pairing: false,
            connect_error: None,
            pair_error: None,
            mic_routes: HashMap::new(),
            mic_levels: HashMap::new(),
            log_expanded: false,
            log_copied: false,
            log_stick: true,
            log_filter: String::new(),
            log_filter_input,
            terminal_input,
            connect_ip_input,
            pair_ip_input,
            pair_code_input,
            modal_code_input,
            vd_name_input,
            background_color_input,
            bitrate_slider,
            zoom_slider,
            vd_width_slider,
            vd_height_slider,
            vd_dpi_slider,
            focus_handle,
            settings_focus,
            settings_button_focus,
            modals,
            alert_action_focus,
            about_action_focus,
            about_update_action_focus,
            about_update_cancel_focus,
            about_update_notes_focus,
            about_update_notes_scroll: ScrollHandle::new(),
            about_update_notes_expanded: false,
            about_focus_target: AboutFocusTarget::None,
            onboarding_action_focus,
            active_modal: None,
            focus_before_modal: None,
            pairing_input_focused: false,
            window_handle: None,
            window_active: true,
            window_visible: true,
            tray: TrayController::new(),
            tray_tx,
            single_instance,
            config_dirty: false,
            config_change_at: None,
            last_poll: Instant::now(),
            last_reconnect: Instant::now(),
            last_pair_poll: Instant::now(),
            last_update_check: Instant::now(),
            device_request_generation: 0,
            auto_refresh_generation: None,
            scrcpy_check_generation: 0,
            list_options_generation: 0,
            scrcpy_update_generation: 0,
            last_notified_update: None,
            last_log_id: 0,
            log_live_until: None,
            log_copied_at: None,
            log_scroll: ScrollHandle::new(),
            clear_terminal_input: false,
            clear_modal_code: false,
            clear_pair_code_input: false,
            initialized: false,
            ui_rx: Some(ui_rx),
            _subs: Vec::new(),
        };

        // Re-create the placeholder with the active locale (the struct was
        // built before `i18n` was moved).
        view.scrcpy_status.message = view.tr("common.loading");

        // ── Config combobox subscriptions ────────────────────────────────
        let combo_states: Vec<_> = SelectField::ALL
            .iter()
            .map(|field| (*field, view.combos.binding(*field).state.clone()))
            .collect();
        for (field, state) in combo_states {
            let state_for_close = state.clone();
            view._subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event: &ComboboxEvent<SearchableVec<SelectChoice>>, window, cx| {
                    match event {
                        ComboboxEvent::Change(values) => {
                            if let Some(value) = values.first() {
                                this.apply_field_select(field.key(), value);
                                this.mark_config_dirty();
                                cx.notify();
                            }
                        }
                        ComboboxEvent::Confirm(_) => {
                            // Confirm fires when the popover closes (including
                            // Escape/outside click): clear stale filters for
                            // the next open.
                            state_for_close.update(cx, |combo, cx| {
                                combo.set_query("", window, cx);
                            });
                        }
                    }
                },
            ));
        }

        // ── Language combobox subscription ───────────────────────────────
        {
            let state = view.combos.language.state.clone();
            let state_for_close = state.clone();
            view._subs.push(cx.subscribe_in(
                &state,
                window,
                move |this, _, event: &ComboboxEvent<SearchableVec<SelectChoice>>, window, cx| {
                    match event {
                        ComboboxEvent::Change(values) => {
                            if let Some(value) = values.first()
                                && let Some(locale) = Locale::parse_code(value)
                                && this.i18n.locale() != locale
                            {
                                this.set_locale(locale, window, cx);
                            }
                        }
                        ComboboxEvent::Confirm(_) => {
                            state_for_close.update(cx, |combo, cx| {
                                combo.set_query("", window, cx);
                            });
                        }
                    }
                },
            ));
        }

        // ── Subscriptions ────────────────────────────────────────────────
        let subs = &mut view._subs;
        subs.push(cx.subscribe_in(
            &view.vd_name_input,
            window,
            |this, _, event: &InputEvent, window, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = this.vd_name_input.read(cx).value().to_string();
                    let normalized: String = value
                        .chars()
                        .filter(|c| !c.is_control())
                        .take(validate::VIRTUAL_DISPLAY_NAME_MAX_CHARS)
                        .collect();
                    if normalized != value {
                        this.vd_name_input.update(cx, |input, cx| {
                            input.set_value(normalized.clone(), window, cx)
                        });
                    }
                    this.config.vd_name = Some(normalized);
                    this.mark_config_dirty();
                    cx.notify();
                }
            },
        ));
        subs.push(cx.subscribe(
            &view.background_color_input,
            |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    let value = this.background_color_input.read(cx).value().to_string();
                    this.config.background_color = Some(value);
                    this.mark_config_dirty();
                    cx.notify();
                }
            },
        ));
        subs.push(
            cx.subscribe(&view.terminal_input, |this, _, event: &InputEvent, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    let command = this.terminal_input.read(cx).value().trim().to_string();
                    if !command.is_empty() {
                        this.run_terminal_command(command);
                        this.clear_terminal_input = true;
                        cx.notify();
                    }
                }
            }),
        );
        subs.push(
            cx.subscribe(&view.log_filter_input, |this, _, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    this.log_filter = this.log_filter_input.read(cx).value().trim().to_string();
                    cx.notify();
                }
            }),
        );
        subs.push(cx.subscribe_in(
            &view.modal_code_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.clear_modal_code_error();
                    let value = this.modal_code_input.read(cx).value().to_string();
                    let truncated: String = value
                        .chars()
                        .filter(|c| c.is_ascii_digit())
                        .take(6)
                        .collect();
                    if truncated != value {
                        this.modal_code_input
                            .update(cx, |input, cx| input.set_value(truncated, window, cx));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let code = this.modal_code_input.read(cx).value().trim().to_string();
                    this.submit_pairing_modal(code, cx);
                    cx.notify();
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe(
            &view.connect_ip_input,
            |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    this.connect_error.take();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let ip = this.connect_ip_input.read(cx).value().trim().to_string();
                    if !ip.is_empty() {
                        this.connect_device(ip, cx);
                    }
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe(
            &view.pair_ip_input,
            |this, _, event: &InputEvent, cx| match event {
                InputEvent::Change => {
                    this.pair_error.take();
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let ip = this.pair_ip_input.read(cx).value().trim().to_string();
                    let code = this.pair_code_input.read(cx).value().trim().to_string();
                    if !ip.is_empty() && validate::pairing_code(&code).is_ok() {
                        this.pair_device(ip, code, cx);
                    }
                }
                _ => {}
            },
        ));
        subs.push(cx.subscribe_in(
            &view.pair_code_input,
            window,
            |this, _, event: &InputEvent, window, cx| match event {
                InputEvent::Change => {
                    this.pair_error.take();
                    let value = this.pair_code_input.read(cx).value().to_string();
                    let truncated: String = value
                        .chars()
                        .filter(|c| c.is_ascii_digit())
                        .take(6)
                        .collect();
                    if truncated != value {
                        this.pair_code_input
                            .update(cx, |input, cx| input.set_value(truncated, window, cx));
                    }
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => {
                    let ip = this.pair_ip_input.read(cx).value().trim().to_string();
                    let code = this.pair_code_input.read(cx).value().trim().to_string();
                    if !ip.is_empty() && validate::pairing_code(&code).is_ok() {
                        this.pair_device(ip, code, cx);
                    }
                }
                _ => {}
            },
        ));
        subs.push(
            cx.subscribe(&view.bitrate_slider, |this, _, event: &SliderEvent, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                if let SliderValue::Single(v) = value {
                    let bitrate = v.round().clamp(1.0, 50.0) as u32;
                    if this.config.bitrate != Some(bitrate) {
                        this.config.bitrate = Some(bitrate);
                        this.mark_config_dirty();
                        cx.notify();
                    }
                }
            }),
        );
        subs.push(cx.subscribe_in(
            &view.zoom_slider,
            window,
            |this, _, event: &SliderEvent, window, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                if let SliderValue::Single(v) = value {
                    let max_zoom = ((this
                        .active_camera_zoom_max()
                        .unwrap_or(10.0)
                        .clamp(1.0, 10.0)
                        * 10.0)
                        .floor()
                        / 10.0)
                        .max(1.0);
                    let zoom =
                        ((v.clamp(1.0, max_zoom) * 10.0).round() / 10.0).clamp(1.0, max_zoom);
                    if (v - zoom).abs() > 0.01 {
                        this.zoom_slider
                            .update(cx, |slider, cx| slider.set_value(zoom, window, cx));
                    }
                    if this.config.camera_zoom != Some(zoom) {
                        this.config.camera_zoom = Some(zoom);
                        this.mark_config_dirty();
                        cx.notify();
                    }
                }
            },
        ));
        subs.push(
            cx.subscribe(&view.vd_width_slider, |this, _, event: &SliderEvent, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                if let SliderValue::Single(v) = value {
                    let width = v.round().clamp(480.0, 3840.0) as u32;
                    if this.config.vd_width != Some(width) {
                        let old_width = this.config.vd_width.unwrap_or(1920).max(1) as f32;
                        let old_height = this.config.vd_height.unwrap_or(1080) as f32;
                        let ratio = old_height / old_width;
                        this.update_config(|c| {
                            c.vd_width = Some(width);
                            if c.aspect_ratio_lock.unwrap_or(true) {
                                c.vd_height =
                                    Some(((width as f32 * ratio).round() as u32).clamp(360, 2160));
                            }
                        });
                        cx.notify();
                    }
                }
            }),
        );
        subs.push(cx.subscribe(
            &view.vd_height_slider,
            |this, _, event: &SliderEvent, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                if let SliderValue::Single(v) = value {
                    let height = v.round().clamp(360.0, 2160.0) as u32;
                    if this.config.vd_height != Some(height) {
                        let old_width = this.config.vd_width.unwrap_or(1920).max(1) as f32;
                        let old_height = this.config.vd_height.unwrap_or(1080).max(1) as f32;
                        let ratio = old_width / old_height;
                        this.update_config(|c| {
                            c.vd_height = Some(height);
                            if c.aspect_ratio_lock.unwrap_or(true) {
                                c.vd_width =
                                    Some(((height as f32 * ratio).round() as u32).clamp(480, 3840));
                            }
                        });
                        cx.notify();
                    }
                }
            },
        ));
        subs.push(
            cx.subscribe(&view.vd_dpi_slider, |this, _, event: &SliderEvent, cx| {
                let (SliderEvent::Change(value) | SliderEvent::Release(value)) = event;
                if let SliderValue::Single(v) = value {
                    let dpi = v.round().clamp(120.0, 640.0) as u32;
                    if this.config.vd_dpi != Some(dpi) {
                        this.update_config(|c| c.vd_dpi = Some(dpi));
                        cx.notify();
                    }
                }
            }),
        );
        let weak_entity = cx.entity().downgrade();
        subs.push(cx.intercept_keystrokes(move |event, window, cx| {
            if event.keystroke.modifiers.modified() {
                return;
            }
            let key = event.keystroke.key.as_str();
            let handled = weak_entity
                .update(cx, |view, cx| view.handle_overlay_key(key, window, cx))
                .unwrap_or(false);
            if handled {
                cx.stop_propagation();
            }
        }));
        subs.push(cx.on_app_quit(|this, cx| {
            this.persist_config();
            this.persist_window_geometry(cx);
            let state = this.state.clone();
            async move {
                session::teardown_sessions(&state);
            }
        }));
        subs.push(cx.observe_window_appearance(window, |this, _window, cx| {
            if this.color_mode == ColorMode::System {
                theme::apply_color_mode(ColorMode::System, cx);
                cx.refresh_windows();
                cx.notify();
            }
        }));
        subs.push(cx.observe_window_activation(window, |this, window, cx| {
            this.window_active = window.is_window_active();
            cx.notify();
        }));
        subs.push(
            cx.observe_window_visibility(window, |this, visibility, _window, cx| {
                this.window_visible = visibility.is_visible();
                cx.notify();
            }),
        );
        subs.push(cx.observe_window_bounds(window, |this, _window, cx| {
            this.window_bounds_dirty = true;
            this.window_bounds_change_at = Some(Instant::now());
            cx.notify();
        }));

        window.focus(&view.focus_handle, cx);
        view
    }

    // ── Translation helpers ──────────────────────────────────────────────
    pub fn tr(&self, key: &str) -> String {
        self.i18n.t(key)
    }

    pub fn trf(&self, key: &str, vars: &[(&str, &str)]) -> String {
        self.i18n.tf(key, vars)
    }

    // ── Initialisation and background loop ───────────────────────────────
    pub fn initialize(&mut self, cx: &mut Context<Self>) {
        if self.initialized {
            return;
        }
        self.initialized = true;
        self.start_ui_loop(cx);
        self.refresh_devices_until_settled(cx, Duration::ZERO);
        self.check_scrcpy(cx, None);
        self.check_app_update(cx, true);
        if self.notifications_enabled && !self.notifications.ensure_permission() {
            self.notifications_enabled = false;
            self.store.set(NOTIFICATIONS_KEY, "false");
        }
        if self.background_mode {
            self.sync_tray();
        }
        // Try to reconnect saved wireless devices once at startup.
        self.try_reconnect_history(cx);
    }

    fn start_ui_loop(&mut self, cx: &mut Context<Self>) {
        let rx = self.ui_rx.take();
        cx.spawn(async move |this, cx| {
            let mut rx = rx;
            loop {
                let mut messages = Vec::new();
                if let Some(receiver) = rx.as_mut() {
                    while let Ok(message) = receiver.try_recv() {
                        messages.push(message);
                    }
                }
                let Some(entity) = this.upgrade() else {
                    break;
                };
                entity.update(cx, |view, cx| {
                    if !messages.is_empty() {
                        view.handle_messages(messages, cx);
                    }
                    view.timer_tick(cx);
                });
                cx.background_executor()
                    .timer(Duration::from_millis(40))
                    .await;
            }
        })
        .detach();
    }

    /// Runs timers and background bookkeeping independently of window
    /// rendering. Called every 40 ms by the UI loop so polling, reconnect,
    /// update checks and single-instance activation keep working while the
    /// window is idle, unfocused or minimized.
    pub fn timer_tick(&mut self, cx: &mut Context<Self>) {
        if self
            .single_instance
            .as_ref()
            .is_some_and(|instance| instance.take_activation())
        {
            self.present_window(cx);
        }
        if self.config_dirty
            && self
                .config_change_at
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(250))
        {
            self.persist_config();
        }
        if self.window_bounds_dirty
            && self
                .window_bounds_change_at
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(350))
        {
            self.persist_window_geometry(cx);
            self.window_bounds_dirty = false;
            self.window_bounds_change_at = None;
        }
        if self.log_copied
            && self
                .log_copied_at
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(1500))
        {
            self.log_copied = false;
            self.log_copied_at = None;
            cx.notify();
        }
        if let Some(at) = self.pending_restart_at
            && Instant::now() >= at
        {
            self.pending_restart_at = None;
            self.persist_config();
            self.persist_window_geometry(cx);
            let program = self.pending_restart_program.take();
            match crate::restart_process(program.as_deref()) {
                Ok(()) => cx.quit(),
                Err(error) => {
                    self.show_alert(
                        self.tr("alerts.updateInstallFailedTitle"),
                        self.trf("alerts.updateInstallFailedMsg", &[("error", &error)]),
                        "error",
                    );
                    cx.notify();
                }
            }
            return;
        }

        // Paused discovery only while the window is hidden/minimized and there
        // is no background mode, notifications or running session; an
        // unfocused but visible window keeps polling.
        let should_poll = self.window_visible
            || self.background_mode
            || self.notifications_enabled
            || !self.running_devices.is_empty();
        if should_poll && self.last_poll.elapsed() >= Duration::from_secs(5) {
            self.last_poll = Instant::now();
            if !self.is_refreshing && self.auto_refresh_generation.is_none() {
                // Polling must not flip the manual refresh button into its
                // "Syncing…" state every five seconds.
                self.refresh_devices(cx, false, true);
            }
        }
        let waiting_pairing = self.window_visible
            && self
                .pairing_target
                .as_ref()
                .is_some_and(|target| !target.service.contains("_adb-tls-pairing"));
        if waiting_pairing
            && self.last_pair_poll.elapsed() >= Duration::from_secs(2)
            && !self.is_refreshing
            && self.auto_refresh_generation.is_none()
        {
            self.last_pair_poll = Instant::now();
            self.refresh_devices(cx, false, true);
        }
        if should_poll && self.last_reconnect.elapsed() >= Duration::from_secs(25) {
            self.last_reconnect = Instant::now();
            self.try_reconnect_history(cx);
        }
        if should_poll {
            self.ensure_device_capabilities();
            let due_devices: Vec<String> = self
                .devices
                .iter()
                .filter(|device| {
                    !self.battery_in_flight.contains(*device)
                        && self
                            .battery_last_polled
                            .get(*device)
                            .is_none_or(|at| at.elapsed() >= Duration::from_secs(15))
                })
                .cloned()
                .collect();
            if !due_devices.is_empty() {
                let path = self.custom_path();
                for device in due_devices {
                    self.battery_last_polled
                        .insert(device.clone(), Instant::now());
                    self.battery_in_flight.insert(device.clone());
                    let tx = self.ui_tx.clone();
                    let rt = self.rt.clone();
                    let path = path.clone();
                    rt.spawn(async move {
                        let info = devices::get_battery_info(device.clone(), path).await;
                        let _ = tx.send(UiMessage::Battery { device, info });
                    });
                }
            }
        }
        if self.scrcpy_checked_once
            && !self.is_downloading
            && self
                .scrcpy_update_retry_at
                .is_some_and(|at| Instant::now() >= at)
        {
            self.scrcpy_update_retry_at = None;
            self.check_scrcpy_update(true, cx);
        }
        if !self.app_update_checking
            && !self.is_updating_app
            && self.last_update_check.elapsed() >= Duration::from_secs(6 * 60 * 60)
        {
            self.check_app_update(cx, true);
        }
    }

    /// Keeps the virtual-display sliders in sync when the dimensions change
    /// from the quick presets or another control.
    fn sync_vd_sliders(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let width = self.config.vd_width.unwrap_or(1920).clamp(480, 3840) as f32;
        let height = self.config.vd_height.unwrap_or(1080).clamp(360, 2160) as f32;
        let dpi = self.config.vd_dpi.unwrap_or(420).clamp(120, 640) as f32;
        let max_zoom = ((self
            .active_camera_zoom_max()
            .unwrap_or(10.0)
            .clamp(1.0, 10.0)
            * 10.0)
            .floor()
            / 10.0)
            .max(1.0);
        if (self.zoom_slider.read(cx).max_value() - max_zoom).abs() > 0.01 {
            self.zoom_slider.update(cx, |slider, cx| {
                slider.set_max(max_zoom, window, cx);
                slider.set_value(
                    self.config.camera_zoom.unwrap_or(1.0).clamp(1.0, max_zoom),
                    window,
                    cx,
                );
            });
        }
        let zoom = self.config.camera_zoom.unwrap_or(1.0).clamp(1.0, max_zoom);
        for (slider, target) in [
            (&self.vd_width_slider, width),
            (&self.vd_height_slider, height),
            (&self.vd_dpi_slider, dpi),
            (&self.zoom_slider, zoom),
        ] {
            let current = match slider.read(cx).value() {
                SliderValue::Single(value) => value,
                _ => continue,
            };
            if (current - target).abs() > 0.01 {
                slider.update(cx, |state, cx| state.set_value(target, window, cx));
            }
        }
    }

    /// Keeps each config combobox's options and selected value in sync with
    /// the current locale, config and dynamic lists (cameras/render drivers).
    fn sync_combos(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.sync_language_combo(window, cx);
        for field in SelectField::ALL {
            let stored = combos::value_for(self, field);
            let mut options = combos::options_for(self, field);
            let mut selected = stored.clone();
            if !options.iter().any(|(value, _)| value == &stored) {
                let keep_fallback = match field {
                    SelectField::VdPreset => stored == "custom",
                    SelectField::CameraId => self.active_camera_caps().is_none(),
                    SelectField::Renderer => {
                        !self.scrcpy_checked_once
                            && validate::render_driver(Some(stored.as_str())).is_ok()
                    }
                    SelectField::Fps => {
                        !(self.config.session_mode == "camera"
                            && self.active_camera_fps().is_some())
                            && !stored.is_empty()
                            && stored
                                .parse::<u32>()
                                .ok()
                                .is_some_and(|value| validate::fps(Some(value)).is_ok())
                    }
                    SelectField::CameraAspect => {
                        validate::camera_aspect_ratio(Some(stored.as_str())).is_ok()
                    }
                    SelectField::MicBitrate => stored
                        .parse::<u32>()
                        .ok()
                        .is_some_and(|value| validate::mic_bitrate(Some(value)).is_ok()),
                    _ => false,
                };
                if keep_fallback {
                    options.push((stored.clone(), combos::fallback_label(self, field, &stored)));
                } else if let Some((value, _)) = options.first().cloned() {
                    // The stored preference is unsupported right now. Show the
                    // first valid option without overwriting the preference;
                    // `effective_config` strips it for the start request and
                    // switching devices restores it when supported again.
                    selected = value;
                } else {
                    options.push((stored.clone(), combos::fallback_label(self, field, &stored)));
                }
            }
            let signature = format!("{}|{}|{:?}", self.i18n.locale().code(), selected, options);
            if self.combos.binding(field).signature() == signature {
                continue;
            }
            let state = self.combos.binding(field).state.clone();
            let choices: Vec<SelectChoice> = options
                .into_iter()
                .map(|(value, label)| SelectChoice::new(value, label))
                .collect();
            state.update(cx, |combo, cx| {
                combo.set_items(SearchableVec::new(choices), window, cx);
                combo.set_selected_values(std::slice::from_ref(&selected), window, cx);
            });
            self.combos.binding_mut(field).set_signature(signature);
        }
    }

    fn sync_language_combo(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.i18n.locale().code().to_string();
        let options = self.available_locales();
        let labels = options
            .iter()
            .map(|(_, label)| label.as_str())
            .collect::<Vec<_>>()
            .join("\u{1f}");
        let signature = format!("{current}|{labels}");
        if self.combos.language.signature() == signature {
            return;
        }
        let choices: Vec<SelectChoice> = options
            .into_iter()
            .map(|(locale, label)| SelectChoice::new(locale.code(), label))
            .collect();
        let state = self.combos.language.state.clone();
        state.update(cx, |combo, cx| {
            combo.set_items(SearchableVec::new(choices), window, cx);
            combo.set_selected_values(std::slice::from_ref(&current), window, cx);
        });
        self.combos.language.set_signature(signature);
    }

    pub fn tick(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.window_active = window.is_window_active();
        self.window_visible = window.is_visible();
        self.sync_vd_sliders(window, cx);
        if self.combos_dirty {
            self.sync_combos(window, cx);
            self.combos_dirty = false;
        }
        self.sync_modal_focus(window, cx);
        self.sync_about_focus(window, cx);
        if self.clear_terminal_input {
            self.clear_terminal_input = false;
            self.terminal_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_modal_code {
            self.clear_modal_code = false;
            self.modal_code_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_pair_code_input {
            self.clear_pair_code_input = false;
            self.pair_code_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
        if self.clear_test_lab_type_input {
            self.clear_test_lab_type_input = false;
            self.test_lab
                .type_input
                .update(cx, |input, cx| input.set_value("", window, cx));
        }

        // Follow the console tail only while the user is near the bottom, and
        // drive the 2 s "live" pulse.
        let max_scroll = self.log_scroll.max_offset().y;
        let offset = self.log_scroll.offset().y;
        self.log_stick = max_scroll + offset <= px(48.);
        let latest_log = self.logs.logs().last().map(|entry| entry.id).unwrap_or(0);
        if latest_log != self.last_log_id {
            if latest_log > self.last_log_id {
                self.log_live_until = Some(Instant::now() + Duration::from_secs(2));
                if self.log_stick {
                    self.log_scroll.scroll_to_bottom();
                }
            }
            self.last_log_id = latest_log;
        }
        if let Some(until) = self.log_live_until {
            if Instant::now() < until {
                window.request_animation_frame();
            } else {
                self.log_live_until = None;
            }
        }
        if self.log_copied {
            window.request_animation_frame();
        }
        if self.config_dirty {
            // Fallback animation while the debounced save is pending; the UI
            // loop also persists it independently of rendering.
            window.request_animation_frame();
        }
        if self.window_bounds_dirty {
            window.request_animation_frame();
            if self
                .window_bounds_change_at
                .is_some_and(|at| at.elapsed() >= Duration::from_millis(350))
            {
                crate::save_main_window_geometry(&self.store, window);
                self.window_bounds_dirty = false;
                self.window_bounds_change_at = None;
            }
        }
        if self.is_downloading {
            window.request_animation_frame();
        }
    }

    pub fn logs_are_live(&self) -> bool {
        self.log_live_until
            .is_some_and(|until| Instant::now() < until)
    }

    pub fn active_modal(&self) -> Option<ModalKind> {
        // Matches overlay render order in views/overlays.rs:
        // settings, onboarding, pairing, test lab, about, alert.
        if self.alert.open {
            Some(ModalKind::Alert)
        } else if self.show_about {
            Some(ModalKind::About)
        } else if self.test_lab.open {
            Some(ModalKind::TestLab)
        } else if self.pairing_target.is_some() {
            Some(ModalKind::Pairing)
        } else if self.onboarding_open {
            Some(ModalKind::Onboarding)
        } else {
            None
        }
    }

    pub fn modal_focus_handle(&self, kind: ModalKind) -> &FocusHandle {
        self.modals.handle(kind)
    }

    pub fn settings_focus_handle(&self) -> &FocusHandle {
        &self.settings_focus
    }

    /// The element that receives initial focus for a modal, mirroring the
    /// legacy `[data-autofocus]` primary actions.
    fn modal_initial_focus(&self, kind: ModalKind) -> Option<&FocusHandle> {
        match kind {
            ModalKind::Alert if self.alert.open && self.alert.progress.is_none() => {
                Some(&self.alert_action_focus)
            }
            ModalKind::About if self.is_updating_app => Some(&self.about_update_cancel_focus),
            ModalKind::About if self.pending_restart_at.is_some() || self.app_update_checking => {
                Some(self.modals.handle(ModalKind::About))
            }
            ModalKind::About if self.app_update.is_some() => Some(&self.about_update_action_focus),
            ModalKind::About => Some(&self.about_action_focus),
            ModalKind::Onboarding => Some(&self.onboarding_action_focus),
            _ => None,
        }
    }

    fn desired_about_focus(&self) -> AboutFocusTarget {
        if !self.show_about {
            AboutFocusTarget::None
        } else if self.is_updating_app {
            AboutFocusTarget::CancelUpdate
        } else if self.pending_restart_at.is_some() || self.app_update_checking {
            AboutFocusTarget::Modal
        } else if self.app_update.is_some() {
            AboutFocusTarget::UpdateAction
        } else {
            AboutFocusTarget::AboutAction
        }
    }

    fn sync_about_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.show_about {
            self.about_focus_target = AboutFocusTarget::None;
            self.about_update_notes_expanded = false;
            return;
        }
        if self.active_modal() != Some(ModalKind::About) {
            // Leave the focus transition pending while an alert covers About.
            return;
        }
        let target = self.desired_about_focus();
        if target == self.about_focus_target {
            return;
        }
        self.about_focus_target = target;
        let handle = match target {
            AboutFocusTarget::AboutAction => self.about_action_focus.clone(),
            AboutFocusTarget::UpdateAction => self.about_update_action_focus.clone(),
            AboutFocusTarget::CancelUpdate => self.about_update_cancel_focus.clone(),
            AboutFocusTarget::Modal => self.modals.handle(ModalKind::About).clone(),
            AboutFocusTarget::None => return,
        };
        handle.focus(window, cx);
    }

    /// Moves focus into a newly opened modal (with the focus trap container
    /// or the pairing code input), and restores the previous control when the
    /// modal closes.
    fn sync_modal_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let current = self.active_modal();
        if current != self.active_modal {
            match (self.active_modal, current) {
                (None, Some(kind)) => {
                    self.focus_before_modal = window.focused(cx);
                    let handle = self
                        .modal_initial_focus(kind)
                        .cloned()
                        .unwrap_or_else(|| self.modals.handle(kind).clone());
                    handle.focus(window, cx);
                }
                (Some(_), None) => {
                    let restore = self
                        .focus_before_modal
                        .take()
                        .unwrap_or_else(|| self.focus_handle.clone());
                    restore.focus(window, cx);
                }
                (Some(_), Some(kind)) => {
                    let handle = self
                        .modal_initial_focus(kind)
                        .cloned()
                        .unwrap_or_else(|| self.modals.handle(kind).clone());
                    handle.focus(window, cx);
                }
                _ => {}
            }
            self.active_modal = current;
        }
        let pairing_ready = self
            .pairing_target
            .as_ref()
            .is_some_and(|target| target.service.contains("_adb-tls-pairing"));
        if current == Some(ModalKind::Pairing) && pairing_ready {
            if !self.pairing_input_focused {
                let handle = self.modal_code_input.read(cx).focus_handle(cx);
                handle.focus(window, cx);
                self.pairing_input_focused = true;
            }
        } else {
            self.pairing_input_focused = false;
        }
    }

    // ── Persistence ──────────────────────────────────────────────────────
    pub(crate) fn mark_config_dirty(&mut self) {
        self.config_dirty = true;
        self.config_change_at = Some(Instant::now());
        self.combos_dirty = true;
    }

    pub fn persist_config(&mut self) {
        self.config_dirty = false;
        self.config_change_at = None;
        let mut persisted = self.config.clone();
        persisted.background_color = Some(validate::normalize_background_color(
            persisted.background_color.as_deref(),
        ));
        persisted.vd_name = Some(validate::normalize_virtual_display_name(
            persisted.vd_name.as_deref(),
        ));
        if let Ok(value) = serde_json::to_string(&persisted) {
            self.store.set(CONFIG_KEY, &value);
        }
        self.state.set_active_device(
            if !self.active_device.is_empty() && self.running_devices.contains(&self.active_device)
            {
                Some(self.active_device.clone())
            } else {
                None
            },
        );
    }

    pub(crate) fn persist_window_geometry(&self, cx: &mut Context<Self>) {
        if let Some(handle) = self.window_handle {
            let store = self.store.clone();
            let _ = handle.update(cx, |_, window, _| {
                crate::save_main_window_geometry(store.as_ref(), window);
            });
        }
    }

    pub fn persist_window_positions(&self) {
        if let Ok(value) = serde_json::to_string(&self.window_positions) {
            self.store.set(WINDOW_POSITIONS_KEY, &value);
        }
    }

    fn persist_history(&self) {
        if let Ok(value) = serde_json::to_string(&self.history_devices) {
            self.store.set(HISTORY_KEY, &value);
        }
    }

    pub fn update_config(&mut self, patch: impl FnOnce(&mut ScrcpyConfig)) {
        patch(&mut self.config);
        self.mark_config_dirty();
        self.state.set_active_device(
            if !self.active_device.is_empty() && self.running_devices.contains(&self.active_device)
            {
                Some(self.active_device.clone())
            } else {
                None
            },
        );
    }

    /// True when the tray is enabled and currently registered, so closing the
    /// window can safely hide it to the tray instead of quitting.
    pub fn background_active(&self) -> bool {
        self.background_mode && self.tray.is_visible()
    }

    /// Brings the main window back from the tray (including unminimizing it
    /// and restoring its taskbar entry) and focuses it.
    pub fn present_window(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.window_handle {
            let _ = handle.update(cx, |_, window, _| {
                window.activate_window();
            });
        }
        #[cfg(target_os = "linux")]
        openscrcpy_platform::main_window::restore(std::process::id());
        cx.activate(true);
    }

    /// Handles the custom title bar close button: hides the window to the tray
    /// (removing it from the taskbar) when background mode is enabled,
    /// otherwise persists state and closes.
    pub fn request_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.background_active() {
            crate::save_main_window_geometry(&self.store, window);
            window.minimize_window();
            #[cfg(target_os = "linux")]
            openscrcpy_platform::main_window::hide(std::process::id());
            return;
        }
        self.persist_config();
        crate::save_main_window_geometry(&self.store, window);
        window.remove_window();
        cx.quit();
    }

    pub fn set_color_mode(&mut self, mode: ColorMode, cx: &mut Context<Self>) {
        self.color_mode = mode;
        self.store.set(COLOR_MODE_KEY, mode.code());
        theme::apply_color_mode(mode, cx);
        cx.refresh_windows();
        cx.notify();
    }

    pub fn set_locale(&mut self, locale: Locale, window: &mut Window, cx: &mut Context<Self>) {
        self.i18n.set_locale(locale);
        self.store.set(LOCALE_KEY, locale.code());
        gpui_kit::base::LayoutDirection::from_locale(locale.code()).set_global(cx);
        // Input placeholders are owned by the GPUI input state, so refresh
        // them explicitly when the locale changes.
        let terminal_placeholder = self.tr("logPanel.terminalPlaceholder");
        let filter_placeholder = self.tr("common.search");
        let ip_placeholder = self.tr("sidebar.ipPlaceholder");
        let port_placeholder = self.tr("sidebar.ipPortPlaceholder");
        let code_placeholder = self.tr("sidebar.pairingCodePlaceholder");
        self.terminal_input.update(cx, |input, cx| {
            input.set_placeholder(terminal_placeholder, window, cx)
        });
        self.log_filter_input.update(cx, |input, cx| {
            input.set_placeholder(filter_placeholder, window, cx)
        });
        self.connect_ip_input.update(cx, |input, cx| {
            input.set_placeholder(ip_placeholder, window, cx)
        });
        self.pair_ip_input.update(cx, |input, cx| {
            input.set_placeholder(port_placeholder.clone(), window, cx)
        });
        self.pair_code_input.update(cx, |input, cx| {
            input.set_placeholder(code_placeholder.clone(), window, cx)
        });
        self.modal_code_input.update(cx, |input, cx| {
            input.set_placeholder(code_placeholder, window, cx)
        });
        self.test_lab.refresh_placeholders(&self.i18n, window, cx);
        self.combos_dirty = true;
        if self.background_mode {
            self.sync_tray();
        }
        cx.refresh_windows();
        cx.notify();
    }

    pub fn available_locales(&self) -> Vec<(Locale, String)> {
        Locale::ALL
            .iter()
            .map(|locale| (*locale, self.tr(&format!("languages.{}", locale.code()))))
            .collect()
    }

    // ── Notifications ────────────────────────────────────────────────────
    fn notify(&mut self, notification: CoreNotification, device: &str) {
        let ctx = NotifyContext {
            enabled: self.notifications_enabled,
            in_background: !self.window_active,
            now_ms: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0),
        };
        let label = self.friendly_name(device);
        self.notifications
            .notify_labeled(notification, device, &label, "", &self.i18n, ctx);
    }

    pub fn set_notifications_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if !enabled {
            self.notifications_enabled = false;
            self.store.set(NOTIFICATIONS_KEY, "false");
            cx.notify();
            return;
        }
        let granted = self.notifications.ensure_permission();
        if !granted {
            self.notifications_enabled = false;
            self.store.set(NOTIFICATIONS_KEY, "false");
            self.show_alert(
                self.tr("alerts.notificationsDeniedTitle"),
                self.tr("alerts.notificationsDeniedMsg"),
                "warning",
            );
            cx.notify();
            return;
        }
        self.notifications_enabled = true;
        self.store.set(NOTIFICATIONS_KEY, "true");
        self.notify(CoreNotification::Enabled, "");
        cx.notify();
    }

    // ── Alerts ───────────────────────────────────────────────────────────
    pub fn show_alert(&mut self, title: String, message: String, kind: &str) {
        // Queue alerts triggered while an app update installs so they do not
        // interrupt the inline progress surface; they reappear when it ends.
        if self.is_updating_app {
            self.queued_alert = Some((title, message, kind.to_string()));
            return;
        }
        self.alert = AlertState {
            open: true,
            title,
            message,
            kind: kind.to_string(),
            ..AlertState::default()
        };
    }

    pub fn close_alert(&mut self) {
        self.alert = AlertState::default();
    }

    pub fn close_settings_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.show_settings_menu {
            self.show_settings_menu = false;
            self.settings_button_focus.focus(window, cx);
            cx.notify();
        }
    }

    pub fn close_pairing_modal(&mut self, cx: &mut Context<Self>) {
        if self.modal_submitting {
            return;
        }
        self.pairing_target = None;
        self.modal_pair_request = None;
        self.pair_request_generation = self.pair_request_generation.wrapping_add(1);
        self.modal_submitting = false;
        self.clear_modal_code_error();
        self.clear_modal_code = true;
        cx.notify();
    }

    fn clear_modal_code_error(&mut self) {
        self.modal_code_error = false;
        self.modal_code_error_message = None;
    }

    fn set_modal_code_error(&mut self, message: String) {
        self.modal_code_error = true;
        self.modal_code_error_message = Some(message);
    }

    /// Opens an allowlisted external URL and surfaces failures in an alert
    /// instead of silently dropping them.
    pub fn open_external_link(&mut self, url: &str, cx: &mut Context<Self>) {
        if let Err(error) = binaries::open_external_url(url) {
            let message = self.trf("logs.genericError", &[("error", &error)]);
            self.show_alert(self.tr("common.kindError"), message, "error");
            cx.notify();
        }
    }

    pub fn run_alert_action(&mut self, action: AlertAction, cx: &mut Context<Self>) {
        self.close_alert();
        match action {
            AlertAction::StartSession => self.perform_start(cx),
            AlertAction::UpdateScrcpy => self.run_update_scrcpy(cx),
        }
        cx.notify();
    }

    // ── Background mode and tray ─────────────────────────────────────────
    pub fn sync_tray(&mut self) {
        let labels = TrayLabels {
            show: self.tr("tray.show"),
            quit: self.tr("tray.quit"),
        };
        if self.background_mode {
            match self.tray.configure(true, &labels, self.tray_tx.clone()) {
                Ok(()) => self.state.set_background_mode(true),
                Err(error) => {
                    self.background_mode = false;
                    self.state.set_background_mode(false);
                    self.store.set(BACKGROUND_MODE_KEY, "false");
                    let message = self.trf("logs.backgroundModeFailed", &[("error", &error)]);
                    self.logs
                        .add(message, Some(openscrcpy_core::logs::LogLevel::Err));
                    self.show_alert(
                        self.tr("alerts.backgroundUnavailableTitle"),
                        self.tr("alerts.backgroundUnavailableMsg"),
                        "error",
                    );
                }
            }
        }
    }

    pub fn set_background_mode(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if !enabled {
            self.background_mode = false;
            self.state.set_background_mode(false);
            self.store.set(BACKGROUND_MODE_KEY, "false");
            let labels = TrayLabels {
                show: String::new(),
                quit: String::new(),
            };
            if let Err(error) = self.tray.configure(false, &labels, self.tray_tx.clone()) {
                self.logs.add(
                    self.trf("logs.backgroundModeFailed", &[("error", &error)]),
                    Some(openscrcpy_core::logs::LogLevel::Err),
                );
            }
            cx.notify();
            return;
        }
        let labels = TrayLabels {
            show: self.tr("tray.show"),
            quit: self.tr("tray.quit"),
        };
        match self.tray.configure(true, &labels, self.tray_tx.clone()) {
            Ok(()) => {
                self.background_mode = true;
                self.state.set_background_mode(true);
                self.store.set(BACKGROUND_MODE_KEY, "true");
            }
            Err(error) => {
                self.background_mode = false;
                self.state.set_background_mode(false);
                self.store.set(BACKGROUND_MODE_KEY, "false");
                self.logs.add(
                    self.trf("logs.backgroundModeFailed", &[("error", &error)]),
                    Some(openscrcpy_core::logs::LogLevel::Err),
                );
                self.show_alert(
                    self.tr("alerts.backgroundUnavailableTitle"),
                    self.tr("alerts.backgroundUnavailableMsg"),
                    "error",
                );
            }
        }
        cx.notify();
    }

    pub fn handle_tray_event(&mut self, event: TrayEvent, cx: &mut Context<Self>) {
        match event {
            TrayEvent::Show => {
                self.present_window(cx);
            }
            TrayEvent::Quit => {
                self.persist_config();
                if let Some(handle) = self.window_handle {
                    let store = self.store.clone();
                    let _ = handle.update(cx, |_, window, _| {
                        crate::save_main_window_geometry(store.as_ref(), window);
                    });
                }
                cx.quit();
            }
        }
    }

    // ── Devices ──────────────────────────────────────────────────────────
    fn begin_device_request(&mut self) -> u64 {
        self.device_request_generation = self.device_request_generation.wrapping_add(1);
        self.device_request_generation
    }

    fn sync_refreshing(&mut self) {
        self.is_refreshing =
            self.manual_refresh_generation.is_some() || self.settle_generation.is_some();
    }

    pub fn refresh_devices(&mut self, cx: &mut Context<Self>, manual: bool, silent: bool) {
        // A manual/auto-settled refresh owns discovery while it is running, and
        // a manual refresh is skipped while busy instead of orphaning the busy
        // state. Non-manual polls also coalesce so a slow adb spawn cannot
        // overlap another automatic poll.
        if self.is_refreshing {
            return;
        }
        if !manual && self.auto_refresh_generation.is_some() {
            return;
        }
        let generation = self.begin_device_request();
        if manual {
            self.manual_refresh_generation = Some(generation);
            self.sync_refreshing();
        } else {
            self.auto_refresh_generation = Some(generation);
        }
        let tx = self.ui_tx.clone();
        let path = self.custom_path();
        let rt = self.rt.clone();
        rt.spawn(async move {
            let list = devices::get_devices(path.clone()).await;
            let mdns = if list.error {
                None
            } else {
                Some(devices::get_mdns_devices(path).await)
            };
            let _ = tx.send(UiMessage::Devices {
                list,
                mdns,
                manual,
                silent,
                generation,
            });
        });
        cx.notify();
    }

    /// Repeatedly refreshes discovery until two consecutive listings match
    /// (port of `refreshDevicesUntilSettled`), used after startup, connect,
    /// pair and downloads so late-registering devices are not missed.
    pub fn refresh_devices_until_settled(
        &mut self,
        cx: &mut Context<Self>,
        initial_delay: Duration,
    ) {
        if self.is_refreshing {
            return;
        }
        let generation = self.begin_device_request();
        self.settle_generation = Some(generation);
        self.sync_refreshing();
        let tx = self.ui_tx.clone();
        let path = self.custom_path();
        let rt = self.rt.clone();
        rt.spawn(async move {
            if !initial_delay.is_zero() {
                tokio::time::sleep(initial_delay).await;
            }
            let mut previous: Option<String> = None;
            for attempt in 0..=8 {
                let list = devices::get_devices(path.clone()).await;
                let mdns = if list.error {
                    None
                } else {
                    Some(devices::get_mdns_devices(path.clone()).await)
                };
                let filtered_mdns: Vec<_> = mdns
                    .as_ref()
                    .map(|result| {
                        result
                            .services
                            .iter()
                            .filter(|service| {
                                service.service.contains("_adb-tls-connect")
                                    || service.service.contains("_adb-tls-pairing")
                            })
                            .cloned()
                            .collect::<Vec<_>>()
                    })
                    .unwrap_or_default();
                let snapshot = format!("{:?}|{:?}", list.devices, filtered_mdns);
                let _ = tx.send(UiMessage::Devices {
                    list,
                    mdns,
                    manual: false,
                    silent: true,
                    generation,
                });
                if previous.as_deref() == Some(snapshot.as_str()) || attempt == 8 {
                    break;
                }
                previous = Some(snapshot);
                tokio::time::sleep(Duration::from_secs(2)).await;
            }
            let _ = tx.send(UiMessage::RefreshSettled { generation });
        });
        cx.notify();
    }

    pub fn custom_path(&self) -> Option<String> {
        self.config.scrcpy_path.clone()
    }

    /// Explicit user selection from the device list: cancels any pending
    /// automatic Wi-Fi selection so a later poll cannot undo the choice.
    pub fn select_device(&mut self, device: String, cx: &mut Context<Self>) {
        self.pending_wireless_device = None;
        self.set_active_device(device, cx);
    }

    pub fn set_active_device(&mut self, device: String, cx: &mut Context<Self>) {
        if !self.devices.contains(&device) && !device.is_empty() {
            return;
        }
        self.active_device = device.clone();
        if !device.is_empty() {
            self.config.device = device.clone();
            self.mark_config_dirty();
        }
        self.state.set_active_device(
            if !device.is_empty() && self.running_devices.contains(&device) {
                Some(device)
            } else {
                None
            },
        );
        if !self.active_device.is_empty() {
            self.ensure_device_capabilities();
        }
        self.reconcile_with_capabilities(cx);
        self.sync_test_lab_device(cx);
        self.combos_dirty = true;
        cx.notify();
    }

    pub(crate) fn handle_devices(
        &mut self,
        list: DeviceListResult,
        mdns: Option<MdnsDevicesResult>,
        manual: bool,
        silent: bool,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        // Clear a manual refresh even when its response was superseded, so the
        // refresh button and polling can never get stuck in "Syncing…".
        if manual && self.manual_refresh_generation == Some(generation) {
            self.manual_refresh_generation = None;
            self.sync_refreshing();
        }
        if !manual && self.auto_refresh_generation == Some(generation) {
            self.auto_refresh_generation = None;
        }
        // Ignore responses from superseded requests so a slow poll cannot
        // overwrite a newer manual refresh or connection result.
        if generation != self.device_request_generation {
            return;
        }
        if !list.error {
            let new_devices = list.devices.clone();
            self.device_models = list
                .device_models
                .iter()
                .map(|(serial, model)| (serial.clone(), model.clone()))
                .collect();
            let added: Vec<String> = new_devices
                .iter()
                .filter(|d| !self.prev_devices.contains(d))
                .cloned()
                .collect();
            let removed: Vec<String> = self
                .prev_devices
                .iter()
                .filter(|d| !new_devices.contains(d))
                .cloned()
                .collect();
            for device in &added {
                let line = self.trf("logs.newDeviceDiscovered", &[("device", device)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Ok));
            }
            let mut handoff = self.wireless_handoff.take();
            if handoff
                .as_ref()
                .is_some_and(|(_, _, at)| at.elapsed() >= Duration::from_secs(120))
            {
                handoff = None;
            }
            let mut handoff_removed: Option<String> = None;
            for device in &removed {
                let switching = self.wireless_switching.as_deref() == Some(device.as_str());
                if let Some((old_serial, ip, _)) = &handoff
                    && old_serial == device
                {
                    // The USB serial vanishes right after switching adbd to
                    // TCP mode; that is expected, not a disconnect error.
                    let line = self.trf("logs.wirelessUsbEnded", &[("device", device), ("ip", ip)]);
                    self.logs
                        .add(line, Some(openscrcpy_core::logs::LogLevel::System));
                    handoff_removed = Some(device.clone());
                    handoff = None;
                } else if switching {
                    // The USB serial disappears during `adb tcpip` before the
                    // async wireless handoff result reaches the UI; suppress
                    // the false disconnect and its notification.
                    self.wireless_switching = None;
                    handoff_removed = Some(device.clone());
                } else {
                    let line = self.trf("logs.deviceDisconnected", &[("device", device)]);
                    self.logs
                        .add(line, Some(openscrcpy_core::logs::LogLevel::System));
                }
            }
            self.wireless_handoff = handoff;
            if self.has_device_baseline {
                for device in &added {
                    self.notify(CoreNotification::DeviceAdded, device);
                }
                for device in &removed {
                    if handoff_removed.as_deref() == Some(device.as_str()) {
                        continue;
                    }
                    self.notify(CoreNotification::DeviceRemoved, device);
                }
            } else {
                self.has_device_baseline = true;
            }
            self.devices = new_devices.clone();
            self.unavailable_devices = list.unavailable.clone();
            self.prev_devices = new_devices.clone();
            let current: HashSet<&String> = new_devices.iter().collect();
            self.device_batteries
                .retain(|serial, _| current.contains(serial));
            self.battery_last_polled
                .retain(|serial, _| current.contains(serial));
            self.device_capabilities
                .retain(|serial, _| current.contains(serial));
            self.capabilities_in_flight
                .retain(|serial| current.contains(serial));
            self.capabilities_next_at
                .retain(|serial, _| current.contains(serial));
            self.capabilities_attempts
                .retain(|serial, _| current.contains(serial));
            if !removed.is_empty() {
                // Invalidate any in-flight probe for a removed/reconnected
                // serial (otherwise a stale result could apply to the new
                // device instance with the same serial).
                self.list_options_generation = self.list_options_generation.wrapping_add(1);
                self.camera_refresh_in_flight = false;
                self.capability_generation = self.capability_generation.wrapping_add(1);
                self.capabilities_in_flight.clear();
                self.capabilities_next_at.clear();
                self.capabilities_attempts.clear();
            }
            for device in &new_devices {
                self.reconnect_backoff.remove(device);
            }
            self.ensure_friendly_names(&new_devices);
            if !silent && added.is_empty() && removed.is_empty() {
                let line = self.trf(
                    "logs.discoveryActive",
                    &[("count", &new_devices.len().to_string())],
                );
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::System));
            }
            // A wireless connect/handoff should move the selection to the
            // newly connected Wi-Fi serial, even while the USB serial is
            // still listed. Keep waiting for it across polls for a short
            // window; otherwise fall back to the usual first-device selection.
            let pending = self
                .pending_wireless_device
                .clone()
                .filter(|(_, at)| at.elapsed() < Duration::from_secs(120));
            if pending.is_none() {
                self.pending_wireless_device = None;
            }
            let pending_match = pending
                .as_ref()
                .map(|(target, _)| target)
                .filter(|target| new_devices.contains(target))
                .cloned();
            if let Some(target) = pending_match {
                self.pending_wireless_device = None;
                self.set_active_device(target, cx);
            } else if !new_devices.contains(&self.active_device) {
                let next = if !self.config.device.is_empty()
                    && new_devices.contains(&self.config.device)
                {
                    self.config.device.clone()
                } else {
                    new_devices.first().cloned().unwrap_or_default()
                };
                self.set_active_device(next, cx);
            }
            self.combos_dirty = true;
        } else {
            self.camera_refresh_in_flight = false;
            self.devices.clear();
            self.unavailable_devices.clear();
            self.mdns_devices.clear();
            self.device_batteries.clear();
            self.battery_last_polled.clear();
            self.device_capabilities.clear();
            self.capabilities_in_flight.clear();
            self.capabilities_next_at.clear();
            self.capabilities_attempts.clear();
            self.capability_generation = self.capability_generation.wrapping_add(1);
            if !self.active_device.is_empty() {
                self.active_device.clear();
                self.state.set_active_device(None);
                self.combos_dirty = true;
            }
            self.list_options_generation = self.list_options_generation.wrapping_add(1);
            if !silent {
                let message = list.message.unwrap_or_else(|| "unknown error".into());
                let line = self.trf("logs.discoveryError", &[("error", &message)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
            }
        }

        if let Some(mdns) = mdns {
            if !mdns.error {
                let parsed: Vec<MdnsDevice> = mdns
                    .services
                    .into_iter()
                    .filter(|s| {
                        s.service.contains("_adb-tls-connect")
                            || s.service.contains("_adb-tls-pairing")
                    })
                    .collect();
                self.mdns_devices = parsed;
                self.pairing_target =
                    upgrade_pairing_target(self.pairing_target.take(), &self.mdns_devices);
            } else {
                if let Some(message) = mdns.message {
                    let line = self.trf("logs.genericError", &[("error", &message)]);
                    self.logs
                        .add(line, Some(openscrcpy_core::logs::LogLevel::Warn));
                }
                self.mdns_devices.clear();
            }
        }
        if !self.active_device.is_empty() {
            self.ensure_device_capabilities();
        }
        cx.notify();
    }

    fn friendly_name(&self, device: &str) -> String {
        self.device_friendly_names
            .get(device)
            .cloned()
            .or_else(|| self.device_models.get(device).cloned())
            .unwrap_or_else(|| device.to_string())
    }

    fn ensure_friendly_names(&mut self, serials: &[String]) {
        // Prune caches for disconnected devices.
        let current: HashSet<&String> = serials.iter().collect();
        self.device_friendly_names
            .retain(|serial, _| current.contains(serial));
        self.fetched_friendly_names
            .retain(|serial| current.contains(serial));
        self.friendly_name_attempts
            .retain(|serial, _| current.contains(serial));
        self.friendly_name_next_at
            .retain(|serial, _| current.contains(serial));

        for serial in serials {
            if self.fetched_friendly_names.contains(serial)
                || self.friendly_name_in_flight.contains(serial)
            {
                continue;
            }
            if self
                .friendly_name_next_at
                .get(serial)
                .is_some_and(|at| *at > Instant::now())
            {
                continue;
            }
            self.friendly_name_in_flight.insert(serial.clone());
            let is_emulator = openscrcpy_core::device_tools::is_emulator_serial(serial);
            let command = if is_emulator {
                "getprop ro.boot.qemu.avd_name; getprop ro.kernel.qemu.avd_name".to_string()
            } else {
                "getprop ro.product.marketname; getprop ro.product.manufacturer; getprop ro.product.model".to_string()
            };
            let tx = self.ui_tx.clone();
            let rt = self.rt.clone();
            let serial_owned = serial.clone();
            let path = self.custom_path();
            rt.spawn(async move {
                let res = devices::adb_shell(serial_owned.clone(), command, path).await;
                let output = if res.success { res.output } else { None };
                let _ = tx.send(UiMessage::FriendlyName {
                    serial: serial_owned,
                    output,
                    is_emulator,
                });
            });
        }
    }

    fn handle_friendly_name(&mut self, serial: String, output: Option<String>, is_emulator: bool) {
        self.friendly_name_in_flight.remove(&serial);
        if !self.devices.contains(&serial) {
            return;
        }
        let Some(output) = output else {
            self.schedule_friendly_retry(&serial, 15_000);
            return;
        };
        if is_emulator {
            let avd = output
                .split('\n')
                .map(str::trim)
                .find(|line| !line.is_empty())
                .map(str::to_string);
            let name = match avd {
                Some(avd) => format!("{} ({})", avd.replace('_', " "), serial),
                None => serial.clone(),
            };
            self.device_friendly_names.insert(serial.clone(), name);
            self.fetched_friendly_names.insert(serial.clone());
            self.friendly_name_attempts.remove(&serial);
            self.friendly_name_next_at.remove(&serial);
            return;
        }
        let lines: Vec<&str> = output.split('\n').map(str::trim).collect();
        let marketname = lines.first().copied().unwrap_or("");
        let manufacturer = lines.get(1).copied().unwrap_or("");
        let model = lines.get(2).copied().unwrap_or("");
        let name = if !marketname.is_empty() {
            marketname.to_string()
        } else if !manufacturer.is_empty()
            && !model.is_empty()
            && !model
                .to_lowercase()
                .starts_with(&manufacturer.to_lowercase())
        {
            format!("{manufacturer} {model}")
        } else {
            model.to_string()
        };
        if name.is_empty() {
            self.schedule_friendly_retry(&serial, 60_000);
        } else {
            self.device_friendly_names.insert(serial.clone(), name);
            self.fetched_friendly_names.insert(serial.clone());
            self.friendly_name_attempts.remove(&serial);
            self.friendly_name_next_at.remove(&serial);
        }
    }

    fn schedule_friendly_retry(&mut self, serial: &str, base_delay_ms: u64) {
        let attempts = self
            .friendly_name_attempts
            .get(serial)
            .copied()
            .unwrap_or(0)
            + 1;
        self.friendly_name_attempts
            .insert(serial.to_string(), attempts);
        let delay = base_delay_ms
            .saturating_mul(1u64 << (attempts - 1).min(16))
            .min(5 * 60_000);
        self.friendly_name_next_at.insert(
            serial.to_string(),
            Instant::now() + Duration::from_millis(delay),
        );
    }

    pub fn clear_history(&mut self, cx: &mut Context<Self>) {
        self.history_devices.clear();
        self.persist_history();
        cx.notify();
    }

    pub fn add_to_history(&mut self, ip: &str) {
        if !ip.contains(':') {
            return;
        }
        self.history_devices.retain(|entry| entry != ip);
        self.history_devices.insert(0, ip.to_string());
        self.history_devices.truncate(10);
        self.persist_history();
    }

    pub fn try_reconnect_history(&mut self, cx: &mut Context<Self>) {
        let rt = self.rt.clone();
        for ip in self.history_devices.clone() {
            if self.prev_devices.contains(&ip) || self.reconnect_in_flight.contains(&ip) {
                continue;
            }
            if let Some((_, next_at)) = self.reconnect_backoff.get(&ip)
                && Instant::now() < *next_at
            {
                continue;
            }
            self.reconnect_in_flight.insert(ip.clone());
            let tx = self.ui_tx.clone();
            let path = self.custom_path();
            let state = self.state.clone();
            let ip_owned = ip.clone();
            rt.spawn(async move {
                let success =
                    match devices::adb_connect(&state.events, ip_owned.clone(), path, true).await {
                        Ok(result) => result.success,
                        Err(_) => false,
                    };
                let _ = tx.send(UiMessage::Reconnect {
                    ip: ip_owned,
                    success,
                });
            });
        }
        let _ = cx;
    }

    fn format_connection_failure(
        &self,
        summary_key: &str,
        message: &str,
        kind: ConnectionFailureKind,
    ) -> String {
        let detail = if message.trim().is_empty() {
            "-"
        } else {
            message.trim()
        };
        let summary = self.trf(summary_key, &[("message", detail)]);
        format!("{summary}\n{}", self.tr(kind.hint_key()))
    }

    fn log_connection_failure_tip(&mut self, kind: ConnectionFailureKind) {
        if let Some(key) = kind.log_tip_key() {
            self.logs
                .add(self.tr(key), Some(openscrcpy_core::logs::LogLevel::System));
        }
    }

    pub fn connect_device(&mut self, ip: String, cx: &mut Context<Self>) {
        let ip = ip.trim().to_string();
        if ip.is_empty() || self.connecting {
            return;
        }
        let target = connect_target(&ip);
        if validate::adb_address(&target).is_err() {
            self.connect_error = Some(self.tr("sidebar.invalidAddress"));
            cx.notify();
            return;
        }
        self.connecting = true;
        self.connect_error = None;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        let path = self.custom_path();
        let target_owned = target.clone();
        rt.spawn(async move {
            let mut res =
                devices::adb_connect(&state.events, target_owned.clone(), path.clone(), false)
                    .await;
            let mut retry = false;
            if let Ok(result) = &res
                && !result.success
                && result.message.as_deref().is_some_and(|m| {
                    let lower = m.to_lowercase();
                    lower.contains("failed to connect")
                        || lower.contains("cannot connect")
                        || lower.contains("timed out")
                        || lower.contains("timeout")
                        || lower.contains("refused")
                })
            {
                retry = true;
            }
            let retried = retry;
            if retry {
                let disconnect = format!("adb disconnect {}", target_owned);
                let _ = devices::run_terminal_command(None, disconnect, path.clone()).await;
                tokio::time::sleep(Duration::from_millis(500)).await;
                res = devices::adb_connect(&state.events, target_owned.clone(), path, false).await;
            }
            let _ = tx.send(UiMessage::AdbConnect {
                ip: target_owned,
                result: res,
                retried,
            });
        });
        cx.notify();
    }

    fn handle_adb_connect(
        &mut self,
        ip: String,
        result: Result<CommandResult, String>,
        retried: bool,
        cx: &mut Context<Self>,
    ) {
        self.connecting = false;
        if retried {
            self.logs.add(
                self.tr("logs.connectionFailedRetrying"),
                Some(openscrcpy_core::logs::LogLevel::Warn),
            );
        }
        match result {
            Ok(res) if res.success => {
                self.connect_error = None;
                let line = self.trf("logs.connectedSuccessfully", &[("ip", &ip)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Ok));
                self.add_to_history(&ip);
                self.pending_wireless_device = Some((ip.clone(), Instant::now()));
                self.refresh_devices_until_settled(cx, Duration::from_secs(1));
            }
            Ok(res) => {
                let message = res.message.unwrap_or_default();
                let kind = classify_connection_failure(&message);
                let line = self.trf("logs.connectionFailed", &[("message", &message)]);
                self.connect_error =
                    Some(self.format_connection_failure("sidebar.connectFailed", &message, kind));
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::System));
                self.log_connection_failure_tip(kind);
            }
            Err(error) => {
                let kind = classify_connection_failure(&error);
                let line = self.trf("logs.connectionError", &[("error", &error)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
                self.connect_error =
                    Some(self.format_connection_failure("sidebar.connectFailed", &error, kind));
                self.log_connection_failure_tip(kind);
            }
        }
        cx.notify();
    }

    pub fn pair_device(&mut self, ip: String, code: String, cx: &mut Context<Self>) {
        let ip = ip.trim().to_string();
        let code = code.trim().to_string();
        if ip.is_empty() || code.is_empty() || self.pairing || self.is_refreshing {
            return;
        }
        if validate::adb_address(&ip).is_err() {
            self.pair_error = Some(self.tr("sidebar.invalidAddress"));
            cx.notify();
            return;
        }
        if validate::pairing_code(&code).is_err() {
            self.pair_error = Some(self.tr("sidebar.invalidPairingCode"));
            cx.notify();
            return;
        }
        self.pairing = true;
        self.pair_error = None;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        let path = self.custom_path();
        let ip_owned = ip.clone();
        rt.spawn(async move {
            let result = devices::adb_pair(&state.events, ip_owned.clone(), code, path).await;
            let _ = tx.send(UiMessage::AdbPair {
                ip: ip_owned,
                result,
                request_generation: 0,
            });
        });
        cx.notify();
    }

    fn handle_adb_pair(
        &mut self,
        ip: String,
        result: Result<CommandResult, String>,
        request_generation: u64,
        cx: &mut Context<Self>,
    ) {
        if request_generation != 0 {
            if self.modal_pair_request.as_ref() != Some(&(ip.clone(), request_generation)) {
                // A closed/reopened modal invalidated this request.
                return;
            }
            self.modal_pair_request = None;
        }
        let is_modal = request_generation != 0;
        if is_modal {
            self.modal_submitting = false;
        } else {
            self.pairing = false;
        }
        match result {
            Ok(res) if res.success => {
                self.pair_error = None;
                let line = self.trf("logs.successfullyPaired", &[("ip", &ip)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Ok));
                if is_modal {
                    self.pairing_target = None;
                    self.clear_modal_code = true;
                    self.clear_modal_code_error();
                } else {
                    self.clear_pair_code_input = true;
                }
                self.refresh_devices_until_settled(cx, Duration::ZERO);
            }
            Ok(res) => {
                let message = res.message.unwrap_or_default();
                let kind = classify_connection_failure(&message);
                let line = self.trf("logs.pairingFailed", &[("message", &message)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::System));
                self.log_connection_failure_tip(kind);
                let error_text =
                    self.format_connection_failure("sidebar.pairFailed", &message, kind);
                if is_modal {
                    self.set_modal_code_error(error_text);
                } else {
                    self.pair_error = Some(error_text);
                }
            }
            Err(error) => {
                let kind = classify_connection_failure(&error);
                let line = self.trf("logs.pairingError", &[("error", &error)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
                self.log_connection_failure_tip(kind);
                let error_text = self.format_connection_failure("sidebar.pairFailed", &error, kind);
                if is_modal {
                    self.set_modal_code_error(error_text);
                } else {
                    self.pair_error = Some(error_text);
                }
            }
        }
        cx.notify();
    }

    pub fn submit_pairing_modal(&mut self, code: String, cx: &mut Context<Self>) {
        if self.modal_submitting {
            return;
        }
        let Some(target) = self.pairing_target.clone() else {
            return;
        };
        if !target.service.contains("_adb-tls-pairing") {
            self.set_modal_code_error(self.tr("sidebar.pairModalNotReadyBody"));
            cx.notify();
            return;
        }
        if validate::pairing_code(&code).is_err() {
            self.set_modal_code_error(self.tr("sidebar.invalidPairingCode"));
            cx.notify();
            return;
        }
        if validate::adb_address(&target.address).is_err() {
            self.set_modal_code_error(self.tr("sidebar.invalidAddress"));
            cx.notify();
            return;
        }
        self.modal_submitting = true;
        self.clear_modal_code_error();
        self.pair_request_generation = self.pair_request_generation.wrapping_add(1);
        let request_generation = self.pair_request_generation;
        self.modal_pair_request = Some((target.address.clone(), request_generation));
        self.pair_error = None;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        let path = self.custom_path();
        let ip = target.address.clone();
        rt.spawn(async move {
            let result = devices::adb_pair(&state.events, ip.clone(), code, path).await;
            let _ = tx.send(UiMessage::AdbPair {
                ip,
                result,
                request_generation,
            });
        });
    }

    pub fn open_pairing(&mut self, device: MdnsDevice, cx: &mut Context<Self>) {
        self.pairing_target = Some(device);
        self.modal_pair_request = None;
        self.pair_request_generation = self.pair_request_generation.wrapping_add(1);
        self.clear_modal_code_error();
        self.modal_submitting = false;
        self.clear_modal_code = true;
        self.last_pair_poll = Instant::now();
        cx.notify();
    }

    pub fn kill_adb(&mut self, cx: &mut Context<Self>) {
        let refresh = !self.is_refreshing;
        let generation = if refresh {
            self.begin_device_request()
        } else {
            self.device_request_generation
        };
        let refresh_tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let _ = devices::kill_adb(&state.events, path.clone()).await;
            if !refresh {
                return;
            }
            let list = devices::get_devices(path.clone()).await;
            let mdns = if list.error {
                None
            } else {
                Some(devices::get_mdns_devices(path).await)
            };
            let _ = refresh_tx.send(UiMessage::Devices {
                list,
                mdns,
                manual: false,
                silent: false,
                generation,
            });
        });
        cx.notify();
    }

    pub fn goto_wireless(&mut self, device: String, cx: &mut Context<Self>) {
        if self.wireless_switching.is_some() {
            return;
        }
        self.wireless_switching = Some(device.clone());
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = devices::goto_wireless(&state.events, device.clone(), path).await;
            let _ = tx.send(UiMessage::Wireless(result));
        });
        cx.notify();
    }

    fn diagnose_wireless_failure(&self, message: &str) -> String {
        match classify_connection_failure(message) {
            ConnectionFailureKind::Auth => self.tr("alerts.wirelessHintAuth"),
            ConnectionFailureKind::Network => self.tr("alerts.wirelessHintConn"),
            _ => self.tr("alerts.wirelessHintGeneric"),
        }
    }

    fn handle_wireless(
        &mut self,
        result: Result<serde_json::Value, String>,
        cx: &mut Context<Self>,
    ) {
        let switched_from = self.wireless_switching.take();
        match result {
            Ok(value) => {
                if value["success"].as_bool().unwrap_or(false) {
                    let ip = value["ip"].as_str().unwrap_or("");
                    if !ip.is_empty() {
                        let target = format!("{ip}:5555");
                        self.add_to_history(&target);
                        // The platform verified the target is in `device`
                        // state before reporting success. Make it selectable
                        // and active immediately so pressing Start before the
                        // next poll cannot launch over the old USB serial.
                        if !self.devices.contains(&target) {
                            self.devices.push(target.clone());
                        }
                        if !self.prev_devices.contains(&target) {
                            self.prev_devices.push(target.clone());
                        }
                        self.pending_wireless_device = None;
                        self.set_active_device(target.clone(), cx);
                        if let Some(old_serial) = switched_from
                            && self.devices.contains(&old_serial)
                        {
                            self.wireless_handoff = Some((old_serial, target, Instant::now()));
                        }
                    }
                    self.show_alert(
                        self.tr("alerts.wirelessOkTitle"),
                        self.trf("alerts.wirelessOkMsg", &[("ip", ip)]),
                        "success",
                    );
                } else {
                    let detail = value["message"].as_str().unwrap_or("").trim().to_string();
                    let message = if detail.is_empty() {
                        self.tr("alerts.wirelessHintGeneric")
                    } else {
                        format!(
                            "{}\n\n{}: {}",
                            self.diagnose_wireless_failure(&detail),
                            self.tr("alerts.wirelessConsoleLabel"),
                            detail
                        )
                    };
                    self.show_alert(self.tr("alerts.wirelessFailTitle"), message, "warning");
                }
            }
            Err(error) => {
                let detail = error.trim().to_string();
                let message = if detail.is_empty() {
                    self.tr("alerts.wirelessHintGeneric")
                } else {
                    format!(
                        "{}\n\n{}: {}",
                        self.diagnose_wireless_failure(&detail),
                        self.tr("alerts.wirelessConsoleLabel"),
                        detail
                    )
                };
                self.show_alert(self.tr("alerts.wirelessFailTitle"), message, "warning");
            }
        }
        self.refresh_devices(cx, false, false);
        cx.notify();
    }

    // ── Files and terminal ───────────────────────────────────────────────
    pub fn handle_file_operation(&mut self, path: String, cx: &mut Context<Self>) {
        if self.active_device.is_empty() {
            self.logs.add(
                self.tr("logs.noDeviceForDragDrop"),
                Some(openscrcpy_core::logs::LogLevel::Warn),
            );
            cx.notify();
            return;
        }
        let device = self.active_device.clone();
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let custom_path = self.custom_path();
        if path.to_lowercase().ends_with(".apk") {
            let line = self.trf(
                "logs.installingApk",
                &[("device", &device), ("filePath", &path)],
            );
            self.logs
                .add(line, Some(openscrcpy_core::logs::LogLevel::System));
            rt.spawn(async move {
                let result = devices::install_apk(device, path, custom_path).await;
                let _ = tx.send(UiMessage::DeviceOp(result));
            });
        } else {
            let line = self.trf(
                "logs.pushingFile",
                &[("device", &device), ("filePath", &path)],
            );
            self.logs
                .add(line, Some(openscrcpy_core::logs::LogLevel::System));
            rt.spawn(async move {
                let result = devices::push_file(device, path, custom_path).await;
                let _ = tx.send(UiMessage::DeviceOp(result));
            });
        }
        cx.notify();
    }

    pub fn browse_files(&mut self, cx: &mut Context<Self>) {
        if self.active_device.is_empty() {
            self.logs.add(
                self.tr("logs.noDeviceForDragDrop"),
                Some(openscrcpy_core::logs::LogLevel::Warn),
            );
            cx.notify();
            return;
        }
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: Some(self.tr("common.allFiles").into()),
        });
        let entity = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await {
                let _ = entity.update(cx, |view, cx| {
                    for path in paths {
                        view.handle_file_operation(path.to_string_lossy().to_string(), cx);
                    }
                });
            }
        })
        .detach();
    }

    pub fn run_terminal_command(&mut self, command: String) {
        let lower = command.trim().to_lowercase();
        let prefix = if lower.starts_with("scrcpy") || lower.starts_with("adb") {
            ""
        } else {
            "adb "
        };
        self.logs.add(
            format!("> {prefix}{command}"),
            Some(openscrcpy_core::logs::LogLevel::System),
        );
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let device = if self.active_device.is_empty() {
            None
        } else {
            Some(self.active_device.clone())
        };
        let path = self.custom_path();
        rt.spawn(async move {
            let result = devices::run_terminal_command(device, command, path).await;
            let _ = tx.send(UiMessage::TerminalResult(result));
        });
    }

    fn handle_terminal_result(&mut self, res: CommandResult) {
        if let Some(stdout) = &res.stdout {
            for line in stdout.trim().lines().filter(|l| !l.is_empty()) {
                self.logs.add(line.to_string(), None);
            }
        }
        if let Some(stderr) = &res.stderr {
            let tag = res
                .binary
                .as_deref()
                .map(|b| b.to_uppercase())
                .unwrap_or_else(|| "ERR".to_string());
            for line in stderr.trim().lines().filter(|l| !l.is_empty()) {
                self.logs.add(format!("[{tag}] {line}"), None);
            }
        }
        if !res.success
            && let Some(message) = &res.message
        {
            let line = self.trf("logs.commandFailed", &[("error", message)]);
            self.logs
                .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
        }
    }

    pub fn list_scrcpy_options(&mut self, device: String, arg: String, cx: &mut Context<Self>) {
        if device.is_empty() {
            self.show_alert(
                self.tr("alerts.noDeviceSelectedTitle"),
                self.tr("alerts.noDeviceForListOptions"),
                "warning",
            );
            cx.notify();
            return;
        }
        let line = self.trf("logs.runningScrcpyArg", &[("arg", &arg)]);
        self.logs
            .add(line, Some(openscrcpy_core::logs::LogLevel::System));
        self.list_options_generation = self.list_options_generation.wrapping_add(1);
        let generation = self.list_options_generation;
        if arg == "--list-cameras" {
            self.camera_refresh_in_flight = true;
        }
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = binaries::list_scrcpy_options(device.clone(), arg.clone(), path).await;
            let _ = tx.send(UiMessage::ListOptions {
                device,
                arg,
                result,
                generation,
            });
        });
        cx.notify();
    }

    fn handle_list_options(
        &mut self,
        device: String,
        arg: String,
        res: CommandResult,
        generation: u64,
    ) {
        let is_latest = generation == self.list_options_generation;
        if arg == "--list-cameras" && is_latest {
            self.camera_refresh_in_flight = false;
        }
        if !is_latest || !self.devices.contains(&device) {
            return;
        }
        if !res.success {
            if let Some(message) = &res.message {
                let line = self.trf("logs.genericError", &[("error", message)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
            }
            if arg == "--list-cameras" {
                if let Some(caps) = self.device_capabilities.get_mut(&device) {
                    caps.cameras = None;
                    caps.cameras_probed = false;
                }
                self.capabilities_next_at
                    .insert(device, Instant::now() + Duration::from_secs(15));
                self.combos_dirty = true;
                self.reconcile_with_capabilities_quiet();
            }
            return;
        }
        if let Some(output) = &res.output {
            for line in output.split('\n') {
                if !line.is_empty() {
                    self.logs.add(line.to_string(), None);
                }
            }
            if arg == "--list-cameras" {
                let camera_label = self.tr("controlPanel.camera");
                if let Some(cameras) = parse_camera_list(output, &camera_label) {
                    if cameras.is_empty() {
                        self.logs.add(
                            self.tr("logs.noCamerasParsed"),
                            Some(openscrcpy_core::logs::LogLevel::Warn),
                        );
                    }
                    let entry = self.device_capabilities.entry(device.clone()).or_default();
                    entry.cameras = Some(cameras);
                    entry.cameras_probed = true;
                    self.capabilities_next_at.remove(&device);
                } else {
                    self.logs.add(
                        self.tr("logs.noCamerasParsed"),
                        Some(openscrcpy_core::logs::LogLevel::Warn),
                    );
                    if let Some(caps) = self.device_capabilities.get_mut(&device) {
                        caps.cameras = None;
                        caps.cameras_probed = false;
                    }
                    self.capabilities_next_at
                        .insert(device, Instant::now() + Duration::from_secs(15));
                }
                self.combos_dirty = true;
                self.reconcile_with_capabilities_quiet();
            }
        } else if let Some(message) = res.message {
            let line = self.trf("logs.genericError", &[("error", &message)]);
            self.logs
                .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
        }
    }

    // ── Sessions ─────────────────────────────────────────────────────────
    pub fn start_session(&mut self, cx: &mut Context<Self>) {
        if self.active_device.is_empty() {
            self.show_alert(
                self.tr("alerts.noDeviceSelectedTitle"),
                self.tr("alerts.noDeviceSelectedMessage"),
                "warning",
            );
            cx.notify();
            return;
        }
        let device = self.active_device.clone();
        if self.running_devices.contains(&device)
            && let Some(running_mode) = self.started_mode_by_device.get(&device).cloned()
            && running_mode != self.config.session_mode
        {
            let mode_key = session_mode_label_key(&running_mode);
            let new_key = session_mode_label_key(&self.config.session_mode);
            let message = self.trf(
                "alerts.sessionReplaceMsg",
                &[("mode", &self.tr(mode_key)), ("newMode", &self.tr(new_key))],
            );
            self.alert = AlertState {
                open: true,
                title: self.tr("alerts.sessionReplaceTitle"),
                message,
                kind: "warning".into(),
                action_label: Some(self.tr("alerts.sessionReplaceConfirm")),
                action: Some(AlertAction::StartSession),
                show_cancel: true,
                cancel_label: Some(self.tr("common.cancel")),
                ..AlertState::default()
            };
            cx.notify();
            return;
        }
        self.perform_start(cx);
    }

    fn perform_start(&mut self, cx: &mut Context<Self>) {
        if self.active_device.is_empty() || self.is_starting {
            return;
        }
        let device = self.active_device.clone();
        let line = self.trf("logs.initializingScrcpy", &[("device", &device)]);
        self.logs
            .add(line, Some(openscrcpy_core::logs::LogLevel::System));

        let mut config = self.effective_config();
        config.device = device.clone();
        self.started_mode_by_device
            .insert(device.clone(), config.session_mode.clone());
        let tracks_window_position =
            config.session_mode == "mirror" && !config.fullscreen.unwrap_or(false);
        if tracks_window_position
            && config.remember_window_position.unwrap_or(true)
            && let Some(pos) = self.window_positions.get(&device)
        {
            config.window_x = Some(pos.x as i32);
            config.window_y = Some(pos.y as i32);
        } else {
            config.window_x = None;
            config.window_y = None;
        }
        self.is_starting = true;
        self.stop_request_generations.remove(&device);
        self.start_request_generation = self.start_request_generation.wrapping_add(1);
        let generation = self.start_request_generation;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        rt.spawn(async move {
            let result = session::run_scrcpy(&state, config).await;
            let _ = tx.send(UiMessage::StartFinished {
                device,
                result,
                generation,
            });
        });
        cx.notify();
    }

    pub fn stop_session(&mut self, cx: &mut Context<Self>) {
        if self.active_device.is_empty() {
            return;
        }
        let device = self.active_device.clone();
        self.stop_scrcpy(device, cx);
    }

    pub fn stop_scrcpy(&mut self, device: String, cx: &mut Context<Self>) {
        let generation = {
            let entry = self
                .stop_request_generations
                .entry(device.clone())
                .or_insert(0);
            *entry = entry.wrapping_add(1);
            *entry
        };
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        rt.spawn(async move {
            let result = session::stop_scrcpy(&state, &device).await;
            let _ = tx.send(UiMessage::StopFinished {
                device,
                result,
                generation,
            });
        });
        cx.notify();
    }

    pub fn session_running(&self) -> bool {
        !self.active_device.is_empty() && self.running_devices.contains(&self.active_device)
    }

    pub fn active_audio_status(&self) -> &str {
        self.audio_status
            .get(&self.active_device)
            .map(String::as_str)
            .unwrap_or("off")
    }

    // ── Engine, downloads and updates ────────────────────────────────────
    pub fn check_scrcpy(&mut self, cx: &mut Context<Self>, custom_path: Option<String>) {
        self.scrcpy_check_generation = self.scrcpy_check_generation.wrapping_add(1);
        let generation = self.scrcpy_check_generation;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = custom_path.or_else(|| self.config.scrcpy_path.clone());
        rt.spawn(async move {
            let status = binaries::check_scrcpy(path.clone()).await;
            let capabilities = if status.found {
                Some(binaries::get_scrcpy_capabilities(path.clone()).await)
            } else {
                None
            };
            let drivers = if status.found {
                let value = binaries::get_render_drivers(path).await;
                let host_os = value["hostOs"].as_str().unwrap_or("unknown").to_string();
                let supports = value["supportsRenderDriver"].as_bool().unwrap_or(false);
                let list: Vec<RenderDriverOption> = value["supportedDrivers"]
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(|item| {
                                Some(RenderDriverOption {
                                    id: item["id"].as_str()?.to_string(),
                                    label: item["label"].as_str()?.to_string(),
                                })
                            })
                            .collect()
                    })
                    .unwrap_or_default();
                Some(RenderDriverSupport {
                    host_os,
                    supports_render_driver: supports,
                    supported_drivers: list,
                })
            } else {
                None
            };
            let _ = tx.send(UiMessage::ScrcpyChecked {
                status,
                drivers,
                capabilities,
                generation,
            });
        });
        cx.notify();
    }

    fn handle_scrcpy_checked(
        &mut self,
        status: DownloadStatus,
        drivers: Option<RenderDriverSupport>,
        capabilities: Option<Capabilities>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if generation != self.scrcpy_check_generation {
            return;
        }
        let found = status.found;
        self.scrcpy_status = status;
        self.scrcpy_checked_once = true;
        self.scrcpy_capabilities = if found {
            capabilities.unwrap_or_default()
        } else {
            Capabilities::default()
        };
        self.render_driver_support = drivers.unwrap_or(RenderDriverSupport {
            host_os: "unknown".into(),
            supports_render_driver: false,
            supported_drivers: Vec::new(),
        });
        // A binary check may follow a path change or an install: invalidate
        // per-device capability probes so they are rerun against this build.
        self.capability_generation = self.capability_generation.wrapping_add(1);
        self.device_capabilities.clear();
        self.capabilities_in_flight.clear();
        self.capabilities_next_at.clear();
        self.capabilities_attempts.clear();
        self.list_options_generation = self.list_options_generation.wrapping_add(1);
        self.camera_refresh_in_flight = false;
        self.combos_dirty = true;
        if !found && !self.onboarding_done {
            self.onboarding_open = true;
        }
        if found {
            self.check_scrcpy_update(true, cx);
        }
        self.reconcile_with_capabilities(cx);
        self.ensure_device_capabilities();
        cx.notify();
    }

    pub fn download_scrcpy(&mut self, cx: &mut Context<Self>) {
        if self.is_downloading {
            return;
        }
        self.download_generation = self.download_generation.wrapping_add(1);
        let generation = self.download_generation;
        self.is_downloading = true;
        self.download_completed = false;
        self.download_error = None;
        self.download_progress = 0;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let state = self.state.clone();
        rt.spawn(async move {
            let result = binaries::download_scrcpy(state.as_ref()).await;
            let _ = tx.send(UiMessage::DownloadDone { result, generation });
        });
        cx.notify();
    }

    fn handle_download_started(&mut self) {
        if !self.is_downloading {
            return;
        }
        self.download_completed = false;
        self.download_error = None;
        self.download_progress = 0;
    }

    fn handle_download_complete(&mut self, cx: &mut Context<Self>) {
        if !self.is_downloading || self.download_completed {
            return;
        }
        self.download_completed = true;
        self.is_downloading = false;
        self.download_error = None;
        self.download_progress = 100;
        self.pending_update_restore_path = None;
        self.check_scrcpy(cx, None);
        self.refresh_devices_until_settled(cx, Duration::ZERO);
    }

    fn handle_download_done(
        &mut self,
        result: Result<(), String>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if generation != self.download_generation {
            return;
        }
        self.is_downloading = false;
        match result {
            Ok(()) => {
                // The authoritative completion path: status events may have
                // been lost or reordered, so allow completion here.
                self.download_completed = false;
                self.is_downloading = true;
                self.handle_download_complete(cx);
            }
            Err(error) => {
                self.download_completed = true;
                self.download_error = Some(error.clone());
                let line = self.trf("logs.downloadError", &[("error", &error)]);
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
                if let Some(previous) = self.pending_update_restore_path.take() {
                    self.config.scrcpy_path = Some(previous.clone());
                    self.mark_config_dirty();
                    self.check_scrcpy(cx, Some(previous));
                }
                if !self.onboarding_open {
                    self.show_alert(self.tr("alerts.downloadFailedTitle"), error, "error");
                }
            }
        }
        cx.notify();
    }

    pub fn complete_onboarding(&mut self, cx: &mut Context<Self>) {
        if self.is_downloading {
            return;
        }
        self.store.set("scrcpy_onboarding_done", "true");
        self.onboarding_done = true;
        self.onboarding_open = false;
        cx.notify();
    }

    pub fn pick_scrcpy_path(&mut self, cx: &mut Context<Self>) {
        let start_path = self
            .config
            .scrcpy_path
            .clone()
            .unwrap_or_else(|| binaries::get_scrcpy_bin_dir().unwrap_or_default());
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.tr("header.selectFolder").into()),
        });
        let entity = cx.entity().downgrade();
        let fallback = start_path.clone();
        cx.spawn(async move |_this, cx| {
            let _ = fallback;
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.first()
            {
                let path = path.to_string_lossy().to_string();
                let _ = entity.update(cx, |view, cx| {
                    view.config.scrcpy_path = Some(path.clone());
                    view.mark_config_dirty();
                    let line = view.trf("logs.customScrcpyPathSet", &[("path", &path)]);
                    view.logs
                        .add(line, Some(openscrcpy_core::logs::LogLevel::System));
                    view.check_scrcpy(cx, Some(path));
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn reset_scrcpy_path(&mut self, cx: &mut Context<Self>) {
        self.config.scrcpy_path = None;
        self.mark_config_dirty();
        self.logs.add(
            self.tr("logs.customScrcpyPathCleared"),
            Some(openscrcpy_core::logs::LogLevel::System),
        );
        self.check_scrcpy(cx, Some(String::new()));
        cx.notify();
    }

    pub fn pick_record_folder(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(self.tr("sessionBehavior.selectRecordingFolderTitle").into()),
        });
        let entity = cx.entity().downgrade();
        cx.spawn(async move |_this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.first()
            {
                let path = path.to_string_lossy().to_string();
                let _ = entity.update(cx, |view, cx| {
                    view.config.record_path = Some(path);
                    view.mark_config_dirty();
                    cx.notify();
                });
            }
        })
        .detach();
    }

    pub fn check_app_update(&mut self, cx: &mut Context<Self>, silent: bool) {
        if self.app_update_checking || self.is_updating_app || self.pending_restart_at.is_some() {
            return;
        }
        self.app_update_checking = true;
        self.app_update_feedback = AppUpdateFeedback::None;
        self.app_update_install_error = None;
        self.last_update_check = Instant::now();
        self.app_update_check_generation = self.app_update_check_generation.wrapping_add(1);
        let generation = self.app_update_check_generation;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let current = self.app_version.clone();
        rt.spawn(async move {
            let result = updater::check_app_update(&current).await;
            let _ = tx.send(UiMessage::AppUpdate {
                result,
                silent,
                generation,
            });
        });
        cx.notify();
    }

    pub(crate) fn handle_app_update(
        &mut self,
        result: Result<Option<AppUpdate>, String>,
        silent: bool,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if generation != self.app_update_check_generation {
            return;
        }
        self.app_update_checking = false;
        if self.is_updating_app {
            return;
        }
        match result {
            Ok(Some(info)) => {
                let latest = info.latest.clone();
                self.app_update = Some(info);
                self.app_update_feedback = AppUpdateFeedback::None;
                self.app_update_install_error = None;
                self.about_update_notes_expanded = false;
                if self.last_notified_update.as_deref() != Some(latest.as_str()) {
                    let ctx = NotifyContext {
                        enabled: self.notifications_enabled,
                        in_background: !self.window_active,
                        now_ms: std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_millis() as u64)
                            .unwrap_or(0),
                    };
                    if self.notifications.notify(
                        CoreNotification::UpdateAvailable,
                        "",
                        &latest,
                        &self.i18n,
                        ctx,
                    ) {
                        self.last_notified_update = Some(latest);
                    }
                }
            }
            Ok(None) => {
                self.app_update = None;
                self.app_update_install_error = None;
                self.app_update_feedback = if silent {
                    AppUpdateFeedback::None
                } else {
                    AppUpdateFeedback::UpToDate
                };
            }
            Err(error) => {
                if !silent {
                    self.app_update_feedback = AppUpdateFeedback::Failed(error);
                }
            }
        }
        cx.notify();
    }

    /// Opens the About modal; available updates render inline there instead of
    /// in a separate popup.
    pub fn open_app_update_view(&mut self) {
        self.about_update_notes_expanded = false;
        self.show_about = true;
    }

    pub fn install_app_update(&mut self, cx: &mut Context<Self>) {
        if self.is_updating_app {
            return;
        }
        let Some(info) = self.app_update.clone() else {
            return;
        };
        if !info.is_installable() {
            self.open_external_link(&info.url, cx);
            return;
        }
        self.is_updating_app = true;
        self.show_about = true;
        self.app_update_check_generation = self.app_update_check_generation.wrapping_add(1);
        self.app_update_checking = false;
        self.pending_restart_program = None;
        self.app_update_downloaded = 0;
        self.app_update_total = None;
        self.app_update_install_error = None;
        self.app_update_install_generation = self.app_update_install_generation.wrapping_add(1);
        let generation = self.app_update_install_generation;
        let cancel = Arc::new(AtomicBool::new(false));
        self.app_update_cancel = Some(cancel.clone());
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        rt.spawn(async move {
            let progress_tx = tx.clone();
            let result = updater::download_and_install_app_update(
                &info,
                cancel,
                move |downloaded, total| {
                    let _ = progress_tx.send(UiMessage::AppUpdateInstallProgress {
                        downloaded,
                        total,
                        generation,
                    });
                },
            )
            .await;
            let _ = tx.send(UiMessage::AppUpdateInstalled { result, generation });
        });
        cx.notify();
    }

    pub fn cancel_app_update(&mut self, cx: &mut Context<Self>) {
        if let Some(cancel) = self.app_update_cancel.take() {
            cancel.store(true, Ordering::Relaxed);
        }
        if self.is_updating_app {
            self.is_updating_app = false;
            self.app_update_downloaded = 0;
            self.app_update_total = None;
            self.app_update_install_generation = self.app_update_install_generation.wrapping_add(1);
            if let Some((title, message, kind)) = self.queued_alert.take() {
                self.show_alert(title, message, &kind);
            }
        }
        cx.notify();
    }

    pub(crate) fn handle_app_update_progress(
        &mut self,
        downloaded: u64,
        total: Option<u64>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if generation != self.app_update_install_generation || !self.is_updating_app {
            return;
        }
        self.app_update_downloaded = downloaded;
        self.app_update_total = total;
        self.app_update_install_error = None;
        cx.notify();
    }

    pub(crate) fn handle_app_update_installed(
        &mut self,
        result: Result<Option<String>, String>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if generation != self.app_update_install_generation {
            return;
        }
        self.is_updating_app = false;
        self.app_update_cancel = None;
        if let Some((title, message, kind)) = self.queued_alert.take()
            && matches!(result, Ok(None) | Err(_))
        {
            self.show_alert(title, message, &kind);
        }
        match result {
            Ok(Some(path)) => {
                self.pending_restart_program = Some(PathBuf::from(path));
                self.pending_restart_at = Some(Instant::now() + Duration::from_millis(1200));
                self.app_update_install_error = None;
            }
            Ok(None) => {
                self.pending_restart_program = None;
                self.app_update_downloaded = 0;
                self.app_update_total = None;
            }
            Err(error) => {
                self.pending_restart_program = None;
                self.app_update_downloaded = 0;
                self.app_update_total = None;
                self.app_update_install_error = Some(error);
            }
        }
        cx.notify();
    }

    pub fn check_scrcpy_update(&mut self, force: bool, cx: &mut Context<Self>) {
        if !self.scrcpy_status.found || self.is_downloading {
            return;
        }
        let key = self.config.scrcpy_path.clone().unwrap_or_default();
        if !force && self.scrcpy_update_checked.as_deref() == Some(key.as_str()) {
            return;
        }
        self.scrcpy_update_checked = Some(key.clone());
        self.scrcpy_update_generation = self.scrcpy_update_generation.wrapping_add(1);
        let generation = self.scrcpy_update_generation;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.config.scrcpy_path.clone();
        rt.spawn(async move {
            let value = binaries::check_scrcpy_update(path).await;
            let _ = tx.send(UiMessage::ScrcpyUpdate { value, generation });
        });
        cx.notify();
    }

    fn run_update_scrcpy(&mut self, cx: &mut Context<Self>) {
        if self.is_downloading {
            return;
        }
        let previous = self.config.scrcpy_path.clone();
        if previous.is_some() {
            self.config.scrcpy_path = None;
            self.mark_config_dirty();
        }
        self.pending_update_restore_path = previous;
        self.download_scrcpy(cx);
    }

    fn handle_scrcpy_update(
        &mut self,
        value: serde_json::Value,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if generation != self.scrcpy_update_generation {
            return;
        }
        if self.is_updating_app {
            self.scrcpy_update_checked = None;
            self.scrcpy_update_retry_at = Some(Instant::now() + Duration::from_secs(5));
            return;
        }
        if value["update_available"].as_bool().unwrap_or(false) {
            let local = value["local_version"].as_str().unwrap_or("unknown");
            let latest = value["latest_version"].as_str().unwrap_or("unknown");
            let message = self.trf(
                "alerts.updateAvailableMessage",
                &[("local", local), ("latest", latest)],
            );
            self.alert = AlertState {
                open: true,
                title: self.tr("alerts.updateAvailableTitle"),
                message,
                kind: "info".into(),
                action_label: Some(self.tr("alerts.updateBtn")),
                action: Some(AlertAction::UpdateScrcpy),
                show_cancel: true,
                cancel_label: Some(self.tr("alerts.cancelBtn")),
                ..AlertState::default()
            };
        } else if value["latest_version"].is_null() {
            // Transient failure: allow a later timed check to retry.
            self.scrcpy_update_checked = None;
            self.scrcpy_update_retry_at = Some(Instant::now() + Duration::from_secs(60));
        }
        cx.notify();
    }

    // ── Log panel actions ────────────────────────────────────────────────
    /// Log entries currently visible under the console text filter.
    pub fn visible_logs(&self) -> Vec<&openscrcpy_core::logs::LogEntry> {
        let needle = self.log_filter.trim().to_lowercase();
        self.logs
            .logs()
            .iter()
            .filter(|entry| {
                needle.is_empty()
                    || entry.text.to_lowercase().contains(&needle)
                    || entry.time.contains(&needle)
            })
            .collect()
    }

    pub fn copy_logs(&mut self, cx: &mut Context<Self>) {
        let text = self
            .visible_logs()
            .iter()
            .map(|entry| format!("[{}] {}", entry.time, redact_diagnostic_text(&entry.text)))
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.log_copied = true;
        self.log_copied_at = Some(Instant::now());
        cx.notify();
    }

    pub fn copy_log_line(&mut self, time: &str, text: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(format!(
            "[{time}] {}",
            redact_diagnostic_text(text)
        )));
        self.log_copied = true;
        self.log_copied_at = Some(Instant::now());
        cx.notify();
    }

    pub fn export_error_diagnostics(&mut self, cx: &mut Context<Self>) {
        let allowlist: Vec<String> = CONFIG_KEYS.iter().map(|s| s.to_string()).collect();
        let mut snapshot = serde_json::Map::new();
        for (key, value) in storage_snapshot(self.store.as_ref(), Some(&allowlist)) {
            snapshot.insert(key, serde_json::Value::String(value));
        }
        let logs: Vec<serde_json::Value> = self
            .logs
            .logs()
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "id": entry.id,
                    "time": entry.time,
                    "text": redact_diagnostic_text(&entry.text),
                    "level": entry.level,
                })
            })
            .collect();
        let error = redact_diagnostic_text(
            self.error_boundary
                .as_deref()
                .unwrap_or("Unknown render error"),
        );
        let stack = redact_diagnostic_text(self.error_boundary_stack.as_deref().unwrap_or(""));
        let user_agent = format!(
            "OpenScrcpy GPUI {} ({}/{})",
            self.app_version,
            std::env::consts::OS,
            std::env::consts::ARCH
        );
        let data = serde_json::json!({
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "appVersion": self.app_version,
            "userAgent": user_agent,
            "localStorage": snapshot,
            "error": error,
            "stack": stack,
            "logs": logs,
        });
        let file_name = format!(
            "openscrcpy-diagnostics-{}.json",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let content = serde_json::to_string_pretty(&data).unwrap_or_default();
        match binaries::save_report(&self.state, content, file_name.clone()) {
            Ok(_) => {
                self.error_diagnostic_status = Some(self.trf(
                    "errorBoundary.diagnosticSavedAlert",
                    &[("fileName", &file_name)],
                ));
            }
            Err(error) => {
                self.error_diagnostic_status =
                    Some(self.trf("logs.genericError", &[("error", &error)]));
            }
        }
        cx.notify();
    }

    pub fn restart_app(&mut self, cx: &mut Context<Self>) {
        self.persist_config();
        self.persist_window_geometry(cx);
        match crate::restart_process(None) {
            Ok(()) => cx.quit(),
            Err(error) => {
                self.error_diagnostic_status = Some(error);
                cx.notify();
            }
        }
    }

    pub fn export_report(&mut self, cx: &mut Context<Self>) {
        let allowlist: Vec<String> = CONFIG_KEYS.iter().map(|s| s.to_string()).collect();
        let mut snapshot = serde_json::Map::new();
        for (key, value) in storage_snapshot(self.store.as_ref(), Some(&allowlist)) {
            snapshot.insert(key, serde_json::Value::String(value));
        }
        let logs: Vec<serde_json::Value> = self
            .logs
            .logs()
            .iter()
            .map(|entry| {
                serde_json::json!({
                    "id": entry.id,
                    "time": entry.time,
                    "text": redact_diagnostic_text(&entry.text),
                    "level": entry.level,
                })
            })
            .collect();
        let data = serde_json::json!({
            "timestamp": chrono::Utc::now().to_rfc3339(),
            "localStorage": snapshot,
            "logs": logs,
        });
        let file_name = format!(
            "openscrcpy-logs-{}.json",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0)
        );
        let content = serde_json::to_string_pretty(&data).unwrap_or_default();
        match binaries::save_report(&self.state, content, file_name.clone()) {
            Ok(_) => {
                let line = self.trf(
                    "logPanel.diagnosticReportSaved",
                    &[("fileName", &file_name)],
                );
                self.logs
                    .add(line, Some(openscrcpy_core::logs::LogLevel::System));
            }
            Err(error) => {
                self.show_alert(
                    self.tr("logPanel.reportTitle"),
                    self.trf("logs.genericError", &[("error", &error)]),
                    "error",
                );
            }
        }
        cx.notify();
    }

    // ── Config field updates ─────────────────────────────────────────────
    /// Routes navigation keys to the active overlay before normal action
    /// dispatch, so pickers and menus work from the keyboard even while a
    /// trigger button or text input holds focus. Returns true when the key
    /// was consumed.
    pub fn handle_overlay_key(
        &mut self,
        key: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        if self.alert.open && key == "escape" {
            // Progress/update-install alerts own the modal until they finish.
            if !self.is_updating_app && self.alert.progress.is_none() {
                self.close_alert();
                cx.notify();
            }
            return true;
        }
        // Route Escape in the same stacking order as `active_modal()` and
        // the overlay renderer: about, test lab, pairing, onboarding.
        if self.show_about && key == "escape" {
            if !self.is_updating_app && self.pending_restart_at.is_none() {
                self.show_about = false;
                cx.notify();
            }
            return true;
        }
        if self.test_lab.open && key == "escape" {
            self.close_test_lab(cx);
            return true;
        }
        if self.pairing_target.is_some() && key == "escape" {
            self.close_pairing_modal(cx);
            return true;
        }
        if self.onboarding_open && key == "escape" {
            if !self.is_downloading {
                self.complete_onboarding(cx);
            }
            return true;
        }
        if self.show_settings_menu && key == "escape" {
            // Let an open language combobox consume Escape first so the user
            // can dismiss the picker without closing the whole settings menu.
            let language_popup_open = {
                let state = self.combos.language.state.read(cx);
                let handle = state.focus_handle(cx);
                handle != self.language_trigger_focus
                    && window.focused(cx).is_some_and(|focused| focused == handle)
            };
            if language_popup_open {
                return false;
            }
            self.close_settings_menu(window, cx);
            return true;
        }
        false
    }

    pub fn apply_field_select(&mut self, field: &str, value: &str) {
        match field {
            "sessionMode" => {
                if SESSION_MODES.contains(&value) {
                    self.config.session_mode = value.to_string();
                }
            }
            "res" => {
                if validate::resolution(Some(value)).is_ok() {
                    self.config.res = Some(value.to_string());
                }
            }
            "codec" => {
                if validate::video_codec(Some(value)).is_ok() {
                    self.config.codec = Some(value.to_string());
                }
            }
            "fps" => {
                if value.is_empty() {
                    self.config.fps = None;
                } else if let Ok(fps) = value.parse::<u32>()
                    && validate::fps(Some(fps)).is_ok()
                {
                    self.config.fps = Some(fps);
                }
            }
            "rotation" => {
                if validate::rotation(Some(value)).is_ok() {
                    self.config.rotation = Some(value.to_string());
                }
            }
            "cameraId" => {
                let trimmed = value.trim();
                if trimmed.is_empty() || validate::camera_id(Some(trimmed)).is_ok() {
                    self.config.camera_id = Some(trimmed.to_string());
                }
            }
            "cameraAr" => {
                let trimmed = value.trim();
                if validate::camera_aspect_ratio(Some(trimmed)).is_ok() {
                    self.config.camera_ar = Some(trimmed.to_string());
                }
            }
            "renderDriver" => {
                if value.is_empty() || value == "auto" {
                    self.config.render_driver = None;
                } else if validate::render_driver(Some(value)).is_ok() {
                    self.config.render_driver = Some(value.to_string());
                }
            }
            "audioCodec" => {
                if validate::audio_codec(Some(value)).is_ok() {
                    self.config.audio_codec = Some(value.to_string());
                }
            }
            "mirrorAudioSource" => {
                if validate::mirror_audio_source(Some(value)).is_ok() {
                    self.config.mirror_audio_source = Some(value.to_string());
                    if value != "playback" {
                        self.config.audio_dup = Some(false);
                    }
                }
            }
            "micSource" => {
                if validate::mic_source(Some(value)).is_ok() {
                    let normalized = validate::normalize_mic_source(value);
                    self.config.mic_source = Some(normalized.to_string());
                }
            }
            "micCodec" => {
                if validate::mic_codec(Some(value)).is_ok() {
                    self.config.mic_codec = Some(value.to_string());
                }
            }
            "micBitrate" => {
                if let Ok(bitrate) = value.parse::<u32>()
                    && validate::mic_bitrate(Some(bitrate)).is_ok()
                {
                    self.config.mic_bitrate = Some(bitrate);
                }
            }
            "vdPreset" => match value {
                "1080p" => {
                    self.config.vd_width = Some(1920);
                    self.config.vd_height = Some(1080);
                }
                "1440p" => {
                    self.config.vd_width = Some(2560);
                    self.config.vd_height = Some(1440);
                }
                "4k" => {
                    self.config.vd_width = Some(3840);
                    self.config.vd_height = Some(2160);
                }
                "ultrawide" => {
                    self.config.vd_width = Some(2560);
                    self.config.vd_height = Some(1080);
                }
                _ => {}
            },
            _ => {}
        }
    }

    // ── Event and message handling ───────────────────────────────────────
    /// Translates stable platform log lines into the active locale and drops
    /// routine meter chatter; unknown lines pass through unchanged.
    fn localize_platform_log(&self, text: &str) -> LogLocalization {
        use LogLocalization::{Drop, Keep, Text};
        if text == "[SYSTEM] Switching to wireless..." {
            return Text(self.tr("logs.wirelessSwitching"));
        }
        if text.starts_with("[SYSTEM] Could not read the Wi-Fi IP") {
            return Text(self.tr("logs.wirelessIpMissing"));
        }
        if let Some(ip) = text
            .strip_prefix("[SYSTEM] adbd restarting in TCP mode (Wi-Fi IP ")
            .and_then(|rest| rest.strip_suffix(")."))
        {
            return Text(self.trf("logs.wirelessRestartAdbd", &[("ip", ip)]));
        }
        if let Some(target) = text
            .strip_prefix("[OK] Wireless ready at ")
            .and_then(|rest| rest.strip_suffix(" — you can unplug the cable."))
        {
            return Text(self.trf("logs.wirelessReady", &[("target", target)]));
        }
        if let Some(rest) = text.strip_prefix("[SYSTEM] Starting ")
            && let Some((mode, tail)) = rest.split_once(" session for ")
            && let Some(device) = tail.strip_suffix("...")
        {
            let mode_key = match mode {
                "Screen Mirroring" => "logs.modeMirror",
                "Camera Mode" => "logs.modeCamera",
                "Desktop Mode" => "logs.modeDesktop",
                "Microphone Bridge" => "logs.modeMicrophone",
                _ => return Keep,
            };
            let mode_label = self.tr(mode_key);
            return Text(self.trf(
                "logs.sessionStarting",
                &[("mode", &mode_label), ("device", device)],
            ));
        }
        if let Some(config) = text.strip_prefix("[SYSTEM] Config: ") {
            return Text(self.trf("logs.sessionConfig", &[("config", config)]));
        }
        if let Some(source) = text
            .strip_prefix("[SYSTEM] Audio-only bridge (source: ")
            .and_then(|rest| rest.strip_suffix(")."))
        {
            return Text(self.trf("logs.sessionAudioOnly", &[("source", source)]));
        }
        if let Some(source) = text
            .strip_prefix("[SYSTEM] Audio source: ")
            .and_then(|rest| rest.strip_suffix('.'))
        {
            return Text(self.trf("logs.sessionAudioSource", &[("source", source)]));
        }
        if let Some(rest) = text.strip_prefix("[SYSTEM] Binaries: scrcpy=")
            && let Some((scrcpy, adb)) = rest.split_once(" | adb=")
        {
            return Text(self.trf("logs.sessionBinaries", &[("scrcpy", scrcpy), ("adb", adb)]));
        }
        if let Some(path) = text.strip_prefix("[SYSTEM] Recording enabled -> output to ") {
            return Text(self.trf("logs.sessionRecording", &[("path", path)]));
        }
        if text == "[SYSTEM] Replacing the previous session for this device." {
            return Text(self.tr("logs.sessionReplacing"));
        }
        if let Some(state) = text
            .strip_prefix("[SYSTEM] Session stopped (")
            .and_then(|rest| rest.strip_suffix(")."))
        {
            let state_key = match state {
                "graceful" => "logs.sessionStopGraceful",
                "forced" => "logs.sessionStopForced",
                _ => return Keep,
            };
            let state_label = self.tr(state_key);
            return Text(self.trf("logs.sessionStopped", &[("state", &state_label)]));
        }
        if text == "[SYSTEM] Session start cancelled." {
            return Text(self.tr("logs.sessionCancelled"));
        }
        if let Some(codec) = text
            .strip_prefix("[SYSTEM] Default audio codec failed, retrying with ")
            .and_then(|rest| rest.strip_suffix("..."))
        {
            return Text(self.trf("logs.audioCodecRetry", &[("codec", codec)]));
        }
        if text == "[MIC] Virtual sink unloaded (no active session is using it)." {
            return Text(self.tr("logs.micSinkUnloaded"));
        }
        if text.starts_with("[MIC] Virtual sink \"") && text.contains("\" created") {
            return Text(self.tr("logs.micSinkCreated"));
        }
        if text == "[MIC] Virtual sink OpenScrcpy Mic already loaded."
            || text.starts_with("[MIC] Shared virtual sink OpenScrcpy Mic already loaded")
        {
            return Text(self.tr("logs.micSinkReused"));
        }
        if let Some(previous) = text
            .strip_prefix(
                "[MIC] Monitor of OpenScrcpy Mic is now the default source; will restore \"",
            )
            .and_then(|rest| rest.strip_suffix("\" when the bridge stops."))
        {
            return Text(self.trf("logs.micDefaultSourceSet", &[("previous", previous)]));
        }
        if text == "[MIC] Audio stream moved into the virtual sink." {
            return Text(self.tr("logs.micStreamMoved"));
        }
        if text == "[MIC] Level meter unavailable (parec not found)." {
            return Text(self.tr("logs.micLevelUnavailable"));
        }
        if text == "[MIC] pactl not found; routing skipped (audio goes to the default output)." {
            return Text(self.tr("logs.micPactlMissing"));
        }
        if text.starts_with("[MIC] Level meter started")
            || text.starts_with("[MIC] Level meter ended")
        {
            return Drop;
        }
        Keep
    }

    pub(crate) fn handle_event(&mut self, event: AppEvent, cx: &mut Context<Self>) {
        match event {
            AppEvent::Log(line) => {
                for raw in line.split('\n') {
                    let text = raw.trim_end_matches('\r');
                    if text.is_empty() {
                        continue;
                    }
                    let Some(filtered) = openscrcpy_core::logs::filter_scrcpy_output_line(text)
                    else {
                        continue;
                    };
                    let level = openscrcpy_core::logs::LogLevel::from_text(&filtered);
                    match self.localize_platform_log(&filtered) {
                        LogLocalization::Drop => {}
                        LogLocalization::Text(localized) => {
                            let localized_level =
                                openscrcpy_core::logs::LogLevel::from_text(&localized).or(level);
                            self.logs.add(localized, localized_level);
                        }
                        LogLocalization::Keep => self.logs.add(filtered, level),
                    }
                }
            }
            AppEvent::Status(status) => self.apply_session_status(status, cx),
            AppEvent::AudioStatus { device, status } => {
                if ["ok", "warning", "error", "off"].contains(&status.as_str()) {
                    if status == "off" {
                        self.audio_status.remove(&device);
                    } else {
                        self.audio_status.insert(device, status);
                    }
                }
            }
            AppEvent::WindowPos { device, x, y } => {
                if self.config.remember_window_position.unwrap_or(true) {
                    self.window_positions.insert(
                        device,
                        WindowPosition {
                            x: x as f64,
                            y: y as f64,
                        },
                    );
                    self.persist_window_positions();
                }
            }
            AppEvent::MicRoute {
                device,
                text,
                in_virtual,
            } => {
                self.mic_routes.insert(device, (text, in_virtual));
            }
            AppEvent::MicLevel { device, db, .. } => {
                self.mic_levels.insert(device, db.round() as i32);
            }
        }
    }

    fn resync_sessions_from_state(&mut self, cx: &mut Context<Self>) {
        let active: Vec<String> = self
            .state
            .sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .keys()
            .cloned()
            .collect();
        for device in &active {
            if !self.running_devices.contains(device) {
                self.running_devices.push(device.clone());
            }
        }
        self.running_devices
            .retain(|device| active.contains(device));
        self.audio_status
            .retain(|device, _| active.contains(device));
        self.mic_routes.retain(|device, _| active.contains(device));
        self.mic_levels.retain(|device, _| active.contains(device));
        self.started_mode_by_device
            .retain(|device, _| active.contains(device));
        if self.active_device.is_empty() || !active.contains(&self.active_device) {
            self.state.set_active_device(None);
        } else {
            self.state
                .set_active_device(Some(self.active_device.clone()));
        }
        cx.notify();
    }

    fn apply_session_status(&mut self, data: SessionStatusEvent, cx: &mut Context<Self>) {
        match data.kind.as_deref() {
            Some("downloading") => self.handle_download_started(),
            Some("download-progress") => {
                if self.is_downloading && !self.download_completed {
                    self.download_progress = data.percent.unwrap_or(0);
                }
            }
            Some("download-complete") => self.handle_download_complete(cx),
            _ => {}
        }
        let (Some(device), Some(running)) = (data.device.clone(), data.running) else {
            return;
        };
        if running {
            if !self.running_devices.contains(&device) {
                self.running_devices.push(device.clone());
            }
            if self.active_device == device {
                self.state.set_active_device(Some(device));
            }
        } else {
            let was_running = self.running_devices.contains(&device);
            self.running_devices.retain(|d| d != &device);
            if self.started_mode_by_device.contains_key(&device) {
                let running_still = self.running_devices.contains(&device);
                if !running_still {
                    self.started_mode_by_device.remove(&device);
                }
            }
            self.audio_status.remove(&device);
            self.mic_routes.remove(&device);
            self.mic_levels.remove(&device);
            if self.active_device == device {
                self.state.set_active_device(None);
            }
            let failed = data.reason.as_deref() == Some("error")
                || (data.reason.as_deref() == Some("exited") && data.success == Some(false));
            if failed && was_running {
                self.notify(CoreNotification::SessionEnded, &device);
            }
        }
        cx.notify();
    }

    pub fn handle_messages(&mut self, messages: Vec<UiMessage>, cx: &mut Context<Self>) {
        let only_mic_levels = !messages.is_empty()
            && messages
                .iter()
                .all(|message| matches!(message, UiMessage::Event(AppEvent::MicLevel { .. })));
        for message in messages {
            match message {
                UiMessage::Event(event) => self.handle_event(event, cx),
                UiMessage::EventBusLagged => self.resync_sessions_from_state(cx),
                UiMessage::Tray(event) => self.handle_tray_event(event, cx),
                UiMessage::Devices {
                    list,
                    mdns,
                    manual,
                    silent,
                    generation,
                } => self.handle_devices(list, mdns, manual, silent, generation, cx),
                UiMessage::FriendlyName {
                    serial,
                    output,
                    is_emulator,
                } => self.handle_friendly_name(serial, output, is_emulator),
                UiMessage::Battery { device, info } => {
                    self.battery_in_flight.remove(&device);
                    if self.devices.contains(&device) {
                        match info {
                            Some(info) => {
                                self.device_batteries.insert(device, info);
                            }
                            None => {
                                self.device_batteries.remove(&device);
                            }
                        }
                        cx.notify();
                    }
                }
                UiMessage::ScrcpyChecked {
                    status,
                    drivers,
                    capabilities,
                    generation,
                } => self.handle_scrcpy_checked(status, drivers, capabilities, generation, cx),
                UiMessage::DeviceCapabilities {
                    device,
                    generation,
                    capabilities,
                } => self.handle_device_capabilities(device, generation, capabilities, cx),
                UiMessage::DownloadDone { result, generation } => {
                    self.handle_download_done(result, generation, cx)
                }
                UiMessage::ScrcpyUpdate { value, generation } => {
                    self.handle_scrcpy_update(value, generation, cx)
                }
                UiMessage::AppUpdate {
                    result,
                    silent,
                    generation,
                } => self.handle_app_update(result, silent, generation, cx),
                UiMessage::AppUpdateInstallProgress {
                    downloaded,
                    total,
                    generation,
                } => self.handle_app_update_progress(downloaded, total, generation, cx),
                UiMessage::AppUpdateInstalled { result, generation } => {
                    self.handle_app_update_installed(result, generation, cx)
                }
                UiMessage::StartFinished {
                    device,
                    result,
                    generation,
                } => {
                    if generation == self.start_request_generation {
                        self.is_starting = false;
                        if let Err(error) = result {
                            self.started_mode_by_device.remove(&device);
                            let line = self.trf("logs.failedToStartScrcpy", &[("error", &error)]);
                            self.logs
                                .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
                            self.notify(CoreNotification::SessionFailed, &device);
                            self.show_alert(
                                self.tr("alerts.startFailedTitle"),
                                self.trf("alerts.startFailedMsg", &[("error", &error)]),
                                "error",
                            );
                        }
                    }
                }
                UiMessage::RefreshSettled { generation } => {
                    if self.settle_generation == Some(generation) {
                        self.settle_generation = None;
                        self.sync_refreshing();
                    }
                }
                UiMessage::StopFinished {
                    device,
                    result,
                    generation,
                } => {
                    if self.stop_request_generations.get(&device) == Some(&generation) {
                        self.stop_request_generations.remove(&device);
                        if let Err(error) = result {
                            let line = self.trf("logs.failedToStopScrcpy", &[("error", &error)]);
                            self.logs
                                .add(line, Some(openscrcpy_core::logs::LogLevel::Err));
                            self.show_alert(
                                self.tr("alerts.stopFailedTitle"),
                                self.trf("alerts.stopFailedMsg", &[("error", &error)]),
                                "error",
                            );
                        } else if !self.running_devices.contains(&device) {
                            self.started_mode_by_device.remove(&device);
                        }
                    }
                }
                UiMessage::AdbConnect {
                    ip,
                    result,
                    retried,
                } => self.handle_adb_connect(ip, result, retried, cx),
                UiMessage::AdbPair {
                    ip,
                    result,
                    request_generation,
                } => self.handle_adb_pair(ip, result, request_generation, cx),
                UiMessage::Wireless(result) => self.handle_wireless(result, cx),
                UiMessage::DeviceOp(res) => {
                    if let Some(message) = res.message {
                        let line = self.trf("logs.adbPrefix", &[("message", &message)]);
                        self.logs.add(
                            line,
                            Some(if res.success {
                                openscrcpy_core::logs::LogLevel::Ok
                            } else {
                                openscrcpy_core::logs::LogLevel::Err
                            }),
                        );
                    }
                }
                UiMessage::ListOptions {
                    device,
                    arg,
                    result,
                    generation,
                } => self.handle_list_options(device, arg, result, generation),
                UiMessage::TerminalResult(result) => self.handle_terminal_result(result),
                UiMessage::TestLabState {
                    device,
                    result,
                    generation,
                } => self.handle_test_lab_state(device, result, generation, cx),
                UiMessage::TestLabDone {
                    device,
                    action,
                    result,
                    refresh,
                    generation,
                } => self.handle_test_lab_done(device, action, result, refresh, generation, cx),
                UiMessage::TestLabScreenshot {
                    device,
                    result,
                    generation,
                } => self.handle_test_lab_screenshot(device, result, generation, cx),
                UiMessage::TestLabAudit {
                    device,
                    result,
                    generation,
                } => self.handle_test_lab_audit(device, result, generation, cx),
                UiMessage::Reconnect { ip, success } => {
                    self.reconnect_in_flight.remove(&ip);
                    if success {
                        self.reconnect_backoff.remove(&ip);
                    } else if let Some((attempts, _)) = self.reconnect_backoff.get(&ip).cloned() {
                        let attempts = attempts + 1;
                        let delay = 25_000u64
                            .saturating_mul(1u64 << (attempts - 1).min(16))
                            .min(5 * 60_000);
                        self.reconnect_backoff.insert(
                            ip,
                            (attempts, Instant::now() + Duration::from_millis(delay)),
                        );
                    } else {
                        let delay = 25_000u64;
                        self.reconnect_backoff
                            .insert(ip, (1, Instant::now() + Duration::from_millis(delay)));
                    }
                }
            }
        }
        if !only_mic_levels || self.last_mic_notify.elapsed() >= Duration::from_millis(100) {
            self.last_mic_notify = Instant::now();
            cx.notify();
        }
    }
}

/// Promotes a waiting pairing modal from an `_adb-tls-connect` mDNS target to
/// the matching `_adb-tls-pairing` service once discovery sees it.
pub fn upgrade_pairing_target(
    target: Option<MdnsDevice>,
    mdns: &[MdnsDevice],
) -> Option<MdnsDevice> {
    let target = target?;
    if target.service.contains("_adb-tls-pairing") {
        return Some(target);
    }
    let target_ip = mdns_host_ip(&target.address);
    mdns.iter()
        .find(|device| {
            device.service.contains("_adb-tls-pairing")
                && mdns_host_ip(&device.address) == target_ip
        })
        .cloned()
        .or(Some(target))
}

pub fn session_mode_label_key(mode: &str) -> &'static str {
    match mode {
        "camera" => "controlPanel.camera",
        "desktop" => "controlPanel.desktop",
        "mic" => "controlPanel.microphone",
        _ => "controlPanel.screen",
    }
}

pub fn format_device_label(serial: &str) -> String {
    // `adb-<name>[ (2)]._adb-tls-connect._(tcp|udp)` -> "<name>[ (2)]"
    if let Some(rest) = serial.strip_prefix("adb-") {
        for suffix in ["._adb-tls-connect._tcp", "._adb-tls-connect._udp"] {
            if let Some(name) = rest.strip_suffix(suffix) {
                return name.to_string();
            }
        }
    }
    serial.to_string()
}

pub fn device_groups(
    devices: &[String],
    friendly: &HashMap<String, String>,
    models: &HashMap<String, String>,
) -> Vec<(String, Vec<String>)> {
    let mut by_name: Vec<(String, Vec<String>)> = Vec::new();
    for device in devices {
        let name = friendly
            .get(device)
            .cloned()
            .or_else(|| models.get(device).cloned())
            .unwrap_or_else(|| format_device_label(device));
        if let Some((_, ids)) = by_name.iter_mut().find(|(n, _)| *n == name) {
            ids.push(device.clone());
        } else {
            by_name.push((name, vec![device.clone()]));
        }
    }
    let mut groups = Vec::new();
    for (name, ids) in by_name {
        let usb: Vec<String> = ids
            .iter()
            .filter(|id| !is_wireless_serial(id))
            .cloned()
            .collect();
        let wireless: Vec<String> = ids
            .iter()
            .filter(|id| is_wireless_serial(id))
            .cloned()
            .collect();
        if usb.len() == 1 && wireless.len() == 1 {
            groups.push((name, vec![usb[0].clone(), wireless[0].clone()]));
        } else {
            for id in ids {
                groups.push((name.clone(), vec![id]));
            }
        }
    }
    groups
}

pub fn unique_unconnected_mdns(mdns: &[MdnsDevice], connected: &[String]) -> Vec<MdnsDevice> {
    let mut order: Vec<String> = Vec::new();
    let mut by_host: HashMap<String, MdnsDevice> = HashMap::new();
    for dev in mdns {
        let key = mdns_host_ip(&dev.address);
        let dev_is_pairing = dev.service.contains("_adb-tls-pairing");
        match by_host.get_mut(&key) {
            Some(existing) => {
                let existing_is_pairing = existing.service.contains("_adb-tls-pairing");
                if dev_is_pairing && !existing_is_pairing {
                    *existing = dev.clone();
                }
            }
            None => {
                order.push(key.clone());
                by_host.insert(key, dev.clone());
            }
        }
    }
    order
        .into_iter()
        .filter_map(|key| by_host.remove(&key))
        .filter(|dev| !is_mdns_device_connected(dev, connected))
        .collect()
}
