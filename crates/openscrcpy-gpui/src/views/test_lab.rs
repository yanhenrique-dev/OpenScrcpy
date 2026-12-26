//! Test Lab modal: ADB quick actions, input and capture tools, emulator
//! console actions and an accessibility audit.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Disableable as _, Icon, Selectable as _, Sizable as _};
use gpui_kit::*;
use openscrcpy_core::device_tools::{
    DISPLAY_SCALES, DeviceToolState, EmulatorAction, FONT_SCALES, NETWORK_PROFILES, NavKey,
    TEST_PHONE_NUMBER, ToolToggle, deep_link_command, is_emulator_serial, network_profile,
    next_scale, parse_lat_lon, type_text_command,
};
use openscrcpy_core::i18n::I18n;
use openscrcpy_core::logs::LogLevel;
use openscrcpy_platform::device_tools;

use crate::app::{AppView, UiMessage};
use crate::theme::Tokens;
use crate::views::overlays::modal_panel;
use crate::widgets::{
    caption_text, inline_error, label_text, modal_title, section_header_with_icon, status_tag,
    switch_row_state,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TestLabTab {
    Display,
    Input,
    Emulator,
    Accessibility,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestLabStatus {
    pub ok: bool,
    pub text: String,
}

pub struct TestLabUi {
    pub open: bool,
    pub tab: TestLabTab,
    pub device: String,
    pub loading: bool,
    pub busy: bool,
    pub loaded: bool,
    pub state: DeviceToolState,
    pub status: Option<TestLabStatus>,
    pub report: Option<String>,
    pub network_profile: String,
    pub pending_network_profile: Option<String>,
    pub generation: u64,
    pub report_scroll: ScrollHandle,
    pub type_input: Entity<InputState>,
    pub deep_link_input: Entity<InputState>,
    pub sms_input: Entity<InputState>,
    pub gps_input: Entity<InputState>,
    pub battery_input: Entity<InputState>,
    pub snapshot_input: Entity<InputState>,
}

impl TestLabUi {
    pub fn new(window: &mut Window, cx: &mut Context<AppView>, i18n: &I18n) -> Self {
        let type_placeholder = i18n.t("testLab.typePlaceholder");
        let link_placeholder = i18n.t("testLab.deepLinkPlaceholder");
        let sms_placeholder = i18n.t("testLab.smsPlaceholder");
        let gps_placeholder = i18n.t("testLab.gpsPlaceholder");
        let battery_placeholder = i18n.t("testLab.batteryPlaceholder");
        let snapshot_placeholder = i18n.t("testLab.snapshotPlaceholder");
        let type_input = cx.new(|cx| InputState::new(window, cx).placeholder(type_placeholder));
        let deep_link_input =
            cx.new(|cx| InputState::new(window, cx).placeholder(link_placeholder));
        let sms_input = cx.new(|cx| InputState::new(window, cx).placeholder(sms_placeholder));
        let gps_input = cx.new(|cx| InputState::new(window, cx).placeholder(gps_placeholder));
        let battery_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("50")
                .placeholder(battery_placeholder)
        });
        let snapshot_input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value("openscrcpy_clean")
                .placeholder(snapshot_placeholder)
        });
        Self {
            open: false,
            tab: TestLabTab::Display,
            device: String::new(),
            loading: false,
            busy: false,
            loaded: false,
            state: DeviceToolState::default(),
            status: None,
            report: None,
            network_profile: "full".to_string(),
            pending_network_profile: None,
            generation: 0,
            report_scroll: ScrollHandle::new(),
            type_input,
            deep_link_input,
            sms_input,
            gps_input,
            battery_input,
            snapshot_input,
        }
    }

    pub fn refresh_placeholders(
        &self,
        i18n: &I18n,
        window: &mut Window,
        cx: &mut Context<AppView>,
    ) {
        for (input, key) in [
            (&self.type_input, "testLab.typePlaceholder"),
            (&self.deep_link_input, "testLab.deepLinkPlaceholder"),
            (&self.sms_input, "testLab.smsPlaceholder"),
            (&self.gps_input, "testLab.gpsPlaceholder"),
            (&self.battery_input, "testLab.batteryPlaceholder"),
            (&self.snapshot_input, "testLab.snapshotPlaceholder"),
        ] {
            let placeholder = i18n.t(key);
            input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx)
            });
        }
    }

    pub fn reset_for_device(&mut self, device: &str) {
        self.device = device.to_string();
        self.loading = false;
        self.busy = false;
        self.loaded = false;
        self.state = DeviceToolState::default();
        self.status = None;
        self.report = None;
        self.pending_network_profile = None;
        self.generation = self.generation.wrapping_add(1);
        self.report_scroll
            .set_offset(gpui_kit::point(px(0.), px(0.)));
    }
}

fn toggle_label_key(toggle: ToolToggle) -> &'static str {
    match toggle {
        ToolToggle::DarkMode => "testLab.darkMode",
        ToolToggle::TalkBack => "testLab.talkBack",
        ToolToggle::BoldText => "testLab.boldText",
        ToolToggle::InvertColors => "testLab.invertColors",
        ToolToggle::AnimationsOff => "testLab.animationsOff",
        ToolToggle::LayoutBounds => "testLab.layoutBounds",
        ToolToggle::ShowTaps => "testLab.showTaps",
        ToolToggle::PointerLocation => "testLab.pointerLocation",
        ToolToggle::AirplaneMode => "testLab.airplaneMode",
        ToolToggle::Wifi => "testLab.wifi",
        ToolToggle::MobileData => "testLab.mobileData",
    }
}

