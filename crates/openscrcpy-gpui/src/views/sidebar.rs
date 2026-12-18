//! Left pane: device hub, wireless setup and file drop target.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle};
use gpui_kit::component::input::{Input, InputGroup, InputGroupAddon};
use gpui_kit::component::skeleton::Skeleton;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::toolbar::Toolbar;
use gpui_kit::component::{Sizable as _, Size as ComponentSize};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use openscrcpy_core::models::is_wireless_serial;

use crate::app::{
    AppView, SidebarTab, device_groups, format_device_label, unique_unconnected_mdns,
};
use crate::theme::{self, Tokens};
use crate::widgets::{
    caption_text, divider, group_label, icon_tile, inline_error, join_sentence, label_text,
    modal_title, section_title, status_dot, status_tag,
};

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut column = div().flex().flex_col().gap(px(20.)).w_full();

    // ── Header + toolbar ────────────────────────────────────────────────
    let kill_label = view.tr("sidebar.killAdb");
    let refresh_label = if view.is_refreshing {
        view.tr("sidebar.syncing")
    } else {
        view.tr("sidebar.refresh")
    };
    let toolbar = Toolbar::new("device-hub-toolbar")
        .p_0()
        .child(
            Button::new("sidebar-kill-adb")
                .ghost()
                .compact()
                .icon(Icon::new(IconName::Zap).size(px(14.)))
                .tooltip(view.tr("sidebar.killAdbTitle"))
                .accessibility_label(kill_label)
                .on_click(cx.listener(|this, _, _, cx| this.kill_adb(cx))),
        )
        .child(
            Button::new("sidebar-refresh")
                .ghost()
                .compact()
                .icon(Icon::new(IconName::RefreshCw).size(px(14.)))
                .loading(view.is_refreshing)
                .disabled(view.is_refreshing)
                .tooltip(refresh_label.clone())
                .accessibility_label(refresh_label)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_devices(cx, true, false);
                })),
        );
    column = column.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .justify_between()
            .gap_2()
            .child(section_title(view.tr("sidebar.deviceHub"), t))
            .child(toolbar),
    );

    // ── Device list ─────────────────────────────────────────────────────
    if view.devices.is_empty() {
        if view.is_refreshing && !view.has_device_baseline {
            column = column.child(render_device_skeleton(t));
        } else {
            column = column.child(
                Empty::new().flex_none().p_5().header(
                    EmptyHeader::new()
                        .media(
                            EmptyMedia::new()
                                .with_variant(EmptyMediaVariant::Icon)
                                .child(Icon::new(IconName::Smartphone)),
                        )
                        .title(EmptyTitle::new().child(view.tr("sidebar.noDevicesDetected"))),
                ),
            );
        }
    } else {
        let groups = device_groups(
            &view.devices,
            &view.device_friendly_names,
            &view.device_models,
        );
        let mut list = div()
            .id("device-list")
            .max_h(px(236.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_1()
            .pe(px(2.), cx);
        for (index, (name, ids)) in groups.into_iter().enumerate() {
            let primary = ids[0].clone();
            let is_running = ids.iter().any(|id| view.running_devices.contains(id));
            let is_selected = !view.active_device.is_empty() && ids.contains(&view.active_device);
            let usb_id = ids.iter().find(|id| !is_wireless_serial(id)).cloned();
            let has_wireless = ids.iter().any(|id| is_wireless_serial(id));
            let switching = view
                .wireless_switching
                .as_ref()
                .is_some_and(|switching| ids.contains(switching));

            let row = div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .px_2()
                .py(px(10.))
                .rounded(px(10.))
                .border_1()
                .border_color(if is_selected {
                    t.primary_soft_border
                } else {
                    hsla(0., 0., 0., 0.)
                })
                .bg(if is_selected {
                    t.primary_soft
                } else {
                    hsla(0., 0., 0., 0.)
                })
                .when(!is_selected, |this| {
                    this.hover(|style| style.bg(t.bg_hover))
                });
            let primary_for_click = primary.clone();
            let primary_for_key = primary.clone();
            let mut row = row
                .id(("device-select", index))
                .test_support()
                .role(Role::Group)
                .aria_label(name.clone())
                .cursor_pointer()
                .focusable()
                .tab_stop(true)
                .focus(|style| style.border_color(t.focus_ring))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        this.set_active_device(primary_for_key.clone(), cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_active_device(primary_for_click.clone(), cx);
                }));

            let tile = icon_tile(
                IconName::Smartphone,
                if is_selected {
                    t.primary_text
                } else {
                    t.text_muted
                },
                if is_selected {
                    t.bg_surface
                } else {
                    t.bg_surface_alt
                },
                32.,
            );

            let mut meta = div()
                .flex_row_dir(cx)
                .items_center()
                .flex_wrap()
                .gap_2()
                .child(
                    div()
                        .flex_row_dir(cx)
                        .items_center()
                        .gap(px(5.))
                        .child(status_dot(if is_running {
                            t.status_ok
                        } else {
                            t.border_strong
                        }))
                        .child(
                            caption_text(
                                if is_running {
                                    view.tr("sidebar.live")
                                } else {
                                    view.tr("sidebar.ready")
                                },
                                t,
                            )
                            .text_color(if is_running {
                                t.status_ok
                            } else {
                                t.text_muted
                            }),
                        ),
                );

            let mut chips = div()
                .id(ElementId::Name(format!("transports-{index}").into()))
                .flex_row_dir(cx)
                .items_center()
                .gap_1();
            for id in &ids {
                let selected_transport = view.active_device == *id;
                let wireless = is_wireless_serial(id);
                let label = if wireless {
                    view.tr("sidebar.wifi")
                } else {
                    view.tr("sidebar.usb")
                };
                let aria = format!("{label}: {id}");
                let id_owned = id.clone();
                chips = chips.child(
                    Button::new(ElementId::Name(format!("transport-{}", id).into()))
                        .ghost()
                        .compact()
                        .label(label)
                        .accessibility_label(aria)
                        .toggled(selected_transport)
                        .icon(
                            Icon::new(if wireless {
                                IconName::Wifi
                            } else {
                                IconName::Usb
                            })
                            .size(px(10.))
                            .text_color(if selected_transport {
                                t.primary_text
                            } else {
                                t.text_muted
                            }),
                        )
                        .px(px(8.))
                        .py(px(2.))
                        .min_h(px(24.))
                        .rounded(px(9999.))
                        .border_1()
                        .border_color(if selected_transport {
                            t.primary_soft_border
                        } else {
                            t.border_subtle
                        })
                        .bg(if selected_transport {
                            t.bg_surface
                        } else {
                            hsla(0., 0., 0., 0.)
                        })
                        .text_size(px(10.))
                        .line_height(px(13.))
                        .text_color(if selected_transport {
                            t.primary_text
                        } else {
                            t.text_secondary
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            cx.stop_propagation();
                            this.set_active_device(id_owned.clone(), cx);
                        })),
                );
            }
            if ids.len() > 1 {
                chips = chips
                    .role(Role::Group)
                    .aria_label(view.tr("sidebar.transport"));
            }
            meta = meta.child(chips);
            if let Some(android) = ids.iter().find_map(|id| {
                view.device_capabilities
                    .get(id)
                    .and_then(|caps| caps.short_android_label())
            }) {
                meta = meta.child(caption_text(android, t));
            }

            let mut name_row = div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .w_full()
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .line_height(px(17.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_base)
                        .overflow_hidden()
                        .whitespace_nowrap()
                        .text_ellipsis()
                        .child(name.clone()),
                );
            if let Some(battery) = ids.iter().find_map(|id| view.device_batteries.get(id)) {
                let charging = battery.is_charging();
                let icon = if charging {
                    IconName::BatteryCharging
                } else if battery.percent >= 80 {
                    IconName::BatteryFull
                } else if battery.percent >= 45 {
                    IconName::BatteryMedium
                } else if battery.percent >= 15 {
                    IconName::BatteryLow
                } else {
                    IconName::BatteryWarning
                };
                let color = if charging {
                    t.status_ok
                } else if battery.percent < 15 {
                    t.status_err
                } else {
                    t.text_muted
                };
                let label = if charging {
                    format!(
                        "{}: {}% ({})",
                        view.tr("sidebar.battery"),
                        battery.percent,
                        view.tr("sidebar.charging")
                    )
                } else {
                    format!("{}: {}%", view.tr("sidebar.battery"), battery.percent)
                };
                name_row = name_row.child(
                    div()
                        .id(("device-battery", index))
                        .test_support()
                        .role(Role::Group)
                        .aria_label(label)
                        .flex_row_dir(cx)
                        .items_center()
                        .gap(px(4.))
                        .flex_none()
                        .child(Icon::new(icon).size(px(12.)).text_color(color))
                        .child(
                            div()
                                .text_size(px(10.5))
                                .line_height(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color)
                                .child(format!("{}%", battery.percent)),
                        ),
                );
            }

            let mut details = div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .flex_1()
                .min_w_0()
                .child(name_row)
                .child(meta);

            if let Some(usb) = usb_id
                && !has_wireless
            {
                let device_for_switch = usb.clone();
                details = details.child(
                    div().pt_1().child(
                        Button::new(ElementId::Name(format!("goto-wireless-{}", usb).into()))
                            .ghost()
                            .compact()
                            .text_color(t.primary_text)
                            .icon(Icon::new(IconName::Wifi).size(px(12.)))
                            .label(if switching {
                                view.tr("sidebar.switching")
                            } else {
                                view.tr("sidebar.gotoWireless")
                            })
                            .disabled(view.wireless_switching.is_some())
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.goto_wireless(device_for_switch.clone(), cx);
                            })),
                    ),
                );
            }

            row = row.child(tile).child(details);
            list = list.child(row);
        }
        column = column.child(list);
    }

    // Unavailable devices.
    if !view.unavailable_devices.is_empty() {
        let mut unavailable = div()
            .id("unavailable-devices")
            .test_support()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .rounded(theme::RADIUS_MD)
            .bg(t.status_warn_soft)
            .role(Role::Status);
        for device in &view.unavailable_devices {
            let state_label = match device.state.as_str() {
                "unauthorized" => view.tr("sidebar.deviceUnauthorized"),
                "offline" => view.tr("sidebar.deviceOffline"),
                "no permissions" => view.tr("sidebar.deviceNoPermissions"),
                _ => view.tr("sidebar.deviceUnavailable"),
            };
            let label = device
                .model
                .clone()
                .unwrap_or_else(|| format_device_label(&device.serial));
            unavailable = unavailable.child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(
                        Icon::new(IconName::CircleAlert)
                            .size(px(13.))
                            .flex_none()
                            .text_color(t.status_warn),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.))
                            .text_color(t.text_base)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .child(label),
                    )
                    .child(status_tag(
                        state_label,
                        match device.state.as_str() {
                            "unauthorized" | "no permissions" => TagVariant::Warning,
                            _ => TagVariant::Secondary,
                        },
                        t,
                    )),
            );
            if device.state == "no permissions" {
                unavailable =
                    unavailable.child(caption_text(view.tr("sidebar.deviceNoPermissionsHint"), t));
            }
        }
        column = column.child(unavailable);
    }

    // ── USB / Wireless mode tabs + contextual panel ─────────────────────
    let selected_tab = match view.sidebar_tab {
        SidebarTab::Usb => 0,
        SidebarTab::Wireless => 1,
    };
    column = column.child(
        TabBar::new("sidebar-tabs")
            .pill()
            .with_size(ComponentSize::Small)
            .selected_index(selected_tab)
            .children([
                Tab::new()
                    .prefix(Icon::new(IconName::Usb).size(px(11.)))
                    .label(view.tr("sidebar.usb")),
                Tab::new()
                    .prefix(Icon::new(IconName::Wifi).size(px(11.)))
                    .label(view.tr("sidebar.wireless")),
            ])
            .on_click(cx.listener(|this, index: &usize, _, cx| {
                this.sidebar_tab = if *index == 0 {
                    SidebarTab::Usb
                } else {
                    SidebarTab::Wireless
                };
                cx.notify();
            })),
    );

    match view.sidebar_tab {
        SidebarTab::Usb => {
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .px(theme::SPACE_4)
                    .py(theme::SPACE_3)
                    .rounded(theme::RADIUS_MD)
                    .bg(t.bg_surface_alt)
                    .child(
                        div()
                            .flex_row_dir(cx)
                            .items_center()
                            .gap_2()
                            .child(status_dot(t.border_strong))
                            .child(label_text(view.tr("sidebar.usbSetupTip"), t)),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(1.))
                            .w_full()
                            .child(caption_text(
                                join_sentence(&[
                                    view.tr("sidebar.usbSetupTipTextBefore"),
                                    view.tr("sidebar.usbSetupTipDeveloperOptions"),
                                ]),
                                t,
                            ))
                            .child(caption_text(
                                join_sentence(&[
                                    view.tr("sidebar.usbSetupTipAnd"),
                                    view.tr("sidebar.usbSetupTipUsbDebugging"),
                                    view.tr("sidebar.usbSetupTipTextAfter"),
                                ]),
                                t,
                            )),
                    ),
            );
        }
        SidebarTab::Wireless => {
            column = column.child(render_wireless(view, t, cx));
        }
    }

    // ── File drop target ────────────────────────────────────────────────
    let mut drop_card = div()
        .flex()
        .flex_col()
        .gap_2()
        .items_center()
        .p_4()
        .bg(t.bg_surface_alt)
        .border_1()
        .border_color(t.border_base)
        .border_dashed()
        .rounded(theme::RADIUS_LG)
        .id("file-drop-card")
        .test_support()
        .role(Role::Group)
        .aria_label(view.tr("sidebar.flashPushFiles"))
        .child(icon_tile(
            IconName::CloudUpload,
            t.primary_text,
            t.primary_soft,
            34.,
        ))
        .child(
            div()
                .text_size(px(12.5))
                .line_height(px(17.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_base)
                .child(view.tr("sidebar.flashPushFiles")),
        )
        .child(caption_text(view.tr("sidebar.flashPushSubtitle"), t).text_center())
        .child(
            Button::new("sidebar-browse-files")
                .secondary()
                .outline()
                .small()
                .label(view.tr("sidebar.selectFiles"))
                .disabled(view.active_device.is_empty())
                .on_click(cx.listener(|this, _, _, cx| {
                    cx.stop_propagation();
                    this.browse_files(cx);
                })),
        );
    if !view.active_device.is_empty() {
        drop_card = drop_card
            .cursor_pointer()
            .focusable()
            .tab_stop(true)
            .focus(|style| style.border_color(t.focus_ring))
            .hover(|style| style.border_color(t.primary))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                    cx.stop_propagation();
                    this.browse_files(cx);
                }
            }))
            .on_click(cx.listener(|this, _, _, cx| this.browse_files(cx)));
    }
    column = column.child(drop_card);
    column
}

