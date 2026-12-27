//! Overlays: alert host, onboarding, pairing, settings popover and about
//! modals.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::{Sizable as _, Size as ComponentSize};
use gpui_kit::*;
use openscrcpy_core::ColorMode;

use crate::app::{AppUpdateFeedback, AppView, ModalKind};
use crate::theme::Tokens;
use crate::theme_switch::ThemeSwitch;
use crate::views::header::localized_status_message;
use crate::views::sidebar::render_pairing_modal;
use crate::views::test_lab;
use crate::widgets::{caption_text, combo_select, join_fragments, label_text, modal_title};
use openscrcpy_platform::updater::clean_release_highlights;

fn color_mode_key(mode: ColorMode) -> &'static str {
    match mode {
        ColorMode::Light => "header.colorModes.light",
        ColorMode::Dark => "header.colorModes.dark",
        ColorMode::System => "header.colorModes.system",
    }
}

fn settings_section_label(text: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .text_size(px(12.))
        .line_height(px(16.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(t.text_secondary)
        .child(crate::widgets::accessible_text(text))
}

/// Applies the GPUI focus trap to a modal panel so Tab/Shift-Tab cycle inside
/// it while it is open.
fn trap_modal<E>(view: &AppView, kind: ModalKind, panel: E) -> AnyElement
where
    E: gpui_kit::InteractiveElement
        + gpui_kit::ParentElement
        + gpui_kit::Styled
        + gpui_kit::Element
        + 'static,
{
    use gpui_kit::base::FocusTrapElement as _;
    // Keep the panel's own id so observation/test queries still address it.
    let id = match kind {
        ModalKind::Alert => "alert-panel",
        ModalKind::Onboarding => "onboarding-panel",
        ModalKind::Pairing => "pairing-panel",
        ModalKind::TestLab => "test-lab-panel",
        ModalKind::About => "about-panel",
    };
    panel
        .focus_trap(id, view.modal_focus_handle(kind))
        .into_any_element()
}

fn backdrop() -> Div {
    div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000099))
        .occlude()
}

pub(crate) fn modal_panel(
    id: &'static str,
    t: &Tokens,
    width: f32,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_col()
        .gap_2()
        .p_5()
        .w(px(width))
        .max_h(relative(0.9))
        .overflow_y_scroll()
        .bg(t.bg_surface)
        .border_1()
        .border_color(t.border_base)
        .rounded(px(8.))
        .shadow_lg()
        .occlude()
        .role(Role::Dialog)
}

pub fn render(view: &AppView, t: &Tokens, _window: &mut Window, cx: &mut Context<AppView>) -> Div {
    let layer = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex_row_dir(cx)
        .items_center()
        .justify_center();
    let layer = add_settings_menu(layer, view, t, cx);
    let layer = add_onboarding_overlay(layer, view, t, cx);
    let layer = add_pairing_overlay(layer, view, t, cx);
    let layer = add_test_lab_overlay(layer, view, t, cx);
    let layer = add_about_overlay(layer, view, t, cx);
    add_alert_overlay(layer, view, t, cx)
}

