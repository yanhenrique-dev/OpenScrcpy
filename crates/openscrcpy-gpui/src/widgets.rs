//! Reusable product primitives shared by every OpenScrcpy view.
//!
//! Views compose these instead of inventing one-off padding, radii or colors.
//! The geometric scale lives in [`crate::theme`]: 4/8/12/16/20/24/32 spacing,
//! 6/8/12 radii and a 12/13/15 px type hierarchy.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::combobox::Combobox;
use gpui_kit::component::group_box::{GroupBox, GroupBoxVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::tag::{Tag, TagVariant};
use gpui_kit::component::{Icon, Sizable as _, Size as ComponentSize};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::combos::SelectState;
use crate::theme::{self, Tokens};

/// Compact filled GPUI Kit `GroupBox` tuned to the OpenScrcpy spacing scale.
pub fn group_box(t: &Tokens) -> GroupBox {
    let mut content = div()
        .flex()
        .flex_col()
        .gap(theme::SPACE_2)
        .p(theme::SPACE_3)
        .border_1()
        .border_color(t.border_subtle);
    let content_style = content.style().clone();
    GroupBox::new().fill().content_style(content_style)
}

pub fn divider(t: &Tokens) -> Separator {
    Separator::horizontal().color(t.border_subtle)
}

/// 15 px page/section title.
pub fn section_title(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(15.))
        .line_height(px(20.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_base)
        .child(text.into())
}

/// 13 px field/group label.
pub fn label_text(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(13.))
        .line_height(px(18.))
        .font_weight(FontWeight::MEDIUM)
        .text_color(t.text_base)
        .child(text.into())
}

/// 11.5 px caption/helper text.
pub fn caption_text(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(11.5))
        .line_height(px(16.))
        .font_weight(FontWeight::NORMAL)
        .text_color(t.text_muted)
        .child(text.into())
}

/// 12 px muted group header used above a cluster of controls.
pub fn group_label(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
        .child(text.into())
}

/// Joins localized sentence fragments without leaving spaces before closing
/// punctuation (`.`/`,`/`;`/`:`/`!`/`?`), matching typographic conventions.
pub fn join_sentence(parts: &[String]) -> String {
    let mut out = String::new();
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        if out.is_empty()
            || out.ends_with('(')
            || part.starts_with(['.', ',', ';', ':', '!', '?', ')'])
        {
            out.push_str(part);
        } else {
            out.push(' ');
            out.push_str(part);
        }
    }
    out
}

pub fn modal_title(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(16.))
        .line_height(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_base)
        .child(text.into())
}

/// Small circular status dot.
pub fn status_dot(color: Hsla) -> Div {
    div().size(px(7.)).rounded(px(9999.)).flex_none().bg(color)
}

/// Leading icon in a soft rounded tile (section headers and callouts).
pub fn icon_tile(icon: IconName, fg: Hsla, bg: Hsla, size: f32) -> Div {
    div()
        .flex()
        .items_center()
        .justify_center()
        .size(px(size))
        .flex_none()
        .rounded(theme::RADIUS_SM)
        .bg(bg)
        .child(Icon::new(icon).size(px(size * 0.48)).text_color(fg))
}

/// Small help affordance carrying a tooltip and accessible description.
/// Kept at a 24 px hit target.
pub fn help_button(
    id: impl Into<ElementId>,
    tooltip: impl Into<SharedString>,
    t: &Tokens,
) -> Button {
    let tooltip: SharedString = tooltip.into();
    Button::new(id)
        .ghost()
        .compact()
        .icon(Icon::new(IconName::CircleQuestionMark).size(px(12.)))
        .tooltip(tooltip.clone())
        .tooltip_show_delay(Duration::from_millis(350))
        .accessibility_label(tooltip)
        .text_color(t.text_muted)
        .w(px(24.))
        .h(px(24.))
        .px_0()
        .py_0()
        .justify_center()
}

