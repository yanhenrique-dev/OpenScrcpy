//! Small reusable building blocks shared by the migrated views.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::combobox::Combobox;
use gpui_kit::component::tag::{Tag, TagVariant};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, Size as ComponentSize};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::combos::SelectState;
use crate::theme::Tokens;

pub fn card(t: &Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_3()
        .p_4()
        .bg(t.bg_surface)
        .border_1()
        .border_color(t.border_base)
        .rounded(px(6.))
        .shadow_sm()
}

pub fn panel(t: &Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(t.bg_surface)
        .border_1()
        .border_color(t.border_base)
        .rounded(px(4.))
}

pub fn inset(t: &Tokens) -> Div {
    div()
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_base)
        .rounded(px(4.))
}

pub fn label_text(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(16.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.text_base)
        .child(text.into())
}

/// Small help affordance carrying a tooltip and accessible description for a
/// setting label (mirrors the legacy `Tooltip.svelte` "(?)" button). The hit
/// target is kept at 24x24 px per the interface guidelines.
pub fn help_button(id: impl Into<ElementId>, tooltip: impl Into<SharedString>) -> Button {
    let tooltip: SharedString = tooltip.into();
    Button::new(id)
        .ghost()
        .compact()
        .icon(Icon::new(IconName::CircleQuestionMark).size(px(12.)))
        .tooltip(tooltip.clone())
        .tooltip_show_delay(Duration::from_millis(350))
        .accessibility_label(tooltip)
        .w(px(24.))
        .h(px(24.))
        .px_0()
        .py_0()
        .justify_center()
}

/// Inline validation/action error built on the GPUI Kit `Alert` component,
/// wrapped in an observed container so layout tests can address it.
pub fn inline_error(
    id: &'static str,
    text: impl Into<SharedString>,
    _t: &Tokens,
) -> impl IntoElement {
    div().id(id).test_support().child(
        Alert::error(ElementId::Name(format!("{id}-alert").into()), text.into())
            .with_size(ComponentSize::XSmall),
    )
}

pub fn label_with_tooltip(
    id: impl Into<ElementId>,
    label: impl Into<SharedString>,
    tooltip: impl Into<SharedString>,
    t: &Tokens,
) -> Div {
    div()
        .flex()
        .items_center()
        .gap_1()
        .child(label_text(label, t))
        .child(help_button(id, tooltip))
}

pub fn caption_text(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(11.))
        .line_height(px(15.))
        .font_weight(FontWeight::NORMAL)
        .text_color(t.text_muted)
        .child(text.into())
}

/// Title shared by every modal surface so dialogs read as one family.
pub fn modal_title(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(16.))
        .line_height(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_base)
        .child(text.into())
}

/// Section header with a leading muted icon (matches the card headers in
/// `AppBehavior.svelte`, `SessionBehavior.svelte`, `ShortcutsPanel.svelte` and
/// `DesktopPanel.svelte`).
pub fn section_header_with_icon(icon: IconName, title: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .flex()
        .items_center()
        .gap_2()
        .pb_1()
        .border_b_1()
        .border_color(t.border_base)
        .child(Icon::new(icon).size(px(12.)).text_color(t.text_muted))
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_base)
                .child(title.into()),
        )
}

/// GPUI Kit outline tag used for status badges across the shell.
pub fn status_tag(text: impl Into<SharedString>, variant: TagVariant) -> Tag {
    Tag::new()
        .with_variant(variant)
        .outline()
        .with_size(ComponentSize::Small)
        .child(text.into())
}

/// Compact switch row matching `SwitchRow.svelte` (compact variant): label,
/// optional short hint, tooltip on the switch, and the control on the right.
/// Clicking the label also toggles the switch.
pub fn switch_row(
    id: &'static str,
    label: impl Into<SharedString>,
    tooltip: Option<String>,
    hint: Option<String>,
    checked: bool,
    t: &Tokens,
    on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    switch_row_state(id, label, tooltip, hint, checked, false, t, on_change)
}

type SwitchHandler = std::rc::Rc<dyn Fn(&bool, &mut Window, &mut App)>;