fn add_settings_menu(mut layer: Div, view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    // ── Settings popover (theme, engine, language) ──────────────────────
    if view.show_settings_menu {
        let mut panel = div()
            .id("settings-menu")
            .test_support()
            .absolute()
            .top(px(54.))
            .inset_e(px(16.), cx)
            .w(px(340.))
            .max_h(relative(0.86))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_4()
            .p_4()
            .bg(t.bg_surface)
            .border_1()
            .border_color(t.border_base)
            .rounded(px(6.))
            .shadow_lg()
            .occlude()
            .role(Role::Dialog)
            .aria_label(view.tr("header.settings"));

        // Theme / color mode: animated light/dark switch.
        let effective_dark = cx.theme().mode.is_dark();
        let mode_label = view.tr(color_mode_key(view.color_mode));
        let switch_label = format!("{}: {mode_label}", view.tr("header.colorModes.label"));
        let theme_switch = {
            let view_handle = cx.entity().downgrade();
            ThemeSwitch::new("theme-switch", effective_dark, switch_label).on_toggle(
                move |next_dark, _window, cx| {
                    let mode = if next_dark {
                        ColorMode::Dark
                    } else {
                        ColorMode::Light
                    };
                    let _ = view_handle.update(cx, |this, cx| {
                        this.set_color_mode(mode, cx);
                    });
                },
            )
        };
        panel = panel.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .gap_3()
                .child(settings_section_label(
                    view.tr("header.colorModes.label"),
                    t,
                ))
                .child(theme_switch),
        );

        // scrcpy engine status + actions.
        let status_text = if view.is_downloading {
            view.trf(
                "header.syncingComponents",
                &[("progress", &view.download_progress.to_string())],
            )
        } else if view.scrcpy_status.found {
            view.tr("header.scrcpyReady")
        } else {
            localized_status_message(view)
        };
        let status_color = if view.is_downloading {
            t.text_base
        } else if view.scrcpy_status.found {
            t.status_ok
        } else {
            t.text_secondary
        };
        let select_folder = view.tr("header.selectFolder");
        let reset_path = view.tr("header.resetPath");
        let about_title = view.tr("header.aboutTitle");
        let actions = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_flex_end()
            .flex_none()
            .gap_1()
            .child(
                Button::new("engine-select-folder")
                    .ghost()
                    .small()
                    .compact()
                    .icon(IconName::FolderOpen)
                    .tooltip(select_folder.clone())
                    .accessibility_label(select_folder)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_settings_menu = false;
                        this.focus_handle.focus(window, cx);
                        this.pick_scrcpy_path(cx);
                    })),
            )
            .child(
                Button::new("engine-reset-path")
                    .ghost()
                    .small()
                    .compact()
                    .icon(IconName::RefreshCcw)
                    .tooltip(reset_path.clone())
                    .accessibility_label(reset_path)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_settings_menu = false;
                        this.focus_handle.focus(window, cx);
                        this.reset_scrcpy_path(cx);
                    })),
            )
            .child(
                Button::new("engine-about")
                    .ghost()
                    .small()
                    .compact()
                    .icon(IconName::Info)
                    .tooltip(about_title.clone())
                    .accessibility_label(about_title)
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.show_settings_menu = false;
                        this.settings_button_focus.focus(window, cx);
                        this.show_about = true;
                        cx.notify();
                    })),
            );
        let mut engine = div().flex().flex_col().gap_2().child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .gap_2()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            settings_section_label(view.tr("controlPanel.engineConfiguration"), t)
                                .id("settings-engine-title")
                                .test_support(),
                        )
                        .child(
                            // Keep the status text on the same left margin as the
                            // section label; the status is conveyed by its text and
                            // colour instead of a leading dot that indented the text.
                            div()
                                .id("settings-engine-status")
                                .test_support()
                                .min_w_0()
                                .text_size(px(13.))
                                .line_height(px(17.))
                                .text_color(status_color)
                                .child(crate::widgets::accessible_text(status_text)),
                        ),
                )
                .child(actions),
        );
        if view.is_downloading {
            engine = engine.child(
                Progress::new("engine-download-progress")
                    .value(view.download_progress as f32)
                    .accessibility_label(view.tr("header.scrcpyEngine")),
            );
        }
        if !view.scrcpy_status.found && !view.is_downloading {
            engine = engine.child(
                Button::new("engine-download-btn")
                    .primary()
                    .label(view.tr("header.installCore"))
                    .w_full()
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.download_scrcpy(cx);
                    })),
            );
        }
        panel = panel.child(engine);

        // Language picker: searchable combobox, matching the config selects.
        let language_label = view.tr("header.languageLabel");
        let language = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(settings_section_label(language_label.clone(), t))
            .child(combo_select(
                "language-select",
                language_label,
                &view.combos.language.state,
                view,
                t,
                cx,
                false,
            ));
        panel = panel.child(language);

        let outside = div()
            .id("settings-menu-outside")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_click(cx.listener(|this, _, window, cx| {
                this.close_settings_menu(window, cx);
            }));
        use gpui_kit::base::FocusTrapElement as _;
        layer = layer.child(outside).child(
            panel
                .focus_trap("settings-menu", view.settings_focus_handle())
                .into_any_element(),
        );
    }

    layer
}

