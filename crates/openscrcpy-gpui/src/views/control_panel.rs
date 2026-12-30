//! Control panel: capture mode tabs, mode-specific settings, performance grid,
//! bitrate/zoom sliders and the start/stop action.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::Tokens;
use crate::widgets::{
    caption_text, card, combo_row, combo_select, join_fragments, label_text, label_with_tooltip,
    panel, status_tag, switch_row, switch_row_state,
};

fn pure_hid_active(view: &AppView) -> bool {
    view.pure_hid_active()
}

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut main = div().flex().flex_col().gap_4().w_full().min_w_0();

    // ── Capture source tabs ─────────────────────────────────────────────
    let modes = [
        ("mirror", "controlPanel.screen"),
        ("camera", "controlPanel.camera"),
        ("desktop", "controlPanel.desktop"),
        ("mic", "controlPanel.microphone"),
    ];
    let selected_index = modes
        .iter()
        .position(|(id, _)| *id == view.config.session_mode)
        .unwrap_or(0);
    let tabs = TabBar::new("capture-tabs")
        .pill()
        .selected_index(selected_index)
        .children(modes.iter().map(|(id, label_key)| {
            let label = view.tr(label_key);
            let available = view.mode_available(id);
            let aria = if available {
                label.clone()
            } else {
                format!(
                    "{}: {}",
                    label,
                    view.mode_unavailable_reason(id).unwrap_or_default()
                )
            };
            Tab::new()
                .label(label)
                .aria_label(aria)
                .disabled(!available)
        }))
        .on_click(cx.listener(|this, index: &usize, _, cx| {
            let mode = match *index {
                1 => "camera",
                2 => "desktop",
                3 => "mic",
                _ => "mirror",
            };
            if !this.mode_available(mode) {
                return;
            }
            this.apply_field_select("sessionMode", mode);
            this.mark_config_dirty();
            cx.notify();
        }))
        .min_w_0();
    let unavailable: Vec<String> = modes
        .iter()
        .filter_map(|(id, label_key)| {
            let reason = view.mode_unavailable_reason(id)?;
            Some(format!("{}: {}", view.tr(label_key), reason))
        })
        .collect();
    let mut capture_card = card(t).p_2().gap_2().child(tabs);
    if !unavailable.is_empty() {
        capture_card = capture_card.child(caption_text(unavailable.join(" · "), t));
    }
    main = main.child(capture_card);

    // ── Engine configuration card ───────────────────────────────────────
    let is_running = view.session_running();
    let pure_hid = pure_hid_active(view);
    let mut badges = div().flex_row_dir(cx).items_center().gap_1();
    if view.config.session_mode == "mirror" && pure_hid {
        let key = if openscrcpy_core::session::is_wireless_device(&view.active_device) {
            "controlPanel.pureHid"
        } else {
            "controlPanel.otgOnly"
        };
        badges = badges.child(status_tag(view.tr(key), TagVariant::Secondary));
    }
    badges = badges.child(status_tag(
        if is_running {
            view.tr("controlPanel.active")
        } else {
            view.tr("controlPanel.ready")
        },
        if is_running {
            TagVariant::Success
        } else {
            TagVariant::Secondary
        },
    ));
    let audio_status = view.active_audio_status();
    if is_running && audio_status != "off" {
        let key = match audio_status {
            "ok" => "controlPanel.audioOk",
            "warning" => "controlPanel.audioWarning",
            "error" => "controlPanel.audioError",
            _ => "controlPanel.audioOff",
        };
        let variant = match audio_status {
            "ok" => TagVariant::Success,
            "warning" => TagVariant::Warning,
            _ => TagVariant::Danger,
        };
        badges = badges.child(status_tag(view.tr(key), variant));
    }

    let mut config_card = card(t).p_3().gap_2();
    config_card = config_card.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .flex_wrap()
            .gap_2()
            .child(
                div()
                    .min_w_0()
                    .text_size(px(13.))
                    .line_height(px(16.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_base)
                    .child(crate::widgets::accessible_text(
                        view.tr("controlPanel.engineConfiguration"),
                    )),
            )
            .child(badges.flex_wrap()),
    );

    let panel = match view.config.session_mode.as_str() {
        "camera" => render_camera(view, t, cx),
        "desktop" => render_desktop(view, t, cx),
        "mic" => render_mic(view, t, cx),
        _ => render_mirror(view, t, cx),
    };
    config_card = config_card.child(panel);
    main = main.child(config_card);

    // ── Start / Stop ────────────────────────────────────────────────────
    let start_label = match view.config.session_mode.as_str() {
        "camera" => view.tr("controlPanel.engageCamera"),
        "mic" => view.tr("controlPanel.startMicBridge"),
        "desktop" => view.tr("controlPanel.ejectToDesktop"),
        _ => {
            if pure_hid {
                if openscrcpy_core::session::is_wireless_device(&view.active_device) {
                    view.tr("controlPanel.pureHid")
                } else {
                    view.tr("controlPanel.initializeOtg")
                }
            } else {
                view.tr("controlPanel.startMission")
            }
        }
    };
    if !is_running {
        main = main.child(
            Button::new("start-session-btn")
                .primary()
                .label(start_label)
                .loading(view.is_starting)
                .disabled(view.is_starting || view.background_color_invalid())
                .on_click(cx.listener(|this, _, _, cx| this.start_session(cx))),
        );
    } else {
        main = main.child(
            Button::new("stop-session-btn")
                .danger()
                .label(view.tr("controlPanel.stopSession"))
                .on_click(cx.listener(|this, _, _, cx| this.stop_session(cx))),
        );
    }
    main
}