fn toggle_id(toggle: ToolToggle) -> &'static str {
    match toggle {
        ToolToggle::DarkMode => "test-lab-toggle-dark",
        ToolToggle::TalkBack => "test-lab-toggle-talkback",
        ToolToggle::BoldText => "test-lab-toggle-bold",
        ToolToggle::InvertColors => "test-lab-toggle-invert",
        ToolToggle::AnimationsOff => "test-lab-toggle-animations",
        ToolToggle::LayoutBounds => "test-lab-toggle-layout",
        ToolToggle::ShowTaps => "test-lab-toggle-taps",
        ToolToggle::PointerLocation => "test-lab-toggle-pointer",
        ToolToggle::AirplaneMode => "test-lab-toggle-airplane",
        ToolToggle::Wifi => "test-lab-toggle-wifi",
        ToolToggle::MobileData => "test-lab-toggle-data",
    }
}

fn network_label_key(id: &str) -> &'static str {
    match id {
        "full" => "testLab.networkFull",
        "lte" => "testLab.networkLte",
        "hsdpa" => "testLab.networkHsdpa",
        "umts" => "testLab.networkUmts",
        "edge" => "testLab.networkEdge",
        "gprs" => "testLab.networkGprs",
        "gsm" => "testLab.networkGsm",
        _ => "testLab.networkFull",
    }
}

fn nav_label_key(key: NavKey) -> &'static str {
    match key {
        NavKey::Back => "testLab.navBack",
        NavKey::Home => "testLab.navHome",
        NavKey::Recents => "testLab.navRecents",
        NavKey::HideKeyboard => "testLab.navHideKeyboard",
    }
}

fn set_error(view: &mut AppView, message: String, cx: &mut Context<AppView>) {
    view.test_lab.busy = false;
    view.test_lab.status = Some(TestLabStatus {
        ok: false,
        text: message,
    });
    cx.notify();
}

impl AppView {
    fn test_lab_target(&self) -> Option<String> {
        if self.active_device.is_empty() {
            None
        } else {
            Some(self.active_device.clone())
        }
    }

    fn begin_test_lab_op(&mut self) -> Option<(String, u64)> {
        let device = self.test_lab_target()?;
        if self.test_lab.busy || self.test_lab.loading {
            return None;
        }
        self.test_lab.busy = true;
        self.test_lab.status = None;
        Some((device, self.test_lab.generation))
    }

    pub fn open_test_lab(&mut self, cx: &mut Context<Self>) {
        self.show_settings_menu = false;
        self.test_lab.open = true;
        self.test_lab.reset_for_device(&self.active_device);
        if !self.active_device.is_empty() {
            self.load_test_lab_state(cx);
        }
        cx.notify();
    }

    pub fn close_test_lab(&mut self, cx: &mut Context<Self>) {
        self.test_lab.open = false;
        self.test_lab.busy = false;
        self.test_lab.loading = false;
        self.test_lab.pending_network_profile = None;
        self.test_lab.generation = self.test_lab.generation.wrapping_add(1);
        cx.notify();
    }

