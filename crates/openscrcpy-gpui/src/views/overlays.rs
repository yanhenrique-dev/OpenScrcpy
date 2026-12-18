//! Overlays: alert host, onboarding, pairing, settings popover, help and about
//! modals.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Selectable as _, Sizable as _, Size as ComponentSize};
use gpui_kit::*;
use openscrcpy_core::ColorMode;

use crate::app::{AppView, ModalKind};
use crate::theme::Tokens;
use crate::views::header::localized_status_message;
use crate::views::sidebar::render_pairing_modal;
use crate::widgets::{caption_text, label_text, modal_title, status_tag};

fn color_mode_icon(mode: ColorMode) -> IconName {
    match mode {
        ColorMode::Light => IconName::Sun,
        ColorMode::Dark => IconName::Moon,
        ColorMode::System => IconName::Monitor,
    }
}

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
        .child(text.into())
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
        ModalKind::Help => "help-panel",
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

fn modal_panel(
    id: &'static str,
    t: &Tokens,
    width: f32,
) -> gpui_kit::base::ObservedElement<Stateful<Div>> {
    div()
        .id(id)
        .test_support()
        .flex()
        .flex_col()
        .gap_3()
        .p_6()
        .w(px(width))
        .max_h(relative(0.9))
        .overflow_y_scroll()
        .bg(t.bg_surface)
        .border_1()
        .border_color(t.border_base)
        .rounded(px(8.))
        .shadow_lg()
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
    let layer = add_help_overlay(layer, view, t, cx);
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
            .top(px(46.))
            .inset_e(px(16.), cx)
            .w(px(340.))
            .max_h(relative(0.9))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .bg(t.bg_surface)
            .border_1()
            .border_color(t.border_base)
            .rounded(px(6.))
            .shadow_lg()
            .occlude()
            .role(Role::Dialog)
            .aria_label(view.tr("header.settings"));

        // Theme / color mode tabs.
        let color_modes = [ColorMode::Light, ColorMode::Dark, ColorMode::System];
        let selected_color = color_modes
            .iter()
            .position(|mode| *mode == view.color_mode)
            .unwrap_or(2);
        let color_tabs = TabBar::new("color-tabs")
            .pill()
            .selected_index(selected_color)
            .children(color_modes.into_iter().map(|mode| {
                let label = view.tr(color_mode_key(mode));
                Tab::new()
                    .prefix(Icon::new(color_mode_icon(mode)).size(px(14.)))
                    .label(label.clone())
                    .aria_label(label)
            }))
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                let mode = match *index {
                    0 => ColorMode::Light,
                    1 => ColorMode::Dark,
                    _ => ColorMode::System,
                };
                this.set_color_mode(mode, cx);
            }));
        panel = panel.child(
            div()
                .flex()
                .flex_col()
                .gap_2()
                .child(settings_section_label(
                    view.tr("header.colorModes.label"),
                    t,
                ))
                .child(color_tabs),
        );
        panel = panel.child(Separator::horizontal().color(t.border_base));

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
        let mut engine = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(settings_section_label(
                view.tr("controlPanel.engineConfiguration"),
                t,
            ))
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(div().size(px(8.)).rounded(px(9999.)).flex_none().bg(
                        if view.scrcpy_status.found {
                            t.status_ok
                        } else {
                            t.border_strong
                        },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .line_height(px(17.))
                            .text_color(t.text_base)
                            .child(status_text),
                    ),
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
        let select_folder = view.tr("header.selectFolder");
        let reset_path = view.tr("header.resetPath");
        let setup_help = view.tr("header.setupHelpTitle");
        let about_title = view.tr("header.aboutTitle");
        let actions = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .pt_2()
            .border_t_1()
            .border_color(t.border_base)
            .child(
                Button::new("engine-select-folder")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::FolderOpen))
                    .tooltip(select_folder.clone())
                    .accessibility_label(select_folder)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_settings_menu = false;
                        this.pick_scrcpy_path(cx);
                    })),
            )
            .child(
                Button::new("engine-reset-path")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::RefreshCcw))
                    .tooltip(reset_path.clone())
                    .accessibility_label(reset_path)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_settings_menu = false;
                        this.reset_scrcpy_path(cx);
                    })),
            )
            .child(
                Button::new("engine-help")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::CircleQuestionMark))
                    .tooltip(setup_help.clone())
                    .accessibility_label(setup_help)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_settings_menu = false;
                        this.show_help = true;
                        cx.notify();
                    })),
            )
            .child(
                Button::new("engine-about")
                    .ghost()
                    .small()
                    .icon(Icon::new(IconName::Info))
                    .tooltip(about_title.clone())
                    .accessibility_label(about_title)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_settings_menu = false;
                        this.show_about = true;
                        cx.notify();
                    })),
            );
        engine = engine.child(actions);
        panel = panel.child(engine);
        panel = panel.child(Separator::horizontal().color(t.border_base));

        // Language picker (two-column grid keeps the panel compact).
        let locales = view.available_locales();
        let mut language = div()
            .flex()
            .flex_col()
            .gap_2()
            .child(settings_section_label(view.tr("header.languageLabel"), t));
        let mut rows = div().flex().flex_col().gap_1();
        for pair in locales.chunks(2) {
            let mut row = div().flex_row_dir(cx).items_center().gap_1();
            for (locale, label) in pair {
                let selected = view.i18n.locale() == *locale;
                let locale = *locale;
                let mut button =
                    Button::new(ElementId::Name(format!("lang-{}", locale.code()).into()))
                        .small()
                        .compact()
                        .w_full()
                        .label(label.clone())
                        .accessibility_label(label.clone());
                button = if selected {
                    button.primary().selected(true)
                } else {
                    button.secondary()
                };
                row = row.child(div().flex_1().min_w_0().child(button.on_click(cx.listener(
                    move |this, _, window, cx| {
                        this.set_locale(locale, window, cx);
                    },
                ))));
            }
            if pair.len() == 1 {
                row = row.child(div().flex_1());
            }
            rows = rows.child(row);
        }
        language = language.child(rows);
        panel = panel.child(language);

        let outside = div()
            .id("settings-menu-outside")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_settings_menu = false;
                cx.notify();
            }));
        layer = layer.child(outside).child(panel);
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
        panel = panel.child(caption_text(view.tr("onboarding.coreInitialization"), t));
        panel = panel.child(caption_text(view.tr("onboarding.introQuote"), t));
        panel = panel.child(caption_text(view.tr("onboarding.setupCoreSubtitle"), t));
        panel = panel.child(label_text(view.tr("onboarding.binariesAndDrivers"), t));
        panel = panel.child(caption_text(view.tr("onboarding.binariesDescription"), t));
        if let Some(error) = &view.download_error {
            panel = panel.child(
                Alert::error("onboarding-error", error.clone())
                    .title(view.tr("onboarding.downloadFailed"))
                    .with_size(ComponentSize::XSmall),
            );
        }
        if !ready {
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
                format!(
                    "{} {} {}",
                    view.tr("onboarding.manualSetupBefore"),
                    view.tr("onboarding.manualSetupAdministrator"),
                    view.tr("onboarding.manualSetupAfter")
                ),
                t,
            ));
            panel = panel.child(
                Button::new("onboarding-releases")
                    .ghost()
                    .label(view.tr("onboarding.githubReleases"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        let _ = openscrcpy_platform::binaries::open_external_url(
                            "https://github.com/Genymobile/scrcpy/releases/latest",
                        );
                        let _ = this;
                        let _ = cx;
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
                        .ghost()
                        .label(view.tr("common.cancel"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.onboarding_open = false;
                            cx.notify();
                        })),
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
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pairing_target = None;
                    cx.notify();
                }))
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

