//! Control panel: capture mode tabs, mode-specific settings, performance grid,
//! bitrate/zoom sliders and the start/stop action (ports `ControlPanel.svelte`
//! and its child panels).

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::Tokens;
use crate::widgets::{
    caption_text, card, label_text, label_with_tooltip, panel, select_row, select_trigger,
    select_trigger_with_aria, status_tag, switch_row, switch_row_state,
};

fn resolution_options(view: &AppView) -> Vec<(String, String)> {
    vec![
        ("0".into(), view.tr("controlPanel.resolutionOriginal")),
        ("3840".into(), "4K".into()),
        ("2560".into(), "2K".into()),
        ("1920".into(), "1080p".into()),
        ("1600".into(), "900p".into()),
        ("1280".into(), "720p".into()),
        ("1024".into(), "576p".into()),
        ("800".into(), "480p".into()),
    ]
}

fn codec_options() -> Vec<(String, String)> {
    vec![
        ("h264".into(), "H.264".into()),
        ("h265".into(), "H.265".into()),
        ("av1".into(), "AV1".into()),
    ]
}

fn fps_options(view: &AppView) -> Vec<(String, String)> {
    vec![
        ("".into(), view.tr("controlPanel.rendererAuto")),
        ("30".into(), "30".into()),
        ("60".into(), "60".into()),
        ("90".into(), "90".into()),
        ("120".into(), "120".into()),
    ]
}

fn rotation_options() -> Vec<(String, String)> {
    vec![
        ("0".into(), "0°".into()),
        ("270".into(), "-90°".into()),
        ("90".into(), "+90°".into()),
        ("180".into(), "180°".into()),
    ]
}