fn render_mirror(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let pure_hid = pure_hid_active(view);
    let mut section = div().flex().flex_col().gap_3();

    let show_keyboard = view.host_supports("keyboard");
    let show_mouse = view.host_supports("mouse");
    if show_keyboard || show_mouse {
        let mut input_panel = panel(t).p_3().gap_2();
        input_panel = input_panel
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(IconName::Keyboard)
                            .size(px(12.))
                            .text_color(t.text_muted),
                    )
                    .child(label_text(view.tr("controlPanel.inputEnhancements"), t)),
            )
            .child(caption_text(
                view.tr("controlPanel.inputEnhancementsDescription"),
                t,
            ));
        let mut hid_row = div().flex_row_dir(cx).items_start().gap_3();
        if show_keyboard {
            hid_row = hid_row.child(div().flex_1().min_w_0().child(switch_row(
                "hid-keyboard",
                view.tr("controlPanel.hidKeyboard"),
                Some(view.tr("controlPanel.hidKeyboardTooltip")),
                None,
                view.config.hid_keyboard.unwrap_or(false),
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| {
                        c.hid_keyboard = Some(*checked);
                        if !c.hid_keyboard.unwrap_or(false) && !c.hid_mouse.unwrap_or(false) {
                            c.otg_pure = Some(false);
                        }
                    });
                    cx.notify();
                }),
            )));
        }
        if show_mouse {
            hid_row = hid_row.child(div().flex_1().min_w_0().child(switch_row(
                "hid-mouse",
                view.tr("controlPanel.hidMouse"),
                Some(view.tr("controlPanel.hidMouseTooltip")),
                None,
                view.config.hid_mouse.unwrap_or(false),
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| {
                        c.hid_mouse = Some(*checked);
                        if !c.hid_keyboard.unwrap_or(false) && !c.hid_mouse.unwrap_or(false) {
                            c.otg_pure = Some(false);
                        }
                    });
                    cx.notify();
                }),
            )));
        }
        input_panel = input_panel.child(hid_row);
        let hid_active = (show_keyboard && view.config.hid_keyboard.unwrap_or(false))
            || (show_mouse && view.config.hid_mouse.unwrap_or(false));
        if hid_active && view.pure_hid_supported() {
            input_panel = input_panel.child(
                div()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(switch_row(
                        "otg-pure",
                        view.tr("controlPanel.pureHid"),
                        Some(view.tr("controlPanel.pureHidTooltip")),
                        None,
                        view.config.otg_pure.unwrap_or(false),
                        t,
                        cx.listener(|this, checked, _, cx| {
                            this.update_config(|c| c.otg_pure = Some(*checked));
                            cx.notify();
                        }),
                    )))
                    .child(div().flex_1()),
            );
        }
        section = section.child(input_panel);
    }

    let mut perf = div().flex().flex_col().gap_2();
    perf = perf.child(performance_grid(view, t, cx, true, true, pure_hid));
    if view.host_supports("video-bit-rate") {
        perf = perf.child(bitrate_slider(view, t, cx, pure_hid));
    }
    if pure_hid {
        perf = perf.opacity(0.45);
    }
    section = section.child(perf);
    section
}