/// Inline validation/action error built on the GPUI Kit `Alert`, wrapped in an
/// observed container so layout/tests can address it by id.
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
        .child(help_button(id, tooltip, t))
}

/// Soft status pill built on the GPUI Kit `Tag`. Every status color is paired
/// with its label (and usually an icon), so color is never the only channel.
pub fn status_tag(text: impl Into<SharedString>, variant: TagVariant, t: &Tokens) -> Tag {
    let (bg, fg, border) = match variant {
        TagVariant::Primary => (t.primary_soft, t.primary_text, t.primary_soft_border),
        TagVariant::Success => (t.status_ok_soft, t.status_ok, t.status_ok_soft),
        TagVariant::Warning => (t.status_warn_soft, t.status_warn, t.status_warn_soft),
        TagVariant::Danger => (t.status_err_soft, t.status_err, t.status_err_soft),
        TagVariant::Info => (t.status_info_soft, t.status_info, t.status_info_soft),
        _ => (t.bg_surface_alt, t.text_secondary, t.border_subtle),
    };
    Tag::custom(bg, fg, border)
        .with_size(ComponentSize::Small)
        .rounded(px(9999.))
        .child(text.into())
}

/// Compact switch row: label + optional hint, tooltip on the switch, control
/// on the end. Clicking the label toggles the switch too.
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
            .text_size(px(12.5))
            .line_height(px(17.))
            .font_weight(FontWeight::MEDIUM)
            .text_color(t.text_base)
            .overflow_hidden()
            .whitespace_nowrap()
            .text_ellipsis()
            .child(label_owned.clone()),
    );
    if let Some(hint) = hint {
        label_col = label_col.child(
            div()
                .text_size(px(11.))
                .line_height(px(14.))
                .text_color(t.text_muted)
                .overflow_hidden()
                .whitespace_nowrap()
                .text_ellipsis()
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
        .color(t.primary)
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
        .py(px(6.))
        .rounded(px(6.))
        .when(!disabled, |this| this.hover(|style| style.bg(t.bg_hover)))
        .child(label_click)
        .child(switch)
}

/// Searchable GPUI Kit `Combobox` trigger wrapped in an observable container
/// so tests and layout queries can address it by its stable field id.
pub fn combo_select(
    id: &'static str,
    state: &SelectState,
    view: &AppView,
    t: &Tokens,
    disabled: bool,
) -> impl IntoElement {
    let search_placeholder = view.tr("common.search");
    let no_results = view.tr("common.noResults");
    let muted = t.text_muted;
    div().id(id).test_support().w_full().min_w_0().child(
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
            .h(px(34.))
            .rounded(theme::RADIUS_MD)
            .bg(t.bg_input)
            .border_color(t.border_base)
            .text_size(px(12.5))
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
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .min_w_0()
        .flex_1()
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_secondary)
                .overflow_hidden()
                .whitespace_nowrap()
                .child(label.into()),
        )
        .child(combo_select(id, state, view, t, disabled))
}

/// Small caption-labeled config select used for nested session settings.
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
            .child(caption_text(label.clone(), t))
            .child(help_button(format!("{id}-help"), tooltip, t)),
        None => caption_text(label, t),
    };
    div()
        .flex()
        .flex_col()
        .gap(px(5.))
        .min_w_0()
        .flex_1()
        .child(label_row)
        .child(combo_select(id, state, view, t, disabled))
}

/// Standard text input styled to the OpenScrcpy token palette.
pub fn text_input(
    id: &'static str,
    state: &Entity<gpui_kit::component::input::InputState>,
    aria_label: impl Into<SharedString>,
    t: &Tokens,
) -> Input {
    Input::new(state)
        .id(id)
        .aria_label(aria_label)
        .h(px(34.))
        .rounded(theme::RADIUS_MD)
        .bg(t.bg_input)
        .border_color(t.border_strong)
        .text_color(t.text_base)
}
