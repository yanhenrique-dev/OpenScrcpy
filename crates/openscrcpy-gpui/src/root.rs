//! Root view implementation for [`AppView`].

use gpui_kit::*;

use crate::app::AppView;
use crate::theme;
use crate::views::{behavior, control_panel, header, log_panel, overlays, sidebar};

impl Render for AppView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(window, cx);
        let t = theme::tokens(cx);

        let sidebar_col = sidebar::render(self, &t, cx);
        let center_col = div()
            .flex()
            .flex_col()
            .gap_6()
            .flex_1()
            .min_w_0()
            .child(control_panel::render(self, &t, cx))
            .child(log_panel::render(self, &t, cx));
        let right_col = div()
            .flex()
            .flex_col()
            .gap_4()
            .w(px(290.))
            .flex_none()
            .child(behavior::render_app_behavior(self, &t, cx))
            .child(behavior::render_session_behavior(self, &t, cx))
            .child(behavior::render_shortcuts(self, &t, cx));

        let content = div()
            .id("main-content")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .px_6()
            .py_4()
            .child(
                div()
                    .flex()
                    .items_start()
                    .gap_6()
                    .child(sidebar_col)
                    .child(center_col)
                    .child(right_col),
            );

        div()
            .id("app-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg_base)
            .text_color(t.text_base)
            .text_size(px(15.))
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
                if event.keystroke.key == "escape" {
                    overlays::handle_escape(this, cx);
                }
            }))
            .child(header::render(self, &t, cx))
            .child(content)
            .child(overlays::render(self, &t, cx))
    }
}