fn render_camera(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_3();

    // Webcam pro tip.
    let tip_description = join_fragments(&[
        view.tr("controlPanel.webcamProTipTextBefore"),
        view.tr("controlPanel.webcamProTipObs"),
        view.tr("controlPanel.webcamProTipAndStart"),
        view.tr("controlPanel.webcamProTipVirtualCamera"),
        view.tr("controlPanel.webcamProTipTextAfter"),
    ]);
    let tip = panel(t)
        .p_2()
        .flex_row_dir(cx)
        .items_start()
        .gap_2()
        .child(
            Icon::new(IconName::Video)
                .size(px(15.))
                .text_color(t.accent_text)
                .mt(px(1.)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(label_text(view.tr("controlPanel.webcamProTip"), t))
                        .child(
                            Button::new("get-obs-btn")
                                .link()
                                .label(view.tr("controlPanel.getObs"))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.open_external_link("https://obsproject.com/", cx);
                                })),
                        ),
                )
                .child(caption_text(tip_description, t)),
        );
    section = section.child(tip);

    // Camera device + refresh lenses, on one row when it fits.
    let camera_label = view.tr("controlPanel.cameraDevice");
    let show_camera_id = view.host_supports("camera-id");
    let show_refresh = view.host_supports("list-cameras");
    if show_camera_id || show_refresh {
        let mut row = div()
            .flex_row_dir(cx)
            .items_center()
            .flex_wrap()
            .gap_2()
            .child(
                label_with_tooltip(
                    "camera-device-help",
                    camera_label.clone(),
                    view.tr("controlPanel.cameraDeviceTooltip"),
                    t,
                )
                .flex_none(),
            );
        if show_camera_id {
            row = row.child(div().flex_1().min_w(px(140.)).child(combo_select(
                "camera-device-select",
                camera_label,
                &view.combos.camera_id.state,
                view,
                t,
                cx,
                false,
            )));
        }
        if show_refresh {
            let refresh_label = view.tr("controlPanel.refreshLenses");
            row = row.child(
                Button::new("refresh-lenses-btn")
                    .flex_none()
                    .icon(IconName::RefreshCw)
                    .tooltip(view.tr("controlPanel.refreshLensesTooltip"))
                    .accessibility_label(refresh_label)
                    .loading(view.camera_refresh_in_flight)
                    .disabled(view.active_device.is_empty() || view.camera_refresh_in_flight)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let device = this.active_device.clone();
                        this.list_scrcpy_options(device, "--list-cameras".into(), cx);
                    })),
            );
        }
        section = section.child(row);
    }

    // Codec + aspect.
    let show_codec = view.host_supports("video-codec");
    let show_aspect = view.host_supports("camera-ar");
    if show_codec || show_aspect {
        let mut row = div().flex_row_dir(cx).gap_2();
        if show_codec {
            row = row.child(div().flex_1().min_w_0().child(combo_row(
                "camera-codec-select",
                view.tr("controlPanel.codec"),
                &view.combos.codec.state,
                view,
                t,
                cx,
                false,
            )));
        }
        if show_aspect {
            row = row.child(div().flex_1().min_w_0().child(combo_row(
                "camera-aspect-select",
                view.tr("controlPanel.aspect"),
                &view.combos.camera_aspect.state,
                view,
                t,
                cx,
                false,
            )));
        }
        section = section.child(row);
    }

    // Camera controls: torch + zoom.
    let show_torch = view.host_supports("camera-torch");
    let zoom_max = view.active_camera_zoom_max().unwrap_or(5.0);
    let show_zoom = view.host_supports("camera-zoom") && zoom_max > 1.005;
    if show_torch || show_zoom {
        let mut controls = panel(t).p_2().gap_1();
        if show_torch {
            controls = controls.child(switch_row(
                "camera-torch",
                view.tr("controlPanel.cameraTorch"),
                Some(view.tr("controlPanel.cameraTorchTooltip")),
                None,
                view.config.camera_torch.unwrap_or(false),
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| c.camera_torch = Some(*checked));
                    cx.notify();
                }),
            ));
        }
        if show_zoom {
            controls = controls.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(
                        div()
                            .flex_row_dir(cx)
                            .items_center()
                            .justify_between()
                            .child(label_with_tooltip(
                                "camera-zoom-help",
                                view.tr("controlPanel.cameraZoom"),
                                view.tr("controlPanel.cameraZoomTooltip"),
                                t,
                            ))
                            .child(
                                caption_text(
                                    format!(
                                        "{:.1}x",
                                        view.config.camera_zoom.unwrap_or(1.0).clamp(
                                            1.0,
                                            ((zoom_max.max(1.0) * 10.0).floor() / 10.0).max(1.0),
                                        )
                                    ),
                                    t,
                                )
                                .text_color(t.accent_text),
                            ),
                    )
                    .child(
                        Slider::new(&view.zoom_slider)
                            .accessibility_label(view.tr("controlPanel.cameraZoom")),
                    ),
            );
        }
        section = section.child(controls);
    }

    #[cfg(target_os = "linux")]
    if view.config.audio_enabled.unwrap_or(true) && view.audio_available() {
        section = section.child(switch_row(
            "camera-mic-sink",
            view.tr("controlPanel.cameraMicSink"),
            Some(view.tr("controlPanel.cameraMicSinkTooltip")),
            None,
            view.config.camera_mic_sink.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.camera_mic_sink = Some(*checked));
                cx.notify();
            }),
        ));
    }

    section = section.child(performance_grid(view, t, cx, true, false, false));
    if view.host_supports("video-bit-rate") {
        section = section.child(bitrate_slider(view, t, cx, false));
    }
    section
}

