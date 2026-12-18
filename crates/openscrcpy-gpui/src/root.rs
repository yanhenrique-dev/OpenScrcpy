//! Root view: three-pane resizable workbench, custom title bar and status bar.

use gpui_kit::assets::IconName;
use gpui_kit::base::{LayoutDirection, LogicalStyledExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{
    Icon, Sizable as _, Size as ComponentSize, h_resizable, resizable_panel,
};
use gpui_kit::*;

use crate::app::AppView;
use crate::theme::{self, Tokens};
use crate::views::{behavior, control_panel, header, log_panel, overlays, sidebar};
use crate::widgets::{caption_text, section_title, status_dot, status_tag};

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
                self.error_boundary_stack =
                    Some(std::backtrace::Backtrace::force_capture().to_string());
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
        let narrow = window.viewport_size().width < px(1120.);
        let rtl = LayoutDirection::global(cx).is_rtl();
        let sidebar_width = if narrow {
            if rtl { px(264.) } else { px(248.) }
        } else if rtl {
            px(320.)
        } else {
            px(284.)
        };
        let inspector_width = if narrow { px(264.) } else { px(304.) };
        let gutter = if narrow {
            theme::SPACE_4
        } else {
            theme::SPACE_6
        };

        let sidebar_pane = resizable_panel()
            .size(sidebar_width)
            .size_range(px(216.)..px(372.))
            .fixed()
            .child(
                div()
                    .id("sidebar-scroll")
                    .size_full()
                    .h_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .bg(t.bg_surface)
                    .border_e(px(1.), cx)
                    .border_color(t.border_subtle)
                    .child(div().p(theme::SPACE_4).child(sidebar::render(self, &t, cx))),
            );

        let center_pane = resizable_panel().child(
            div()
                .size_full()
                .h_full()
                .min_h_0()
                .flex()
                .flex_col()
                .bg(t.bg_base)
                .child(control_panel::render(self, &t, gutter, cx))
                .child(
                    div()
                        .flex_none()
                        .px(gutter)
                        .pb(if narrow {
                            theme::SPACE_4
                        } else {
                            theme::SPACE_5
                        })
                        .child(log_panel::render(self, &t, cx)),
                ),
        );

        let inspector_pane = resizable_panel()
            .size(inspector_width)
            .size_range(px(228.)..px(392.))
            .fixed()
            .child(
                div()
                    .id("right-scroll")
                    .size_full()
                    .h_full()
                    .min_h_0()
                    .overflow_y_scroll()
                    .bg(t.bg_surface)
                    .border_s(px(1.), cx)
                    .border_color(t.border_subtle)
                    .child(
                        div()
                            .p(theme::SPACE_4)
                            .child(behavior::render(self, &t, cx)),
                    ),
            );

        let panels = if rtl {
            h_resizable("workbench-panels")
                .child(inspector_pane)
                .child(center_pane)
                .child(sidebar_pane)
        } else {
            h_resizable("workbench-panels")
                .child(sidebar_pane)
                .child(center_pane)
                .child(inspector_pane)
        };
        let workbench = div()
            .id("main-content")
            .flex_1()
            .min_h_0()
            .w_full()
            .overflow_hidden()
            .child(panels);

        div()
            .id("app-root")
            .relative()
            .size_full()
            .flex()
            .flex_col()
            .bg(t.bg_base)
            .text_color(t.text_base)
            .text_size(px(13.))
            // Drops are accepted on the whole window, matching the legacy
            // webview drag-drop listener.
            .can_drop(|_, _, _| true)
            .on_drop(cx.listener(|this, paths: &ExternalPaths, _window, cx| {
                for path in paths.paths() {
                    this.handle_file_operation(path.to_string_lossy().to_string(), cx);
                }
            }))
            .track_focus(&self.focus_handle)
            .child(header::render(self, &t, cx))
            .child(workbench)
            .child(render_status_bar(self, &t, cx))
            .child(overlays::render(self, &t, window, cx))
    }

    fn render_error_boundary(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let t = theme::tokens(cx);
        let error_text = self.error_boundary.clone().unwrap_or_default();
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
            .rounded(theme::RADIUS_LG)
            .shadow_lg()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_center()
                    .size(px(48.))
                    .rounded(theme::RADIUS_MD)
                    .bg(t.status_err_soft)
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .size(px(24.))
                            .text_color(t.status_err),
                    ),
            )
            .child(status_tag(
                self.tr("errorBoundary.errorSignature"),
                TagVariant::Danger,
                &t,
            ))
            .child(section_title(self.tr("errorBoundary.title"), &t))
            .child(
                caption_text(self.tr("errorBoundary.subtitle"), &t)
                    .text_center()
                    .max_w(px(360.)),
            )
            .child(
                Alert::error("error-boundary-error", error_text.clone())
                    .with_size(ComponentSize::XSmall),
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
            card = card.child(caption_text(status.clone(), &t).text_center());
        }
        card = card.child(caption_text(self.tr("errorBoundary.recoveryEngine"), &t));
        div()
            .id("error-boundary-root")
            .size_full()
            .flex_row_dir(cx)
            .items_center()
            .justify_center()
            .p_6()
            .bg(t.bg_base)
            .text_color(t.text_base)
            .text_size(px(13.))
            .child(card)
    }
}

fn render_status_bar(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> StatusBar {
    let mono = cx.theme().mono_font_family.clone();
    let engine_ok = view.scrcpy_status.found;
    let engine_text = if engine_ok {
        view.tr("header.scrcpyReady")
    } else {
        header::localized_status_message(view)
    };
    let left = div()
        .flex_row_dir(cx)
        .items_center()
        .gap(px(8.))
        .child(status_dot(if engine_ok {
            t.status_ok
        } else {
            t.status_warn
        }))
        .child(
            div()
                .text_size(px(11.))
                .text_color(t.text_secondary)
                .child(engine_text),
        )
        .child(div().w(px(1.)).h(px(11.)).bg(t.border_base))
        .child(
            div()
                .text_size(px(11.))
                .font_family(mono)
                .text_color(t.text_muted)
                .child(format!("v{}", view.app_version)),
        );

    let right = if view.active_device.is_empty() {
        div()
            .flex_row_dir(cx)
            .items_center()
            .gap(px(6.))
            .child(caption_text(view.tr("sidebar.noDevicesDetected"), t))
    } else {
        let running = view.running_devices.contains(&view.active_device);
        let name = view.friendly_name(&view.active_device);
        let mut row = div()
            .flex_row_dir(cx)
            .items_center()
            .gap(px(6.))
            .child(status_dot(if running {
                t.status_ok
            } else {
                t.border_strong
            }))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(t.text_secondary)
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .child(name),
            );
        if let Some(battery) = view.device_batteries.get(&view.active_device) {
            row = row.child(
                div()
                    .text_size(px(11.))
                    .text_color(t.text_muted)
                    .child(format!("{}%", battery.percent)),
            );
        }
        row
    };

    StatusBar::new()
        .h(px(28.))
        .px(theme::SPACE_4)
        .py(px(4.))
        .bg(t.bg_surface)
        .border_color(t.border_subtle)
        .text_size(px(11.))
        .left(left)
        .right(right)
}