fn add_help_overlay(mut layer: Div, view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    // ── Help modal ───────────────────────────────────────────────────────
    if view.show_help {
        let mut panel =
            modal_panel("help-panel", t, 480.).aria_label(view.tr("header.manualSetupGuide"));
        panel = panel.child(modal_title(view.tr("header.manualSetupGuide"), t));
        panel = panel.child(caption_text(view.tr("header.manualSetupIntro"), t));
        panel = panel.child(caption_text(
            format!(
                "1. {} {}",
                view.tr("header.manualStep1"),
                view.tr("header.manualStep1Link")
            ),
            t,
        ));
        panel = panel.child(caption_text(
            format!("2. {}", view.tr("header.manualStep2")),
            t,
        ));
        panel = panel.child(caption_text(
            format!(
                "3. {} {} {}",
                view.tr("header.manualStep3Before"),
                view.tr("header.manualStep3Browse"),
                view.tr("header.manualStep3After")
            ),
            t,
        ));
        panel = panel.child(caption_text(
            format!(
                "4. {} {} {}",
                view.tr("header.manualStep4Before"),
                view.tr("header.manualStep4Executable"),
                view.tr("header.manualStep4After")
            ),
            t,
        ));
        panel = panel.child(caption_text(view.tr("header.manualNote"), t));
        panel = panel.child(Separator::horizontal().color(t.border_base));
        panel = panel.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_flex_end()
                .gap_2()
                .child(
                    Button::new("help-releases")
                        .secondary()
                        .label(view.tr("header.manualStep1Link"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = openscrcpy_platform::binaries::open_external_url(
                                "https://github.com/Genymobile/scrcpy/releases/latest",
                            );
                            let _ = this;
                            let _ = cx;
                        })),
                )
                .child(
                    Button::new("help-close")
                        .primary()
                        .label(view.tr("header.gotIt"))
                        .track_focus(&view.help_action_focus)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_help = false;
                            cx.notify();
                        })),
                ),
        );
        layer = layer.child(backdrop().child(trap_modal(view, ModalKind::Help, panel)));
    }

    layer
}