fn vd_slider_row(
    id: &'static str,
    label: String,
    tooltip: Option<String>,
    value: String,
    slider: &Entity<SliderState>,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> Div {
    let accessible_label = label.clone();
    let header = match tooltip {
        Some(tooltip) => label_with_tooltip(
            ElementId::Name(format!("{id}-help").into()),
            label,
            tooltip,
            t,
        ),
        None => label_text(label, t),
    };
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .child(header)
                .child(caption_text(value, t).text_color(t.accent_text)),
        )
        .child(Slider::new(slider).accessibility_label(accessible_label))
}

fn render_desktop(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_3();
    let mut engine = panel(t).p_3().gap_3();

    let lock_on = view.config.aspect_ratio_lock.unwrap_or(true);
    let ratio_lock = Button::new("ratio-lock-btn")
        .compact()
        .toggled(lock_on)
        .selected(lock_on)
        .icon(if lock_on {
            IconName::Lock
        } else {
            IconName::LockOpen
        })
        .label(view.tr("controlPanel.ratioLock"))
        .tooltip(view.tr("controlPanel.ratioLockTitle"))
        .when(lock_on, |b| b.primary())
        .on_click(cx.listener(|this, _, _, cx| {
            let next = !this.config.aspect_ratio_lock.unwrap_or(true);
            this.update_config(|c| c.aspect_ratio_lock = Some(next));
            cx.notify();
        }));
    let mut header_actions = div().flex_row_dir(cx).items_center().gap_2();
    if view.host_supports("flex-display") {
        let flex_on = view.config.flex_display.unwrap_or(false);
        let flex_toggle = Button::new("flex-display-btn")
            .compact()
            .label(view.tr("controlPanel.flexDisplay"))
            .accessibility_label(view.tr("controlPanel.flexDisplay"))
            .tooltip(view.tr("controlPanel.flexDisplayTooltip"))
            .toggled(flex_on)
            .selected(flex_on)
            .when(flex_on, |button| button.primary())
            .on_click(cx.listener(|this, _, _, cx| {
                let next = !this.config.flex_display.unwrap_or(false);
                this.update_config(|c| c.flex_display = Some(next));
                cx.notify();
            }));
        header_actions = header_actions.child(flex_toggle);
    }
    header_actions = header_actions.child(ratio_lock);
    let header = div()
        .flex_row_dir(cx)
        .items_center()
        .justify_between()
        .gap_2()
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(
                    Icon::new(IconName::Settings2)
                        .size(px(12.))
                        .text_color(t.text_muted),
                )
                .child(label_text(view.tr("controlPanel.virtualDisplayEngine"), t)),
        )
        .child(header_actions);
    engine = engine.child(header);

    // Width / height on the first row, UI scaling + quick presets on the second.
    let width_row = vd_slider_row(
        "vd-width",
        view.tr("controlPanel.width"),
        Some(view.tr("controlPanel.vdWidthTooltip")),
        format!(
            "{}px",
            view.config.vd_width.unwrap_or(1920).clamp(480, 3840)
        ),
        &view.vd_width_slider,
        t,
        cx,
    );
    let height_row = vd_slider_row(
        "vd-height",
        view.tr("controlPanel.height"),
        Some(view.tr("controlPanel.vdHeightTooltip")),
        format!(
            "{}px",
            view.config.vd_height.unwrap_or(1080).clamp(360, 2160)
        ),
        &view.vd_height_slider,
        t,
        cx,
    );
    let dpi_row = vd_slider_row(
        "vd-dpi",
        view.tr("controlPanel.uiScaling"),
        Some(view.tr("controlPanel.uiScalingTooltip")),
        format!("{} DPI", view.config.vd_dpi.unwrap_or(420).clamp(120, 640)),
        &view.vd_dpi_slider,
        t,
        cx,
    );
    let preset_select = combo_row(
        "vd-preset-select",
        view.tr("controlPanel.quickPresets"),
        &view.combos.vd_preset.state,
        view,
        t,
        cx,
        false,
    );
    engine = engine.child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_4()
                    .child(div().flex_1().min_w_0().child(width_row))
                    .child(div().flex_1().min_w_0().child(height_row)),
            )
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_4()
                    .child(div().flex_1().min_w_0().child(dpi_row))
                    .child(div().flex_1().min_w_0().child(preset_select)),
            ),
    );

    // Desktop mode eligibility (Android 17+, scrcpy 5.2+).
    if view.host_supports("vd-desktop-mode") {
        let supported = view
            .active_capabilities()
            .is_none_or(|caps| caps.supports_virtual_display_desktop_mode());
        let enabled = supported && view.config.vd_desktop_mode.unwrap_or(false);
        let hint =
            (!supported).then(|| view.trf("controlPanel.requiresAndroid", &[("version", "17")]));
        engine = engine.child(switch_row_state(
            "vd-desktop-mode",
            view.tr("controlPanel.vdDesktopMode"),
            Some(view.tr("controlPanel.vdDesktopModeTooltip")),
            hint,
            enabled,
            !supported,
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.vd_desktop_mode = Some(*checked));
                cx.notify();
            }),
        ));
    }

    // Display name.
    if view.host_supports("vd-name") {
        engine = engine.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(label_with_tooltip(
                    "vd-name-help",
                    view.tr("controlPanel.virtualDisplayName"),
                    view.tr("controlPanel.virtualDisplayNameTooltip"),
                    t,
                ))
                .child(
                    gpui_kit::component::input::Input::new(&view.vd_name_input)
                        .id("cp-vd-name")
                        .aria_label(view.tr("controlPanel.virtualDisplayName")),
                ),
        );
    }
    section = section.child(engine);
    section = section.child(performance_grid(view, t, cx, false, true, false));
    if view.host_supports("video-bit-rate") {
        section = section.child(bitrate_slider(view, t, cx, false));
    }

    if view.host_supports("background-color") {
        // Background color.
        let color = view.config.background_color.clone().unwrap_or_default();
        let valid_color = color.trim().is_empty()
            || openscrcpy_core::validate::is_valid_background_color(color.trim());
        let invalid_color = !color.trim().is_empty() && !valid_color;
        let swatch = if valid_color && !color.trim().is_empty() {
            parse_hex_color(color.trim()).unwrap_or(t.text_base)
        } else {
            t.bg_input
        };
        section = section.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(label_with_tooltip(
                    "bg-color-help",
                    view.tr("controlPanel.backgroundColor"),
                    view.tr("controlPanel.backgroundColorTooltip"),
                    t,
                ))
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .gap_2()
                        .child(
                            div()
                                .size(px(20.))
                                .rounded(px(2.))
                                .border_1()
                                .border_color(if invalid_color {
                                    t.status_err
                                } else {
                                    t.border_base
                                })
                                .bg(swatch),
                        )
                        .child(
                            div().flex_1().min_w_0().child(
                                gpui_kit::component::input::Input::new(
                                    &view.background_color_input,
                                )
                                .id("cp-background-color")
                                .aria_label(if invalid_color {
                                    format!(
                                        "{} — {}",
                                        view.tr("controlPanel.backgroundColor"),
                                        view.tr("controlPanel.backgroundColorInvalid")
                                    )
                                } else {
                                    view.tr("controlPanel.backgroundColor")
                                })
                                .when(invalid_color, |input| input.border_color(t.status_err)),
                            ),
                        )
                        .child(
                            Button::new("bg-color-clear")
                                .compact()
                                .label(view.tr("controlPanel.backgroundColorNone"))
                                .disabled(color.is_empty())
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.background_color_input.update(cx, |input, cx| {
                                        input.set_value("", window, cx);
                                    });
                                    this.update_config(|c| {
                                        c.background_color = Some(String::new())
                                    });
                                    cx.notify();
                                })),
                        ),
                )
                .when(invalid_color, |column| {
                    column.child(
                        caption_text(view.tr("controlPanel.backgroundColorInvalid"), t)
                            .text_color(t.status_err),
                    )
                }),
        );
    }
    section
}

