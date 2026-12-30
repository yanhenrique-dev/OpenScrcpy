//! Right column panels: application behavior, session behavior and shortcuts.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::Tokens;
use crate::widgets::{
    caption_text, card, combo_caption_row, inset, label_text, section_header_with_icon, switch_row,
};

pub fn render_app_behavior(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut card = card(t).p_3().gap_1();
    card = card.child(section_header_with_icon(
        IconName::Settings2,
        view.tr("appBehavior.title"),
        t,
    ));
    card = card.child(switch_row(
        "background-mode",
        view.tr("appBehavior.keepInBackground"),
        Some(view.tr("appBehavior.keepInBackgroundTooltip")),
        None,
        view.background_mode,
        t,
        cx.listener(|this, checked, _, cx| {
            this.set_background_mode(*checked, cx);
        }),
    ));
    card = card.child(switch_row(
        "notifications-toggle",
        view.tr("appBehavior.notifications"),
        Some(view.tr("appBehavior.notificationsTooltip")),
        None,
        view.notifications_enabled,
        t,
        cx.listener(|this, checked, _, cx| {
            this.set_notifications_enabled(*checked, cx);
        }),
    ));
    card
}

pub fn render_session_behavior(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    if view.config.session_mode == "mic" || view.pure_hid_active() {
        return div();
    }
    let mut card = card(t).p_3().gap_1();
    card = card.child(section_header_with_icon(
        IconName::Settings2,
        view.tr("sessionBehavior.title"),
        t,
    ));

    let mode = view.config.session_mode.as_str();
    if mode == "mirror" || mode == "desktop" {
        if view.host_supports("stay-awake") {
            card = card.child(switch_row(
                "stay-awake",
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
            card = card.child(switch_row(
                "keep-active",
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
        if view.host_supports("turn-screen-off") {
            card = card.child(switch_row(
                "turn-off",
                view.tr("sessionBehavior.screenOff"),
                Some(view.tr("sessionBehavior.screenOffTooltip")),
                None,
                view.config.turn_off.unwrap_or(false),
                t,
                cx.listener(|this, checked, _, cx| {
                    this.update_config(|c| c.turn_off = Some(*checked));
                    cx.notify();
                }),
            ));
        }
    }

    if view.audio_available() {
        card = card.child(switch_row(
            "audio-enabled",
            view.tr("sessionBehavior.forwardAudio"),
            Some(view.tr("sessionBehavior.forwardAudioTooltip")),
            None,
            view.config.audio_enabled.unwrap_or(true),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.audio_enabled = Some(*checked));
                cx.notify();
            }),
        ));

        if view.config.audio_enabled.unwrap_or(true) {
            card = card.child(combo_caption_row(
                "audio-codec-select",
                view.tr("sessionBehavior.audioCodec"),
                Some(view.tr("sessionBehavior.audioCodecTooltip")),
                &view.combos.audio_codec.state,
                view,
                t,
                cx,
                false,
            ));

            if mode == "mirror" {
                card = card.child(combo_caption_row(
                    "audio-source-select",
                    view.tr("sessionBehavior.audioSource"),
                    Some(view.tr("sessionBehavior.audioSourceTooltip")),
                    &view.combos.audio_source.state,
                    view,
                    t,
                    cx,
                    false,
                ));
                if view.config.mirror_audio_source.as_deref() == Some("playback")
                    && view.audio_dup_available()
                {
                    card = card.child(switch_row(
                        "audio-dup",
                        view.tr("sessionBehavior.audioDup"),
                        Some(view.tr("sessionBehavior.audioDupTooltip")),
                        None,
                        view.config.audio_dup.unwrap_or(false),
                        t,
                        cx.listener(|this, checked, _, cx| {
                            this.update_config(|c| c.audio_dup = Some(*checked));
                            cx.notify();
                        }),
                    ));
                }
            }
            if view.host_supports("require-audio") {
                card = card.child(switch_row(
                    "require-audio",
                    view.tr("sessionBehavior.requireAudio"),
                    Some(view.tr("sessionBehavior.requireAudioTooltip")),
                    None,
                    view.config.require_audio.unwrap_or(false),
                    t,
                    cx.listener(|this, checked, _, cx| {
                        this.update_config(|c| c.require_audio = Some(*checked));
                        cx.notify();
                    }),
                ));
            }
        }
    } else {
        let reason = view.audio_unavailable_reason();
        card = card.child(
            div()
                .id("audio-unavailable-panel")
                .test_support()
                .flex()
                .flex_col()
                .gap(px(2.))
                .px_2()
                .py(px(2.))
                .min_h(px(28.))
                .w_full()
                .child(label_text(view.tr("sessionBehavior.forwardAudio"), t))
                .child(caption_text(reason, t).w_full().min_w_0()),
        );
    }

    if view.host_supports("always-on-top") {
        card = card.child(switch_row(
            "always-on-top",
            view.tr("sessionBehavior.alwaysOnTop"),
            Some(view.tr("sessionBehavior.alwaysOnTopTooltip")),
            None,
            view.config.always_on_top.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.always_on_top = Some(*checked));
                cx.notify();
            }),
        ));
    }
    if view.host_supports("fullscreen") {
        card = card.child(switch_row(
            "fullscreen-mode",
            view.tr("sessionBehavior.fullScreen"),
            Some(view.tr("sessionBehavior.fullScreenTooltip")),
            None,
            view.config.fullscreen.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.fullscreen = Some(*checked));
                cx.notify();
            }),
        ));
    }
    if view.host_supports("window-borderless") {
        card = card.child(switch_row(
            "borderless-mode",
            view.tr("sessionBehavior.borderless"),
            Some(view.tr("sessionBehavior.borderlessTooltip")),
            None,
            view.config.borderless.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.borderless = Some(*checked));
                cx.notify();
            }),
        ));
    }
    if mode == "mirror" {
        card = card.child(switch_row(
            "remember-window-position",
            view.tr("sessionBehavior.rememberWindowPosition"),
            Some(view.tr("sessionBehavior.rememberWindowPositionTooltip")),
            None,
            view.config.remember_window_position.unwrap_or(true),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.remember_window_position = Some(*checked));
                cx.notify();
            }),
        ));
    }

    if view.host_supports("record") {
        card = card.child(switch_row(
            "record-feed",
            view.tr("sessionBehavior.recordFeed"),
            Some(view.tr("sessionBehavior.recordFeedTooltip")),
            None,
            view.config.record.unwrap_or(false),
            t,
            cx.listener(|this, checked, _, cx| {
                this.update_config(|c| c.record = Some(*checked));
                cx.notify();
            }),
        ));

        let record_path = view
            .config
            .record_path
            .clone()
            .filter(|p| !p.is_empty())
            .unwrap_or_else(|| view.tr("sessionBehavior.defaultVideosFolder"));
        card = card.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .w_full()
                .px_2()
                .py(px(2.))
                .min_h(px(28.))
                .child(
                    Icon::new(IconName::FolderOpen)
                        .size(px(13.))
                        .text_color(t.text_muted),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(caption_text(record_path, t).truncate()),
                )
                .child(
                    Button::new("record-path-change")
                        .small()
                        .compact()
                        .label(view.tr("sessionBehavior.change"))
                        .tooltip(view.tr("sessionBehavior.recordPathChangeTooltip"))
                        .accessibility_label(format!(
                            "{}: {}",
                            view.tr("sessionBehavior.recordPath"),
                            view.tr("sessionBehavior.change")
                        ))
                        .on_click(cx.listener(|this, _, _, cx| this.pick_record_folder(cx))),
                ),
        );
    }
    card
}