    pub fn load_test_lab_state(&mut self, cx: &mut Context<Self>) {
        let device = self.active_device.clone();
        if device.is_empty() || self.test_lab.busy {
            return;
        }
        self.test_lab.device = device.clone();
        self.test_lab.loading = true;
        let generation = self.test_lab.generation;
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::read_state(&device, path).await;
            let _ = tx.send(UiMessage::TestLabState {
                device,
                result,
                generation,
            });
        });
        cx.notify();
    }

    pub fn test_lab_toggle(&mut self, toggle: ToolToggle, enabled: bool, cx: &mut Context<Self>) {
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let action = self.tr(toggle_label_key(toggle));
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::apply_toggle(&device, toggle, enabled, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: true,
            });
        });
        cx.notify();
    }

    pub fn test_lab_font_scale(&mut self, delta: i32, cx: &mut Context<Self>) {
        let current = self.test_lab.state.font_scale;
        let target = next_scale(current, delta, FONT_SCALES);
        if (target - current).abs() < 0.001 {
            return;
        }
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let action = self.tr("testLab.fontScale");
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::set_font_scale(&device, target, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: true,
            });
        });
        cx.notify();
    }

    pub fn test_lab_display_scale(&mut self, delta: i32, cx: &mut Context<Self>) {
        let current = self.test_lab.state.display_scale;
        let target = next_scale(current, delta, DISPLAY_SCALES);
        if (target - current).abs() < 0.001 {
            return;
        }
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let action = self.tr("testLab.displayScale");
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::set_display_scale(&device, target, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: true,
            });
        });
        cx.notify();
    }

    pub fn test_lab_nav(&mut self, key: NavKey, cx: &mut Context<Self>) {
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let action = self.tr(nav_label_key(key));
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::run_nav_key(&device, key, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: false,
            });
        });
        cx.notify();
    }

    pub fn test_lab_type_text(&mut self, cx: &mut Context<Self>) {
        let text = self.test_lab.type_input.read(cx).value().to_string();
        if type_text_command(&text).is_err() {
            set_error(self, self.tr("testLab.typeAsciiOnly"), cx);
            return;
        }
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let action = self.tr("testLab.typeAction");
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::type_text(&device, &text, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: false,
            });
        });
        cx.notify();
    }

    pub fn test_lab_deep_link(&mut self, cx: &mut Context<Self>) {
        let url = self
            .test_lab
            .deep_link_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if deep_link_command(&url).is_err() {
            set_error(self, self.tr("testLab.deepLinkInvalid"), cx);
            return;
        }
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let action = self.tr("testLab.openLink");
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::open_deep_link(&device, &url, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: false,
            });
        });
        cx.notify();
    }

    pub fn test_lab_screenshot(&mut self, cx: &mut Context<Self>) {
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let download_dir = self.state.paths.download_dir.clone();
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::capture_screenshot(&device, &download_dir, path).await;
            let _ = tx.send(UiMessage::TestLabScreenshot {
                device,
                result,
                generation,
            });
        });
        cx.notify();
    }

    pub fn test_lab_audit(&mut self, cx: &mut Context<Self>) {
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::run_accessibility_audit(&device, path).await;
            let _ = tx.send(UiMessage::TestLabAudit {
                device,
                result,
                generation,
            });
        });
        cx.notify();
    }

    pub fn test_lab_network_profile(&mut self, profile_id: &str, cx: &mut Context<Self>) {
        let Some(profile) = network_profile(profile_id) else {
            return;
        };
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        self.test_lab.pending_network_profile = Some(profile.id.to_string());
        let action = self.tr("testLab.networkProfile");
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::set_network_profile(&device, profile.id, path).await;
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action,
                result,
                refresh: true,
            });
        });
        cx.notify();
    }

    pub fn test_lab_emulator_action(
        &mut self,
        action: EmulatorAction,
        label_key: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some((device, generation)) = self.begin_test_lab_op() else {
            return;
        };
        if !is_emulator_serial(&device) {
            set_error(self, self.tr("testLab.emulatorOnly"), cx);
            return;
        }
        let action_label = self.tr(label_key);
        let tx = self.ui_tx.clone();
        let rt = self.rt.clone();
        let path = self.custom_path();
        rt.spawn(async move {
            let result = device_tools::run_emulator_action(&device, &action, path)
                .await
                .map(|_| String::new());
            let _ = tx.send(UiMessage::TestLabDone {
                device,
                generation,
                action: action_label,
                result,
                refresh: false,
            });
        });
        cx.notify();
    }

    pub fn test_lab_gps(&mut self, cx: &mut Context<Self>) {
        let text = self.test_lab.gps_input.read(cx).value().to_string();
        let Ok((lat, lon)) = parse_lat_lon(&text) else {
            set_error(self, self.tr("testLab.gpsInvalid"), cx);
            return;
        };
        self.test_lab_emulator_action(EmulatorAction::Gps { lat, lon }, "testLab.applyGps", cx);
    }

    pub fn test_lab_battery(&mut self, cx: &mut Context<Self>) {
        let text = self
            .test_lab
            .battery_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        let Ok(level) = text.parse::<u8>() else {
            set_error(self, self.tr("testLab.batteryInvalid"), cx);
            return;
        };
        if level > 100 {
            set_error(self, self.tr("testLab.batteryInvalid"), cx);
            return;
        }
        self.test_lab_emulator_action(EmulatorAction::Battery(level), "testLab.setBattery", cx);
    }

    pub fn test_lab_sms(&mut self, cx: &mut Context<Self>) {
        let text = self.test_lab.sms_input.read(cx).value().trim().to_string();
        if text.is_empty() || text.chars().any(|character| character.is_control()) {
            set_error(self, self.tr("testLab.smsInvalid"), cx);
            return;
        }
        self.test_lab_emulator_action(EmulatorAction::Sms(text), "testLab.sendSms", cx);
    }

    pub fn test_lab_snapshot(&mut self, save: bool, cx: &mut Context<Self>) {
        let name = self
            .test_lab
            .snapshot_input
            .read(cx)
            .value()
            .trim()
            .to_string();
        if save {
            self.test_lab_emulator_action(
                EmulatorAction::SaveSnapshot(name),
                "testLab.saveSnapshot",
                cx,
            );
        } else {
            self.test_lab_emulator_action(
                EmulatorAction::LoadSnapshot(name),
                "testLab.loadSnapshot",
                cx,
            );
        }
    }

    pub fn copy_test_lab_report(&mut self, cx: &mut Context<Self>) {
        let Some(report) = self.test_lab.report.clone() else {
            return;
        };
        cx.write_to_clipboard(ClipboardItem::new_string(report));
        self.test_lab.status = Some(TestLabStatus {
            ok: true,
            text: self.tr("testLab.reportCopied"),
        });
        cx.notify();
    }

    pub fn handle_test_lab_state(
        &mut self,
        device: String,
        result: Result<DeviceToolState, String>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if self.test_lab.device != device || self.test_lab.generation != generation {
            return;
        }
        self.test_lab.loading = false;
        match result {
            Ok(state) => {
                self.test_lab.state = state;
                self.test_lab.loaded = true;
            }
            Err(error) => {
                self.test_lab.loaded = false;
                self.test_lab.status = Some(TestLabStatus {
                    ok: false,
                    text: self.trf("testLab.stateFailed", &[("error", &error)]),
                });
            }
        }
        cx.notify();
    }

    pub fn handle_test_lab_done(
        &mut self,
        device: String,
        action: String,
        result: Result<String, String>,
        refresh: bool,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if self.test_lab.device != device || self.test_lab.generation != generation {
            return;
        }
        self.test_lab.busy = false;
        let pending_profile = self.test_lab.pending_network_profile.take();
        match result {
            Ok(_) => {
                if let Some(profile) = pending_profile {
                    self.test_lab.network_profile = profile;
                }
                if action == self.tr("testLab.typeAction") {
                    self.clear_test_lab_type_input = true;
                }
                let message = self.trf("testLab.operationDone", &[("action", &action)]);
                self.test_lab.status = Some(TestLabStatus {
                    ok: true,
                    text: message.clone(),
                });
                self.logs.add(message, Some(LogLevel::Ok));
                if refresh {
                    self.load_test_lab_state(cx);
                }
            }
            Err(error) => {
                let message = self.trf(
                    "testLab.operationFailed",
                    &[("action", &action), ("error", &error)],
                );
                self.test_lab.status = Some(TestLabStatus {
                    ok: false,
                    text: message.clone(),
                });
                self.logs.add(message, Some(LogLevel::Err));
            }
        }
        cx.notify();
    }

    pub fn handle_test_lab_screenshot(
        &mut self,
        device: String,
        result: Result<std::path::PathBuf, String>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if self.test_lab.device != device || self.test_lab.generation != generation {
            return;
        }
        self.test_lab.busy = false;
        match result {
            Ok(path) => {
                let path_text = path.to_string_lossy().to_string();
                let message = self.trf("testLab.screenshotSaved", &[("path", &path_text)]);
                self.test_lab.status = Some(TestLabStatus {
                    ok: true,
                    text: message.clone(),
                });
                self.logs.add(message, Some(LogLevel::Ok));
            }
            Err(error) => {
                let action = self.tr("testLab.takeScreenshot");
                let message = self.trf(
                    "testLab.operationFailed",
                    &[("action", &action), ("error", &error)],
                );
                self.test_lab.status = Some(TestLabStatus {
                    ok: false,
                    text: message.clone(),
                });
                self.logs.add(message, Some(LogLevel::Err));
            }
        }
        cx.notify();
    }

    pub fn handle_test_lab_audit(
        &mut self,
        device: String,
        result: Result<String, String>,
        generation: u64,
        cx: &mut Context<Self>,
    ) {
        if self.test_lab.device != device || self.test_lab.generation != generation {
            return;
        }
        self.test_lab.busy = false;
        match result {
            Ok(report) => {
                self.test_lab.report = Some(report);
                self.test_lab
                    .report_scroll
                    .set_offset(gpui_kit::point(px(0.), px(0.)));
                let message = self.tr("testLab.auditDone");
                self.test_lab.status = Some(TestLabStatus {
                    ok: true,
                    text: message.clone(),
                });
                self.logs.add(message, Some(LogLevel::Ok));
            }
            Err(error) => {
                let action = self.tr("testLab.runAudit");
                let message = self.trf(
                    "testLab.operationFailed",
                    &[("action", &action), ("error", &error)],
                );
                self.test_lab.status = Some(TestLabStatus {
                    ok: false,
                    text: message.clone(),
                });
                self.logs.add(message, Some(LogLevel::Err));
            }
        }
        cx.notify();
    }

    pub fn sync_test_lab_device(&mut self, cx: &mut Context<Self>) {
        if self.test_lab.open && self.test_lab.device != self.active_device {
            self.test_lab.reset_for_device(&self.active_device);
            if !self.active_device.is_empty() {
                self.load_test_lab_state(cx);
            }
        }
    }
}

