//! Docked system console: dark terminal surface with toolbar, sticky log
//! viewport and command line.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::component::badge::Badge;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::component::toolbar::Toolbar;
use gpui_kit::*;
use openscrcpy_core::logs::{LogEntry, LogLevel};

use crate::app::AppView;
use crate::theme::{self, Tokens};
use crate::widgets::caption_text;

fn log_color(entry: &LogEntry, t: &Tokens) -> Hsla {
    if let Some(level) = entry.level {
        return match level {
            LogLevel::System => t.log_info,
            LogLevel::Warn => t.log_warn,
            LogLevel::Err => t.log_err,
            LogLevel::Ok => t.log_ok,
        };
    }
    let text = &entry.text;
    let lower = text.to_lowercase();
    if text.contains("[SYSTEM]") || text.contains("[INFO]") {
        t.log_info
    } else if text.contains("[ERR")
        || lower.contains("failed")
        || lower.contains("falha")
        || lower.contains("erro:")
        || lower.contains("erro ")
        || lower.contains("error")
    {
        t.log_err
    } else if text.contains("[WARN") || lower.contains("aviso") {
        t.log_warn
    } else if text.contains("[OK]")
        || lower.contains("connected")
        || lower.contains("descobert")
        || lower.contains("estabelecid")
        || lower.contains("concluíd")
        || lower.contains("pronto")
        || lower.contains("ready")
        || lower.contains("success")
    {
        t.log_ok
    } else {
        t.log_text
    }
}

fn console_button(
    cx: &mut Context<AppView>,
    id: &'static str,
    icon: IconName,
    label: Option<String>,
    tooltip: String,
    on_click: impl Fn(&mut AppView, &mut Window, &mut Context<AppView>) + 'static,
) -> Button {
    let muted = crate::theme::tokens(cx).log_muted;
    let mut button = Button::new(id)
        .ghost()
        .compact()
        .text_color(muted)
        .icon(Icon::new(icon).size(px(14.)))
        .tooltip(tooltip.clone())
        .accessibility_label(tooltip)
        .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx)));
    if let Some(label) = label {
        button = button.label(label);
    }
    button
}

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let height = if view.log_expanded { 420. } else { 208. };
    let mono_font = cx.theme().mono_font_family.clone();
    let mut panel = div()
        .flex()
        .flex_col()
        .flex_none()
        .h(px(height))
        .overflow_hidden()
        .rounded(theme::RADIUS_LG)
        .border_1()
        .border_color(t.log_border)
        .bg(t.log_bg);

    // Header / toolbar.
    let live = view.logs_are_live();
    let report_label = view.tr("logPanel.report");
    let clear_label = view.tr("logPanel.clear");
    let copy_tooltip = if view.log_copied {
        view.tr("logPanel.copied")
    } else {
        view.tr("logPanel.copy")
    };
    let expand_tooltip = if view.log_expanded {
        view.tr("logPanel.collapse")
    } else {
        view.tr("logPanel.expand")
    };

    let report_btn = console_button(
        cx,
        "log-report-btn",
        IconName::Download,
        Some(report_label.clone()),
        report_label,
        |this, _, cx| this.export_report(cx),
    );
    let clear_btn = console_button(
        cx,
        "log-clear-btn",
        IconName::Trash,
        Some(clear_label.clone()),
        clear_label,
        |this, _, cx| {
            this.logs.clear();
            cx.notify();
        },
    );
    let copy_btn = console_button(
        cx,
        "log-copy-btn",
        if view.log_copied {
            IconName::Check
        } else {
            IconName::Copy
        },
        None,
        copy_tooltip,
        |this, _, cx| this.copy_logs(cx),
    );
    let expand_btn = console_button(
        cx,
        "log-expand-btn",
        if view.log_expanded {
            IconName::Minimize2
        } else {
            IconName::Maximize2
        },
        None,
        expand_tooltip,
        |this, _, cx| {
            this.log_expanded = !this.log_expanded;
            cx.notify();
        },
    );

    panel = panel.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .px(theme::SPACE_3)
            .py(px(7.))
            .flex_none()
            .border_b_1()
            .border_color(t.log_border)
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        Badge::new()
                            .dot()
                            .color(if live { t.log_ok } else { t.log_border })
                            .child(
                                Icon::new(IconName::Terminal)
                                    .size(px(14.))
                                    .text_color(t.log_muted),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(12.5))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.log_text)
                            .child(view.tr("logPanel.systemConsole")),
                    ),
            )
            .child(
                Toolbar::new("log-toolbar")
                    .p_0()
                    .child(report_btn)
                    .child(clear_btn)
                    .child(copy_btn)
                    .child(expand_btn),
            ),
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
        .focus(|style| style.border_1().border_color(t.log_info))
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
        .px(theme::SPACE_4)
        .py_2()
        .role(Role::Log)
        .aria_label(view.tr("logPanel.systemConsole"));
    if view.logs.logs().is_empty() {
        scroll = scroll.child(
            div()
                .size_full()
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap_2()
                .child(
                    Icon::new(IconName::Terminal)
                        .size(px(20.))
                        .text_color(t.log_muted.opacity(0.6)),
                )
                .child(
                    caption_text(view.tr("logPanel.waitingForSequence"), t).text_color(t.log_muted),
                ),
        );
    } else {
        let mut entries = div().flex().flex_col().gap(px(2.));
        for entry in view.logs.logs() {
            let color = log_color(entry, t);
            entries = entries.child(
                div()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_3()
                    .child(
                        div()
                            .flex_none()
                            .w(px(54.))
                            .text_size(px(10.5))
                            .line_height(px(17.))
                            .font_family(mono_font.clone())
                            .text_color(t.log_muted)
                            .child(entry.time.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .line_height(px(17.))
                            .font_family(mono_font.clone())
                            .text_color(color)
                            .child(entry.text.clone()),
                    ),
            );
        }
        scroll = scroll.child(entries);
    }
    panel = panel.child(scroll);

    // Command line. The input keeps the app's normal input surface so its text
    // colors follow the active light/dark mode; the `$` prompt stays terminal-tinted.
    let terminal_bg = t.log_bg;
    let terminal_border = t.log_border;
    let prompt = t.log_info;
    panel = panel.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .gap_2()
            .px(theme::SPACE_3)
            .py_2()
            .flex_none()
            .border_t_1()
            .border_color(terminal_border)
            .bg(terminal_bg)
            .child(
                div()
                    .text_size(px(12.))
                    .font_weight(FontWeight::BOLD)
                    .font_family(mono_font.clone())
                    .text_color(prompt)
                    .child("$"),
            )
            .child(
                div().flex_1().min_w_0().child(
                    Input::new(&view.terminal_input)
                        .id("log-terminal-input")
                        .aria_label(view.tr("logPanel.terminalPlaceholder"))
                        .h(px(30.))
                        .rounded(theme::RADIUS_SM)
                        .bg(t.bg_input)
                        .border_color(t.border_base)
                        .text_color(t.text_base),
                ),
            ),
    );
    panel
}