fn option_label(options: &[(String, String)], value: &str) -> String {
    options
        .iter()
        .find(|(v, _)| v == value)
        .map(|(_, label)| label.clone())
        .unwrap_or_else(|| value.to_string())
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
        .children([
            Tab::new().label(view.tr("controlPanel.screen")),
            Tab::new().label(view.tr("controlPanel.camera")),
            Tab::new().label(view.tr("controlPanel.desktop")),
            Tab::new().label(view.tr("controlPanel.microphone")),
        ])
        .on_click(cx.listener(|this, index: &usize, _, cx| {
            let mode = match *index {
                1 => "camera",
                2 => "desktop",
                3 => "mic",
                _ => "mirror",
            };
            this.apply_field_select("sessionMode", mode);
            this.mark_config_dirty();
            cx.notify();
        }))
        .min_w_0();
    let capture_label = div()
        .flex_none()
        .text_size(px(13.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.text_secondary)
        .child(view.tr("controlPanel.captureSource"));
    main = main.child(
        card(t).p_3().child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_3()
                .child(capture_label)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex_row_dir(cx)
                        .items_center()
                        .justify_flex_end()
                        .child(tabs),
                ),
        ),
    );

    // ── Engine configuration card ───────────────────────────────────────
    let is_running = view.session_running();
    let pure_hid = (view.config.hid_keyboard.unwrap_or(false)
        || view.config.hid_mouse.unwrap_or(false))
        && view.config.otg_pure.unwrap_or(false);
    let mut badges = div().flex_row_dir(cx).items_center().gap_1();
    if view.config.session_mode == "mirror" && pure_hid {
        badges = badges.child(status_tag(
            view.tr("controlPanel.otgOnly"),
            TagVariant::Secondary,
        ));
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

    let mut config_card = card(t).p_3().gap_3();
    config_card = config_card.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .pb_2()
            .border_b_1()
            .border_color(t.border_base)
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_base)
                    .child(view.tr("controlPanel.engineConfiguration")),
            )
            .child(badges),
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
                view.tr("controlPanel.initializeOtg")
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
                .disabled(view.is_starting)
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
    let pure_hid = (view.config.hid_keyboard.unwrap_or(false)
        || view.config.hid_mouse.unwrap_or(false))
        && view.config.otg_pure.unwrap_or(false);
    let mut section = div().flex().flex_col().gap_3();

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
    hid_row = hid_row
        .child(div().flex_1().min_w_0().child(switch_row(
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
        )))
        .child(div().flex_1().min_w_0().child(switch_row(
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
    input_panel = input_panel.child(hid_row);
    if view.config.hid_keyboard.unwrap_or(false) || view.config.hid_mouse.unwrap_or(false) {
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

    let mut perf = div().flex().flex_col().gap_2();
    perf = perf.child(performance_grid(view, t, cx, true, true, pure_hid));
    perf = perf.child(bitrate_slider(view, t, cx, pure_hid));
    if pure_hid {
        perf = perf.opacity(0.45);
    }
    section = section.child(perf);
    section
}

fn render_camera(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_3();

    // Webcam pro tip.
    let tip_description = format!(
        "{} {} {} {} {}",
        view.tr("controlPanel.webcamProTipTextBefore"),
        view.tr("controlPanel.webcamProTipObs"),
        view.tr("controlPanel.webcamProTipAndStart"),
        view.tr("controlPanel.webcamProTipVirtualCamera"),
        view.tr("controlPanel.webcamProTipTextAfter"),
    );
    let tip = panel(t)
        .p_3()
        .flex_row_dir(cx)
        .items_center()
        .gap_3()
        .child(
            div()
                .flex_row_dir(cx)
                .flex_none()
                .items_center()
                .justify_center()
                .size(px(34.))
                .rounded(px(4.))
                .bg(t.bg_input)
                .border_1()
                .border_color(t.border_base)
                .child(
                    Icon::new(IconName::Video)
                        .size(px(15.))
                        .text_color(t.primary),
                ),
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
                                .text_color(t.primary)
                                .label(view.tr("controlPanel.getObs"))
                                .on_click(cx.listener(|this, _, _, _| {
                                    let _ = openscrcpy_platform::binaries::open_external_url(
                                        "https://obsproject.com/",
                                    );
                                    let _ = this;
                                })),
                        ),
                )
                .child(caption_text(tip_description, t)),
        );
    section = section.child(tip);

    // Camera device + refresh lenses.
    let mut cameras = vec![("".to_string(), view.tr("controlPanel.autoSelect"))];
    cameras.extend(view.active_cameras());
    let camera_id_value = view.config.camera_id.clone().unwrap_or_default();
    let camera_label = view.tr("controlPanel.cameraDevice");
    let camera_select = select_trigger_with_aria(
        "camera-device-select",
        None,
        camera_label.clone(),
        option_label(&cameras, &camera_id_value),
        t,
        false,
        cx.listener(|this, _, _, cx| {
            let cameras = this.active_cameras();
            let mut options = vec![("".to_string(), this.tr("controlPanel.autoSelect"))];
            options.extend(cameras);
            let selected = this.config.camera_id.clone().unwrap_or_default();
            this.open_config_select(
                "cameraId",
                this.tr("controlPanel.cameraDevice"),
                options,
                selected,
            );
            cx.notify();
        }),
    );
    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .child(label_with_tooltip(
                        "camera-device-help",
                        camera_label,
                        view.tr("controlPanel.cameraDeviceTooltip"),
                        t,
                    ))
                    .child(
                        Button::new("refresh-lenses-btn")
                            .ghost()
                            .compact()
                            .icon(Icon::new(IconName::RefreshCw))
                            .label(view.tr("controlPanel.refreshLenses"))
                            .tooltip(view.tr("controlPanel.refreshLensesTooltip"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                let device = this.active_device.clone();
                                this.list_scrcpy_options(device, "--list-cameras".into(), cx);
                            })),
                    ),
            )
            .child(camera_select),
    );

    // Codec + aspect.
    let codec_choices = codec_options();
    let aspect_options = vec![
        ("0".to_string(), view.tr("controlPanel.aspectDefault")),
        ("16:9".to_string(), "16:9".to_string()),
        ("4:3".to_string(), "4:3".to_string()),
    ];
    let codec_value = view.config.codec.clone().unwrap_or_else(|| "h264".into());
    let aspect_value = view.config.camera_ar.clone().unwrap_or_else(|| "0".into());
    section = section.child(
        div()
            .flex_row_dir(cx)
            .gap_2()
            .child(div().flex_1().min_w_0().child(select_row(
                "camera-codec-select",
                view.tr("controlPanel.codec"),
                option_label(&codec_choices, &codec_value),
                t,
                false,
                cx.listener(|this, _, _, cx| {
                    this.open_config_select(
                        "codec",
                        this.tr("controlPanel.codec"),
                        codec_options(),
                        this.config.codec.clone().unwrap_or_else(|| "h264".into()),
                    );
                    cx.notify();
                }),
            )))
            .child(div().flex_1().min_w_0().child(select_row(
                "camera-aspect-select",
                view.tr("controlPanel.aspect"),
                option_label(&aspect_options, &aspect_value),
                t,
                false,
                cx.listener(|this, _, _, cx| {
                    let options = vec![
                        ("0".to_string(), this.tr("controlPanel.aspectDefault")),
                        ("16:9".to_string(), "16:9".to_string()),
                        ("4:3".to_string(), "4:3".to_string()),
                    ];
                    this.open_config_select(
                        "cameraAr",
                        this.tr("controlPanel.aspect"),
                        options,
                        this.config.camera_ar.clone().unwrap_or_else(|| "0".into()),
                    );
                    cx.notify();
                }),
            ))),
    );

    // Camera controls: torch + zoom.
    let mut controls = panel(t).p_3().gap_2();
    controls = controls.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .gap_2()
            .child(caption_text(view.tr("controlPanel.cameraControls"), t))
            .child(status_tag(
                view.tr("controlPanel.badgeNew"),
                TagVariant::Primary,
            )),
    );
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
                        caption_text(format!("{:.1}x", view.config.camera_zoom.unwrap_or(1.0)), t)
                            .text_color(t.primary),
                    ),
            )
            .child(
                Slider::new(&view.zoom_slider)
                    .accessibility_label(view.tr("controlPanel.cameraZoom")),
            ),
    );
    section = section.child(controls);

    #[cfg(target_os = "linux")]
    if view.config.audio_enabled.unwrap_or(true) {
        section = section.child(panel(t).p_2().child(switch_row(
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
        )));
    }

    section = section.child(performance_grid(view, t, cx, false, false, false));
    section = section.child(bitrate_slider(view, t, cx, false));
    section
}