pub fn render_shortcuts(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    if view.config.session_mode == "mic" {
        // The microphone bridge runs windowless; no scrcpy window receives
        // these shortcuts.
        return div();
    }
    let items = [
        ("shortcuts.full", "F", IconName::Maximize),
        ("shortcuts.home", "H", IconName::House),
        ("shortcuts.back", "B", IconName::ChevronLeft),
        ("shortcuts.recents", "S", IconName::List),
        ("shortcuts.power", "P", IconName::Power),
        ("shortcuts.rotate", "R", IconName::RotateCw),
        ("shortcuts.paste", "V", IconName::Clipboard),
        ("shortcuts.off", "O", IconName::MonitorOff),
    ];
    let mut card = card(t).p_3().gap_1();
    card = card.child(section_header_with_icon(
        IconName::Keyboard,
        view.tr("shortcuts.title"),
        t,
    ));
    let mut grid = div().flex().flex_col().gap_1();
    for chunk in items.chunks(4) {
        let mut row = div().flex_row_dir(cx).gap_1().w_full();
        for &(label_key, key, icon) in chunk {
            let label = view.tr(label_key);
            let tooltip_label = label.clone();
            let stroke = match key {
                "F" => "f",
                "H" => "h",
                "B" => "b",
                "S" => "s",
                "P" => "p",
                "R" => "r",
                "V" => "v",
                "O" => "o",
                _ => "a",
            };
            let key_badge = match Keystroke::parse(stroke) {
                Ok(stroke) => Kbd::new(stroke).outline().into_any_element(),
                Err(_) => div().child(key).into_any_element(),
            };
            row = row.child(
                inset(t)
                    .id(ElementId::Name(format!("shortcut-{key}").into()))
                    .test_support()
                    .flex_1()
                    .min_w(px(0.))
                    .px_1()
                    .py(px(3.))
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .role(Role::Group)
                    .aria_label(format!("{label} ({key})"))
                    .tooltip(move |window, cx| {
                        Tooltip::new(tooltip_label.clone()).build(window, cx)
                    })
                    .child(Icon::new(icon).size(px(13.)).text_color(t.text_muted))
                    .child(key_badge),
            );
        }
        grid = grid.child(row);
    }
    card = card.child(grid);
    card
}
