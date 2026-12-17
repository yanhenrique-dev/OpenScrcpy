//! Small reusable building blocks shared by the migrated views.

use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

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

pub fn caption_text(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(11.))
        .line_height(px(15.))
        .font_weight(FontWeight::NORMAL)
        .text_color(t.text_muted)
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
        .pb_2()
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

pub fn badge(text: impl Into<SharedString>, color: Hsla, _t: &Tokens) -> Div {
    div()
        .px_2()
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(color)
        .text_size(px(11.))
        .line_height(px(13.))
        .text_color(color)
        .child(text.into())
}

pub fn neutral_badge(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .px_2()
        .py(px(2.))
        .rounded(px(4.))
        .border_1()
        .border_color(t.border_base)
        .text_size(px(11.))
        .line_height(px(13.))
        .text_color(t.text_secondary)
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

    let mut label_col = div().flex().flex_col().gap(px(1.)).min_w_0().child(
        div()
            .text_size(px(13.))
            .line_height(px(16.))
            .text_color(t.text_base)
            .overflow_hidden()
            .whitespace_nowrap()
            .child(label_owned.clone()),
    );
    if let Some(hint) = hint {
        label_col = label_col.child(
            div()
                .text_size(px(10.5))
                .line_height(px(13.))
                .text_color(t.text_muted)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(hint),
        );
    }

    let label_handler = handler.clone();
    let label_click = div()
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
        .py(px(4.))
        .rounded(px(4.))
        .when(!disabled, |this| this.hover(|style| style.bg(t.bg_input)))
        .child(label_click)
        .child(switch)
}

/// Generic labeled setting row with a dropdown-style trigger. `on_open` is
/// expected to populate the view's shared popup picker.
pub fn select_trigger(
    id: &'static str,
    label: Option<String>,
    value_text: impl Into<SharedString>,
    t: &Tokens,
    disabled: bool,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let value_text: SharedString = value_text.into();
    let accessible_label = label.clone().unwrap_or_else(|| value_text.to_string());
    select_trigger_with_aria(
        id,
        label,
        accessible_label,
        value_text,
        t,
        disabled,
        on_open,
    )
}

/// Same as [`select_trigger`], with an explicit accessible label (used when
/// the visible label lives in a separate header row).
pub fn select_trigger_with_aria(
    id: &'static str,
    label: Option<String>,
    aria_label: impl Into<SharedString>,
    value_text: impl Into<SharedString>,
    t: &Tokens,
    disabled: bool,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let mut column = div().flex().flex_col().gap(px(4.)).min_w_0().flex_1();
    if let Some(label) = label {
        column = column.child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_base)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(label),
        );
    }
    column.child(select_box(
        id,
        aria_label.into(),
        value_text,
        t,
        disabled,
        on_open,
    ))
}

/// Bare select trigger without a label.
fn select_box(
    id: &'static str,
    aria_label: SharedString,
    value_text: impl Into<SharedString>,
    t: &Tokens,
    disabled: bool,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let value_text: SharedString = value_text.into();
    let trigger = div()
        .id(id)
        .test_support()
        .role(Role::ComboBox)
        .aria_label(aria_label)
        .aria_expanded(false)
        .flex()
        .items_center()
        .justify_between()
        .gap_2()
        .px_2()
        .py(px(6.))
        .rounded(px(4.))
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_base)
        .text_size(px(13.))
        .line_height(px(18.))
        .text_color(t.text_base)
        .when(!disabled, |this| {
            this.hover(|s| s.border_color(t.primary)).cursor_pointer()
        })
        .when(disabled, |this| this.opacity(0.5))
        .child(
            div()
                .min_w_0()
                .overflow_hidden()
                .whitespace_nowrap()
                .child(value_text),
        )
        .child(
            Icon::new(IconName::ChevronDown)
                .size(px(12.))
                .text_color(t.text_muted),
        );
    if disabled {
        trigger
    } else {
        trigger.on_click(on_open)
    }
}

/// Small caption-labeled select used for nested session settings (matches the
/// compact `ds-caption` + `sb-select` rows in `SessionBehavior.svelte`).
pub fn select_caption_row(
    id: &'static str,
    label: impl Into<SharedString>,
    value_text: impl Into<SharedString>,
    t: &Tokens,
    disabled: bool,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    let label: SharedString = label.into();
    let mut column = div().flex().flex_col().gap(px(3.)).min_w_0().flex_1();
    column = column.child(caption_text(label.clone(), t));
    column.child(select_box(id, label, value_text, t, disabled, on_open))
}

/// Generic inline select with visible label above.
pub fn select_row(
    id: &'static str,
    label: impl Into<SharedString>,
    value_text: impl Into<SharedString>,
    t: &Tokens,
    disabled: bool,
    on_open: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    select_trigger(
        id,
        Some(label.into().to_string()),
        value_text,
        t,
        disabled,
        on_open,
    )
}
