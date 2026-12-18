//! System console panel (ports `LogPanel.svelte`).

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::input::Input;
use gpui_kit::*;
use openscrcpy_core::logs::{LogEntry, LogLevel};

use crate::app::AppView;
use crate::theme::Tokens;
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
    panel = panel.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .px_4()
            .py(px(10.))
            .flex_none()
            .border_b_1()
            .border_color(t.log_border)
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_3()
                    .child(
                        Icon::new(IconName::Terminal)
                            .size(px(13.))
                            .text_color(t.log_muted),
                    )
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(t.log_muted)
                            .child(view.tr("logPanel.systemConsole")),
                    )
                    .child(div().size(px(8.)).rounded(px(9999.)).bg(if live {
                        t.log_ok
                    } else {
                        t.log_border
                    })),
            )
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        Button::new("log-report-btn")
                            .ghost()
                            .compact()
                            .text_color(t.log_muted)
                            .icon(Icon::new(IconName::Download))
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
                            .icon(Icon::new(IconName::Trash))
                            .label(view.tr("logPanel.clear"))
                            .tooltip(view.tr("logPanel.clear"))
                            .accessibility_label(view.tr("logPanel.clear"))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.logs.clear();
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("log-copy-btn")
                            .ghost()
                            .compact()
                            .text_color(t.log_muted)
                            .icon(Icon::new(if view.log_copied {
                                IconName::Check
                            } else {
                                IconName::Copy
                            }))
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
                            .icon(Icon::new(if view.log_expanded {
                                IconName::Minimize2
                            } else {
                                IconName::Maximize2
                            }))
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
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.log_expanded = !this.log_expanded;
                                cx.notify();
                            })),
                    ),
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
    if view.logs.logs().is_empty() {
        scroll = scroll.child(
            div()
                .size_full()
                .flex_row_dir(cx)
                .items_center()
                .justify_center()
                .child(
                    caption_text(view.tr("logPanel.waitingForSequence"), t).text_color(t.log_muted),
                ),
        );
    } else {
        let mut entries = div().flex().flex_col().gap_1();
        for entry in view.logs.logs() {
            let color = log_color(entry, t);
            entries = entries.child(
                div()
                    .flex_row_dir(cx)
                    .gap_3()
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
                            .child(entry.time.clone()),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .font_family(mono_font.clone())
                            .text_color(color)
                            .child(entry.text.clone()),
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