fn parse_hex_color(value: &str) -> Option<Hsla> {
    let hex = value.strip_prefix('#')?;
    let expanded = match hex.len() {
        3 => hex.chars().flat_map(|c| [c, c]).collect::<String>(),
        6 => hex.to_string(),
        _ => return None,
    };
    let rgb_value = u32::from_str_radix(&expanded, 16).ok()?;
    Some(rgb(rgb_value).into())
}

fn render_mic(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let is_running = view.session_running();
    let mut section = div().flex().flex_col().gap_3();

    let mut bridge = panel(t).p_3().gap_2();
    let mut title_row = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .child(
            Icon::new(IconName::Mic)
                .size(px(12.))
                .text_color(t.text_muted),
        )
        .child(label_text(view.tr("controlPanel.micBridgeTitle"), t));
    if is_running {
        title_row =
            title_row.child(
                div().flex_1().flex_row_dir(cx).justify_flex_end().child(
                    caption_text(view.tr("controlPanel.micActive"), t).text_color(t.status_ok),
                ),
            );
    }
    bridge = bridge.child(title_row);

    // Mic meter: destination + level.
    let linux_routing = cfg!(target_os = "linux");
    let route = view.mic_routes.get(&view.active_device).cloned();
    let dest_text = if !is_running {
        caption_text(view.tr("controlPanel.micDestIdle"), t).text_color(t.text_muted)
    } else if !linux_routing {
        caption_text(view.tr("controlPanel.micDestOther"), t).text_color(t.text_muted)
    } else {
        match route {
            Some((sink, ok)) if !sink.is_empty() => {
                let label = if ok {
                    sink
                } else {
                    format!("{} ({})", sink, view.tr("controlPanel.audioWarning"))
                };
                caption_text(label, t).text_color(if ok { t.status_ok } else { t.status_warn })
            }
            _ => caption_text(view.tr("controlPanel.micDestSearching"), t).text_color(t.text_muted),
        }
    };
    bridge = bridge.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .child(caption_text(view.tr("controlPanel.micDestLabel"), t))
            .child(dest_text),
    );
    if is_running && linux_routing {
        let level = view.mic_levels.get(&view.active_device).copied();
        let width_pct = level
            .map(|db| (((db + 60) as f32) / 60.0).clamp(0.0, 1.0) * 100.0)
            .unwrap_or(0.0);
        bridge = bridge.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .justify_between()
                        .child(caption_text(view.tr("controlPanel.micLevelLabel"), t))
                        .child(caption_text(
                            level
                                .map(|db| format!("{db} dB"))
                                .unwrap_or_else(|| "—".into()),
                            t,
                        )),
                )
                .child(
                    div()
                        .id("mic-level-meter")
                        .role(Role::ProgressIndicator)
                        .aria_label(view.tr("controlPanel.micLevelLabel"))
                        .aria_value(
                            level
                                .map(|db| format!("{db} dB"))
                                .unwrap_or_else(|| "—".into()),
                        )
                        .h(px(8.))
                        .w_full()
                        .rounded(px(9999.))
                        .bg(t.bg_input)
                        .overflow_hidden()
                        .child(
                            div()
                                .h(px(8.))
                                .w(relative(width_pct / 100.0))
                                .rounded(px(9999.))
                                .bg(t.primary),
                        ),
                ),
        );
    }

    bridge = bridge.child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_row_dir(cx)
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(combo_row(
                        "mic-source-select",
                        view.tr("controlPanel.micSourceLabel"),
                        &view.combos.mic_source.state,
                        view,
                        t,
                        cx,
                        false,
                    )))
                    .child(div().flex_1().min_w_0().child(combo_row(
                        "mic-bitrate-select",
                        view.tr("controlPanel.micQualityLabel"),
                        &view.combos.mic_bitrate.state,
                        view,
                        t,
                        cx,
                        false,
                    ))),
            )
            .child(
                div()
                    .flex_row_dir(cx)
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(combo_row(
                        "mic-codec-select",
                        view.tr("controlPanel.micCodecLabel"),
                        &view.combos.mic_codec.state,
                        view,
                        t,
                        cx,
                        false,
                    )))
                    .child(div().flex_1()),
            ),
    );

    if view.host_supports("stay-awake") {
        bridge = bridge.child(switch_row(
            "mic-stay-awake",
            view.tr("sessionBehavior.stayAwake"),
            Some(view.tr("sessionBehavior.stayAwakeTooltip")),
            None,
            view.config.stay_awake.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.stay_awake = Some(*checked));
                cx.notify();
            }),
        ));
    }

    if view.host_supports("keep-active") {
        bridge = bridge.child(switch_row(
            "mic-keep-active",
            view.tr("sessionBehavior.keepActive"),
            Some(view.tr("sessionBehavior.keepActiveTooltip")),
            None,
            view.config.keep_active.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.keep_active = Some(*checked));
                cx.notify();
            }),
        ));
    }

    #[cfg(target_os = "linux")]
    {
        bridge = bridge.child(switch_row(
            "mic-denoise",
            view.tr("controlPanel.micDenoiseLabel"),
            Some(view.tr("controlPanel.micDenoiseTooltip")),
            None,
            view.config.mic_denoise.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.mic_denoise = Some(*checked));
                cx.notify();
            }),
        ));
        bridge = bridge.child(switch_row(
            "mic-default-source",
            view.tr("controlPanel.micSetDefaultSource"),
            Some(view.tr("controlPanel.micSetDefaultSourceTooltip")),
            None,
            view.config.mic_set_default_source.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.mic_set_default_source = Some(*checked));
                cx.notify();
            }),
        ));
    }
    let mic_destination_note = if cfg!(target_os = "linux") {
        view.tr("controlPanel.micDestLinux")
    } else {
        view.tr("controlPanel.micDestOther")
    };
    bridge = bridge.child(
        div()
            .flex()
            .flex_col()
            .gap(px(2.))
            .when(cfg!(target_os = "linux"), |this| {
                this.child(caption_text(view.tr("controlPanel.micBridgeDesc"), t))
            })
            .child(caption_text(view.tr("controlPanel.micAndroidReq"), t))
            .child(caption_text(mic_destination_note, t)),
    );
    section = section.child(bridge);

    section = section.child(caption_text(
        if is_running {
            view.tr("controlPanel.micStopHint")
        } else {
            view.tr("controlPanel.micStartHint")
        },
        t,
    ));
    section
}

