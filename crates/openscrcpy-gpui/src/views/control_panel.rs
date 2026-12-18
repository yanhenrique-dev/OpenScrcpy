//! Center workspace: capture source tabs, mode-specific settings and the
//! start/stop action bar.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonCustomVariant, ButtonVariants as _};
use gpui_kit::component::slider::{Slider, SliderState};
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{self, Tokens};
use crate::widgets::{
    caption_text, combo_row, combo_select, divider, group_box, group_label, icon_tile,
    join_sentence, label_text, label_with_tooltip, section_title, status_tag, switch_row,
    switch_row_state, text_input,
};

fn pure_hid_active(view: &AppView) -> bool {
    (view.config.hid_keyboard.unwrap_or(false) || view.config.hid_mouse.unwrap_or(false))
        && view.config.otg_pure.unwrap_or(false)
        && view.pure_hid_supported()
}

pub fn render(view: &AppView, t: &Tokens, gutter: Pixels, cx: &mut Context<AppView>) -> Div {
    let root = div().flex().flex_col().flex_1().min_h_0().w_full();

    root.child(render_capture_tabs(view, t, gutter, cx))
        .child(render_scroll_body(view, t, gutter, cx))
        .child(render_action_bar(view, t, gutter, cx))
}

fn render_capture_tabs(
    view: &AppView,
    t: &Tokens,
    gutter: Pixels,
    cx: &mut Context<AppView>,
) -> Div {
    let modes = [
        ("mirror", "controlPanel.screen", IconName::Monitor),
        ("camera", "controlPanel.camera", IconName::Video),
        ("desktop", "controlPanel.desktop", IconName::AppWindow),
        ("mic", "controlPanel.microphone", IconName::Mic),
    ];
    let selected_index = modes
        .iter()
        .position(|(id, _, _)| *id == view.config.session_mode)
        .unwrap_or(0);
    let tabs = TabBar::new("capture-tabs")
        .pill()
        .with_size(gpui_kit::component::Size::Small)
        .selected_index(selected_index)
        .children(modes.iter().map(|(id, label_key, icon)| {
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
                .prefix(Icon::new(*icon).size(px(13.)))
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
        .filter_map(|(id, label_key, _)| {
            let reason = view.mode_unavailable_reason(id)?;
            Some(format!("{}: {}", view.tr(label_key), reason))
        })
        .collect();

    let mut column = div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .min_w_0()
        .flex_1()
        .child(tabs);
    if !unavailable.is_empty() {
        column = column.child(caption_text(unavailable.join(" · "), t));
    }

    div()
        .flex_row_dir(cx)
        .items_center()
        .gap_3()
        .flex_none()
        .px(gutter)
        .pt(theme::SPACE_3)
        .pb(theme::SPACE_3)
        .child(column)
}

fn render_scroll_body(
    view: &AppView,
    t: &Tokens,
    gutter: Pixels,
    cx: &mut Context<AppView>,
) -> impl IntoElement {
    let is_running = view.session_running();
    let mut badges = div().flex_row_dir(cx).items_center().gap_1();
    if view.config.session_mode == "mirror" && pure_hid_active(view) {
        badges = badges.child(status_tag(
            view.tr("controlPanel.otgOnly"),
            TagVariant::Secondary,
            t,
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
        t,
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
        badges = badges.child(status_tag(view.tr(key), variant, t));
    }

    let panel_content = match view.config.session_mode.as_str() {
        "camera" => render_camera(view, t, cx),
        "desktop" => render_desktop(view, t, cx),
        "mic" => render_mic(view, t, cx),
        _ => render_mirror(view, t, cx),
    };

    let engine_panel = div()
        .flex()
        .flex_col()
        .w_full()
        .bg(t.bg_surface)
        .border_1()
        .border_color(t.border_subtle)
        .rounded(theme::RADIUS_LG)
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .gap_3()
                .px_4()
                .py(theme::SPACE_3)
                .border_b_1()
                .border_color(t.border_subtle)
                .child(section_title(
                    view.tr("controlPanel.engineConfiguration"),
                    t,
                ))
                .child(badges),
        )
        .child(div().p_4().child(panel_content));

    div()
        .id("center-scroll")
        .flex_1()
        .min_h_0()
        .w_full()
        .overflow_y_scroll()
        .px(gutter)
        .child(
            div()
                .flex()
                .flex_col()
                .gap_4()
                .w_full()
                .pt_1()
                .pb(theme::SPACE_4)
                .child(engine_panel),
        )
}

fn render_action_bar(view: &AppView, t: &Tokens, gutter: Pixels, cx: &mut Context<AppView>) -> Div {
    let is_running = view.session_running();
    let pure_hid = pure_hid_active(view);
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
    let button = if !is_running {
        Button::new("start-session-btn")
            .primary()
            .w_full()
            .h(px(40.))
            .icon(Icon::new(IconName::Play).size(px(14.)))
            .label(start_label)
            .loading(view.is_starting)
            .disabled(view.is_starting)
            .on_click(cx.listener(|this, _, _, cx| this.start_session(cx)))
            .into_any_element()
    } else {
        let soft_danger = ButtonCustomVariant::new(cx)
            .color(t.status_err)
            .foreground(t.status_err)
            .hover(t.status_err_soft)
            .active(t.status_err_soft);
        Button::new("stop-session-btn")
            .custom(soft_danger)
            .w_full()
            .h(px(40.))
            .icon(Icon::new(IconName::Square).size(px(13.)))
            .label(view.tr("controlPanel.stopSession"))
            .on_click(cx.listener(|this, _, _, cx| this.stop_session(cx)))
            .into_any_element()
    };
    div()
        .flex_none()
        .px(gutter)
        .pt(theme::SPACE_2)
        .pb(theme::SPACE_3)
        .border_t_1()
        .border_color(t.border_subtle)
        .bg(t.bg_base)
        .child(button)
}

fn render_mirror(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let pure_hid = pure_hid_active(view);
    let mut section = div().flex().flex_col().gap(px(16.));

    let show_keyboard = view.host_supports("keyboard");
    let show_mouse = view.host_supports("mouse");
    if show_keyboard || show_mouse {
        let mut input_panel = group_box(t).id("input-enhancements-panel");
        input_panel = input_panel.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(icon_tile(
                    IconName::Keyboard,
                    t.text_secondary,
                    t.bg_surface,
                    26.,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(1.))
                        .min_w_0()
                        .child(label_text(view.tr("controlPanel.inputEnhancements"), t))
                        .child(caption_text(
                            view.tr("controlPanel.inputEnhancementsDescription"),
                            t,
                        )),
                ),
        );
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
            input_panel = input_panel.child(switch_row(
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
            ));
        }
        section = section.child(input_panel);
    }

    let mut perf = div().flex().flex_col().gap(px(16.));
    perf = perf.child(performance_grid(view, t, cx, true, true, pure_hid));
    if view.host_supports("video-bit-rate") {
        perf = perf.child(bitrate_slider(view, t, cx, pure_hid));
    }
    if pure_hid {
        perf = perf.opacity(0.5);
    }
    section = section.child(perf);
    section
}

fn render_camera(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap(px(16.));

    let tip_description = join_sentence(&[
        view.tr("controlPanel.webcamProTipTextBefore"),
        view.tr("controlPanel.webcamProTipObs"),
        view.tr("controlPanel.webcamProTipAndStart"),
        view.tr("controlPanel.webcamProTipVirtualCamera"),
        view.tr("controlPanel.webcamProTipTextAfter"),
    ]);
    section = section.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .gap_3()
            .p_3()
            .rounded(theme::RADIUS_MD)
            .bg(t.primary_soft)
            .border_1()
            .border_color(t.primary_soft_border)
            .child(icon_tile(
                IconName::Video,
                t.primary_text,
                t.bg_surface,
                32.,
            ))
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
                                    .compact()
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
            ),
    );

    let show_camera_id = view.host_supports("camera-id");
    let show_refresh = view.host_supports("list-cameras");
    if show_camera_id || show_refresh {
        let mut header = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_2()
            .child(label_with_tooltip(
                "camera-device-help",
                view.tr("controlPanel.cameraDevice"),
                view.tr("controlPanel.cameraDeviceTooltip"),
                t,
            ));
        if show_refresh {
            header = header.child(
                Button::new("refresh-lenses-btn")
                    .ghost()
                    .compact()
                    .icon(Icon::new(IconName::RefreshCw).size(px(12.)))
                    .label(view.tr("controlPanel.refreshLenses"))
                    .tooltip(view.tr("controlPanel.refreshLensesTooltip"))
                    .disabled(view.active_device.is_empty())
                    .on_click(cx.listener(|this, _, _, cx| {
                        let device = this.active_device.clone();
                        this.list_scrcpy_options(device, "--list-cameras".into(), cx);
                    })),
            );
        }
        let mut block = div().flex().flex_col().gap_2().child(header);
        if show_camera_id {
            block = block.child(combo_select(
                "camera-device-select",
                &view.combos.camera_id.state,
                view,
                t,
                false,
            ));
        }
        section = section.child(block);
    }

    let show_codec = view.host_supports("video-codec");
    let show_aspect = view.host_supports("camera-ar");
    if show_codec || show_aspect {
        let mut row = div().flex_row_dir(cx).gap_3();
        if show_codec {
            row = row.child(div().flex_1().min_w_0().child(combo_row(
                "camera-codec-select",
                view.tr("controlPanel.codec"),
                &view.combos.codec.state,
                view,
                t,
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
                false,
            )));
        }
        section = section.child(row);
    }

    let show_torch = view.host_supports("camera-torch");
    let zoom_max = view.active_camera_zoom_max().unwrap_or(5.0);
    let show_zoom = view.host_supports("camera-zoom") && zoom_max > 1.005;
    if show_torch || show_zoom {
        let mut controls = group_box(t).id("camera-controls-panel");
        controls = controls.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(group_label(view.tr("controlPanel.cameraControls"), t))
                .child(status_tag(
                    view.tr("controlPanel.badgeNew"),
                    TagVariant::Primary,
                    t,
                )),
        );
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
                    .gap_2()
                    .px_2()
                    .pt_1()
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
                                div()
                                    .text_size(px(12.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(t.primary_text)
                                    .child(format!(
                                        "{:.1}×",
                                        view.config
                                            .camera_zoom
                                            .unwrap_or(1.0)
                                            .min(zoom_max.max(1.0))
                                    )),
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
        section = section.child(group_box(t).id("camera-mic-sink-panel").child(switch_row(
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
    if view.host_supports("video-bit-rate") {
        section = section.child(bitrate_slider(view, t, cx, false));
    }
    section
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
        None => text_size_label(label, t),
    };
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
                .child(header)
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.primary_text)
                        .child(value),
                ),
        )
        .child(Slider::new(slider).accessibility_label(accessible_label))
}

fn text_size_label(label: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.text_secondary)
        .child(label.into())
}

