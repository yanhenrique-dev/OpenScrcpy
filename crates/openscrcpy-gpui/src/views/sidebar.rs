//! Sidebar: device hub, wireless pairing/history and file drop.

use gpui_kit::assets::IconName;
use gpui_kit::base::LogicalStyledExt as _;
use gpui_kit::component::Disableable as _;
use gpui_kit::component::Icon;
use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::empty::{Empty, EmptyHeader, EmptyMedia, EmptyMediaVariant, EmptyTitle};
use gpui_kit::component::input::Input;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::tab::{Tab, TabBar};
use gpui_kit::component::tag::TagVariant;
use gpui_kit::component::{Selectable as _, Sizable as _, Size as ComponentSize};
use gpui_kit::*;
use openscrcpy_core::models::is_wireless_serial;

use crate::app::{
    AppView, SidebarTab, connect_target, device_groups, format_device_label,
    unique_unconnected_mdns,
};
use crate::theme::Tokens;
use crate::widgets::{
    caption_text, card, inline_error, join_fragments, label_text, modal_title, panel, status_tag,
};

pub fn render(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut column = div().flex().flex_col().gap_3().w_full();

    // ── Device hub card ─────────────────────────────────────────────────
    let mut hub = card(t).p_3().gap_2();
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
                .child(crate::widgets::accessible_text(
                    view.tr("sidebar.deviceHub"),
                )),
        );
    let refresh_label = if view.is_refreshing {
        view.tr("sidebar.syncing")
    } else {
        view.tr("sidebar.refresh")
    };
    let hub_actions = div()
        .flex_row_dir(cx)
        .items_center()
        .gap_1()
        .flex_none()
        .child(
            Button::new("sidebar-kill-adb")
                .ghost()
                .compact()
                .icon(IconName::Zap)
                .tooltip(view.tr("sidebar.killAdbTitle"))
                .accessibility_label(view.tr("sidebar.killAdb"))
                .on_click(cx.listener(|this, _, _, cx| this.kill_adb(cx))),
        )
        .child(
            Button::new("sidebar-refresh")
                .ghost()
                .compact()
                .icon(IconName::RefreshCw)
                .tooltip(refresh_label.clone())
                .accessibility_label(refresh_label)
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
            Empty::new().flex_none().p_3().header(
                EmptyHeader::new()
                    .media(
                        EmptyMedia::new()
                            .with_variant(EmptyMediaVariant::Icon)
                            .child(Icon::new(IconName::Smartphone)),
                    )
                    .title(EmptyTitle::new().child(crate::widgets::accessible_text(
                        view.tr("sidebar.noDevicesDetected"),
                    ))),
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
            let is_selected = !view.active_device.is_empty() && ids.contains(&view.active_device);
            let usb_id = ids.iter().find(|id| !is_wireless_serial(id)).cloned();
            let has_wireless = ids.iter().any(|id| is_wireless_serial(id));
            let switching = view
                .wireless_switching
                .as_ref()
                .is_some_and(|switching| ids.contains(switching));
            let is_running = ids.iter().any(|id| view.running_devices.contains(id));

            let mut row = panel(t).p_2().gap_1();
            if is_selected {
                row = row.border_color(t.primary);
            }
            let primary_for_click = primary.clone();
            let primary_for_key = primary.clone();
            let row_label = if is_running {
                format!("{} — {}", name, view.tr("sidebar.live"))
            } else {
                name.clone()
            };
            let mut row = row
                .id(("device-select", index))
                .test_support()
                .role(Role::ListBoxOption)
                .aria_label(row_label)
                .aria_selected(is_selected)
                .cursor_pointer()
                .focusable()
                .tab_stop(true)
                .focus(|style| style.border_color(t.text_base).bg(t.bg_input))
                .on_key_down(cx.listener(move |this, event: &KeyDownEvent, _, cx| {
                    if matches!(event.keystroke.key.as_str(), "enter" | "space")
                        && !event.keystroke.modifiers.modified()
                    {
                        cx.stop_propagation();
                        this.select_device(primary_for_key.clone(), cx);
                    }
                }))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.select_device(primary_for_click.clone(), cx);
                }));

            let ids_for_click = ids.clone();
            let mut chip_group =
                ButtonGroup::new(ElementId::Name(format!("transports-{index}").into()))
                    .small()
                    .compact()
                    .outline()
                    .on_click(cx.listener(move |this, selected: &Vec<usize>, _, cx| {
                        cx.stop_propagation();
                        if let Some(id) = selected
                            .first()
                            .and_then(|&ix| ids_for_click.get(ix))
                            .cloned()
                        {
                            this.select_device(id, cx);
                        }
                    }));
            for id in &ids {
                let selected_transport = view.active_device == *id;
                let wireless = is_wireless_serial(id);
                let label = if wireless {
                    view.tr("sidebar.wifi")
                } else {
                    view.tr("sidebar.usb")
                };
                let aria = format!("{label}: {id}");
                let mut chip = Button::new(ElementId::Name(format!("transport-{}", id).into()))
                    .label(label)
                    .accessibility_label(aria)
                    .icon(if wireless {
                        IconName::Wifi
                    } else {
                        IconName::Usb
                    })
                    .selected(selected_transport);
                if selected_transport {
                    chip = chip.primary();
                }
                chip_group = chip_group.child(chip);
            }
            let mut chips = div()
                .id(ElementId::Name(format!("transports-group-{index}").into()))
                .flex_row_dir(cx)
                .items_center()
                .on_key_down(cx.listener(|_, _, _, cx| cx.stop_propagation()));
            if ids.len() > 1 {
                chips = chips
                    .role(Role::Group)
                    .aria_label(view.tr("sidebar.transport"));
            }
            chips = chips.child(chip_group);
            let mut meta_info = div()
                .flex_row_dir(cx)
                .items_center()
                .flex_wrap()
                .gap_2()
                .flex_1()
                .min_w_0()
                .child(chips);
            if let Some(android) = ids.iter().find_map(|id| {
                view.device_capabilities
                    .get(id)
                    .and_then(|caps| caps.short_android_label())
            }) {
                meta_info = meta_info.child(caption_text(android, t));
            }
            let mut meta = div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .w_full()
                .child(meta_info);
            if let Some(usb) = usb_id.clone().filter(|_| !has_wireless) {
                let device_for_switch = usb.clone();
                let label = if switching {
                    view.tr("sidebar.switching")
                } else {
                    view.tr("sidebar.gotoWireless")
                };
                meta = meta.child(
                    div()
                        .id(ElementId::Name(
                            format!("goto-wireless-wrap-{}", usb).into(),
                        ))
                        .on_key_down(cx.listener(|_, _, _, cx| cx.stop_propagation()))
                        .child(
                            Button::new(ElementId::Name(format!("goto-wireless-{}", usb).into()))
                                .small()
                                .flex_none()
                                .icon(IconName::Wifi)
                                .tooltip(label.clone())
                                .accessibility_label(label)
                                .disabled(view.wireless_switching.is_some())
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.goto_wireless(device_for_switch.clone(), cx);
                                })),
                        ),
                );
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
                        .truncate()
                        .child(crate::widgets::accessible_text(name.clone())),
                );
            if is_running {
                name_row = name_row.child(status_tag(view.tr("sidebar.live"), TagVariant::Success));
            }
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
                                .child(crate::widgets::accessible_text(format!(
                                    "{}%",
                                    battery.percent
                                ))),
                        ),
                );
            }

            let right = div()
                .flex()
                .flex_col()
                .gap_1()
                .flex_1()
                .min_w_0()
                .child(name_row)
                .child(meta);

            row = row.child(right);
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
                            .truncate()
                            .child(crate::widgets::accessible_text(label)),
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
    let usb_tab_label = view.tr("sidebar.usb");
    let wireless_tab_label = view.tr("sidebar.wireless");
    hub = hub.child(
        TabBar::new("sidebar-tabs")
            .pill()
            .selected_index(selected_tab)
            .children([
                Tab::new()
                    .label(usb_tab_label.clone())
                    .aria_label(usb_tab_label),
                Tab::new()
                    .label(wireless_tab_label.clone())
                    .aria_label(wireless_tab_label),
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
                    .p_2()
                    .gap(px(2.))
                    .child(label_text(view.tr("sidebar.usbSetupTip"), t))
                    .child(
                        caption_text(
                            join_fragments(&[
                                view.tr("sidebar.usbSetupTipTextBefore"),
                                view.tr("sidebar.usbSetupTipDeveloperOptions"),
                                view.tr("sidebar.usbSetupTipAnd"),
                                view.tr("sidebar.usbSetupTipUsbDebugging"),
                                view.tr("sidebar.usbSetupTipTextAfter"),
                            ]),
                            t,
                        )
                        .w_full()
                        .min_w_0(),
                    ),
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
        .p_3()
        .gap_2()
        .border_dashed()
        .id("file-drop-card")
        .test_support()
        .role(Role::Group)
        .aria_label(view.tr("sidebar.flashPushFiles"))
        .child(
            div()
                .flex_row_dir(cx)
                .items_center()
                .gap_2()
                .child(
                    Icon::new(IconName::CloudUpload)
                        .size(px(18.))
                        .text_color(t.text_muted),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(2.))
                        .flex_1()
                        .min_w_0()
                        .child(label_text(view.tr("sidebar.flashPushFiles"), t))
                        .child(caption_text(view.tr("sidebar.flashPushSubtitle"), t)),
                ),
        )
        .child(
            Button::new("sidebar-browse-files")
                .compact()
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
            .hover(|style| style.border_color(t.primary))
            .on_click(cx.listener(|this, _, _, cx| this.browse_files(cx)));
    }
    column = column.child(drop_card);
    column
}

fn render_wireless(view: &AppView, t: &Tokens, cx: &mut Context<AppView>) -> Div {
    let mut section = div().flex().flex_col().gap_2().pt_1();

    section = section.child(
        panel(t)
            .p_2()
            .gap(px(2.))
            .child(label_text(view.tr("sidebar.wirelessSetupTip"), t))
            .child(
                caption_text(
                    join_fragments(&[
                        view.tr("sidebar.wirelessSetupTipTextBefore"),
                        view.tr("sidebar.wirelessSetupTipSameWifi"),
                        view.tr("sidebar.wirelessSetupTipAnd"),
                        view.tr("sidebar.wirelessSetupTipWirelessDebugging"),
                        view.tr("sidebar.wirelessSetupTipTextAfter"),
                    ]),
                    t,
                )
                .w_full()
                .min_w_0(),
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
                    Input::new(&view.connect_ip_input)
                        .id("sidebar-connect-ip")
                        .aria_label(view.tr("sidebar.ipConnect")),
                ),
            )
            .child({
                let raw = view.connect_ip_input.read(cx).value().trim().to_string();
                let target = connect_target(&raw);
                let can_connect =
                    !raw.is_empty() && openscrcpy_core::validate::adb_address(&target).is_ok();
                Button::new("sidebar-connect-btn")
                    .label(view.tr("sidebar.connect"))
                    .loading(view.connecting)
                    .disabled(view.connecting || !can_connect)
                    .on_click(cx.listener(|this, _, _, cx| {
                        let ip = this.connect_ip_input.read(cx).value().trim().to_string();
                        this.connect_device(ip, cx);
                    }))
            }),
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
                    .label(label.clone())
                    .accessibility_label(label)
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
                        .small()
                        .compact()
                        .label(view.tr("sidebar.clear"))
                        .accessibility_label(view.tr("sidebar.clear"))
                        .on_click(cx.listener(|this, _, _, cx| this.clear_history(cx))),
                ),
        );
        for (index, ip) in view.history_devices.iter().enumerate() {
            let ip_owned = ip.clone();
            history = history.child(
                Button::new(("history-device", index))
                    .icon(IconName::Wifi)
                    .label(ip.clone())
                    .accessibility_label(format!("{} {}", ip, view.tr("sidebar.connect")))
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
        Input::new(&view.pair_ip_input)
            .id("sidebar-pair-ip")
            .aria_label(view.tr("sidebar.ipPortPlaceholder")),
    );
    pair = pair.child(
        Input::new(&view.pair_code_input)
            .id("sidebar-pair-code")
            .aria_label(view.tr("sidebar.pairingCodePlaceholder")),
    );
    pair = pair.child({
        let ip = view.pair_ip_input.read(cx).value().trim().to_string();
        let code = view.pair_code_input.read(cx).value().trim().to_string();
        let pair_ready = openscrcpy_core::validate::adb_address(&ip).is_ok()
            && openscrcpy_core::validate::pairing_code(&code).is_ok();
        Button::new("sidebar-pair-btn")
            .primary()
            .label(if view.pairing {
                view.tr("sidebar.synchronizing")
            } else {
                view.tr("sidebar.startPairing")
            })
            .loading(view.pairing)
            .disabled(view.pairing || view.is_refreshing || !pair_ready)
            .on_click(cx.listener(|this, _, _, cx| {
                let ip = this.pair_ip_input.read(cx).value().trim().to_string();
                let code = this.pair_code_input.read(cx).value().trim().to_string();
                this.pair_device(ip, code, cx);
            }))
    });
    if let Some(error) = &view.pair_error {
        pair = pair.child(inline_error("pair-error", error.clone(), t));
    }
    section = section.child(pair);
    section
}