pub fn render(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    let device = view.active_device.clone();
    let emulator = is_emulator_serial(&device);
    let disconnected = device.is_empty();
    let base_disabled =
        disconnected || view.test_lab.busy || view.test_lab.loading || !view.test_lab.loaded;
    let emulator_disabled = base_disabled || !emulator;

    let mut panel = modal_panel("test-lab-panel", t, 620.).aria_label(view.tr("testLab.title"));

    // Header: title, device target and close icon.
    let close_label = view.tr("common.close");
    let mut title_row = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .child(
            Icon::new(IconName::FlaskConical)
                .size(px(17.))
                .text_color(t.accent_text),
        )
        .child(modal_title(view.tr("testLab.title"), t))
        .child(div().flex_1());
    title_row = title_row.child(
        Button::new("test-lab-close-icon")
            .ghost()
            .compact()
            .icon(IconName::X)
            .tooltip(close_label.clone())
            .accessibility_label(close_label.clone())
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_test_lab(cx);
                this.focus_handle.focus(window, cx);
            })),
    );
    panel = panel.child(title_row);

    let mut target_row = div().flex_row_dir(cx).items_center().gap_2().flex_wrap();
    if disconnected {
        target_row = target_row.child(div().flex_1().min_w_0().child(inline_error(
            "test-lab-no-device",
            view.tr("testLab.noDevice"),
            t,
        )));
    } else {
        let target = view.trf("testLab.target", &[("device", &device)]);
        target_row = target_row
            .child(
                Icon::new(IconName::Smartphone)
                    .size(px(13.))
                    .text_color(t.text_muted),
            )
            .child(
                div()
                    .min_w_0()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(t.text_secondary)
                    .child(crate::widgets::accessible_text(target)),
            );
        if emulator {
            target_row = target_row.child(status_tag(
                view.tr("testLab.emulatorBadge"),
                TagVariant::Secondary,
            ));
        }
        let refresh_label = view.tr("testLab.refresh");
        target_row = target_row.child(div().flex_1()).child(
            Button::new("test-lab-refresh")
                .small()
                .compact()
                .icon(IconName::RefreshCw)
                .label(refresh_label.clone())
                .loading(view.test_lab.loading)
                .disabled(view.test_lab.loading || view.test_lab.busy)
                .accessibility_label(refresh_label)
                .on_click(cx.listener(|this, _, _, cx| this.load_test_lab_state(cx))),
        );
    }
    panel = panel.child(target_row);
    if view.test_lab.loading {
        panel = panel.child(caption_text(view.tr("testLab.loading"), t));
    }

    // Tabs.
    let tabs = [
        (TestLabTab::Display, "testLab.tabDisplay"),
        (TestLabTab::Input, "testLab.tabInput"),
        (TestLabTab::Emulator, "testLab.tabEmulator"),
        (TestLabTab::Accessibility, "testLab.tabAccessibility"),
    ];
    let selected_index = tabs
        .iter()
        .position(|(tab, _)| *tab == view.test_lab.tab)
        .unwrap_or(0);
    let tab_bar = TabBar::new("test-lab-tabs")
        .pill()
        .selected_index(selected_index)
        .children(tabs.iter().map(|(_, key)| {
            let label = view.tr(key);
            Tab::new().label(label.clone()).aria_label(label)
        }))
        .on_click(cx.listener(|this, index: &usize, _, cx| {
            this.test_lab.tab = match *index {
                1 => TestLabTab::Input,
                2 => TestLabTab::Emulator,
                3 => TestLabTab::Accessibility,
                _ => TestLabTab::Display,
            };
            cx.notify();
        }))
        .min_w_0();
    panel = panel.child(tab_bar);

    let body = match view.test_lab.tab {
        TestLabTab::Display => render_display(view, t, cx, base_disabled),
        TestLabTab::Input => render_input(view, t, cx, base_disabled),
        TestLabTab::Emulator => render_emulator(view, t, cx, emulator_disabled, emulator),
        TestLabTab::Accessibility => render_accessibility(view, t, cx, base_disabled),
    };
    panel = panel.child(body);

    if view.test_lab.busy && view.test_lab.status.is_none() {
        panel = panel.child(caption_text(view.tr("testLab.working"), t));
    }
    if let Some(status) = &view.test_lab.status {
        let color = if status.ok { t.status_ok } else { t.status_err };
        let icon = if status.ok {
            IconName::CircleCheck
        } else {
            IconName::CircleX
        };
        panel = panel.child(
            div()
                .id("test-lab-status")
                .test_support()
                .role(Role::Status)
                .aria_label(status.text.clone())
                .aria_value(status.text.clone())
                .flex_row_dir(cx)
                .items_start()
                .gap_2()
                .w_full()
                .p_2()
                .rounded(px(4.))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_base)
                .child(Icon::new(icon).size(px(14.)).text_color(color).flex_none())
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(12.))
                        .line_height(px(17.))
                        .text_color(t.text_secondary)
                        .child(crate::widgets::accessible_text(status.text.clone())),
                ),
        );
    }

    panel = panel.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_flex_end()
            .gap_2()
            .child(
                Button::new("test-lab-close")
                    .primary()
                    .label(close_label)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.close_test_lab(cx);
                        this.focus_handle.focus(window, cx);
                    })),
            ),
    );
    panel
}

