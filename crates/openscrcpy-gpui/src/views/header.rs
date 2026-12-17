//! Application header and custom title bar: branding, update badge, color
//! mode, language and the scrcpy engine menu trigger (ports `Header.svelte`
//! and `WindowButtons.svelte` into a single client-side decorated bar).

use gpui_kit::assets::IconName;
use gpui_kit::component::Selectable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{Icon, TitleBar};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use openscrcpy_core::ColorMode;

use crate::app::AppView;
use crate::theme::Tokens;

fn color_mode_icon(mode: ColorMode) -> IconName {
    match mode {
        ColorMode::Light => IconName::Sun,
        ColorMode::Dark => IconName::Moon,
        ColorMode::System => IconName::Monitor,
    }
}

fn color_mode_key(mode: ColorMode) -> &'static str {
    match mode {
        ColorMode::Light => "header.colorModes.light",
        ColorMode::Dark => "header.colorModes.dark",
        ColorMode::System => "header.colorModes.system",
    }
}

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> TitleBar {
    let mut row = div()
        .flex()
        .items_center()
        .gap_3()
        .px_1()
        .h_full()
        .flex_1()
        .min_w_0();

    row = row.child(
        div()
            .flex()
            .items_center()
            .gap_2()
            .flex_none()
            .child(
                div()
                    .text_size(px(17.))
                    .line_height(px(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_base)
                    .child("OpenScrcpy"),
            )
            .child(
                div()
                    .px_2()
                    .py(px(2.))
                    .rounded(px(4.))
                    .border_1()
                    .border_color(t.border_base)
                    .text_size(px(11.))
                    .text_color(t.text_muted)
                    .child(format!("V{}", view.app_version)),
            ),
    );
    if let Some(update) = &view.app_update {
        let label = view.trf("header.updateBadge", &[("v", &update.latest)]);
        let info = update.clone();
        row = row.child(
            div()
                .id("header-update-badge")
                .test_support()
                .role(Role::Button)
                .aria_label(label.clone())
                .px_2()
                .py(px(2.))
                .rounded(px(4.))
                .border_1()
                .border_color(t.status_warn)
                .text_size(px(11.))
                .text_color(t.status_warn)
                .cursor_pointer()
                .child(format!("↑ {label}"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_app_update_modal(info.clone());
                    cx.notify();
                })),
        );
    }

    row = row.child(div().flex_1());

    // ── Color mode tabs ─────────────────────────────────────────────────
    let mut color_tabs = div()
        .id("color-tabs")
        .test_support()
        .flex()
        .items_center()
        .gap(px(2.))
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_base)
        .rounded(px(4.))
        .p(px(3.))
        .role(Role::TabList)
        .aria_label(view.tr("header.colorModes.label"));
    for mode in [ColorMode::Light, ColorMode::Dark, ColorMode::System] {
        let selected = view.color_mode == mode;
        let label = view.tr(color_mode_key(mode));
        let id = match mode {
            ColorMode::Light => "color-mode-light",
            ColorMode::Dark => "color-mode-dark",
            ColorMode::System => "color-mode-system",
        };
        color_tabs = color_tabs.child(
            Button::new(id)
                .role(Role::Tab)
                .selected(selected)
                .icon(Icon::new(color_mode_icon(mode)))
                .compact()
                .accessibility_label(label)
                .when(selected, |b| b.primary())
                .when(!selected, |b| b.ghost())
                .tooltip(view.tr(color_mode_key(mode)))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_color_mode(mode, cx);
                })),
        );
    }
    row = row.child(color_tabs);

    // ── Language ────────────────────────────────────────────────────────
    let locale_code = view.i18n.locale().code().to_string();
    let lang_label = view.tr("header.languageLabel");
    row = row.child(
        Button::new("language-btn")
            .ghost()
            .compact()
            .icon(Icon::new(IconName::Globe))
            .label(locale_code.clone())
            .dropdown_caret(true)
            .accessibility_label(format!("{lang_label}: {locale_code}"))
            .on_click(cx.listener(|this, _, _, cx| this.toggle_lang_menu(cx))),
    );

    // ── scrcpy engine menu trigger ──────────────────────────────────────
    let engine_text = if view.is_downloading {
        view.trf(
            "header.syncingComponents",
            &[("progress", &view.download_progress.to_string())],
        )
    } else if view.scrcpy_status.found {
        view.tr("header.scrcpyReady")
    } else {
        localized_status_message(view)
    };
    let engine_aria = format!("{}: {}", view.tr("header.scrcpyEngine"), engine_text);
    row = row.child(
        Button::new("engine-btn")
            .ghost()
            .compact()
            .icon(Icon::new(IconName::Cpu))
            .label(view.tr("header.scrcpyEngine"))
            .child(
                div()
                    .size(px(6.))
                    .rounded(px(9999.))
                    .bg(if view.scrcpy_status.found {
                        t.status_ok
                    } else {
                        t.border_strong
                    }),
            )
            .accessibility_label(engine_aria)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_engine_menu = !this.show_engine_menu;
                this.show_lang_menu = false;
                cx.notify();
            })),
    );

    let entity = cx.entity().downgrade();
    TitleBar::new()
        .h(px(46.))
        .bg(t.bg_surface)
        .border_color(t.border_base)
        .on_close_window(move |_, window, cx| {
            if let Some(entity) = entity.upgrade() {
                entity.update(cx, |view, cx| view.request_close(window, cx));
            }
        })
        .child(row)
}

pub fn localized_status_message(view: &AppView) -> String {
    let raw = view.scrcpy_status.message.trim();
    if raw.starts_with("Failed to start scrcpy") {
        view.tr("header.scrcpyCheckFailed")
    } else if raw == "Loading..." || raw == view.tr("common.loading") {
        view.tr("common.loading")
    } else {
        view.tr("header.scrcpyNotFound")
    }
}