fn render_device_skeleton(t: &Tokens) -> Div {
    let mut rows = div().flex().flex_col().gap_2();
    for _ in 0..2 {
        rows = rows.child(
            div()
                .flex_row()
                .items_center()
                .gap_3()
                .p_3()
                .rounded(px(10.))
                .bg(t.bg_surface_alt)
                .child(Skeleton::new().size(px(30.)).rounded(theme::RADIUS_SM))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap_2()
                        .flex_1()
                        .child(Skeleton::new().h(px(10.)).w(relative(0.6)).rounded(px(4.)))
                        .child(Skeleton::new().h(px(8.)).w(relative(0.35)).rounded(px(4.))),
                ),
        );
    }
    rows
}

fn render_wireless(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_4();

    section = section.child(
        div()
            .flex()
            .flex_col()
            .gap_2()
            .px(theme::SPACE_4)
            .py(theme::SPACE_3)
            .rounded(theme::RADIUS_MD)
            .bg(t.bg_surface_alt)
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(status_dot(t.border_strong))
                    .child(label_text(view.tr("sidebar.wirelessSetupTip"), t)),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(1.))
                    .w_full()
                    .child(caption_text(
                        join_sentence(&[
                            view.tr("sidebar.wirelessSetupTipTextBefore"),
                            view.tr("sidebar.wirelessSetupTipSameWifi"),
                        ]),
                        t,
                    ))
                    .child(caption_text(
                        join_sentence(&[
                            view.tr("sidebar.wirelessSetupTipAnd"),
                            view.tr("sidebar.wirelessSetupTipWirelessDebugging"),
                            view.tr("sidebar.wirelessSetupTipTextAfter"),
                        ]),
                        t,
                    )),
            ),
    );

    // IP connect.
    let mut connect = div().flex().flex_col().gap_2();
    connect = connect.child(wireless_section_header(view.tr("sidebar.ipConnect"), t));
    connect = connect.child(
        div()
            .flex_row_dir(cx)
            .items_center()
            .gap_2()
            .child(
                div().flex_1().min_w_0().child(
                    InputGroup::new("sidebar-connect-ip-group")
                        .aria_label(view.tr("sidebar.ipConnect"))
                        .bg(t.bg_input)
                        .rounded(theme::RADIUS_MD)
                        .input(
                            Input::new(&view.connect_ip_input)
                                .id("sidebar-connect-ip")
                                .aria_label(view.tr("sidebar.ipConnect")),
                        )
                        .addon(
                            InputGroupAddon::new("sidebar-connect-ip-icon").child(
                                Icon::new(IconName::Wifi)
                                    .size(px(13.))
                                    .text_color(t.text_muted),
                            ),
                        ),
                ),
            )
            .child(
                Button::new("sidebar-connect-btn")
                    .secondary()
                    .label(if view.connecting {
                        view.tr("sidebar.connecting")
                    } else {
                        view.tr("sidebar.connect")
                    })
                    .loading(view.connecting)
                    .disabled(view.connecting)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ip = this.connect_ip_input.read(cx).value().trim().to_string();
                        this.connect_device(ip, cx);
                    })),
            ),
    );
    if let Some(error) = &view.connect_error {
        connect = connect.child(inline_error("connect-error", error.clone(), t));
    }
    section = section.child(connect);

    // Discovered mDNS devices.
    let unconnected = unique_unconnected_mdns(&view.mdns_devices, &view.devices);
    if !unconnected.is_empty() {
        let mut discovered = div().flex().flex_col().gap_2();
        discovered = discovered.child(wireless_section_header(
            view.tr("sidebar.discoveredDevices"),
            t,
        ));
        discovered = discovered.child(caption_text(view.tr("sidebar.discoveredHint"), t));
        let pairing_disabled = view.connecting || view.is_refreshing;
        for (index, dev) in unconnected.into_iter().enumerate() {
            let name = format_mdns_name(&dev.name);
            let action = view.tr("sidebar.startPairing");
            let label = format!("{} ({}) — {}", dev.address, name, action);
            let device_for_click = dev.clone();
            let device_for_key = dev.clone();
            let card = div()
                .id(("mdns-pair", index))
                .test_support()
                .role(Role::Button)
                .aria_label(label)
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .p(theme::SPACE_2)
                .w_full()
                .min_w_0()
                .rounded(theme::RADIUS_MD)
                .bg(t.bg_surface_alt)
                .border_1()
                .border_color(t.border_subtle)
                .when(!pairing_disabled, |this| {
                    this.cursor_pointer()
                        .focusable()
                        .tab_stop(true)
                        .focus(|style| style.border_color(t.focus_ring))
                        .hover(|style| style.bg(t.bg_hover).border_color(t.border_base))
                        .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                            if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                                cx.stop_propagation();
                                this.open_pairing(device_for_key.clone(), cx);
                            }
                        }))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.open_pairing(device_for_click.clone(), cx);
                        }))
                })
                .when(pairing_disabled, |this| this.opacity(0.55))
                .child(icon_tile(
                    IconName::Wifi,
                    t.primary_text,
                    t.primary_soft,
                    28.,
                ))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .items_start()
                        .gap(px(1.))
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .w_full()
                                .text_size(px(12.))
                                .line_height(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(t.text_base)
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(dev.address.clone()),
                        )
                        .child(
                            caption_text(format!("{} · {}", name, action), t)
                                .w_full()
                                .overflow_hidden()
                                .whitespace_nowrap()
                                .text_ellipsis(),
                        ),
                );
            discovered = discovered.child(card);
        }
        section = section.child(discovered);
    }

    // History.
    if !view.history_devices.is_empty() {
        let mut history = div().flex().flex_col().gap_2();
        history = history.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_between()
                .child(group_label(view.tr("sidebar.recentDevices"), t))
                .child(
                    Button::new("sidebar-clear-history")
                        .ghost()
                        .compact()
                        .label(view.tr("sidebar.clear"))
                        .on_click(cx.listener(|this, _, _, cx| this.clear_history(cx))),
                ),
        );
        history = history.child(divider(t));
        for (index, ip) in view.history_devices.iter().enumerate() {
            let ip_owned = ip.clone();
            history = history.child(
                Button::new(("history-device", index))
                    .ghost()
                    .w_full()
                    .icon(Icon::new(IconName::Wifi).size(px(12.)))
                    .label(format!("{} — {}", ip, view.tr("sidebar.connect")))
                    .disabled(view.connecting || view.is_refreshing)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.connect_ip_input.update(cx, |input, cx| {
                            input.set_value(ip_owned.clone(), window, cx);
                        });
                        this.connect_device(ip_owned.clone(), cx);
                    })),
            );
        }
        section = section.child(history);
    }

    // Pairing form.
    let mut pair = div().flex().flex_col().gap_2();
    pair = pair.child(wireless_section_header(
        view.tr("sidebar.pairDeviceTitle"),
        t,
    ));
    pair = pair.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption_text(view.tr("sidebar.ipPortPlaceholder"), t))
            .child(
                InputGroup::new("sidebar-pair-ip-group")
                    .aria_label(view.tr("sidebar.ipPortPlaceholder"))
                    .bg(t.bg_input)
                    .rounded(theme::RADIUS_MD)
                    .input(
                        Input::new(&view.pair_ip_input)
                            .id("sidebar-pair-ip")
                            .aria_label(view.tr("sidebar.ipPortPlaceholder")),
                    )
                    .addon(
                        InputGroupAddon::new("sidebar-pair-ip-icon").child(
                            Icon::new(IconName::Smartphone)
                                .size(px(13.))
                                .text_color(t.text_muted),
                        ),
                    ),
            ),
    );
    pair = pair.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption_text(view.tr("sidebar.pairingCodePlaceholder"), t))
            .child(
                InputGroup::new("sidebar-pair-code-group")
                    .aria_label(view.tr("sidebar.pairingCodePlaceholder"))
                    .bg(t.bg_input)
                    .rounded(theme::RADIUS_MD)
                    .input(
                        Input::new(&view.pair_code_input)
                            .id("sidebar-pair-code")
                            .aria_label(view.tr("sidebar.pairingCodePlaceholder")),
                    )
                    .addon(
                        InputGroupAddon::new("sidebar-pair-code-icon").child(
                            Icon::new(IconName::KeyRound)
                                .size(px(13.))
                                .text_color(t.text_muted),
                        ),
                    ),
            ),
    );
    pair = pair.child(
        Button::new("sidebar-pair-btn")
            .primary()
            .w_full()
            .label(if view.pairing {
                view.tr("sidebar.synchronizing")
            } else {
                view.tr("sidebar.startPairing")
            })
            .loading(view.pairing)
            .disabled(view.pairing || view.is_refreshing)
            .on_click(cx.listener(|this, _, _, cx| {
                let ip = this.pair_ip_input.read(cx).value().trim().to_string();
                let code = this.pair_code_input.read(cx).value().trim().to_string();
                this.pair_device(ip, code, cx);
            })),
    );
    if let Some(error) = &view.pair_error {
        pair = pair.child(inline_error("pair-error", error.clone(), t));
    }
    section = section.child(pair);
    section
}