fn render_desktop(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap(px(16.));
    let mut engine = group_box(t).id("virtual-display-panel");

    let lock_on = view.config.aspect_ratio_lock.unwrap_or(true);
    let ratio_lock = Button::new("ratio-lock-btn")
        .ghost()
        .compact()
        .toggled(lock_on)
        .icon(if lock_on {
            Icon::new(IconName::Lock).size(px(13.))
        } else {
            Icon::new(IconName::LockOpen).size(px(13.))
        })
        .label(view.tr("controlPanel.ratioLock"))
        .tooltip(view.tr("controlPanel.ratioLockTitle"))
        .when(lock_on, |b| b.text_color(t.primary_text))
        .on_click(cx.listener(|this, _, _, cx| {
            let next = !this.config.aspect_ratio_lock.unwrap_or(true);
            this.update_config(|c| c.aspect_ratio_lock = Some(next));
            cx.notify();
        }));
    let mut header_actions = div().flex_row_dir(cx).items_center().gap_2();
    if view.host_supports("flex-display") {
        let flex_on = view.config.flex_display.unwrap_or(false);
        let flex_toggle = Button::new("flex-display-btn")
            .ghost()
            .compact()
            .label(view.tr("controlPanel.flexDisplay"))
            .accessibility_label(view.tr("controlPanel.flexDisplay"))
            .tooltip(view.tr("controlPanel.flexDisplayTooltip"))
            .toggled(flex_on)
            .when(flex_on, |button| {
                button.bg(t.primary_soft).text_color(t.primary_text)
            })
            .on_click(cx.listener(|this, _, _, cx| {
                let next = !this.config.flex_display.unwrap_or(false);
                this.update_config(|c| c.flex_display = Some(next));
                cx.notify();
            }));
        header_actions = header_actions.child(flex_toggle);
    }
    header_actions = header_actions.child(ratio_lock);
    engine = engine.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_2()
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(icon_tile(
                        IconName::Settings2,
                        t.text_secondary,
                        t.bg_surface,
                        26.,
                    ))
                    .child(label_text(view.tr("controlPanel.virtualDisplayEngine"), t)),
            )
            .child(header_actions),
    );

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
    let preset_select = div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_secondary)
                .child(view.tr("controlPanel.quickPresets")),
        )
        .child(combo_select(
            "vd-preset-select",
            &view.combos.vd_preset.state,
            view,
            t,
            false,
        ));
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

    if view.host_supports("vd-name") {
        engine = engine.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(label_with_tooltip(
                    "vd-name-help",
                    view.tr("controlPanel.virtualDisplayName"),
                    view.tr("controlPanel.virtualDisplayNameTooltip"),
                    t,
                ))
                .child(text_input(
                    "cp-vd-name",
                    &view.vd_name_input,
                    view.tr("controlPanel.virtualDisplayName"),
                    t,
                )),
        );
    }
    section = section.child(engine);
    section = section.child(performance_grid(view, t, cx, false, true, false));
    if view.host_supports("video-bit-rate") {
        section = section.child(bitrate_slider(view, t, cx, false));
    }

    if view.host_supports("background-color") {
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
                .gap(px(6.))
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
                                .size(px(34.))
                                .flex_none()
                                .rounded(theme::RADIUS_SM)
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
                                text_input(
                                    "cp-background-color",
                                    &view.background_color_input,
                                    view.tr("controlPanel.backgroundColor"),
                                    t,
                                )
                                .when(invalid_color, |input| input.border_color(t.status_err)),
                            ),
                        )
                        .child(
                            Button::new("bg-color-clear")
                                .ghost()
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
                ),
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
    let mut section = div().flex().flex_col().gap(px(16.));

    let mut bridge = group_box(t).id("mic-bridge-panel");
    let mut title_row = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .child(icon_tile(
            IconName::Mic,
            t.text_secondary,
            t.bg_surface,
            26.,
        ))
        .child(label_text(view.tr("controlPanel.micBridgeTitle"), t));
    if is_running {
        title_row = title_row.child(div().flex_1()).child(status_tag(
            view.tr("controlPanel.micActive"),
            TagVariant::Success,
            t,
        ));
    }
    bridge = bridge.child(title_row);
    bridge = bridge.child(divider(t));

    // Destination + level meter.
    let route = view.mic_routes.get(&view.active_device).cloned();
    let dest_text = if !is_running {
        caption_text(view.tr("controlPanel.micDestIdle"), t).text_color(t.text_muted)
    } else {
        match route {
            Some((sink, ok)) if !sink.is_empty() => {
                let label = if ok { sink } else { format!("{sink} *") };
                caption_text(label, t).text_color(if ok { t.status_ok } else { t.status_warn })
            }
            _ => {
                caption_text(view.tr("controlPanel.micDestSearching"), t).text_color(t.status_warn)
            }
        }
    };
    bridge = bridge.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_3()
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
                .gap_2()
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .justify_between()
                        .child(caption_text(view.tr("controlPanel.micLevelLabel"), t))
                        .child(
                            div().text_size(px(11.)).text_color(t.text_secondary).child(
                                level
                                    .map(|db| format!("{db} dB"))
                                    .unwrap_or_else(|| "—".into()),
                            ),
                        ),
                )
                .child(
                    div()
                        .h(px(6.))
                        .w_full()
                        .rounded(px(9999.))
                        .bg(t.border_subtle)
                        .overflow_hidden()
                        .child(
                            div()
                                .h(px(6.))
                                .w(relative(width_pct / 100.0))
                                .rounded(px(9999.))
                                .bg(t.primary),
                        ),
                ),
        );
    }

    bridge = bridge.child(divider(t));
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
                        false,
                    )))
                    .child(div().flex_1().min_w_0().child(combo_row(
                        "mic-bitrate-select",
                        view.tr("controlPanel.micQualityLabel"),
                        &view.combos.mic_bitrate.state,
                        view,
                        t,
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
                        false,
                    )))
                    .child(div().flex_1()),
            ),
    );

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
    bridge = bridge.child(divider(t));
    bridge = bridge.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption_text(view.tr("controlPanel.micBridgeDesc"), t))
            .child(caption_text(view.tr("controlPanel.micAndroidReq"), t))
            .child(caption_text(view.tr("controlPanel.micDestLinux"), t))
            .child(caption_text(view.tr("controlPanel.micDestOther"), t)),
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
    let mode = view.config.session_mode.as_str();
    let mut fields: Vec<Div> = Vec::new();
    if show_resolution && view.host_supports("max-size") {
        fields.push(div().flex_1().min_w_0().child(combo_row(
            "res-select",
            view.tr("controlPanel.resolution"),
            &view.combos.resolution.state,
            view,
            t,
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
            disabled,
        )));
    }

    let show_renderer = view.render_driver_support.supports_render_driver
        && view.host_supports("render-driver")
        && !view.render_driver_support.supported_drivers.is_empty();

    let has_fields = !fields.is_empty() || show_renderer;
    let mut rows = div().flex().flex_col().gap_3();
    let mut iter = fields.into_iter();
    while let Some(first) = iter.next() {
        // Do not silently drop a trailing field when the count is odd.
        let mut row = div().flex_row_dir(cx).items_start().gap_3().child(first);
        if let Some(second) = iter.next() {
            row = row.child(second);
        }
        rows = rows.child(row);
    }
    if show_renderer {
        rows = rows.child(div().w_full().child(combo_row(
            "renderer-select",
            view.tr("controlPanel.graphicsRenderer"),
            &view.combos.renderer.state,
            view,
            t,
            disabled,
        )));
    }

    let mut grid = div().flex().flex_col().gap_3();
    if has_fields {
        grid = grid.child(rows);
    }
    grid = grid.child(divider(t));
    let mut switches =
        div()
            .flex_row_dir(cx)
            .items_start()
            .gap_4()
            .child(div().flex_1().min_w_0().child(switch_row_state(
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
            )));
    if view.host_supports("ignore-video-encoder-constraints") {
        switches = switches.child(
            div().flex_1().min_w_0().child(switch_row_state(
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
        .gap_2()
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .child(text_size_label(view.tr("controlPanel.bitrate"), t))
                .child(
                    div()
                        .text_size(px(12.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.primary_text)
                        .child(format!("{value} Mbps")),
                ),
        )
        .child(
            Slider::new(&view.bitrate_slider)
                .disabled(disabled)
                .accessibility_label(view.tr("controlPanel.bitrate")),
        )
}
