//! Application header and custom title bar: branding, update badge and the
//! settings popover trigger in a single client-side decorated bar.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Selectable as _, Sizable as _, TitleBar};
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::Tokens;
use crate::widgets::status_tag;

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> TitleBar {
    let mut row = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_3()
        .px_1()
        .h_full()
        .flex_1()
        .min_w_0();

    row = row.child(
        div()
            .flex_row_dir(cx)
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
            .child(status_tag(
                format!("V{}", view.app_version),
                TagVariant::Secondary,
            )),
    );
    if let Some(update) = &view.app_update {
        let label = view.trf("header.updateBadge", &[("v", &update.latest)]);
        let info = update.clone();
        let tooltip = label.clone();
        row = row.child(
            Button::new("header-update-badge")
                .ghost()
                .small()
                .compact()
                .child(status_tag(format!("↑ {label}"), TagVariant::Warning))
                .tooltip(tooltip)
                .accessibility_label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_app_update_modal(info.clone());
                    cx.notify();
                })),
        );
    }

    row = row.child(div().flex_1());

    // ── Test Lab trigger ────────────────────────────────────────────────
    let test_lab_label = view.tr("header.testLab");
    row = row.child(
        Button::new("test-lab-btn")
            .ghost()
            .compact()
            .icon(IconName::FlaskConical)
            .selected(view.test_lab.open)
            .toggled(view.test_lab.open)
            .aria_expanded(view.test_lab.open)
            .tooltip(test_lab_label.clone())
            .accessibility_label(test_lab_label)
            .on_click(cx.listener(|this, _, window, cx| {
                if this.test_lab.open {
                    this.close_test_lab(cx);
                    this.focus_handle.focus(window, cx);
                } else {
                    this.open_test_lab(cx);
                }
                cx.notify();
            })),
    );

    // ── Settings popover trigger ────────────────────────────────────────
    // Theme, language and the scrcpy engine live inside one settings panel
    // anchored under this button (rendered by `views/overlays.rs`).
    let settings_label = view.tr("header.settings");
    row = row.child(
        Button::new("settings-btn")
            .ghost()
            .compact()
            .icon(IconName::Settings)
            .selected(view.show_settings_menu)
            .toggled(view.show_settings_menu)
            .tooltip(settings_label.clone())
            .accessibility_label(settings_label)
            .aria_expanded(view.show_settings_menu)
            .track_focus(&view.settings_button_focus)
            .on_click(cx.listener(|this, _, window, cx| {
                this.show_settings_menu = !this.show_settings_menu;
                if this.show_settings_menu {
                    this.settings_focus.focus(window, cx);
                } else {
                    this.settings_button_focus.focus(window, cx);
                }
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