fn render_display(view: &AppView, t: &Tokens, cx: &mut Context<AppView>, disabled: bool) -> Div {
    let mut section = div().flex().flex_col().gap_4().w_full();

    section = section.child(section_header_with_icon(
        IconName::Smartphone,
        view.tr("testLab.displaySection"),
        t,
    ));
    section = section.child(toggle_grid(
        view,
        t,
        cx,
        disabled,
        &[
            ToolToggle::DarkMode,
            ToolToggle::TalkBack,
            ToolToggle::BoldText,
            ToolToggle::InvertColors,
            ToolToggle::AnimationsOff,
        ],
    ));

    section = section.child(section_header_with_icon(
        IconName::Bug,
        view.tr("testLab.debugSection"),
        t,
    ));
    section = section.child(toggle_grid(
        view,
        t,
        cx,
        disabled,
        &[
            ToolToggle::LayoutBounds,
            ToolToggle::ShowTaps,
            ToolToggle::PointerLocation,
        ],
    ));

    section = section.child(section_header_with_icon(
        IconName::Wifi,
        view.tr("testLab.networkSection"),
        t,
    ));
    section = section.child(toggle_grid(
        view,
        t,
        cx,
        disabled,
        &[
            ToolToggle::AirplaneMode,
            ToolToggle::Wifi,
            ToolToggle::MobileData,
        ],
    ));

    section = section.child(section_header_with_icon(
        IconName::Gauge,
        view.tr("testLab.scalingSection"),
        t,
    ));
    let font_label = view.tr("testLab.fontScale");
    let display_label = view.tr("testLab.displayScale");
    let font_current = view.test_lab.state.font_scale;
    let display_current = view.test_lab.state.display_scale;
    let font_down = next_scale(font_current, -1, FONT_SCALES);
    let font_up = next_scale(font_current, 1, FONT_SCALES);
    let display_down = next_scale(display_current, -1, DISPLAY_SCALES);
    let display_up = next_scale(display_current, 1, DISPLAY_SCALES);
    let mut scales = div().flex_row_dir(cx).items_start().gap_3().w_full();
    scales = scales
        .child(div().flex_1().min_w_0().child(scale_control(
            view,
            t,
            cx,
            "font",
            &font_label,
            format!("{font_current:.2}×"),
            disabled || (font_down - font_current).abs() < 0.001,
            disabled || (font_up - font_current).abs() < 0.001,
            |this, delta, cx| this.test_lab_font_scale(delta, cx),
        )))
        .child(div().flex_1().min_w_0().child(scale_control(
            view,
            t,
            cx,
            "display",
            &display_label,
            format!(
                "{display_current:.2}× · {} dpi",
                view.test_lab.state.density
            ),
            disabled || (display_down - display_current).abs() < 0.001,
            disabled || (display_up - display_current).abs() < 0.001,
            |this, delta, cx| this.test_lab_display_scale(delta, cx),
        )));
    section = section.child(scales);
    section
}