fn add_onboarding_overlay(
    mut layer: Div,
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> Div {
    // ── Onboarding ───────────────────────────────────────────────────────
    if view.onboarding_open {
        let ready = view.scrcpy_status.found;
        let mut panel = modal_panel("onboarding-panel", t, 560.)
            .aria_label(view.tr("onboarding.setupCoreComponents"));
        panel = panel.child(modal_title(view.tr("onboarding.setupCoreComponents"), t));
        if !ready {
            panel = panel.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .child(caption_text(view.tr("onboarding.coreInitialization"), t))
                    .child(caption_text(view.tr("onboarding.introQuote"), t))
                    .child(caption_text(view.tr("onboarding.setupCoreSubtitle"), t)),
            );
            panel = panel.child(label_text(view.tr("onboarding.binariesAndDrivers"), t));
            panel = panel.child(caption_text(view.tr("onboarding.binariesDescription"), t));
            if let Some(error) = &view.download_error {
                panel = panel.child(
                    Alert::error("onboarding-error", error.clone())
                        .title(view.tr("onboarding.downloadFailed"))
                        .with_size(ComponentSize::XSmall),
                );
            }
            panel = panel.child(
                Button::new("onboarding-download")
                    .primary()
                    .label(view.tr("onboarding.downloadCoreBinaries"))
                    .loading(view.is_downloading)
                    .disabled(view.is_downloading)
                    .track_focus(&view.onboarding_action_focus)
                    .on_click(cx.listener(|this, _, _, cx| this.download_scrcpy(cx))),
            );
            if view.is_downloading {
                panel = panel.child(caption_text(
                    view.trf(
                        "onboarding.downloadingProgress",
                        &[("progress", &view.download_progress.to_string())],
                    ),
                    t,
                ));
                panel = panel.child(
                    Progress::new("onboarding-progress")
                        .value(view.download_progress as f32)
                        .accessibility_label(view.tr("onboarding.downloadCoreBinaries")),
                );
            }
            panel = panel.child(caption_text(view.tr("onboarding.manualSetupFallback"), t));
            panel = panel.child(caption_text(
                join_fragments(&[
                    view.tr("onboarding.manualSetupBefore"),
                    view.tr("onboarding.manualSetupAdministrator"),
                    view.tr("onboarding.manualSetupAfter"),
                ]),
                t,
            ));
            panel = panel.child(
                Button::new("onboarding-releases")
                    .link()
                    .label(view.tr("onboarding.githubReleases"))
                    .accessibility_label(view.tr("onboarding.githubReleases"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_external_link(
                            "https://github.com/Genymobile/scrcpy/releases/latest",
                            cx,
                        );
                    })),
            );
        } else {
            panel = panel.child(
                caption_text(view.tr("onboarding.successBinariesActive"), t)
                    .text_color(t.status_ok),
            );
        }
        panel = panel.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_flex_end()
                .gap_2()
                .pt_3()
                .border_t_1()
                .border_color(t.border_base)
                .child(
                    Button::new("onboarding-close")
                        .label(view.tr("common.cancel"))
                        .disabled(view.is_downloading)
                        .on_click(cx.listener(|this, _, _, cx| this.complete_onboarding(cx))),
                )
                .child(if ready {
                    Button::new("onboarding-continue")
                        .primary()
                        .label(view.tr("onboarding.continueToApp"))
                        .track_focus(&view.onboarding_action_focus)
                        .on_click(cx.listener(|this, _, _, cx| this.complete_onboarding(cx)))
                } else {
                    Button::new("onboarding-continue")
                        .primary()
                        .label(view.tr("onboarding.continueToApp"))
                        .disabled(true)
                        .on_click(cx.listener(|this, _, _, cx| this.complete_onboarding(cx)))
                }),
        );
        layer = layer.child(backdrop().child(trap_modal(view, ModalKind::Onboarding, panel)));
    }

    layer
}

