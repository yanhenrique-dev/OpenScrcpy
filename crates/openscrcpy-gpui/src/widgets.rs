//! Small reusable building blocks shared by the migrated views.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::combobox::Combobox;
use gpui_kit::component::searchable_list::SearchableListItem as _;
use gpui_kit::component::tag::{Tag, TagVariant};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon, Sizable as _, Size as ComponentSize};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

use crate::app::AppView;
use crate::combos::SelectState;
use crate::theme::Tokens;

/// Wraps static visible text in an accesskit Label node with an accessible
/// value; GPUI drops bare `SharedString` children from the accessibility tree.
/// The id is stable per call site and text hash.
#[track_caller]
pub fn accessible_text(text: impl Into<SharedString>) -> impl IntoElement {
    use std::hash::{Hash as _, Hasher as _};
    let text = text.into();
    let location = std::panic::Location::caller();
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    let id = format!(
        "a11y-{}:{}:{:x}",
        location.file(),
        location.line(),
        hasher.finish()
    );
    div()
        .id(ElementId::Name(id.into()))
        .role(Role::Label)
        .aria_value(text.clone())
        .child(text)
}

/// Joins localized sentence fragments without inserting a space before
/// punctuation, and without spaces between adjacent CJK glyphs.
pub fn join_fragments(parts: &[String]) -> String {
    fn is_cjk(character: char) -> bool {
        matches!(
            character as u32,
            0x3000..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF
        )
    }
    let mut out = String::new();
    for part in parts {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let first = part.chars().next().unwrap_or_default();
        let no_space_before = matches!(
            first,
            '.' | ','
                | ';'
                | ':'
                | '!'
                | '?'
                | '…'
                | '。'
                | '，'
                | '、'
                | '；'
                | '：'
                | '！'
                | '？'
                | '،'
                | '؛'
                | '؟'
                | ')'
                | ']'
                | '}'
                | '»'
                | '”'
                | '’'
        );
        let last = out.chars().last();
        let cjk_tight = last.is_some_and(|last| is_cjk(last) && is_cjk(first));
        let elision_tight = last.is_some_and(|last| matches!(last, '\'' | '’'));
        if !out.is_empty() && !no_space_before && !cjk_tight && !elision_tight {
            out.push(' ');
        }
        out.push_str(part);
    }
    out
}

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
        .child(accessible_text(text))
}

/// Small help affordance carrying a tooltip and accessible description for a
/// setting label. The hit target is kept at 24x24 px per the interface
/// guidelines.
pub fn help_button(id: impl Into<ElementId>, tooltip: impl Into<SharedString>) -> Button {
    let tooltip: SharedString = tooltip.into();
    Button::new(id)
        .ghost()
        .small()
        .icon(IconName::CircleQuestionMark)
        .tooltip(tooltip.clone())
        .tooltip_show_delay(Duration::from_millis(350))
        .accessibility_label(tooltip)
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
        .child(accessible_text(text))
}

/// Title shared by every modal surface so dialogs read as one family.
pub fn modal_title(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(16.))
        .line_height(px(22.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_base)
        .child(accessible_text(text))
}

/// Section header with a leading muted icon for card headers.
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
                .child(accessible_text(title)),
        )
}

/// GPUI Kit outline tag used for status badges across the shell.
pub fn status_tag(text: impl Into<SharedString>, variant: TagVariant) -> Tag {
    Tag::new()
        .with_variant(variant)
        .outline()
        .with_size(ComponentSize::Small)
        .child(accessible_text(text))
}

/// Compact switch row: label, optional short hint, tooltip on the switch, and
/// the control on the right.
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
                .child(accessible_text(label_owned.clone())),
        );
    if let Some(hint) = hint {
        label_row = label_row.child(
            div()
                .flex_none()
                .text_size(px(10.5))
                .line_height(px(13.))
                .text_color(t.text_muted)
                .whitespace_nowrap()
                .child(accessible_text(hint)),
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
    cx: &App,
    disabled: bool,
) -> impl IntoElement {
    let search_placeholder = view.tr("common.search");
    let no_results = view.tr("common.noResults");
    let muted = t.text_muted;
    let label = label.into();
    let selected_titles: Vec<SharedString> = state
        .read(cx)
        .selection()
        .iter()
        .map(|(_, item)| item.title())
        .collect();
    let value: SharedString = if selected_titles.is_empty() {
        "—".into()
    } else {
        selected_titles.join(", ").into()
    };
    div()
        .id(id)
        .test_support()
        .role(Role::ComboBox)
        .aria_label(label)
        .aria_value(value)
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
    cx: &App,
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
                .child(accessible_text(label.clone())),
        )
        .child(combo_select(id, label, state, view, t, cx, disabled))
}

/// Small caption-labeled config select used for nested session settings.
#[allow(clippy::too_many_arguments)]
pub fn combo_caption_row(
    id: &'static str,
    label: impl Into<SharedString>,
    tooltip: Option<String>,
    state: &SelectState,
    view: &AppView,
    t: &Tokens,
    cx: &App,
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
                .child(combo_select(id, label, state, view, t, cx, disabled)),
        )
}

#[cfg(test)]
mod tests {
    use super::join_fragments;

    #[test]
    fn joins_fragments_without_space_before_punctuation_or_between_cjk() {
        assert_eq!(
            join_fragments(&["Administrator".into(), ". Alternative".into()]),
            "Administrator. Alternative"
        );
        assert_eq!(
            join_fragments(&["请以".into(), "管理员".into(), "身份运行。".into(),]),
            "请以管理员身份运行。"
        );
        assert_eq!(
            join_fragments(&["Select the folder".into(), "scrcpy".into(), ".".into()]),
            "Select the folder scrcpy."
        );
        assert_eq!(
            join_fragments(&[
                "Essayez de l'exécuter en tant qu'".into(),
                "Administrateur".into()
            ]),
            "Essayez de l'exécuter en tant qu'Administrateur"
        );
    }
}