fn toggle_grid(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
    disabled: bool,
    toggles: &[ToolToggle],
) -> Div {
    let mut rows = div().flex().flex_col().gap_2().w_full();
    for chunk in toggles.chunks(2) {
        let mut row = div().flex_row_dir(cx).items_start().gap_3().w_full();
        for &toggle in chunk {
            let label = view.tr(toggle_label_key(toggle));
            let checked = view.test_lab.state.toggle(toggle);
            row = row.child(div().flex_1().min_w_0().child(switch_row_state(
                toggle_id(toggle),
                label,
                None,
                None,
                checked,
                disabled,
                t,
                cx.listener(move |this, enabled, _, cx| {
                    this.test_lab_toggle(toggle, *enabled, cx);
                }),
            )));
        }
        if chunk.len() == 1 {
            row = row.child(div().flex_1());
        }
        rows = rows.child(row);
    }
    rows
}

#[allow(clippy::too_many_arguments)]
fn scale_control(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
    id_prefix: &'static str,
    label: &str,
    value: String,
    dec_disabled: bool,
    inc_disabled: bool,
    on_step: impl Fn(&mut AppView, i32, &mut Context<AppView>) + Copy + 'static,
) -> Div {
    let dec_label = view.trf("testLab.decreaseLabel", &[("label", label)]);
    let inc_label = view.trf("testLab.increaseLabel", &[("label", label)]);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .rounded(px(4.))
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_base)
        .child(label_text(label.to_string(), t))
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(
                    Button::new(ElementId::Name(format!("test-lab-{id_prefix}-dec").into()))
                        .small()
                        .compact()
                        .label("−")
                        .tooltip(dec_label.clone())
                        .accessibility_label(dec_label)
                        .disabled(dec_disabled)
                        .on_click(cx.listener(move |this, _, _, cx| on_step(this, -1, cx))),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_align(TextAlign::Center)
                        .text_size(px(13.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_base)
                        .child(crate::widgets::accessible_text(value)),
                )
                .child(
                    Button::new(ElementId::Name(format!("test-lab-{id_prefix}-inc").into()))
                        .small()
                        .compact()
                        .label("+")
                        .tooltip(inc_label.clone())
                        .accessibility_label(inc_label)
                        .disabled(inc_disabled)
                        .on_click(cx.listener(move |this, _, _, cx| on_step(this, 1, cx))),
                ),
        )
}

fn render_input(view: &AppView, t: &Tokens, cx: &mut Context<AppView>, disabled: bool) -> Div {
    let mut section = div().flex().flex_col().gap_4().w_full();

    section = section.child(section_header_with_icon(
        IconName::Smartphone,
        view.tr("testLab.navSection"),
        t,
    ));
    let nav_items = [
        (NavKey::Back, IconName::ChevronLeft, "test-lab-nav-back"),
        (NavKey::Home, IconName::House, "test-lab-nav-home"),
        (NavKey::Recents, IconName::List, "test-lab-nav-recents"),
        (
            NavKey::HideKeyboard,
            IconName::Keyboard,
            "test-lab-nav-hide-keyboard",
        ),
    ];
    let mut nav_row = div().flex_row_dir(cx).items_center().gap_2().flex_wrap();
    for (key, icon, id) in nav_items {
        let label = view.tr(nav_label_key(key));
        nav_row = nav_row.child(
            Button::new(id)
                .small()
                .compact()
                .icon(icon)
                .label(label.clone())
                .accessibility_label(label)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| this.test_lab_nav(key, cx))),
        );
    }
    section = section.child(nav_row);

    section = section.child(section_header_with_icon(
        IconName::Type,
        view.tr("testLab.textSection"),
        t,
    ));
    let type_label = view.tr("testLab.typeText");
    let type_value = view.test_lab.type_input.read(cx).value().trim().to_string();
    let type_action = view.tr("testLab.typeAction");
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label_text(type_label.clone(), t))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&view.test_lab.type_input)
                                .id("test-lab-type-input")
                                .aria_label(type_label),
                        ),
                    )
                    .child(
                        Button::new("test-lab-type-btn")
                            .label(type_action.clone())
                            .accessibility_label(type_action)
                            .disabled(disabled || type_value.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.test_lab_type_text(cx);
                            })),
                    ),
            )
            .child(caption_text(view.tr("testLab.typeHint"), t)),
    );

    section = section.child(section_header_with_icon(
        IconName::Link2,
        view.tr("testLab.linkSection"),
        t,
    ));
    let link_label = view.tr("testLab.deepLinkLabel");
    let link_value = view
        .test_lab
        .deep_link_input
        .read(cx)
        .value()
        .trim()
        .to_string();
    let open_label = view.tr("testLab.openLink");
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label_text(link_label.clone(), t))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&view.test_lab.deep_link_input)
                                .id("test-lab-deep-link-input")
                                .aria_label(link_label),
                        ),
                    )
                    .child(
                        Button::new("test-lab-deep-link-btn")
                            .label(open_label.clone())
                            .accessibility_label(open_label)
                            .disabled(disabled || link_value.is_empty())
                            .on_click(cx.listener(|this, _, _, cx| this.test_lab_deep_link(cx))),
                    ),
            ),
    );

    section = section.child(section_header_with_icon(
        IconName::Camera,
        view.tr("testLab.captureSection"),
        t,
    ));
    let screenshot_label = view.tr("testLab.takeScreenshot");
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(
                div().flex_row_dir(cx).items_center().gap_2().child(
                    Button::new("test-lab-screenshot-btn")
                        .icon(IconName::Camera)
                        .label(screenshot_label.clone())
                        .accessibility_label(screenshot_label)
                        .disabled(disabled)
                        .on_click(cx.listener(|this, _, _, cx| this.test_lab_screenshot(cx))),
                ),
            )
            .child(caption_text(view.tr("testLab.screenshotHint"), t)),
    );
    section
}

