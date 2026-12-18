//! Sidebar: device hub (ports `Sidebar.svelte`, `DeviceList.svelte`,
//! `WirelessPanel.svelte`, `FileDropCard.svelte`).

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle};
use gpui_kit::component::input::Input;
use gpui_kit::component::separator::Separator;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Sizable as _, Size as ComponentSize};
use gpui_kit::*;
use openscrcpy_core::models::is_wireless_serial;

use crate::app::{
    AppView, SidebarTab, device_groups, format_device_label, unique_unconnected_mdns,
};
use crate::theme::Tokens;
use crate::widgets::{
    caption_text, card, inline_error, inset, label_text, modal_title, panel, status_tag,
};

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut column = div().flex().flex_col().gap_4().w_full();

    // ── Device hub card ─────────────────────────────────────────────────
    let mut hub = card(t).gap_3();
    let hub_title = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        .flex_none()
        .child(
            Icon::new(IconName::Smartphone)
                .size(px(14.))
                .text_color(t.text_muted),
        )
        .child(
            div()
                .text_size(px(13.))
                .line_height(px(16.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(t.text_muted)
                .child(view.tr("sidebar.deviceHub")),
        );
    let hub_actions = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_2()
        // Cancels the compact ghost button's inline padding so the actions
        // line up with the card content edge when the header wraps, and their
        // label ends flush with the content edge on wide layouts.
        .ms(px(-6.), cx)
        .child(
            Button::new("sidebar-kill-adb")
                .ghost()
                .compact()
                .icon(Icon::new(IconName::Zap))
                .label(view.tr("sidebar.killAdb"))
                .tooltip(view.tr("sidebar.killAdbTitle"))
                .on_click(cx.listener(|this, _, _, cx| this.kill_adb(cx))),
        )
        .child(
            Button::new("sidebar-refresh")
                .ghost()
                .compact()
                .icon(Icon::new(IconName::RefreshCw))
                .label(if view.is_refreshing {
                    view.tr("sidebar.syncing")
                } else {
                    view.tr("sidebar.refresh")
                })
                .disabled(view.is_refreshing)
                .on_click(cx.listener(|this, _, _, cx| {
                    this.refresh_devices(cx, true, false);
                })),
        );
    let hub_header = div()
        .flex_row_dir(cx)
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap_2()
        .pb_2()
        .border_b_1()
        .border_color(t.border_base)
        .child(hub_title)
        .child(hub_actions);
    hub = hub.child(hub_header);

    // Device list.
    if view.devices.is_empty() {
        hub = hub.child(
            Empty::new().flex_none().p_4().header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .child(Icon::new(IconName::Smartphone)),
                    )
                    .title(EmptyTitle::new().child(view.tr("sidebar.noDevicesDetected"))),
            ),
        );
    } else {
        let groups = device_groups(
            &view.devices,
            &view.device_friendly_names,
            &view.device_models,
        );
        let mut list = div()
            .id("device-list")
            .max_h(px(220.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_2()
            .pe(px(4.), cx);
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

            let mut row = panel(t).p_2().gap_2().flex_row_dir(cx).items_center();
            if is_selected {
                row = row.border_color(t.primary);
            }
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
                .focus(|style| style.border_color(t.primary))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space") {
                        cx.stop_propagation();
                        this.set_active_device(primary_for_key.clone(), cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_active_device(primary_for_click.clone(), cx);
                }));

            let icon_box = inset(t)
                .p(px(6.))
                .flex_none()
                .flex_row_dir(cx)
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::Smartphone)
                        .size(px(14.))
                        .text_color(if is_selected { t.primary } else { t.text_muted }),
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
                        .gap_1()
                        .child(div().size(px(8.)).rounded(px(9999.)).bg(if is_running {
                            t.status_ok
                        } else {
                            t.border_strong
                        }))
                        .child(status_tag(
                            if is_running {
                                view.tr("sidebar.live")
                            } else {
                                view.tr("sidebar.ready")
                            },
                            if is_running {
                                TagVariant::Success
                            } else {
                                TagVariant::Secondary
                            },
                        )),
                );
            let mut chips = div()
                .id(ElementId::Name(format!("transports-{index}").into()))
                .flex_row_dir(cx)
                .items_center()
                .gap_2();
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
                                t.primary
                            } else {
                                t.text_muted
                            }),
                        )
                        .px_2()
                        .py(px(2.))
                        .min_h(px(24.))
                        .rounded(px(4.))
                        .border_1()
                        .border_color(if selected_transport {
                            t.primary
                        } else {
                            t.border_base
                        })
                        .text_size(px(10.))
                        .line_height(px(13.))
                        .text_color(if selected_transport {
                            t.primary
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
                        .line_height(px(16.))
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(t.text_base)
                        .overflow_hidden()
                        .whitespace_nowrap()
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
                        .gap_1()
                        .flex_none()
                        .child(Icon::new(icon).size(px(12.)).text_color(color))
                        .child(
                            div()
                                .text_size(px(10.))
                                .line_height(px(12.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(color)
                                .child(format!("{}%", battery.percent)),
                        ),
                );
            }

            let mut right = div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(name_row)
                .child(meta);

            if let Some(usb) = usb_id
                && !has_wireless
            {
                let device_for_switch = usb.clone();
                right = right.child(
                    Button::new(ElementId::Name(format!("goto-wireless-{}", usb).into()))
                        .secondary()
                        .compact()
                        .w_full()
                        .mt_1()
                        .icon(Icon::new(IconName::Wifi))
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
                );
            }

            row = row.child(icon_box).child(right);
            list = list.child(row);
        }
        hub = hub.child(list);
    }

    // Unavailable devices.
    if !view.unavailable_devices.is_empty() {
        let mut unavailable = panel(t)
            .id("unavailable-devices")
            .test_support()
            .p_2()
            .gap_1()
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
                            .size(px(12.))
                            .text_color(t.status_warn),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(11.))
                            .text_color(t.text_secondary)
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
                    )),
            );
            if device.state == "no permissions" {
                unavailable =
                    unavailable.child(caption_text(view.tr("sidebar.deviceNoPermissionsHint"), t));
            }
        }
        hub = hub.child(unavailable);
    }

    // Sidebar tabs: USB / Wireless.
    let selected_tab = match view.sidebar_tab {
        SidebarTab::Usb => 0,
        SidebarTab::Wireless => 1,
    };
    hub = hub.child(
        TabBar::new("sidebar-tabs")
            .pill()
            .selected_index(selected_tab)
            .children([
                Tab::new().label(view.tr("sidebar.usb")),
                Tab::new().label(view.tr("sidebar.wireless")),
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
            hub = hub.child(
                panel(t)
                    .p_3()
                    .gap_1()
                    .child(
                        div()
                            .flex_row_dir(cx)
                            .items_center()
                            .gap_2()
                            .child(div().size(px(8.)).rounded(px(9999.)).bg(t.border_strong))
                            .child(label_text(view.tr("sidebar.usbSetupTip"), t)),
                    )
                    .child(caption_text(
                        format!(
                            "{} {} {} {} {}",
                            view.tr("sidebar.usbSetupTipTextBefore"),
                            view.tr("sidebar.usbSetupTipDeveloperOptions"),
                            view.tr("sidebar.usbSetupTipAnd"),
                            view.tr("sidebar.usbSetupTipUsbDebugging"),
                            view.tr("sidebar.usbSetupTipTextAfter"),
                        ),
                        t,
                    )),
            );
        }
        SidebarTab::Wireless => {
            hub = hub.child(render_wireless(view, t, cx));
        }
    }

    column = column.child(hub);

    // ── File drop card ──────────────────────────────────────────────────
    // Drops are accepted on the whole window (root.rs); the card and its
    // keyboard-reachable button both open the file picker while a device is
    // selected. Without a device the card stays inert instead of looking
    // clickable but doing nothing.
    let mut drop_card = panel(t)
        .p_4()
        .gap_2()
        .items_center()
        .border_dashed()
        .id("file-drop-card")
        .test_support()
        .role(Role::Group)
        .aria_label(view.tr("sidebar.flashPushFiles"))
        .child(
            inset(t)
                .p_2()
                .rounded(px(9999.))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    Icon::new(IconName::CloudUpload)
                        .size(px(22.))
                        .text_color(t.text_muted),
                ),
        )
        .child(label_text(view.tr("sidebar.flashPushFiles"), t))
        .child(caption_text(view.tr("sidebar.flashPushSubtitle"), t))
        .child(
            Button::new("sidebar-browse-files")
                .secondary()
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
            .focus(|style| style.border_color(t.primary))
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

fn render_wireless(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_3().pt_2();

    section = section.child(
        panel(t)
            .p_3()
            .gap_1()
            .child(
                div()
                    .flex_row_dir(cx)
                    .items_center()
                    .gap_2()
                    .child(div().size(px(8.)).rounded(px(9999.)).bg(t.border_strong))
                    .child(label_text(view.tr("sidebar.wirelessSetupTip"), t)),
            )
            .child(caption_text(
                format!(
                    "{} {} {} {} {}",
                    view.tr("sidebar.wirelessSetupTipTextBefore"),
                    view.tr("sidebar.wirelessSetupTipSameWifi"),
                    view.tr("sidebar.wirelessSetupTipAnd"),
                    view.tr("sidebar.wirelessSetupTipWirelessDebugging"),
                    view.tr("sidebar.wirelessSetupTipTextAfter"),
                ),
                t,
            )),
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
                    Input::new(&view.connect_ip_input)
                        .id("sidebar-connect-ip")
                        .aria_label(view.tr("sidebar.ipConnect")),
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
        for (index, dev) in unconnected.into_iter().enumerate() {
            let name = format_mdns_name(&dev.name);
            let label = format!(
                "{} ({}) — {}",
                dev.address,
                name,
                view.tr("sidebar.startPairing")
            );
            let device_owned = dev.clone();
            discovered = discovered.child(
                Button::new(("mdns-pair", index))
                    .secondary()
                    .label(label)
                    .disabled(view.connecting || view.is_refreshing)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.open_pairing(device_owned.clone(), cx);
                    })),
            );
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
                .child(label_text(view.tr("sidebar.recentDevices"), t))
                .child(
                    Button::new("sidebar-clear-history")
                        .ghost()
                        .label(view.tr("sidebar.clear"))
                        .on_click(cx.listener(|this, _, _, cx| this.clear_history(cx))),
                ),
        );
        history = history.child(Separator::horizontal().color(t.border_base));
        for (index, ip) in view.history_devices.iter().enumerate() {
            let ip_owned = ip.clone();
            history = history.child(
                Button::new(("history-device", index))
                    .secondary()
                    .icon(Icon::new(IconName::Wifi))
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
    // Each field gets its own full-width row with a caption label above it,
    // so localized placeholders like "Código de Pareamento" are never clipped
    // by the narrow sidebar column.
    pair = pair.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption_text(view.tr("sidebar.ipPortPlaceholder"), t))
            .child(
                Input::new(&view.pair_ip_input)
                    .id("sidebar-pair-ip")
                    .aria_label(view.tr("sidebar.ipPortPlaceholder")),
            ),
    );
    pair = pair.child(
        div()
            .flex()
            .flex_col()
            .gap_1()
            .child(caption_text(view.tr("sidebar.pairingCodePlaceholder"), t))
            .child(
                Input::new(&view.pair_code_input)
                    .id("sidebar-pair-code")
                    .aria_label(view.tr("sidebar.pairingCodePlaceholder")),
            ),
    );
    pair = pair.child(
        Button::new("sidebar-pair-btn")
            .primary()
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
        .child(label_text(label, t))
        .child(Separator::horizontal().color(t.border_base))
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
    let mut body = div().flex().flex_col().gap_2();
    body = body.child(modal_title(title, t));
    body = body.child(caption_text(
        format!("{} ({})", target.address, format_mdns_name(&target.name)),
        t,
    ));
    if is_pairing_modal {
        body = body.child(label_text(view.tr("sidebar.pairingCodePlaceholder"), t));
        body = body.child(
            Input::new(&view.modal_code_input)
                .id("sidebar-modal-code")
                .aria_label(view.tr("sidebar.pairingCodePlaceholder")),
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
                .border_color(t.border_base)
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
