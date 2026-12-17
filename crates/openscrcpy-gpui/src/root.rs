//! Root view implementation for [`AppView`].

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;

use crate::app::AppView;
use crate::theme;
use crate::views::{behavior, control_panel, header, log_panel, overlays, sidebar};

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.error_boundary.is_some() {
            return self.render_error_boundary(cx).into_any_element();
        }
        let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.render_workspace(window, cx).into_any_element()
        }));
        match outcome {
            Ok(element) => element,
            Err(payload) => {
                self.error_boundary = Some(crate::panic_payload_message(payload.as_ref()));
                self.render_error_boundary(cx).into_any_element()
            }
        }
    }
}

impl AppView {
    fn render_workspace(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        #[cfg(test)]
        if std::mem::take(&mut self.trigger_render_panic) {
            panic!("simulated render panic");
        }
        self.tick(window, cx);
        let t = theme::tokens(cx);

        // Each column scrolls independently, so a tall settings panel never
        // pushes the sidebar or the console off-screen.
        let sidebar_col = div()
            .id("sidebar-scroll")
            .h_full()
            .min_h_0()
            .w(relative(0.24))
            .min_w(px(250.))
            .flex_none()
            .overflow_y_scroll()
            .pe(px(4.), cx)
            .child(sidebar::render(self, &t, cx));

        let center_col = div()
            .id("center-scroll")
            .h_full()
            .min_h_0()
            .flex_1()
            .min_w(px(0.))
            .overflow_y_scroll()
            .pe(px(4.), cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_6()
                    .w_full()
                    .child(control_panel::render(self, &t, cx))
                    .child(log_panel::render(self, &t, cx)),
            );

        let right_col = div()
            .id("right-scroll")
            .h_full()
            .min_h_0()
            .w(relative(0.24))
            .min_w(px(250.))
            .flex_none()
            .overflow_y_scroll()
            .pe(px(4.), cx)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .w_full()
                    .child(behavior::render_app_behavior(self, &t, cx))
                    .child(behavior::render_session_behavior(self, &t, cx))
                    .child(behavior::render_shortcuts(self, &t, cx)),
            );

        let content = div()
            .id("main-content")
            .flex_1()
            .min_h_0()
            .flex_row_dir(cx)
            .items_start()
            .gap_6()
            .px_6()
            .py_4()
            .overflow_hidden()
            .child(sidebar_col)
            .child(center_col)
            .child(right_col);

        div()
            .id("app-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg_base)
            .text_color(t.text_base)
            .text_size(px(15.))
            // Accept dropped files anywhere in the window, matching the
            // legacy webview `tauri://drag-drop` listener.
            .can_drop(|_, _, _| true)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                for path in paths.paths() {
                    this.handle_file_operation(path.to_string_lossy().to_string(), cx);
                }
            }))
            .track_focus(&self.focus_handle)
            .capture_any_mouse_down(cx.listener(|this, event: &MouseDownEvent, _window, _cx| {
                this.last_pointer_down = Some(event.position);
            }))
            .child(header::render(self, &t, cx))
            .child(content)
            .child(overlays::render(self, &t, window, cx))
    }

    fn render_error_boundary(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::tokens(cx);
        let error_text = self.error_boundary.clone().unwrap_or_default();
        let mono_font = cx.theme().mono_font_family.clone();
        let mut card = div()
            .id("error-boundary")
            .test_support()
            .role(Role::Dialog)
            .aria_label(self.tr("errorBoundary.title"))
            .flex()
            .flex_col()
            .items_center()
            .gap_4()
            .p_6()
            .w(px(480.))
            .bg(t.bg_surface)
            .border_1()
            .border_color(t.border_base)
            .rounded(px(8.))
            .shadow_lg()
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_center()
                    .p_4()
                    .rounded(px(6.))
                    .bg(t.bg_input)
                    .border_1()
                    .border_dashed()
                    .border_color(t.border_base)
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .size(px(40.))
                            .text_color(t.text_muted),
                    ),
            )
            .child(
                div()
                    .px_2()
                    .py(px(2.))
                    .rounded(px(4.))
                    .border_1()
                    .border_dashed()
                    .border_color(t.border_base)
                    .text_size(px(11.))
                    .text_color(t.text_secondary)
                    .child(self.tr("errorBoundary.errorSignature")),
            )
            .child(
                div()
                    .text_size(px(16.))
                    .line_height(px(22.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.text_base)
                    .text_center()
                    .child(self.tr("errorBoundary.title")),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(t.text_muted)
                    .text_center()
                    .child(self.tr("errorBoundary.subtitle")),
            )
            .child(
                div()
                    .w_full()
                    .p_4()
                    .rounded(px(6.))
                    .bg(t.bg_input)
                    .border_1()
                    .border_color(t.border_base)
                    .child(
                        div()
                            .text_size(px(11.))
                            .line_height(px(15.))
                            .font_family(mono_font)
                            .text_color(t.text_base)
                            .child(error_text),
                    ),
            )
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_3()
                    .w_full()
                    .child(
                        div().flex_1().child(
                            Button::new("error-reboot-btn")
                                .secondary()
                                .w_full()
                                .icon(Icon::new(IconName::RefreshCw))
                                .label(self.tr("errorBoundary.reboot"))
                                .on_click(cx.listener(|this, _, _, cx| this.restart_app(cx))),
                        ),
                    )
                    .child(
                        div().flex_1().child(
                            Button::new("error-export-btn")
                                .primary()
                                .w_full()
                                .icon(Icon::new(IconName::Download))
                                .label(self.tr("errorBoundary.exportLogs"))
                                .on_click(
                                    cx.listener(|this, _, _, cx| this.export_error_diagnostics(cx)),
                                ),
                        ),
                    ),
            );
        if let Some(status) = &self.error_diagnostic_status {
            card = card.child(
                div()
                    .text_size(px(11.))
                    .text_color(t.text_muted)
                    .text_center()
                    .child(status.clone()),
            );
        }
        card = card.child(
            div()
                .text_size(px(11.))
                .text_color(t.text_muted)
                .child(self.tr("errorBoundary.recoveryEngine")),
        );
        div()
            .id("error-boundary-root")
            .size_full()
            .flex_row_dir(cx)
            .items_center()
            .justify_center()
            .p_6()
            .bg(t.bg_base)
            .text_color(t.text_base)
            .text_size(px(15.))
            .child(card)
    }
}