fn add_pairing_overlay(
    mut layer: Div,
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> Div {
    // ── Pairing modal ────────────────────────────────────────────────────
    if let Some(target) = &view.pairing_target {
        let label = if target.service.contains("_adb-tls-pairing") {
            view.tr("sidebar.pairModalTitle")
        } else {
            view.tr("sidebar.pairModalNotReadyTitle")
        };
        let body = render_pairing_modal(view, t, cx);
        layer = layer.child(
            backdrop()
                .id("pairing-backdrop")
                .on_click(cx.listener(|this, _, _, cx| this.close_pairing_modal(cx)))
                .child(trap_modal(
                    view,
                    ModalKind::Pairing,
                    modal_panel("pairing-panel", t, 380.)
                        .aria_label(label)
                        .child(body),
                )),
        );
    }

    layer
}

fn add_test_lab_overlay(
    mut layer: Div,
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> Div {
    // ── Test Lab modal ───────────────────────────────────────────────────
    if view.test_lab.open {
        let panel = test_lab::render(view, t, cx);
        let overlay = backdrop()
            .id("test-lab-backdrop")
            .on_click(cx.listener(|this, _, _, cx| this.close_test_lab(cx)))
            .child(trap_modal(view, ModalKind::TestLab, panel))
            .into_any_element();
        layer = layer.child(overlay);
    }
    layer
}

fn update_status_row(
    id: &'static str,
    icon_name: IconName,
    color: Hsla,
    title: String,
    message: String,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> AnyElement {
    div()
        .id(id)
        .test_support()
        .role(Role::Status)
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .w_full()
        .p_3()
        .rounded(px(8.))
        .bg(t.bg_input)
        .border_1()
        .border_color(t.border_base)
        .child(
            div()
                .flex_none()
                .child(Icon::new(icon_name).size(px(16.)).text_color(color)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(
                    div()
                        .text_size(px(12.5))
                        .line_height(px(17.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(t.text_base)
                        .child(crate::widgets::accessible_text(title)),
                )
                .child(
                    caption_text(message, t)
                        .text_size(px(11.5))
                        .line_height(px(16.)),
                ),
        )
        .into_any_element()
}

fn about_update_notes(
    notes: &str,
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> Option<AnyElement> {
    let cleaned = clean_release_highlights(notes);
    if cleaned.trim().is_empty() {
        return None;
    }
    let mut list = div()
        .id("about-update-notes")
        .test_support()
        .track_scroll(&view.about_update_notes_scroll)
        .focusable()
        .tab_stop(true)
        .track_focus(&view.about_update_notes_focus)
        .focus(|style| style.border_color(t.primary))
        .max_h(px(120.))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .gap(px(4.))
        .p_1()
        .pe(px(4.), cx)
        .rounded(px(4.))
        .border_1()
        .border_color(t.bg_input)
        .on_key_down(cx.listener(|this, event: &KeyDownEvent, _window, cx| {
            let max = this.about_update_notes_scroll.max_offset().y;
            let mut offset = this.about_update_notes_scroll.offset();
            let step = px(24.);
            let bounds_height = this.about_update_notes_scroll.bounds().size.height;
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
            this.about_update_notes_scroll.set_offset(offset);
            cx.stop_propagation();
            cx.notify();
        }));
    for line in cleaned.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let is_bullet =
            trimmed.starts_with("- ") || trimmed.starts_with("• ") || trimmed.starts_with("* ");
        if is_bullet {
            let text = trimmed
                .trim_start_matches(['-', '•', '*', ' '])
                .trim()
                .to_string();
            list = list.child(
                div()
                    .flex_row_dir(cx)
                    .items_start()
                    .gap_2()
                    .child(
                        div()
                            .mt(px(5.))
                            .size(px(4.))
                            .flex_none()
                            .rounded(px(9999.))
                            .bg(t.accent_text),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.5))
                            .line_height(px(16.))
                            .text_color(t.text_secondary)
                            .child(crate::widgets::accessible_text(text)),
                    ),
            );
        } else {
            let starts_numbered = trimmed.split_once('.').is_some_and(|(number, rest)| {
                !number.is_empty()
                    && number.chars().all(|c| c.is_ascii_digit())
                    && rest.starts_with(' ')
            });
            let is_heading = !starts_numbered
                && trimmed.chars().count() <= 48
                && !trimmed.ends_with(['.', ':', '!', '?', ',']);
            list = list.child(
                div()
                    .text_size(px(if is_heading { 12. } else { 11.5 }))
                    .line_height(px(16.))
                    .font_weight(if is_heading {
                        FontWeight::SEMIBOLD
                    } else {
                        FontWeight::NORMAL
                    })
                    .text_color(if is_heading {
                        t.text_base
                    } else {
                        t.text_secondary
                    })
                    .child(crate::widgets::accessible_text(trimmed.to_string())),
            );
        }
    }
    Some(list.into_any_element())
}

fn about_update_failed_message(view: &AppView, error: &str) -> String {
    if error.trim().is_empty() {
        view.tr("alerts.appCheckFailedMsg")
    } else {
        format!("{}: {}", view.tr("alerts.appCheckFailedMsg"), error.trim())
    }
}

fn about_update_section(
    view: &AppView,
    t: &Tokens,
    cx: &mut Context<AppView>,
) -> Option<AnyElement> {
    if view.pending_restart_at.is_some() {
        return Some(update_status_row(
            "about-update-status",
            IconName::CircleCheck,
            t.status_ok,
            view.tr("header.autoInstalled"),
            view.tr("header.autoRestarting"),
            t,
            cx,
        ));
    }
    if let Some(info) = &view.app_update {
        let mut card = div()
            .id("about-update-panel")
            .test_support()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .w_full()
            .rounded(px(8.))
            .bg(t.bg_input)
            .border_1()
            .border_color(t.border_base);
        let version_pill = div()
            .flex_none()
            .px_2()
            .py(px(2.))
            .rounded(px(9999.))
            .bg(t.primary)
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(15.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(t.on_primary)
                    .child(crate::widgets::accessible_text(format!("v{}", info.latest))),
            );
        let header = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_2()
            .w_full()
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .min_w_0()
                    .child(
                        div()
                            .flex_none()
                            .size(px(28.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .rounded(px(7.))
                            .bg(t.primary.opacity(0.16))
                            .child(
                                Icon::new(IconName::Rocket)
                                    .size(px(14.))
                                    .text_color(t.accent_text),
                            ),
                    )
                    .child(
                        div()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .child(
                                div()
                                    .text_size(px(13.))
                                    .line_height(px(17.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(t.text_base)
                                    .child(crate::widgets::accessible_text(
                                        view.tr("alerts.newAppVersionTitle"),
                                    )),
                            )
                            .child(
                                caption_text(
                                    view.trf(
                                        "header.versionTransition",
                                        &[("from", &view.app_version), ("to", &info.latest)],
                                    ),
                                    t,
                                )
                                .text_size(px(11.)),
                            ),
                    ),
            )
            .child(version_pill);
        card = card.child(header);

        if view.is_updating_app {
            let total = view.app_update_total.filter(|total| *total > 0);
            let indeterminate = total.is_none();
            let percent_value = total
                .map(|total| {
                    ((view.app_update_downloaded as f64 / total as f64) * 100.0).clamp(0.0, 100.0)
                })
                .unwrap_or(0.);
            card = card.child(
                Progress::new("about-update-progress")
                    .value(percent_value as f32)
                    .loading(indeterminate)
                    .accessibility_label(view.tr("header.autoDownloading")),
            );
            let done = format!("{:.1}", view.app_update_downloaded as f64 / 1_048_576.0);
            let detail = match total {
                Some(total) => {
                    let percent = percent_value.round() as u32;
                    let progress = view.trf("header.autoProgress", &[("p", &percent.to_string())]);
                    let detail = view.trf(
                        "header.autoProgressDetail",
                        &[
                            ("done", &done),
                            ("total", &format!("{:.1}", total as f64 / 1_048_576.0)),
                        ],
                    );
                    format!("{progress} · {detail}")
                }
                None => view.trf("header.autoProgressUnknown", &[("done", &done)]),
            };
            let cancel_label = view.tr("common.cancel");
            card = card.child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_between()
                    .gap_2()
                    .w_full()
                    .child(caption_text(detail, t))
                    .child(
                        Button::new("about-update-cancel")
                            .ghost()
                            .small()
                            .compact()
                            .label(cancel_label.clone())
                            .accessibility_label(cancel_label)
                            .track_focus(&view.about_update_cancel_focus)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.cancel_app_update(cx);
                            })),
                    ),
            );
        } else {
            if let Some(error) = &view.app_update_install_error {
                card = card.child(
                    div()
                        .id("about-update-error")
                        .test_support()
                        .role(Role::Status)
                        .flex_row_dir(cx)
                        .items_start()
                        .gap_2()
                        .w_full()
                        .child(
                            div().flex_none().mt(px(1.)).child(
                                Icon::new(IconName::CircleAlert)
                                    .size(px(14.))
                                    .text_color(t.status_err),
                            ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(1.))
                                .child(
                                    div()
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(t.status_err)
                                        .child(crate::widgets::accessible_text(
                                            view.tr("alerts.updateInstallFailedTitle"),
                                        )),
                                )
                                .child(
                                    caption_text(
                                        view.trf(
                                            "alerts.updateInstallFailedMsg",
                                            &[("error", error)],
                                        ),
                                        t,
                                    )
                                    .text_size(px(11.))
                                    .line_height(px(15.)),
                                ),
                        ),
                );
            }
            let notes = about_update_notes(&info.notes, view, t, cx);
            let has_notes = notes.is_some();
            if let Some(notes) = notes {
                if view.about_update_notes_expanded {
                    card = card.child(notes);
                }
            } else {
                card = card.child(caption_text(view.tr("alerts.newAppVersionMsg"), t));
            }
            let installable = info.is_installable();
            let download_url = info.download_url.clone();
            let release_url = info.url.clone();
            let actions_disabled = view.app_update_checking;
            let mut actions = div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .flex_wrap()
                .gap_2()
                .w_full();
            if has_notes {
                let expanded = view.about_update_notes_expanded;
                let label = if expanded {
                    view.tr("alerts.releaseNotesHide")
                } else {
                    view.tr("alerts.releaseNotesShow")
                };
                actions = actions.child(
                    Button::new("about-update-notes-toggle")
                        .ghost()
                        .small()
                        .compact()
                        .icon(IconName::List)
                        .label(label.clone())
                        .accessibility_label(label)
                        .aria_expanded(expanded)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.about_update_notes_expanded = !this.about_update_notes_expanded;
                            cx.notify();
                        })),
                );
            } else {
                actions = actions.child(div());
            }
            let mut primary_actions = div()
                .flex_row_dir(cx)
                .items_center()
                .justify_flex_end()
                .flex_wrap()
                .gap_2();
            if installable || download_url.is_some() {
                let url = release_url.clone();
                let label = view.tr("alerts.updateOpenBtn");
                primary_actions = primary_actions.child(
                    Button::new("about-update-github")
                        .ghost()
                        .small()
                        .compact()
                        .label(label.clone())
                        .accessibility_label(label)
                        .disabled(actions_disabled)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_external_link(&url, cx);
                        })),
                );
            }
            if installable {
                let label = view.tr("alerts.updateInstallBtn");
                primary_actions = primary_actions.child(
                    Button::new("about-update-action")
                        .primary()
                        .small()
                        .compact()
                        .icon(IconName::Download)
                        .label(label.clone())
                        .accessibility_label(label)
                        .disabled(actions_disabled)
                        .track_focus(&view.about_update_action_focus)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.install_app_update(cx);
                        })),
                );
            } else if let Some(url) = download_url {
                let label = view.tr("alerts.updateDownloadBtn");
                primary_actions = primary_actions.child(
                    Button::new("about-update-action")
                        .primary()
                        .small()
                        .compact()
                        .icon(IconName::Download)
                        .label(label.clone())
                        .accessibility_label(label)
                        .disabled(actions_disabled)
                        .track_focus(&view.about_update_action_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_external_link(&url, cx);
                        })),
                );
            } else {
                let label = view.tr("alerts.updateOpenBtn");
                primary_actions = primary_actions.child(
                    Button::new("about-update-action")
                        .primary()
                        .small()
                        .compact()
                        .icon(IconName::Link2)
                        .label(label.clone())
                        .accessibility_label(label)
                        .disabled(actions_disabled)
                        .track_focus(&view.about_update_action_focus)
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_external_link(&release_url, cx);
                        })),
                );
            }
            card = card.child(actions.child(primary_actions));
        }
        let mut section = div().flex().flex_col().gap_2().w_full().child(card);
        if let AppUpdateFeedback::Failed(error) = &view.app_update_feedback {
            section = section.child(update_status_row(
                "about-update-status",
                IconName::TriangleAlert,
                t.status_warn,
                view.tr("alerts.appCheckFailedTitle"),
                about_update_failed_message(view, error),
                t,
                cx,
            ));
        }
        return Some(section.into_any_element());
    }
    match &view.app_update_feedback {
        AppUpdateFeedback::UpToDate => Some(update_status_row(
            "about-update-status",
            IconName::CircleCheck,
            t.status_ok,
            view.tr("alerts.appUpToDateTitle"),
            view.trf("alerts.appUpToDateMsg", &[("v", &view.app_version)]),
            t,
            cx,
        )),
        AppUpdateFeedback::Failed(error) => Some(update_status_row(
            "about-update-status",
            IconName::TriangleAlert,
            t.status_warn,
            view.tr("alerts.appCheckFailedTitle"),
            about_update_failed_message(view, error),
            t,
            cx,
        )),
        AppUpdateFeedback::None => None,
    }
}