fn wireless_section_header(label: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .child(group_label(label, t))
        .child(divider(t))
}

pub fn format_mdns_name(name: &str) -> String {
    name.strip_prefix("adb-").unwrap_or(name).to_string()
}

pub fn render_pairing_modal(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let Some(target) = &view.pairing_target else {
        return div();
    };
    let is_pairing_modal = target.service.contains("_adb-tls-pairing");
    let title = if is_pairing_modal {
        view.tr("sidebar.pairModalTitle")
    } else {
        view.tr("sidebar.pairModalNotReadyTitle")
    };
    let mut body = div().flex().flex_col().gap_3();
    body = body.child(modal_title(title, t));
    body = body.child(
        caption_text(
            format!("{} ({})", target.address, format_mdns_name(&target.name)),
            t,
        )
        .font_family(view_mono_font(cx))
        .text_color(t.text_muted),
    );
    if is_pairing_modal {
        body = body.child(
            div()
                .flex()
                .flex_col()
                .gap_1()
                .child(label_text(view.tr("sidebar.pairingCodePlaceholder"), t))
                .child(
                    InputGroup::new("sidebar-modal-code-group")
                        .aria_label(view.tr("sidebar.pairingCodePlaceholder"))
                        .bg(t.bg_input)
                        .rounded(theme::RADIUS_MD)
                        .input(
                            Input::new(&view.modal_code_input)
                                .id("sidebar-modal-code")
                                .aria_label(view.tr("sidebar.pairingCodePlaceholder")),
                        )
                        .addon(
                            InputGroupAddon::new("sidebar-modal-code-icon").child(
                                Icon::new(IconName::KeyRound)
                                    .size(px(13.))
                                    .text_color(t.text_muted),
                            ),
                        ),
                ),
        );
        if view.modal_code_error {
            body = body.child(inline_error(
                "pair-modal-error",
                view.tr("sidebar.pairModalError"),
                t,
            ));
        }
        let close = cx.listener(|this, _, _, cx| {
            this.pairing_target = None;
            cx.notify();
        });
        body = body.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .justify_flex_end()
                .gap_2()
                .pt_3()
                .border_t_1()
                .border_color(t.border_subtle)
                .child(
                    Button::new("pair-modal-cancel")
                        .secondary()
                        .label(view.tr("common.cancel"))
                        .on_click(close),
                )
                .child(
                    Button::new("pair-modal-confirm")
                        .primary()
                        .label(if view.modal_submitting {
                            view.tr("sidebar.synchronizing")
                        } else {
                            view.tr("common.ok")
                        })
                        .loading(view.modal_submitting)
                        .disabled(
                            view.modal_submitting
                                || view.modal_code_input.read(cx).value().trim().is_empty(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let code = this.modal_code_input.read(cx).value().trim().to_string();
                            this.submit_pairing_modal(code);
                        })),
                ),
        );
    } else {
        body = body.child(caption_text(view.tr("sidebar.pairModalNotReadyBody"), t));
        body = body.child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .p_3()
                .rounded(theme::RADIUS_MD)
                .bg(t.bg_surface_alt)
                .child(
                    Spinner::new()
                        .with_size(ComponentSize::Small)
                        .color(t.primary),
                )
                .child(caption_text(view.tr("sidebar.pairModalWaiting"), t)),
        );
        body = body.child(
            div().flex_row_dir(cx).justify_flex_end().child(
                Button::new("pair-modal-cancel")
                    .secondary()
                    .label(view.tr("common.cancel"))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pairing_target = None;
                        cx.notify();
                    })),
            ),
        );
    }
    body
}

fn view_mono_font(cx: &Context<AppView>) -> SharedString {
    cx.theme().mono_font_family.clone()
}