fn add_about_overlay(mut layer: Div, view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    // ── About modal ──────────────────────────────────────────────────────
    if view.show_about {
        let mut panel =
            modal_panel("about-panel", t, 460.).aria_label(view.tr("header.aboutTitle"));
        panel = panel
            .child(modal_title(view.tr("header.aboutTitle"), t))
            .child(caption_text(format!("OpenScrcpy V{}", view.app_version), t))
            .child(caption_text(view.tr("header.aboutDescription"), t));
        panel = panel.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(
                    Button::new("about-repository")
                        .secondary()
                        .label(view.tr("header.aboutRepository"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = openscrcpy_platform::binaries::open_external_url(
                                "https://github.com/yanhenrique-dev/OpenScrcpy",
                            );
                            let _ = this;
                            let _ = cx;
                        })),
                )
                .child(
                    Button::new("about-releases")
                        .secondary()
                        .label(view.tr("header.aboutReleases"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = openscrcpy_platform::binaries::open_external_url(
                                "https://github.com/yanhenrique-dev/OpenScrcpy/releases",
                            );
                            let _ = this;
                            let _ = cx;
                        })),
                )
                .child(
                    Button::new("about-donate")
                        .secondary()
                        .label(view.tr("header.aboutDonate"))
                        .on_click(cx.listener(|this, _, _, cx| {
                            let _ = openscrcpy_platform::binaries::open_external_url(
                                "https://liberapay.com/mryofc/donate",
                            );
                            let _ = this;
                            let _ = cx;
                        })),
                ),
        );
        panel = panel.child(
            Button::new("about-check-update")
                .ghost()
                .label(view.tr("header.checkAppUpdate"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.check_app_update(cx, false);
                })),
        );
        panel = panel.child(Separator::horizontal().color(t.border_base));
        panel = panel.child(caption_text(view.tr("header.aboutLicense"), t));
        panel = panel.child(
            div().flex_row_dir(cx).justify_flex_end().child(
                Button::new("about-close")
                    .primary()
                    .label(view.tr("header.gotIt"))
                    .track_focus(&view.about_action_focus)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.show_about = false;
                        cx.notify();
                    })),
            ),
        );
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
        let mut panel = modal_panel("alert-panel", t, 460.).aria_label(alert.title.clone());
        let kind_key = match alert.kind.as_str() {
            "error" => "common.kindError",
            "warning" => "common.kindWarning",
            "success" => "common.kindSuccess",
            _ => "common.kindInfo",
        };
        let (kind_variant, kind_icon) = match alert.kind.as_str() {
            "error" => (TagVariant::Danger, IconName::CircleX),
            "warning" => (TagVariant::Warning, IconName::TriangleAlert),
            "success" => (TagVariant::Success, IconName::CircleCheck),
            _ => (TagVariant::Info, IconName::Info),
        };
        let mut header = div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_2()
            .w_full();
        if let Some(eyebrow) = &alert.eyebrow {
            header = header.child(caption_text(eyebrow.clone(), t).text_color(t.primary));
        } else {
            header = header.child(status_tag(view.tr(kind_key), kind_variant));
        }
        if alert.progress.is_none() {
            header = header.child(
                Button::new("alert-close")
                    .ghost()
                    .compact()
                    .icon(Icon::new(IconName::Close))
                    .accessibility_label(view.tr("common.close"))
                    .on_click(cx.listener(|this, _, _, _cx| this.close_alert())),
            );
        }
        panel = panel.child(header);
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
                            .child(alert.title.clone()),
                    ),
            )
            .child(
                div()
                    .text_size(px(13.))
                    .line_height(px(19.))
                    .text_color(t.text_secondary)
                    .child(alert.message.clone()),
            );
        if let Some(progress) = alert.progress {
            panel = panel.child(
                Progress::new("alert-progress")
                    .value(progress)
                    .accessibility_label(alert.title.clone()),
            );
        }
        if let Some(detail) = &alert.progress_detail {
            panel = panel.child(caption_text(detail.clone(), t));
        }
        if alert.progress.is_none() {
            panel = panel.child(Separator::horizontal().color(t.border_base));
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
                buttons = buttons.child(
                    Button::new("alert-cancel")
                        .secondary()
                        .label(label)
                        .on_click(cx.listener(|this, _, _, _cx| this.close_alert())),
                );
            }
            if let Some(label) = &alert.secondary_label
                && let Some(action) = &alert.secondary_action
            {
                let action = action.clone();
                buttons = buttons.child(
                    Button::new("alert-secondary")
                        .secondary()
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
