//! Application title bar: brand, update affordance and settings popover trigger.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Icon, Selectable as _, TitleBar};
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{self, Tokens};
use crate::widgets::status_tag;

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> TitleBar {
    let mut row = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_3()
        .px(px(6.))
        .h_full()
        .flex_1()
        .min_w_0();

    let brand = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .flex_none()
        .child(
            div()
                .flex()
                .items_center()
                .justify_center()
                .size(px(26.))
                .rounded(theme::RADIUS_SM)
                .bg(t.primary_soft)
                .child(
                    Icon::new(IconName::Smartphone)
                        .size(px(14.))
                        .text_color(t.primary_text),
                ),
        )
        .child(
            div()
                .text_size(px(14.))
                .line_height(px(18.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(t.text_base)
                .child("OpenScrcpy"),
        );
    row = row.child(brand);

    if let Some(update) = &view.app_update {
        let label = view.trf("header.updateBadge", &[("v", &update.latest)]);
        let info = update.clone();
        let tooltip = label.clone();
        row = row.child(
            Button::new("header-update-badge")
                .ghost()
                .compact()
                .child(status_tag(format!("↑ {label}"), TagVariant::Warning, t))
                .tooltip(tooltip)
                .accessibility_label(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.open_app_update_modal(info.clone());
                    cx.notify();
                })),
        );
    }

    row = row.child(div().flex_1());

    let settings_label = view.tr("header.settings");
    row = row.child(
        Button::new("settings-btn")
            .ghost()
            .compact()
            .icon(Icon::new(IconName::Settings).size(px(17.)))
            .selected(view.show_settings_menu)
            .tooltip(settings_label.clone())
            .accessibility_label(settings_label)
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_settings_menu = !this.show_settings_menu;
                cx.notify();
            })),
    );

    let entity = cx.entity().downgrade();
    TitleBar::new()
        .h(px(48.))
        .bg(t.bg_surface)
        .border_color(t.border_subtle)
        .text_color(t.text_base)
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