fn wireless_section_header(label: impl Into<SharedString>, t: &Tokens) -> Div {
    div()
        .pb(px(4.))
        .border_b_1()
        .border_color(t.border_base)
        .child(label_text(label, t))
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
        if let Some(message) = view.modal_code_error_message.as_ref() {
            body = body.child(inline_error("pair-modal-error", message.clone(), t));
        } else if view.modal_code_error {
            body = body.child(inline_error(
                "pair-modal-error",
                view.tr("sidebar.pairModalError"),
                t,
            ));
        }
        let close = cx.listener(|this, _, _, cx| this.close_pairing_modal(cx));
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
                        .label(view.tr("common.cancel"))
                        .disabled(view.modal_submitting)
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
                                || openscrcpy_core::validate::pairing_code(
                                    view.modal_code_input.read(cx).value().trim(),
                                )
                                .is_err()
                                || openscrcpy_core::validate::adb_address(&target.address).is_err(),
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            let code = this.modal_code_input.read(cx).value().trim().to_string();
                            this.submit_pairing_modal(code, cx);
                            cx.notify();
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
                    .label(view.tr("common.cancel"))
                    .disabled(view.modal_submitting)
                    .on_click(cx.listener(|this, _, _, cx| this.close_pairing_modal(cx))),
            ),
        );
    }
    body
}
