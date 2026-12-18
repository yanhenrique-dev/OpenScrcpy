//! Right column panels: application behavior, session behavior and shortcuts
//! (ports `AppBehavior.svelte`, `SessionBehavior.svelte`,
//! `ShortcutsPanel.svelte`).

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::Tokens;
use crate::widgets::{
    caption_text, card, inset, label_text, section_header_with_icon, select_caption_row, switch_row,
};

pub fn render_app_behavior(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut card = card(t).p_3().gap_2();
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
    if view.config.session_mode == "mic" {
        return div();
    }
    let mut card = card(t).p_3().gap_2();
    card = card.child(section_header_with_icon(
        IconName::Settings2,
        view.tr("sessionBehavior.title"),
        t,
    ));

    let mode = view.config.session_mode.as_str();
    if mode == "mirror" || mode == "desktop" {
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
    card = card.child(switch_row(
        "audio-enabled",
        view.tr("sessionBehavior.forwardAudio"),
        Some(view.tr("sessionBehavior.forwardAudioTooltip")),
        None,
        view.config.audio_enabled.unwrap_or(false),
        t,
        cx.listener(|this, checked, _, cx| {
            this.update_config(|c| c.audio_enabled = Some(*checked));
            cx.notify();
        }),
    ));

    if view.config.audio_enabled.unwrap_or(true) {
        let codec_options = [
            (
                "auto".to_string(),
                view.tr("sessionBehavior.audioCodecAuto"),
            ),
            (
                "opus".to_string(),
                view.tr("sessionBehavior.audioCodecOpus"),
            ),
            ("aac".to_string(), view.tr("sessionBehavior.audioCodecAac")),
            (
                "flac".to_string(),
                view.tr("sessionBehavior.audioCodecFlac"),
            ),
            ("raw".to_string(), view.tr("sessionBehavior.audioCodecRaw")),
        ];
        let codec_value = view
            .config
            .audio_codec
            .clone()
            .unwrap_or_else(|| "auto".into());
        let codec_label = codec_options
            .iter()
            .find(|(v, _)| *v == codec_value)
            .map(|(_, l)| l.clone())
            .unwrap_or_else(|| view.tr("sessionBehavior.audioCodecAuto"));
        card = card.child(div().ps(px(16.), cx).child(select_caption_row(
            "audio-codec-select",
            view.tr("sessionBehavior.audioCodec"),
            Some(view.tr("sessionBehavior.audioCodecTooltip")),
            codec_label,
            t,
            false,
            cx.listener(|this, _, _, cx| {
                let options = vec![
                    (
                        "auto".to_string(),
                        this.tr("sessionBehavior.audioCodecAuto"),
                    ),
                    (
                        "opus".to_string(),
                        this.tr("sessionBehavior.audioCodecOpus"),
                    ),
                    ("aac".to_string(), this.tr("sessionBehavior.audioCodecAac")),
                    (
                        "flac".to_string(),
                        this.tr("sessionBehavior.audioCodecFlac"),
                    ),
                    ("raw".to_string(), this.tr("sessionBehavior.audioCodecRaw")),
                ];
                let selected = this
                    .config
                    .audio_codec
                    .clone()
                    .unwrap_or_else(|| "auto".into());
                this.open_config_select(
                    "audioCodec",
                    this.tr("sessionBehavior.audioCodec"),
                    options,
                    selected,
                );
                cx.notify();
            }),
        )));

        if mode == "mirror" {
            let source_options = [
                (
                    "output".to_string(),
                    view.tr("sessionBehavior.audioSourceOutput"),
                ),
                (
                    "playback".to_string(),
                    view.tr("sessionBehavior.audioSourcePlayback"),
                ),
                ("mic".to_string(), view.tr("sessionBehavior.audioSourceMic")),
                (
                    "voice-call".to_string(),
                    view.tr("sessionBehavior.audioSourceVoiceCall"),
                ),
                (
                    "voice-performance".to_string(),
                    view.tr("sessionBehavior.audioSourceVoicePerformance"),
                ),
            ];
            let source_value = view
                .config
                .mirror_audio_source
                .clone()
                .unwrap_or_else(|| "output".into());
            let source_label = source_options
                .iter()
                .find(|(v, _)| *v == source_value)
                .map(|(_, l)| l.clone())
                .unwrap_or_else(|| view.tr("sessionBehavior.audioSourceOutput"));
            card = card.child(div().ps(px(16.), cx).child(select_caption_row(
                "audio-source-select",
                view.tr("sessionBehavior.audioSource"),
                Some(view.tr("sessionBehavior.audioSourceTooltip")),
                source_label,
                t,
                false,
                cx.listener(|this, _, _, cx| {
                    let options = vec![
                        (
                            "output".to_string(),
                            this.tr("sessionBehavior.audioSourceOutput"),
                        ),
                        (
                            "playback".to_string(),
                            this.tr("sessionBehavior.audioSourcePlayback"),
                        ),
                        ("mic".to_string(), this.tr("sessionBehavior.audioSourceMic")),
                        (
                            "voice-call".to_string(),
                            this.tr("sessionBehavior.audioSourceVoiceCall"),
                        ),
                        (
                            "voice-performance".to_string(),
                            this.tr("sessionBehavior.audioSourceVoicePerformance"),
                        ),
                    ];
                    let selected = this
                        .config
                        .mirror_audio_source
                        .clone()
                        .unwrap_or_else(|| "output".into());
                    this.open_config_select(
                        "mirrorAudioSource",
                        this.tr("sessionBehavior.audioSource"),
                        options,
                        selected,
                    );
                    cx.notify();
                }),
            )));
            if source_value == "playback" {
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
            .flex()
            .flex_col()
            .gap_2()
            .pt_2()
            .border_t_1()
            .border_color(t.border_base)
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_between()
                    .child(label_text(view.tr("sessionBehavior.recordPath"), t))
                    .child(
                        Button::new("record-path-change")
                            .ghost()
                            .label(view.tr("sessionBehavior.change"))
                            .on_click(cx.listener(|this, _, _, cx| this.pick_record_folder(cx))),
                    ),
            )
            .child(
                inset(t)
                    .px_3()
                    .py(px(6.))
                    .child(caption_text(record_path, t)),
            ),
    );
    card
}

pub fn render_shortcuts(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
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
    let mut card = card(t).p_3().gap_2();
    card = card.child(section_header_with_icon(
        IconName::Keyboard,
        view.tr("shortcuts.title"),
        t,
    ));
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
                inset(t)
                    .id(ElementId::Name(format!("shortcut-{key}").into()))
                    .test_support()
                    .flex_1()
                    .min_w(px(0.))
                    .p_1()
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_1()
                    .role(Role::Group)
                    .aria_label(format!("{label} ({key})"))
                    .child(
                        div()
                            .flex_row_dir(cx)
                            .items_center()
                            .justify_center()
                            .h(px(16.))
                            .child(Icon::new(icon).size(px(13.)).text_color(t.text_muted)),
                    )
                    .child(key_badge),
            );
        }
        grid = grid.child(row);
    }
    card = card.child(grid);
    card
}