fn render_emulator(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
    disabled: bool,
    emulator: bool,
) -> Div {
    let mut section = div().flex().flex_col().gap_4().w_full();
    if !emulator {
        section = section.child(
            caption_text(view.tr("testLab.emulatorOnly"), t)
                .w_full()
                .min_w_0()
                .text_color(t.status_warn),
        );
    }

    section = section.child(section_header_with_icon(
        IconName::Wifi,
        view.tr("testLab.networkProfile"),
        t,
    ));
    let mut network_row = div().flex_row_dir(cx).items_center().gap_2().flex_wrap();
    for profile in NETWORK_PROFILES {
        let selected = view.test_lab.network_profile == profile.id;
        let label = view.tr(network_label_key(profile.id));
        let profile_id = profile.id;
        let mut button = Button::new(ElementId::Name(
            format!("test-lab-network-{}", profile.id).into(),
        ))
        .small()
        .compact()
        .label(label.clone())
        .accessibility_label(label)
        .toggled(selected)
        .disabled(disabled);
        if selected {
            button = button.primary().selected(true);
        }
        network_row = network_row.child(button.on_click(
            cx.listener(move |this, _, _, cx| this.test_lab_network_profile(profile_id, cx)),
        ));
    }
    section = section.child(network_row);

    section = section.child(section_header_with_icon(
        IconName::Beaker,
        view.tr("testLab.deviceControlSection"),
        t,
    ));
    let mut controls = div().flex_row_dir(cx).items_center().gap_2().flex_wrap();
    let emulator_actions: [(&'static str, IconName, &'static str, EmulatorAction); 3] = [
        (
            "test-lab-rotate",
            IconName::RotateCw,
            "testLab.rotate",
            EmulatorAction::Rotate,
        ),
        (
            "test-lab-fingerprint",
            IconName::FingerprintPattern,
            "testLab.fingerprint",
            EmulatorAction::Fingerprint,
        ),
        (
            "test-lab-call",
            IconName::PhoneCall,
            "testLab.incomingCall",
            EmulatorAction::IncomingCall,
        ),
    ];
    for (id, icon, key, action) in emulator_actions {
        let label = view.tr(key);
        controls = controls.child(
            Button::new(id)
                .small()
                .compact()
                .icon(icon)
                .label(label.clone())
                .accessibility_label(label)
                .disabled(disabled)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.test_lab_emulator_action(action.clone(), key, cx);
                })),
        );
    }
    section = section.child(controls);

    // GPS.
    let gps_label = view.tr("testLab.gpsLabel");
    let gps_action = view.tr("testLab.applyGps");
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label_text(gps_label.clone(), t))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&view.test_lab.gps_input)
                                .id("test-lab-gps-input")
                                .aria_label(gps_label),
                        ),
                    )
                    .child(
                        Button::new("test-lab-gps-btn")
                            .icon(IconName::MapPin)
                            .label(gps_action.clone())
                            .accessibility_label(gps_action)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| this.test_lab_gps(cx))),
                    ),
            ),
    );

    // Battery.
    let battery_label = view.tr("testLab.batteryLabel");
    let set_battery = view.tr("testLab.setBattery");
    let charging_on = view.tr("testLab.chargingOn");
    let charging_off = view.tr("testLab.chargingOff");
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label_text(battery_label.clone(), t))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .flex_wrap()
                    .child(
                        div().w(px(120.)).child(
                            Input::new(&view.test_lab.battery_input)
                                .id("test-lab-battery-input")
                                .aria_label(battery_label),
                        ),
                    )
                    .child(
                        Button::new("test-lab-battery-btn")
                            .small()
                            .compact()
                            .icon(IconName::BatteryMedium)
                            .label(set_battery.clone())
                            .accessibility_label(set_battery)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| this.test_lab_battery(cx))),
                    )
                    .child(
                        Button::new("test-lab-charging-on")
                            .small()
                            .compact()
                            .label(charging_on.clone())
                            .accessibility_label(charging_on)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.test_lab_emulator_action(
                                    EmulatorAction::Charging(true),
                                    "testLab.chargingOn",
                                    cx,
                                );
                            })),
                    )
                    .child(
                        Button::new("test-lab-charging-off")
                            .small()
                            .compact()
                            .label(charging_off.clone())
                            .accessibility_label(charging_off)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.test_lab_emulator_action(
                                    EmulatorAction::Charging(false),
                                    "testLab.chargingOff",
                                    cx,
                                );
                            })),
                    ),
            ),
    );

    // SMS.
    let sms_label = view.tr("testLab.smsLabel");
    let send_sms = view.tr("testLab.sendSms");
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label_text(sms_label.clone(), t))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&view.test_lab.sms_input)
                                .id("test-lab-sms-input")
                                .aria_label(sms_label),
                        ),
                    )
                    .child(
                        Button::new("test-lab-sms-btn")
                            .icon(IconName::MessageSquare)
                            .label(send_sms.clone())
                            .accessibility_label(send_sms)
                            .disabled(disabled)
                            .on_click(cx.listener(|this, _, _, cx| this.test_lab_sms(cx))),
                    ),
            )
            .child(caption_text(
                view.trf("testLab.testNumberHint", &[("number", TEST_PHONE_NUMBER)]),
                t,
            )),
    );

    // Snapshots.
    let snapshot_label = view.tr("testLab.snapshotLabel");
    let save_label = view.tr("testLab.saveSnapshot");
    let load_label = view.tr("testLab.loadSnapshot");
    section = section.child(section_header_with_icon(
        IconName::Save,
        view.tr("testLab.snapshotsSection"),
        t,
    ));
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(label_text(snapshot_label.clone(), t))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        div().flex_1().min_w_0().child(
                            Input::new(&view.test_lab.snapshot_input)
                                .id("test-lab-snapshot-input")
                                .aria_label(snapshot_label),
                        ),
                    )
                    .child(
                        Button::new("test-lab-snapshot-save")
                            .small()
                            .compact()
                            .label(save_label.clone())
                            .accessibility_label(save_label)
                            .disabled(disabled)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.test_lab_snapshot(true, cx)),
                            ),
                    )
                    .child(
                        Button::new("test-lab-snapshot-load")
                            .small()
                            .compact()
                            .label(load_label.clone())
                            .accessibility_label(load_label)
                            .disabled(disabled)
                            .on_click(
                                cx.listener(|this, _, _, cx| this.test_lab_snapshot(false, cx)),
                            ),
                    ),
            ),
    );
    section
}