fn add_about_overlay(mut layer: Div, view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    // ── About modal ──────────────────────────────────────────────────────
    if view.show_about {
        let mut panel =
            modal_panel("about-panel", t, 480.).aria_label(view.tr("header.aboutTitle"));
        let checking_update = view.app_update_checking;
        let check_label = if checking_update {
            view.tr("header.checkingAppUpdate")
        } else {
            view.tr("header.checkAppUpdate")
        };
        let app_icon = img(ImageSource::Image(std::sync::Arc::new(Image::from_bytes(
            ImageFormat::Png,
            include_bytes!(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/../../packaging/appimage/openscrcpy.png"
            ))
            .to_vec(),
        ))))
        .size(px(72.))
        .object_fit(ObjectFit::Contain);
        let hero = div()
            .flex()
            .flex_col()
            .items_center()
            .gap_1()
            .w_full()
            .child(
                div()
                    .id("about-app-icon")
                    .test_support()
                    .role(Role::Image)
                    .aria_label("OpenScrcpy")
                    .size(px(72.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(app_icon),
            )
            .child(
                modal_title(view.tr("header.aboutTitle"), t)
                    .text_center()
                    .w_full(),
            )
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .justify_center()
                    .flex_wrap()
                    .gap_2()
                    .child(caption_text(format!("OpenScrcpy v{}", view.app_version), t))
                    .child(
                        Button::new("about-check-update")
                            .ghost()
                            .small()
                            .compact()
                            .icon(IconName::RefreshCw)
                            .label(check_label.clone())
                            .accessibility_label(check_label)
                            .loading(checking_update)
                            .disabled(
                                checking_update
                                    || view.is_updating_app
                                    || view.pending_restart_at.is_some(),
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.check_app_update(cx, false);
                            })),
                    ),
            );
        let description = div().flex().justify_center().w_full().child(
            caption_text(view.tr("header.aboutDescription"), t)
                .max_w(px(360.))
                .text_center()
                .text_size(px(13.))
                .line_height(px(19.))
                .text_color(t.text_secondary),
        );
        let links = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_center()
            .flex_wrap()
            .gap_2()
            .w_full()
            .child(
                Button::new("about-repository")
                    .compact()
                    .icon(IconName::Github)
                    .label(view.tr("header.aboutRepository"))
                    .accessibility_label(view.tr("header.aboutRepository"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_external_link(
                            "https://github.com/yanhenrique-dev/OpenScrcpy",
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("about-releases")
                    .compact()
                    .icon(IconName::Rocket)
                    .label(view.tr("header.aboutReleases"))
                    .accessibility_label(view.tr("header.aboutReleases"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_external_link(
                            "https://github.com/yanhenrique-dev/OpenScrcpy/releases",
                            cx,
                        );
                    })),
            )
            .child(
                Button::new("about-donate")
                    .compact()
                    .icon(IconName::Heart)
                    .label(view.tr("header.aboutDonate"))
                    .accessibility_label(view.tr("header.aboutDonate"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.open_external_link("https://liberapay.com/mryofc/donate", cx);
                    })),
            );
        let update_busy = view.is_updating_app || view.pending_restart_at.is_some();
        let has_update_card = view.app_update.is_some() || update_busy;
        let mut close_button = Button::new("about-close")
            .label(view.tr("header.gotIt"))
            .disabled(update_busy)
            .track_focus(&view.about_action_focus)
            .on_click(cx.listener(|this, _, _, cx| {
                if !this.is_updating_app && this.pending_restart_at.is_none() {
                    this.show_about = false;
                    cx.notify();
                }
            }));
        close_button = if has_update_card {
            close_button.secondary()
        } else {
            close_button.primary()
        };
        let footer = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_3()
            .w_full()
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(caption_text(view.tr("header.aboutLicense"), t)),
            )
            .child(close_button);
        let update_section = about_update_section(view, t, cx);
        panel = panel.child(hero);
        if let Some(update) = update_section {
            panel = panel.child(update);
        }
        panel = panel
            .child(description)
            .child(links)
            .child(div().h(px(1.)).w_full().bg(t.border_base.opacity(0.35)))
            .child(footer);
        layer = layer.child(backdrop().child(trap_modal(view, ModalKind::About, panel)));
    }

    layer
}