/// Same as [`switch_row`], but optionally disabled.
#[allow(clippy::too_many_arguments)]
pub fn switch_row_state(
    id: &'static str,
    label: impl Into<SharedString>,
    tooltip: Option<String>,
    hint: Option<String>,
    checked: bool,
    disabled: bool,
    t: &Tokens,
    on_change: impl Fn(&bool, &mut Window, &mut App) + 'static,
) -> Div {
    let label_owned: SharedString = label.into();
    let handler: SwitchHandler = std::rc::Rc::new(on_change);

    let mut label_row = div()
        .flex()
        .flex_1()
        .items_center()
        .gap_2()
        .min_w_0()
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(13.))
                .line_height(px(16.))
                .text_color(t.text_base)
                .truncate()
                .child(label_owned.clone()),
        );
    if let Some(hint) = hint {
        label_row = label_row.child(
            div()
                .flex_none()
                .text_size(px(10.5))
                .line_height(px(13.))
                .text_color(t.text_muted)
                .whitespace_nowrap()
                .child(hint),
        );
    }
    let label_col = label_row;

    let label_handler = handler.clone();
    let mut label_click = div()
        .id(ElementId::Name(format!("{id}-label").into()))
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .flex_1()
        .when(!disabled, |this| this.cursor_pointer())
        .child(label_col)
        .when(!disabled, |this| {
            this.on_click(move |_: &ClickEvent, window, cx| {
                label_handler(&!checked, window, cx);
            })
        });
    if let Some(tooltip) = tooltip.clone() {
        label_click =
            label_click.tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx));
    }

    let switch_handler = handler;
    let mut switch = gpui_kit::component::switch::Switch::new(id)
        .checked(checked)
        .disabled(disabled)
        .accessibility_label(label_owned)
        .on_change(move |value, window, cx| switch_handler(value, window, cx));
    if let Some(tooltip) = tooltip {
        switch = switch.tooltip(tooltip);
    }

    div()
        .flex()
        .items_center()
        .justify_between()
        .gap_3()
        .px_2()
        .py(px(2.))
        .min_h(px(28.))
        .rounded(px(4.))
        .when(!disabled, |this| this.hover(|style| style.bg(t.bg_input)))
        .child(label_click)
        .child(switch)
}

/// Searchable GPUI Kit `Combobox` trigger wrapped in an observable container
/// so tests and layout queries can address it by its stable field id.
pub fn combo_select(
    id: &'static str,
    label: impl Into<SharedString>,
    state: &SelectState,
    view: &AppView,
    t: &Tokens,
    disabled: bool,
) -> impl IntoElement {
    let search_placeholder = view.tr("common.search");
    let no_results = view.tr("common.noResults");
    let muted = t.text_muted;
    let label = label.into();
    div()
        .id(id)
        .test_support()
        .role(Role::Group)
        .aria_label(label)
        .w_full()
        .min_w_0()
        .child(
            Combobox::new(state)
                .w_full()
                .min_w_0()
                .search_placeholder(search_placeholder)
                .placeholder("—")
                .empty(move |_, _| {
                    div()
                        .flex()
                        .items_center()
                        .justify_center()
                        .py_4()
                        .text_size(px(12.))
                        .text_color(muted)
                        .child(no_results.clone())
                })
                .px_2()
                .h(px(32.))
                .rounded(px(4.))
                .bg(t.bg_input)
                .border_color(t.border_base)
                .text_size(px(13.))
                .line_height(px(18.))
                .disabled(disabled),
        )
}

/// Labeled config select with its label above the combobox.
pub fn combo_row(
    id: &'static str,
    label: impl Into<SharedString>,
    state: &SelectState,
    view: &AppView,
    t: &Tokens,
    disabled: bool,
) -> Div {
    let label: SharedString = label.into();
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .min_w_0()
        .flex_1()
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_base)
                .truncate()
                .child(label.clone()),
        )
        .child(combo_select(id, label, state, view, t, disabled))
}

/// Small caption-labeled config select used for nested session settings
/// (matches the compact `ds-caption` + `sb-select` rows in
/// `SessionBehavior.svelte`).
pub fn combo_caption_row(
    id: &'static str,
    label: impl Into<SharedString>,
    tooltip: Option<String>,
    state: &SelectState,
    view: &AppView,
    t: &Tokens,
    disabled: bool,
) -> Div {
    let label: SharedString = label.into();
    let label_row = match tooltip {
        Some(tooltip) => div()
            .flex()
            .items_center()
            .gap_1()
            .flex_none()
            .child(caption_text(label.clone(), t))
            .child(help_button(format!("{id}-help"), tooltip)),
        None => div().flex_none().child(caption_text(label.clone(), t)),
    };
    div()
        .flex()
        .items_center()
        .gap_2()
        .min_w_0()
        .flex_1()
        .child(label_row)
        .child(
            div()
                .flex_1()
                .min_w_0()
                .child(combo_select(id, label, state, view, t, disabled)),
        )
}
