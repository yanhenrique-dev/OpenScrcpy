//! Right inspector: application behavior, session behavior and shortcuts,
//! grouped into collapsible GPUI Kit `Accordion` sections.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Icon;
use gpui_kit::component::accordion::Accordion;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{self, Tokens};
use crate::widgets::{caption_text, combo_caption_row, divider, group_box, label_text, switch_row};

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut accordion = Accordion::new("inspector-accordion")
        .multiple(true)
        .bordered(false)
        .w_full()
        .item(|item| {
            item.open(true)
                .icon(Icon::new(IconName::Settings2).size(px(14.)))
                .title(label_text(view.tr("appBehavior.title"), t))
                .child(app_behavior_content(view, t, cx))
        });
    if view.config.session_mode != "mic" {
        accordion = accordion.item(|item| {
            item.open(true)
                .icon(Icon::new(IconName::SlidersHorizontal).size(px(14.)))
                .title(label_text(view.tr("sessionBehavior.title"), t))
                .child(session_behavior_content(view, t, cx))
        });
    }
    accordion = accordion.item(|item| {
        item.open(true)
            .icon(Icon::new(IconName::Keyboard).size(px(14.)))
            .title(label_text(view.tr("shortcuts.title"), t))
            .child(shortcuts_content(view, t, cx))
    });
    div().flex().flex_col().w_full().child(accordion)
}

fn app_behavior_content(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(2.))
        .child(switch_row(
            "background-mode",
            view.tr("appBehavior.keepInBackground"),
            Some(view.tr("appBehavior.keepInBackgroundTooltip")),
            None,
            view.background_mode,
            t,
            cx.listener(|this, checked, _, cx| {
                this.set_background_mode(*checked, cx);
            }),
        ))
        .child(switch_row(
            "notifications-toggle",
            view.tr("appBehavior.notifications"),
            Some(view.tr("appBehavior.notificationsTooltip")),
            None,
            view.notifications_enabled,
            t,
            cx.listener(|this, checked, _, cx| {
                this.set_notifications_enabled(*checked, cx);
            }),
        ))
}

fn session_behavior_content(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut content = div().flex().flex_col().gap(px(2.));
    let mode = view.config.session_mode.as_str();

    if mode == "mirror" || mode == "desktop" {
        if view.host_supports("stay-awake") {
            content = content.child(switch_row(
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
            content = content.child(switch_row(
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
            content = content.child(switch_row(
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
        content = content.child(switch_row(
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
            let mut nested = div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .ps(px(10.), cx)
                .pb(px(4.))
                .border_s(px(1.), cx)
                .border_color(t.border_subtle)
                .child(combo_caption_row(
                    "audio-codec-select",
                    view.tr("sessionBehavior.audioCodec"),
                    Some(view.tr("sessionBehavior.audioCodecTooltip")),
                    &view.combos.audio_codec.state,
                    view,
                    t,
                    false,
                ));
            if mode == "mirror" {
                nested = nested.child(combo_caption_row(
                    "audio-source-select",
                    view.tr("sessionBehavior.audioSource"),
                    Some(view.tr("sessionBehavior.audioSourceTooltip")),
                    &view.combos.audio_source.state,
                    view,
                    t,
                    false,
                ));
                if view.config.mirror_audio_source.as_deref() == Some("playback")
                    && view.audio_dup_available()
                {
                    nested = nested.child(switch_row(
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
                nested = nested.child(switch_row(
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
            content = content.child(nested);
        }
    } else {
        let reason = view.audio_unavailable_reason();
        content = content.child(
            div().id("audio-unavailable-panel").test_support().child(
                group_box(t).child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .child(label_text(view.tr("sessionBehavior.forwardAudio"), t))
                        .child(caption_text(reason, t)),
                ),
            ),
        );
    }

    let mut window_options = div().flex().flex_col().gap(px(2.));
    let mut has_window_options = false;
    if view.host_supports("always-on-top") {
        window_options = window_options.child(switch_row(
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
        has_window_options = true;
    }
    if view.host_supports("fullscreen") {
        window_options = window_options.child(switch_row(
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
        has_window_options = true;
    }
    if view.host_supports("window-borderless") {
        window_options = window_options.child(switch_row(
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
        has_window_options = true;
    }
    if mode == "mirror" {
        window_options = window_options.child(switch_row(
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
        has_window_options = true;
    }
    if has_window_options {
        content = content.child(divider(t)).child(window_options);
    }

    if view.host_supports("record") {
        content = content.child(divider(t)).child(switch_row(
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
        content = content.child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .px_2()
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .justify_between()
                        .gap_2()
                        .child(caption_text(view.tr("sessionBehavior.recordPath"), t))
                        .child(
                            Button::new("record-path-change")
                                .ghost()
                                .compact()
                                .label(view.tr("sessionBehavior.change"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.pick_record_folder(cx)),
                                ),
                        ),
                )
                .child(
                    div()
                        .px(px(8.))
                        .py(px(6.))
                        .rounded(theme::RADIUS_SM)
                        .bg(t.bg_surface_alt)
                        .border_1()
                        .border_color(t.border_subtle)
                        .text_size(px(11.))
                        .line_height(px(15.))
                        .text_color(t.text_muted)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .child(record_path),
                ),
        );
    }
    content
}

fn shortcuts_content(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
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
    let mut grid = div().flex().flex_col().gap_2();
    for chunk in items.chunks(4) {
        let mut row = div().flex_row_dir(cx).gap_2().w_full();
        for &(label_key, key, icon) in chunk {
            let label = view.tr(label_key);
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
                div()
                    .id(ElementId::Name(format!("shortcut-{key}").into()))
                    .test_support()
                    .flex_1()
                    .min_w(px(0.))
                    .h(px(56.))
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.))
                    .rounded(theme::RADIUS_MD)
                    .bg(t.bg_surface_alt)
                    .border_1()
                    .border_color(t.border_subtle)
                    .role(Role::Group)
                    .aria_label(format!("{label} ({key})"))
                    .child(Icon::new(icon).size(px(13.)).text_color(t.text_muted))
                    .child(key_badge),
            );
        }
        grid = grid.child(row);
    }
    grid
}