fn vd_preset(view: &AppView) -> &'static str {
    match (view.config.vd_width, view.config.vd_height) {
        (Some(1920), Some(1080)) => "1080p",
        (Some(2560), Some(1440)) => "1440p",
        (Some(3840), Some(2160)) => "4k",
        (Some(2560), Some(1080)) => "ultrawide",
        _ => "custom",
    }
}

fn vd_slider_row(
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
            ElementId::Name(format!("{label}-help").into()),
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
                .child(caption_text(value, t).text_color(t.primary)),
        )
        .child(Slider::new(slider).accessibility_label(accessible_label))
}

fn render_desktop(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_3();
    let mut engine = panel(t).p_3().gap_3();

    let flex_on = view.config.flex_display.unwrap_or(false);
    let lock_on = view.config.aspect_ratio_lock.unwrap_or(true);
    let flex_toggle = Button::new("flex-display-btn")
        .ghost()
        .compact()
        .label(view.tr("controlPanel.flexDisplay"))
        .accessibility_label(view.tr("controlPanel.flexDisplay"))
        .tooltip(view.tr("controlPanel.flexDisplayTooltip"))
        .toggled(flex_on)
        .when(flex_on, |button| button.primary())
        .on_click(cx.listener(|this, _, _, cx| {
            let next = !this.config.flex_display.unwrap_or(false);
            this.update_config(|c| c.flex_display = Some(next));
            cx.notify();
        }));
    let ratio_lock = Button::new("ratio-lock-btn")
        .ghost()
        .compact()
        .icon(if lock_on {
            Icon::new(IconName::Lock)
        } else {
            Icon::new(IconName::LockOpen)
        })
        .label(view.tr("controlPanel.ratioLock"))
        .tooltip(view.tr("controlPanel.ratioLockTitle"))
        .when(lock_on, |b| b.text_color(t.primary))
        .on_click(cx.listener(|this, _, _, cx| {
            let next = !this.config.aspect_ratio_lock.unwrap_or(true);
            this.update_config(|c| c.aspect_ratio_lock = Some(next));
            cx.notify();
        }));
    let header = div()
        .flex_row_dir(cx)
        .items_center()
        .justify_between()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(t.border_base)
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
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(flex_toggle)
                .child(ratio_lock),
        );
    engine = engine.child(header);

    // Width / height on the first row, UI scaling + quick presets on the
    // second (mirrors the 2-column grid in `DesktopPanel.svelte`).
    let width_row = vd_slider_row(
        view.tr("controlPanel.width"),
        None,
        format!("{}px", view.config.vd_width.unwrap_or(1920)),
        &view.vd_width_slider,
        t,
        cx,
    );
    let height_row = vd_slider_row(
        view.tr("controlPanel.height"),
        None,
        format!("{}px", view.config.vd_height.unwrap_or(1080)),
        &view.vd_height_slider,
        t,
        cx,
    );
    let dpi_row = vd_slider_row(
        view.tr("controlPanel.uiScaling"),
        Some(view.tr("controlPanel.uiScalingTooltip")),
        format!("{} DPI", view.config.vd_dpi.unwrap_or(420)),
        &view.vd_dpi_slider,
        t,
        cx,
    );
    let preset_options = vec![
        ("1080p".to_string(), view.tr("controlPanel.preset1080p")),
        ("1440p".to_string(), view.tr("controlPanel.preset1440p")),
        ("4k".to_string(), view.tr("controlPanel.preset4k")),
        (
            "ultrawide".to_string(),
            view.tr("controlPanel.presetUltrawide"),
        ),
    ];
    let current_preset = vd_preset(view);
    let current_preset_label = if current_preset == "custom" {
        view.tr("controlPanel.custom")
    } else {
        option_label(&preset_options, current_preset)
    };
    let preset_select = select_row(
        "vd-preset-select",
        view.tr("controlPanel.quickPresets"),
        current_preset_label,
        t,
        false,
        cx.listener(|this, _, _, cx| {
            let options = vec![
                ("1080p".to_string(), this.tr("controlPanel.preset1080p")),
                ("1440p".to_string(), this.tr("controlPanel.preset1440p")),
                ("4k".to_string(), this.tr("controlPanel.preset4k")),
                (
                    "ultrawide".to_string(),
                    this.tr("controlPanel.presetUltrawide"),
                ),
            ];
            this.open_config_select(
                "vdPreset",
                this.tr("controlPanel.quickPresets"),
                options,
                vd_preset(this).to_string(),
            );
            cx.notify();
        }),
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

    // Display name.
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
    section = section.child(engine);
    section = section.child(performance_grid(view, t, cx, false, true, false));
    section = section.child(bitrate_slider(view, t, cx, false));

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
                            gpui_kit::component::input::Input::new(&view.background_color_input)
                                .id("cp-background-color")
                                .aria_label(view.tr("controlPanel.backgroundColor")),
                        ),
                    )
                    .child(
                        Button::new("bg-color-clear")
                            .ghost()
                            .label(view.tr("controlPanel.backgroundColorNone"))
                            .disabled(color.is_empty())
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.background_color_input.update(cx, |input, cx| {
                                    input.set_value("", window, cx);
                                });
                                this.update_config(|c| c.background_color = Some(String::new()));
                                cx.notify();
                            })),
                    ),
            ),
    );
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

    let mut bridge = panel(t).p_3().gap_3();
    let mut title_row = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(t.border_base)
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
    let route = view.mic_routes.get(&view.active_device).cloned();
    let dest_text = if !is_running {
        caption_text(view.tr("controlPanel.micDestIdle"), t).text_color(t.text_muted)
    } else {
        match route {
            Some((sink, ok)) if !sink.is_empty() => caption_text(sink.clone(), t)
                .text_color(if ok { t.status_ok } else { t.status_warn }),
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
    if is_running {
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

    let mic_source_options = vec![
        ("mic".to_string(), view.tr("controlPanel.micSourceMic")),
        (
            "mic-voice-communication".to_string(),
            view.tr("controlPanel.micSourceVoiceComm"),
        ),
    ];
    let mic_bitrate_options = vec![
        ("64".to_string(), "64 kbps".to_string()),
        ("128".to_string(), "128 kbps".to_string()),
        ("192".to_string(), "192 kbps".to_string()),
        ("256".to_string(), "256 kbps".to_string()),
    ];
    let mic_codec_options = vec![
        ("opus".to_string(), "Opus".to_string()),
        ("aac".to_string(), "AAC".to_string()),
    ];
    let source_value = view
        .config
        .mic_source
        .clone()
        .unwrap_or_else(|| "mic".into());
    let bitrate_value = view.config.mic_bitrate.unwrap_or(128).to_string();
    let codec_value = view
        .config
        .mic_codec
        .clone()
        .unwrap_or_else(|| "opus".into());

    bridge = bridge.child(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .flex_row_dir(cx)
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(select_row(
                        "mic-source-select",
                        view.tr("controlPanel.micSourceLabel"),
                        option_label(&mic_source_options, &source_value),
                        t,
                        false,
                        cx.listener(|this, _, _, cx| {
                            let options = vec![
                                ("mic".to_string(), this.tr("controlPanel.micSourceMic")),
                                (
                                    "mic-voice-communication".to_string(),
                                    this.tr("controlPanel.micSourceVoiceComm"),
                                ),
                            ];
                            let selected = this
                                .config
                                .mic_source
                                .clone()
                                .unwrap_or_else(|| "mic".into());
                            this.open_config_select(
                                "micSource",
                                this.tr("controlPanel.micSourceLabel"),
                                options,
                                selected,
                            );
                            cx.notify();
                        }),
                    )))
                    .child(div().flex_1().min_w_0().child(select_row(
                        "mic-bitrate-select",
                        view.tr("controlPanel.micQualityLabel"),
                        option_label(&mic_bitrate_options, &bitrate_value),
                        t,
                        false,
                        cx.listener(|this, _, _, cx| {
                            let options = vec![
                                ("64".to_string(), "64 kbps".to_string()),
                                ("128".to_string(), "128 kbps".to_string()),
                                ("192".to_string(), "192 kbps".to_string()),
                                ("256".to_string(), "256 kbps".to_string()),
                            ];
                            let selected = this.config.mic_bitrate.unwrap_or(128).to_string();
                            this.open_config_select(
                                "micBitrate",
                                this.tr("controlPanel.micQualityLabel"),
                                options,
                                selected,
                            );
                            cx.notify();
                        }),
                    ))),
            )
            .child(
                div()
                    .flex_row_dir(cx)
                    .gap_3()
                    .child(div().flex_1().min_w_0().child(select_row(
                        "mic-codec-select",
                        view.tr("controlPanel.micCodecLabel"),
                        option_label(&mic_codec_options, &codec_value),
                        t,
                        false,
                        cx.listener(|this, _, _, cx| {
                            let options = vec![
                                ("opus".to_string(), "Opus".to_string()),
                                ("aac".to_string(), "AAC".to_string()),
                            ];
                            let selected = this
                                .config
                                .mic_codec
                                .clone()
                                .unwrap_or_else(|| "opus".into());
                            this.open_config_select(
                                "micCodec",
                                this.tr("controlPanel.micCodecLabel"),
                                options,
                                selected,
                            );
                            cx.notify();
                        }),
                    )))
                    .child(div().flex_1()),
            ),
    );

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
    #[cfg(target_os = "linux")]
    {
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
    bridge = bridge.child(caption_text(view.tr("controlPanel.micBridgeDesc"), t));
    bridge = bridge.child(caption_text(view.tr("controlPanel.micAndroidReq"), t));
    bridge = bridge.child(caption_text(view.tr("controlPanel.micDestLinux"), t));
    bridge = bridge.child(caption_text(view.tr("controlPanel.micDestOther"), t));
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

    let mut fields: Vec<Div> = Vec::new();
    if show_resolution {
        let options = resolution_options(view);
        let value = view.config.res.clone().unwrap_or_else(|| "0".into());
        fields.push(div().flex_1().min_w_0().child(select_trigger(
            "res-select",
            Some(view.tr("controlPanel.resolution")),
            option_label(&options, &value),
            t,
            disabled,
            cx.listener(|this, _, _, cx| {
                let options = vec![
                    ("0".to_string(), this.tr("controlPanel.resolutionOriginal")),
                    ("3840".to_string(), "4K".to_string()),
                    ("2560".to_string(), "2K".to_string()),
                    ("1920".to_string(), "1080p".to_string()),
                    ("1600".to_string(), "900p".to_string()),
                    ("1280".to_string(), "720p".to_string()),
                    ("1024".to_string(), "576p".to_string()),
                    ("800".to_string(), "480p".to_string()),
                ];
                let selected = this.config.res.clone().unwrap_or_else(|| "0".into());
                this.open_config_select(
                    "res",
                    this.tr("controlPanel.resolution"),
                    options,
                    selected,
                );
                cx.notify();
            }),
        )));
    }
    if show_codec {
        let options = codec_options();
        let value = view.config.codec.clone().unwrap_or_else(|| "h264".into());
        fields.push(div().flex_1().min_w_0().child(select_trigger(
            "codec-select",
            Some(view.tr("controlPanel.codec")),
            option_label(&options, &value),
            t,
            disabled,
            cx.listener(|this, _, _, cx| {
                this.open_config_select(
                    "codec",
                    this.tr("controlPanel.codec"),
                    codec_options(),
                    this.config.codec.clone().unwrap_or_else(|| "h264".into()),
                );
                cx.notify();
            }),
        )));
    }
    let fps = fps_options(view);
    let fps_value = view.config.fps.map(|v| v.to_string()).unwrap_or_default();
    fields.push(div().flex_1().min_w_0().child(select_trigger(
        "fps-select",
        Some(view.tr("controlPanel.fps")),
        option_label(&fps, &fps_value),
        t,
        disabled,
        cx.listener(|this, _, _, cx| {
            let options = vec![
                ("".to_string(), this.tr("controlPanel.rendererAuto")),
                ("30".to_string(), "30".to_string()),
                ("60".to_string(), "60".to_string()),
                ("90".to_string(), "90".to_string()),
                ("120".to_string(), "120".to_string()),
            ];
            let selected = this.config.fps.map(|v| v.to_string()).unwrap_or_default();
            this.open_config_select("fps", this.tr("controlPanel.fps"), options, selected);
            cx.notify();
        }),
    )));
    let rotations = rotation_options();
    let rotation_value = view.config.rotation.clone().unwrap_or_else(|| "0".into());
    fields.push(div().flex_1().min_w_0().child(select_trigger(
        "rotation-select",
        Some(view.tr("controlPanel.rotation")),
        option_label(&rotations, &rotation_value),
        t,
        disabled,
        cx.listener(|this, _, _, cx| {
            let options = vec![
                ("0".to_string(), "0°".to_string()),
                ("270".to_string(), "-90°".to_string()),
                ("90".to_string(), "+90°".to_string()),
                ("180".to_string(), "180°".to_string()),
            ];
            let selected = this.config.rotation.clone().unwrap_or_else(|| "0".into());
            this.open_config_select(
                "rotation",
                this.tr("controlPanel.rotation"),
                options,
                selected,
            );
            cx.notify();
        }),
    )));
    let drivers = renderer_options_for(view);
    let driver_value = view
        .config
        .render_driver
        .clone()
        .unwrap_or_else(|| "auto".into());
    fields.push(div().flex_1().min_w_0().child(select_trigger(
        "renderer-select",
        Some(view.tr("controlPanel.graphicsRenderer")),
        option_label(&drivers, &driver_value),
        t,
        disabled,
        cx.listener(|this, _, _, cx| {
            let current = this
                .config
                .render_driver
                .clone()
                .unwrap_or_else(|| "auto".into());
            let options = renderer_options_for(this);
            this.open_config_select(
                "renderDriver",
                this.tr("controlPanel.graphicsRenderer"),
                options,
                current,
            );
            cx.notify();
        }),
    )));
    let columns: usize = if show_resolution { 3 } else { 2 };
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

    grid = grid.child(
        div()
            .flex_row_dir(cx)
            .gap_3()
            .child(div().flex_1().child(switch_row_state(
                "vsync-switch",
                view.tr("controlPanel.vsync"),
                Some(view.tr("controlPanel.vsyncTooltip")),
                Some(view.tr("controlPanel.vsyncHint")),
                view.config.vsync.unwrap_or(true),
                disabled,
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| c.vsync = Some(*checked));
                    cx.notify();
                }),
            )))
            .child(
                div().flex_1().child(switch_row_state(
                    "ignore-constraints-switch",
                    view.tr("controlPanel.ignoreEncoderConstraints"),
                    Some(view.tr("controlPanel.ignoreEncoderConstraintsTooltip")),
                    Some("v4.1".to_string()),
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
            ),
    );
    grid
}

fn renderer_options_for(view: &AppView) -> Vec<(String, String)> {
    let mut options = vec![("auto".to_string(), view.tr("controlPanel.rendererAuto"))];
    for driver in &view.render_driver_support.supported_drivers {
        options.push((driver.id.clone(), driver.label.clone()));
    }
    options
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
                .child(label_text(view.tr("controlPanel.bitrate"), t))
                .child(caption_text(format!("{value}M"), t).text_color(t.primary)),
        )
        .child(
            Slider::new(&view.bitrate_slider)
                .disabled(disabled)
                .accessibility_label(view.tr("controlPanel.bitrate")),
        )
}
