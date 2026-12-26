//! System console panel.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LogicalStyledExt as _, SelectableText};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::component::Sizable as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::*;
use openscrcpy_core::logs::{LogEntry, LogLevel};

use crate::app::AppView;
use crate::theme::Tokens;
use crate::widgets::{accessible_text, caption_text};

fn log_color(entry: &LogEntry, t: &Tokens) -> Hsla {
    let level = entry.level.or_else(|| LogLevel::from_text(&entry.text));
    match level {
        Some(LogLevel::System) => t.log_info,
        Some(LogLevel::Warn) => t.log_warn,
        Some(LogLevel::Err) => t.log_err,
        Some(LogLevel::Ok) => t.log_ok,
        None => t.log_text,
    }
}

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let height = if view.log_expanded { 420. } else { 220. };
    let mono_font = cx.theme().mono_font_family.clone();
    let mut panel = div()
        .flex()
        .flex_col()
        .flex_none()
        .h(px(height))
        .overflow_hidden()
        .rounded(px(8.))
        .border_1()
        .border_color(t.log_border)
        .bg(t.log_bg);

    // Header.
    let live = view.logs_are_live();
    let live_label = view.tr("sidebar.live");
    let filter_label = view.tr("common.search");
    let copy_label = view.tr("logPanel.copy");
    let mut title = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_3()
        .min_w_0()
        .child(
            Icon::new(IconName::Terminal)
                .size(px(13.))
                .text_color(t.log_muted),
        )
        .child(
            div()
                .min_w_0()
                .text_size(px(13.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.log_muted)
                .child(accessible_text(view.tr("logPanel.systemConsole"))),
        );
    if live {
        title = title.child(
            div()
                .id("log-live-status")
                .role(Role::Status)
                .aria_label(live_label.clone())
                .flex_row_dir(cx)
                .items_center()
                .gap_1()
                .child(div().size(px(8.)).rounded(px(9999.)).bg(t.log_ok))
                .child(caption_text(live_label, t).text_color(t.log_ok)),
        );
    } else {
        title = title.child(
            div()
                .size(px(8.))
                .rounded(px(9999.))
                .border_1()
                .border_color(t.log_muted),
        );
    }
    let actions = div()
        .flex_row_dir(cx)
        .flex_wrap()
        .items_center()
        .justify_flex_end()
        .gap_2()
        .min_w_0()
        .child(
            div().w(px(150.)).min_w(px(96.)).child(
                Input::new(&view.log_filter_input)
                    .id("log-filter-input")
                    .small()
                    .aria_label(filter_label),
            ),
        )
        .child(
            Button::new("log-report-btn")
                .ghost()
                .compact()
                .text_color(t.log_muted)
                .icon(IconName::Download)
                .label(view.tr("logPanel.report"))
                .tooltip(view.tr("logPanel.reportTitle"))
                .accessibility_label(view.tr("logPanel.reportTitle"))
                .on_click(cx.listener(|this, _, _, cx| this.export_report(cx))),
        )
        .child(
            Button::new("log-clear-btn")
                .ghost()
                .compact()
                .text_color(t.log_muted)
                .icon(IconName::Trash)
                .label(view.tr("logPanel.clear"))
                .tooltip(view.tr("logPanel.clear"))
                .accessibility_label(view.tr("logPanel.clear"))
                .on_click(cx.listener(|this, _, window, cx| {
                    this.logs.clear();
                    this.log_filter.clear();
                    this.log_filter_input
                        .update(cx, |input, cx| input.set_value("", window, cx));
                    cx.notify();
                })),
        )
        .child(
            Button::new("log-copy-btn")
                .ghost()
                .compact()
                .text_color(t.log_muted)
                .icon(if view.log_copied {
                    IconName::Check
                } else {
                    IconName::Copy
                })
                .tooltip(if view.log_copied {
                    view.tr("logPanel.copied")
                } else {
                    view.tr("logPanel.copy")
                })
                .accessibility_label(if view.log_copied {
                    view.tr("logPanel.copied")
                } else {
                    view.tr("logPanel.copy")
                })
                .on_click(cx.listener(|this, _, _, cx| this.copy_logs(cx))),
        )
        .child(
            Button::new("log-expand-btn")
                .ghost()
                .compact()
                .text_color(t.log_muted)
                .icon(if view.log_expanded {
                    IconName::Minimize2
                } else {
                    IconName::Maximize2
                })
                .tooltip(if view.log_expanded {
                    view.tr("logPanel.collapse")
                } else {
                    view.tr("logPanel.expand")
                })
                .accessibility_label(if view.log_expanded {
                    view.tr("logPanel.collapse")
                } else {
                    view.tr("logPanel.expand")
                })
                .aria_expanded(view.log_expanded)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.log_expanded = !this.log_expanded;
                    cx.notify();
                })),
        );
    panel = panel.child(
        div()
            .flex_row_dir(cx)
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap_2()
            .px_4()
            .py(px(8.))
            .flex_none()
            .border_b_1()
            .border_color(t.log_border)
            .child(title)
            .child(actions),
    );

    // Log entries.
    let mut scroll = div()
        .id("log-scroll")
        .test_support()
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .track_scroll(&view.log_scroll)
        .focusable()
        .tab_stop(true)
        .focus(|style| style.border_1().border_color(t.primary))
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
            let max = this.log_scroll.max_offset().y;
            let mut offset = this.log_scroll.offset();
            let step = px(28.);
            let bounds_height = this.log_scroll.bounds().size.height;
            let page = if bounds_height > step {
                bounds_height - step
            } else {
                step
            };
            match event.keystroke.key.as_str() {
                "up" => offset.y = (offset.y + step).min(px(0.)),
                "down" => offset.y = (offset.y - step).max(-max),
                "pageup" => offset.y = (offset.y + page).min(px(0.)),
                "pagedown" => offset.y = (offset.y - page).max(-max),
                "home" => offset.y = px(0.),
                "end" => offset.y = -max,
                _ => return,
            }
            this.log_scroll.set_offset(offset);
            this.log_stick = max + offset.y <= px(48.);
            cx.stop_propagation();
            cx.notify();
        }))
        .p_4()
        .pt_2()
        .role(Role::Log)
        .aria_label(view.tr("logPanel.systemConsole"));
    let visible_logs = view.visible_logs();
    if visible_logs.is_empty() {
        let empty_message = if view.logs.logs().is_empty() {
            view.tr("logPanel.waitingForSequence")
        } else {
            view.tr("common.noResults")
        };
        scroll = scroll.child(
            div()
                .size_full()
                .flex_row_dir(cx)
                .items_center()
                .justify_center()
                .child(caption_text(empty_message, t).text_color(t.log_muted)),
        );
    } else {
        let mut entries = div().flex().flex_col().gap_1();
        for entry in visible_logs {
            let color = log_color(entry, t);
            let line_style = TextStyleRefinement {
                color: Some(color),
                font_family: Some(mono_font.clone()),
                font_size: Some(px(11.).into()),
                line_height: Some(px(15.).into()),
                ..TextStyleRefinement::default()
            };
            let copy_time = entry.time.clone();
            let copy_text = entry.text.clone();
            entries = entries.child(
                div()
                    .id(("log-line-row", entry.id))
                    .test_support()
                    .group("log-line")
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_2()
                    .py(px(1.))
                    .ps(px(10.), cx)
                    .border_s(px(1.), cx)
                    .border_color(t.log_border)
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(11.))
                            .font_family(mono_font.clone())
                            .text_color(t.log_muted)
                            .child(accessible_text(entry.time.clone())),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            SelectableText::new(("log-line", entry.id), entry.text.clone())
                                .text_style(line_style),
                        ),
                    )
                    .child(
                        Button::new(("log-copy-line", entry.id))
                            .ghost()
                            .compact()
                            .icon(IconName::Copy)
                            .text_color(t.log_muted)
                            // Keep the console clean: the action only appears
                            // when the row is hovered or the button is focused.
                            .opacity(0.)
                            .group_hover("log-line", |style| style.opacity(1.))
                            .focus(|style| style.opacity(1.))
                            .tooltip(copy_label.clone())
                            .accessibility_label(format!("{} — {}", copy_label, entry.time))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.copy_log_line(&copy_time, &copy_text, cx);
                            })),
                    ),
            );
        }
        scroll = scroll.child(entries);
    }
    panel = panel.child(scroll);

    // Command input.
    panel = panel.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .gap_2()
            .px_4()
            .py_2()
            .flex_none()
            .border_t_1()
            .border_color(t.log_border)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .text_color(t.accent_text)
                    .child("$"),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&view.terminal_input)
                        .id("log-terminal-input")
                        .aria_label(view.tr("logPanel.terminalPlaceholder")),
                ),
            ),
    );
    panel
}