fn render_accessibility(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
    disabled: bool,
) -> Div {
    let mut section = div().flex().flex_col().gap_3().w_full();
    section = section.child(section_header_with_icon(
        IconName::Accessibility,
        view.tr("testLab.tabAccessibility"),
        t,
    ));
    section = section.child(
        caption_text(view.tr("testLab.auditHint"), t)
            .w_full()
            .min_w_0(),
    );
    let run_label = view.tr("testLab.runAudit");
    section = section.child(
        div().flex_row_dir(cx).items_center().gap_2().child(
            Button::new("test-lab-audit-btn")
                .icon(IconName::ScanSearch)
                .label(run_label.clone())
                .accessibility_label(run_label)
                .disabled(disabled)
                .on_click(cx.listener(|this, _, _, cx| this.test_lab_audit(cx))),
        ),
    );
    if let Some(report) = &view.test_lab.report {
        let copy_label = view.tr("testLab.copyReport");
        section = section.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(label_text(view.tr("testLab.reportTitle"), t))
                .child(div().flex_1())
                .child(
                    Button::new("test-lab-report-copy")
                        .ghost()
                        .small()
                        .compact()
                        .icon(IconName::Copy)
                        .tooltip(copy_label.clone())
                        .accessibility_label(copy_label)
                        .on_click(cx.listener(|this, _, _, cx| this.copy_test_lab_report(cx))),
                ),
        );
        let report_label = view.tr("testLab.reportTitle");
        section = section.child(
            div()
                .id("test-lab-report")
                .test_support()
                .role(Role::Document)
                .aria_label(report_label)
                .aria_value(report.clone())
                .w_full()
                .max_h(px(230.))
                .overflow_y_scroll()
                .track_scroll(&view.test_lab.report_scroll)
                .focusable()
                .tab_stop(true)
                .focus(|style| style.border_color(t.primary))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                    let max = this.test_lab.report_scroll.max_offset().y;
                    let mut offset = this.test_lab.report_scroll.offset();
                    let step = px(28.);
                    let bounds_height = this.test_lab.report_scroll.bounds().size.height;
                    let page = if bounds_height > step {
                        bounds_height - step
                    } else {
                        step
                    };
                    match event.keystroke.key.as_str() {
                        "up" => offset.y = (offset.y + step).min(px(0.)),
                        "down" => offset.y = (offset.y - step).max(-max),
                        "pageup" => offset.y = (offset.y + page).min(px(0.)),
                        "pagedown" => offset.y = (offset.y - page).max(-max),
                        "home" => offset.y = px(0.),
                        "end" => offset.y = -max,
                        _ => return,
                    }
                    this.test_lab.report_scroll.set_offset(offset);
                    cx.stop_propagation();
                    cx.notify();
                }))
                .p_2()
                .rounded(px(4.))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_base)
                .text_size(px(11.))
                .line_height(px(16.))
                .text_color(t.text_secondary)
                .child(crate::widgets::accessible_text(report.clone())),
        );
    } else {
        section = section.child(caption_text(view.tr("testLab.auditEmpty"), t));
    }
    section
}