fn add_alert_overlay(mut layer: Div, view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    // ── Alert host ───────────────────────────────────────────────────────
    if view.alert.open {
        let alert = view.alert.clone();
        let color = match alert.kind.as_str() {
            "error" => t.status_err,
            "warning" => t.status_warn,
            "success" => t.status_ok,
            _ => t.status_info,
        };
        let mut panel = modal_panel("alert-panel", t, 460.)
            .role(Role::AlertDialog)
            .aria_label(alert.title.clone());
        let kind_icon = match alert.kind.as_str() {
            "error" => IconName::CircleX,
            "warning" => IconName::TriangleAlert,
            "success" => IconName::CircleCheck,
            _ => IconName::Info,
        };
        panel = panel
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(Icon::new(kind_icon).size(px(16.)).text_color(color))
                    .child(
                        div()
                            .text_size(px(16.))
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(color)
                            .child(crate::widgets::accessible_text(alert.title.clone())),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(t.text_secondary)
                    .child(crate::widgets::accessible_text(alert.message.clone())),
            );
        if let Some(progress) = alert.progress {
            panel = panel.child(
                Progress::new("alert-progress")
                    .value(progress)
                    .loading(alert.progress_indeterminate)
                    .accessibility_label(alert.title.clone()),
            );
        }
        if let Some(detail) = &alert.progress_detail {
            panel = panel.child(caption_text(detail.clone(), t));
        }
        if alert.progress.is_none() || alert.show_cancel {
            let mut buttons = div()
                .flex_row_dir(cx)
                .items_center()
                .justify_flex_end()
                .gap_2();
            if alert.show_cancel {
                let label = alert
                    .cancel_label
                    .clone()
                    .unwrap_or_else(|| view.tr("common.cancel"));
                let cancel_action = alert.cancel_action.clone();
                buttons = buttons.child(Button::new("alert-cancel").label(label).on_click(
                    cx.listener(move |this, _, _, cx| {
                        if let Some(action) = cancel_action.clone() {
                            this.run_alert_action(action, cx);
                        } else {
                            this.close_alert();
                            cx.notify();
                        }
                    }),
                ));
            }
            if alert.progress.is_none() {
                if let Some(label) = &alert.secondary_label
                    && let Some(action) = &alert.secondary_action
                {
                    let action = action.clone();
                    buttons = buttons.child(
                        Button::new("alert-secondary")
                            .label(label.clone())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.run_alert_action(action.clone(), cx);
                            })),
                    );
                }
                match (&alert.action_label, &alert.action) {
                    (Some(label), Some(action)) => {
                        let action = action.clone();
                        buttons = buttons.child(
                            Button::new("alert-action")
                                .primary()
                                .label(label.clone())
                                .track_focus(&view.alert_action_focus)
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_alert_action(action.clone(), cx);
                                })),
                        );
                    }
                    (Some(label), None) => {
                        buttons = buttons.child(
                            Button::new("alert-action")
                                .primary()
                                .label(label.clone())
                                .track_focus(&view.alert_action_focus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_alert();
                                    cx.notify();
                                })),
                        );
                    }
                    (None, _) => {
                        // Legacy ThemedModal always resolves an action label to OK
                        // when none was supplied.
                        buttons = buttons.child(
                            Button::new("alert-action")
                                .primary()
                                .label(view.tr("common.ok"))
                                .track_focus(&view.alert_action_focus)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.close_alert();
                                    cx.notify();
                                })),
                        );
                    }
                }
            }
            panel = panel.child(buttons);
        }
        let overlay = if alert.progress.is_none() {
            backdrop()
                .id("alert-backdrop")
                .on_click(cx.listener(|this, _, _, cx| {
                    this.close_alert();
                    cx.notify();
                }))
                .child(trap_modal(view, ModalKind::Alert, panel))
                .into_any_element()
        } else {
            backdrop()
                .child(trap_modal(view, ModalKind::Alert, panel))
                .into_any_element()
        };
        layer = layer.child(overlay);
    }

    layer
}