fn performance_grid(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
    show_resolution: bool,
    show_codec: bool,
    disabled: bool,
) -> Div {
    let mut grid = div().flex().flex_col().gap_2();
    let mode = view.config.session_mode.as_str();
    let mut fields: Vec<Div> = Vec::new();
    let resolution_supported = if mode == "camera" {
        view.host_supports("camera-size")
    } else {
        view.host_supports("max-size")
    };
    if show_resolution && resolution_supported {
        fields.push(div().flex_1().min_w_0().child(combo_row(
            "res-select",
            view.tr("controlPanel.resolution"),
            &view.combos.resolution.state,
            view,
            t,
            cx,
            disabled,
        )));
    }
    if show_codec && view.host_supports("video-codec") {
        fields.push(div().flex_1().min_w_0().child(combo_row(
            "codec-select",
            view.tr("controlPanel.codec"),
            &view.combos.codec.state,
            view,
            t,
            cx,
            disabled,
        )));
    }
    let fps_flag = if mode == "camera" {
        "camera-fps"
    } else {
        "max-fps"
    };
    if view.host_supports(fps_flag) {
        fields.push(div().flex_1().min_w_0().child(combo_row(
            "fps-select",
            view.tr("controlPanel.fps"),
            &view.combos.fps.state,
            view,
            t,
            cx,
            disabled,
        )));
    }
    if view.host_supports("orientation") {
        fields.push(div().flex_1().min_w_0().child(combo_row(
            "rotation-select",
            view.tr("controlPanel.rotation"),
            &view.combos.rotation.state,
            view,
            t,
            cx,
            disabled,
        )));
    }
    let show_renderer = view.render_driver_support.supports_render_driver
        && view.host_supports("render-driver")
        && !view.render_driver_support.supported_drivers.is_empty();
    if show_renderer {
        fields.push(div().flex_1().min_w_0().child(combo_row(
            "renderer-select",
            view.tr("controlPanel.graphicsRenderer"),
            &view.combos.renderer.state,
            view,
            t,
            cx,
            disabled,
        )));
    }
    if !fields.is_empty() {
        let columns: usize = if show_resolution {
            3
        } else if fields.len() == 4 {
            4
        } else {
            3
        };
        let mut rows = div().flex().flex_col().gap_2();
        let mut iter = fields.into_iter().peekable();
        while iter.peek().is_some() {
            let mut row = div().flex_row_dir(cx).items_start().gap_2();
            for _ in 0..columns {
                let cell = iter.next().unwrap_or_else(|| div().flex_1());
                row = row.child(cell);
            }
            rows = rows.child(row);
        }
        grid = grid.child(rows);
    }

    let mut switches =
        div()
            .flex_row_dir(cx)
            .gap_3()
            .child(div().flex_1().child(switch_row_state(
                "vsync-switch",
                view.tr("controlPanel.vsync"),
                Some(view.tr("controlPanel.vsyncTooltip")),
                None,
                view.config.vsync.unwrap_or(true),
                disabled,
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| c.vsync = Some(*checked));
                    cx.notify();
                }),
            )));
    if view.host_supports("ignore-video-encoder-constraints") {
        switches = switches.child(
            div().flex_1().child(switch_row_state(
                "ignore-constraints-switch",
                view.tr("controlPanel.ignoreEncoderConstraints"),
                Some(view.tr("controlPanel.ignoreEncoderConstraintsTooltip")),
                None,
                view.config
                    .ignore_video_encoder_constraints
                    .unwrap_or(false),
                disabled,
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| {
                        c.ignore_video_encoder_constraints = Some(*checked);
                    });
                    cx.notify();
                }),
            )),
        );
    }
    grid = grid.child(switches);
    grid
}

fn bitrate_slider(view: &AppView, t: &Tokens, cx: &mut Context<AppView>, disabled: bool) -> Div {
    let value = view.config.bitrate.unwrap_or(8);
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .child(label_with_tooltip(
                    "bitrate-help",
                    view.tr("controlPanel.bitrate"),
                    view.tr("controlPanel.bitrateTooltip"),
                    t,
                ))
                .child(caption_text(format!("{value}M"), t).text_color(t.accent_text)),
        )
        .child(
            Slider::new(&view.bitrate_slider)
                .disabled(disabled)
                .accessibility_label(view.tr("controlPanel.bitrate")),
        )
}
