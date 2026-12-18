//! Overlays: alert host, onboarding, pairing, select picker, language/engine
//! popups, help and about modals.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::alert::Alert;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::progress::Progress;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Sizable as _, Size as ComponentSize};
use gpui_kit::*;

use crate::app::{AppView, ModalKind};
use crate::theme::Tokens;
use crate::views::header::localized_status_message;
use crate::views::sidebar::render_pairing_modal;
use crate::widgets::{caption_text, label_text, modal_title, status_tag};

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
        ModalKind::Picker => "menu-picker",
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

pub fn render(view: &AppView, t: &Tokens, window: &mut Window, cx: &mut Context<AppView>) -> Div {
    let viewport = window.viewport_size();
    let mut layer = div()
        .absolute()
        .top_0()
        .left_0()
        .size_full()
        .flex_row_dir(cx)
        .items_center()
        .justify_center();

    // ── Language menu (anchored under the header) ───────────────────────
    if view.show_lang_menu {
        let mut menu = div()
            .id("language-menu")
            .test_support()
            .absolute()
            .top(px(46.))
            .inset_e(px(120.), cx)
            .w(px(190.))
            .flex()
            .flex_col()
            .gap_1()
            .p_2()
            .bg(t.bg_surface)
            .border_1()
            .border_color(t.border_base)
            .rounded(px(6.))
            .shadow_lg()
            .occlude()
            .role(Role::ListBox)
            .aria_label(view.tr("header.languageLabel"));
        for (index, (locale, label)) in view.available_locales().into_iter().enumerate() {
            let selected = view.i18n.locale() == locale;
            let highlighted = view.lang_menu_highlight == index;
            let mut item = div()
                .id(ElementId::Name(format!("lang-{}", locale.code()).into()))
                .test_support()
                .role(Role::ListBoxOption)
                .aria_selected(selected)
                .aria_label(label.clone())
                .px_2()
                .py(px(6.))
                .rounded(px(4.))
                .text_size(px(13.))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, window, cx| {
                    this.show_lang_menu = false;
                    this.set_locale(locale, window, cx);
                }));
            item = if selected && highlighted {
                item.bg(t.primary).text_color(t.on_primary)
            } else if selected {
                item.text_color(t.primary)
            } else if highlighted {
                item.bg(t.bg_input).text_color(t.text_base)
            } else {
                item.text_color(t.text_base).hover(|s| s.bg(t.bg_input))
            };
            menu = menu.child(item);
        }
        let outside = div()
            .id("language-menu-outside")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_lang_menu = false;
                cx.notify();
            }));
        layer = layer.child(outside).child(menu);
    }

    // ── Engine popup ─────────────────────────────────────────────────────
    if view.show_engine_menu {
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
        let mut menu = div()
            .id("engine-menu")
            .test_support()
            .absolute()
            .top(px(46.))
            .inset_e(px(16.), cx)
            .w(px(250.))
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(t.bg_surface)
            .border_1()
            .border_color(t.border_base)
            .rounded(px(6.))
            .shadow_lg()
            .occlude()
            .role(Role::Dialog)
            .aria_label(view.tr("header.scrcpyEngine"))
            .child(caption_text(view.tr("header.scrcpyEngine"), t))
            .child(label_text(status_text, t));
        if view.is_downloading {
            menu = menu.child(
                Progress::new("engine-download-progress")
                    .value(view.download_progress as f32)
                    .accessibility_label(view.tr("header.scrcpyEngine")),
            );
        }
        if !view.scrcpy_status.found && !view.is_downloading {
            menu = menu.child(
                Button::new("engine-download-btn")
                    .primary()
                    .label(view.tr("header.installCore"))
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
                        this.show_engine_menu = false;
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
                        this.show_engine_menu = false;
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
                        this.show_engine_menu = false;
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
                        this.show_engine_menu = false;
                        this.show_about = true;
                        cx.notify();
                    })),
            );
        menu = menu.child(actions);
        let outside = div()
            .id("engine-menu-outside")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .occlude()
            .on_click(cx.listener(|this, _, _, cx| {
                this.show_engine_menu = false;
                cx.notify();
            }));
        layer = layer.child(outside).child(menu);
    }

    // ── Select menu picker ───────────────────────────────────────────────
    if let Some(menu_state) = &view.open_menu {
        let title = menu_state.title.clone();
        let options = menu_state.options.clone();
        let option_count = options.len();
        let selected = menu_state.selected.clone();
        let mut picker = modal_panel("menu-picker", t, 360.)
            .aria_label(title.clone())
            .child(label_text(title, t));
        for (index, (value, label)) in options.into_iter().enumerate() {
            let is_selected = value == selected;
            let is_highlighted = menu_state.highlighted == index;
            let value_for_click = value.clone();
            let mut row = div()
                .id(ElementId::Name(format!("menu-option-{value}").into()))
                .test_support()
                .role(Role::ListBoxOption)
                .aria_selected(is_selected)
                .aria_label(label.clone())
                .px_3()
                .py(px(7.))
                .rounded(px(4.))
                .text_size(px(13.))
                .cursor_pointer()
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    let value = value_for_click.clone();
                    this.choose_menu_value(value, cx);
                }));
            row = if is_selected && is_highlighted {
                row.bg(t.primary).text_color(t.on_primary)
            } else if is_selected {
                row.text_color(t.primary)
            } else if is_highlighted {
                row.bg(t.bg_input).text_color(t.text_base)
            } else {
                row.text_color(t.text_base).hover(|s| s.bg(t.bg_input))
            };
            picker = picker.child(row);
        }
        picker = picker.child(
            div().flex_row_dir(cx).justify_flex_end().child(
                Button::new("menu-cancel")
                    .secondary()
                    .label(view.tr("common.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| this.close_menu(cx))),
            ),
        );
        if let Some(anchor) = view.menu_anchor {
            let height_estimate = 150.0 + option_count as f32 * 31.0;
            let (x, y) = anchored_picker_position(anchor, viewport, 360.0, height_estimate);
            let outside = div()
                .id("menu-picker-outside")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_click(cx.listener(|this, _, _, cx| this.close_menu(cx)));
            let picker = trap_modal(
                view,
                ModalKind::Picker,
                picker.absolute().top(px(y)).left(px(x)).occlude(),
            );
            layer = layer.child(outside).child(picker);
        } else {
            let picker = trap_modal(view, ModalKind::Picker, picker);
            layer = layer.child(backdrop().child(picker));
        }
    }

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
        let has_buttons =
            alert.show_cancel || alert.secondary_label.is_some() || alert.action_label.is_some();
        if has_buttons {
            panel = panel.child(Separator::horizontal().color(t.border_base));
        }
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
        if let Some(label) = &alert.action_label
            && let Some(action) = &alert.action
        {
            let action = action.clone();
            buttons = buttons.child(
                Button::new("alert-action")
                    .primary()
                    .label(label.clone())
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.run_alert_action(action.clone(), cx);
                    })),
            );
        }
        panel = panel.child(buttons);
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
                .child(
                    Button::new("onboarding-continue")
                        .primary()
                        .label(view.tr("onboarding.continueToApp"))
                        .disabled(!ready)
                        .on_click(cx.listener(|this, _, _, cx| this.complete_onboarding(cx))),
                ),
        );
        layer = layer.child(backdrop().child(trap_modal(view, ModalKind::Onboarding, panel)));
    }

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
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_help = false;
                            cx.notify();
                        })),
                ),
        );
        layer = layer.child(backdrop().child(trap_modal(view, ModalKind::Help, panel)));
    }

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

pub(crate) fn anchored_picker_position(
    anchor: Point<Pixels>,
    viewport: Size<Pixels>,
    width: f32,
    height: f32,
) -> (f32, f32) {
    const MARGIN: f32 = 8.0;
    let viewport_width = viewport.width.as_f32();
    let viewport_height = viewport.height.as_f32();
    let max_x = (viewport_width - width - MARGIN).max(MARGIN);
    let x = (anchor.x.as_f32() - width / 2.0).clamp(MARGIN, max_x);
    let height = height.min((viewport_height - MARGIN * 2.0).max(0.0));
    let below = anchor.y.as_f32() + 8.0;
    let above = anchor.y.as_f32() - height - 8.0;
    let y = if below + height <= viewport_height - MARGIN {
        below
    } else if above >= MARGIN {
        above
    } else {
        (viewport_height - height - MARGIN).max(MARGIN)
    };
    (x, y)
}
