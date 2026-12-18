//! Network, Dual-Stack DoH & Dynamic NIC Tuning View (1:1 port of NetworkView.tsx).

use egui::{Align, Layout, RichText, Ui, Vec2};

use crate::app::{QuasarApp, ToastKind, ViewId};
use crate::ui::format::fmt_kb_s;
use crate::ui::theme::{QuasarTheme, Tone};
use crate::ui::widgets::{
    badge, btn_danger, btn_ghost, btn_primary_sm, btn_sm, card_header, elevate_button, empty_state,
    eyebrow, glass_card, glass_well, help_tip, kbd_tag, legend_popover_button, notice, page_header,
    segmented, setting_row, toggle_switch,
};

fn bloat_tone(grade: &str) -> Tone {
    let g = grade.to_uppercase();
    if g.starts_with('A') || g == "CRISP" {
        Tone::Ok
    } else if g == "B" || g == "GOOD" {
        Tone::Info
    } else if g == "C" || g == "ELEVATED" {
        Tone::Warn
    } else if g == "D" || g == "F" {
        Tone::Danger
    } else {
        Tone::Neutral
    }
}

fn wifi_generation_badge(adapter: &str, media: &str, is_wifi: bool) -> String {
    let low = adapter.to_lowercase();
    if is_wifi || media.to_lowercase().contains("wi-fi") {
        if low.contains("wi-fi 7") || low.contains("be200") || low.contains("be202") {
            "Wi-Fi 7 Adapter Detected".into()
        } else if low.contains("wi-fi 6e")
            || low.contains("ax210")
            || low.contains("ax211")
            || low.contains("ax411")
            || low.contains("rz616")
        {
            "Wi-Fi 6E Adapter Detected".into()
        } else if low.contains("wi-fi 6")
            || low.contains("ax200")
            || low.contains("ax201")
            || low.contains("ax1650")
        {
            "Wi-Fi 6 Adapter Detected".into()
        } else {
            "Wi-Fi Adapter Detected".into()
        }
    } else if !adapter.is_empty() {
        format!(
            "{} Adapter Detected",
            if media.is_empty() { "Ethernet" } else { media }
        )
    } else {
        "Detecting Adapter...".into()
    }
}

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    if !app.network_ui.loaded_once {
        app.network_ui.loaded_once = true;
        app.refresh_network();
    }

    let elevated = app.privilege.is_elevated;
    let net = app.snap.network.clone();
    let tcp = app.tcp_stack.clone();
    let nic = app.nic_advanced.clone();

    let mut guide_open = app.active_view_legend == Some(ViewId::Network);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · Network & Latency Stack",
        "Network, Dual-Stack DoH & Dynamic NIC Tuning",
        "Live DNS latency racing with dual-stack IPv4 + IPv6 Encrypted DoH, canonical Windows 11 TCP/BBR2 controls, adapter-aware Wi-Fi/Ethernet properties, and DSCP QoS.",
        |ui| {
            let items = [
                (theme.accent, "TCP BBR2", "Modern congestion control that estimates real link bandwidth to cut lag spikes and keep downloads fast."),
                (theme.ok, "ECN (Explicit Congestion)", "Lets routers gently warn your PC about crowding before packets get dropped and retried."),
                (theme.info, "RSS (Receive Side Scaling)", "Spreads incoming network packet work across multiple CPU cores instead of piling onto core 0."),
                (theme.warn, "Network Throttling Index", "Windows' built-in cap limiting background network packets during media playback. Disabling it removes that cap."),
                (theme.violet, "DSCP QoS (EF 46 / AF41 34)", "Stamps priority tags onto voice/game traffic so compatible routers put those packets ahead of downloads."),
                (theme.ok, "DoH (DNS-over-HTTPS)", "Encrypts your website lookups so ISPs or public Wi-Fi cannot snoop on or tamper with them."),
                (theme.info, "Bufferbloat & Jitter Grade", "Jitter = how much ping bounces around. Grade A/Crisp means steady ping even under load; C–F means queues are delaying packets."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "network_guide", "Network & Latency Guide", &items);
            if btn_sm(ui, theme, "Refresh Stack").clicked() {
                app.refresh_network();
            }
            if ui
                .add_enabled_ui(!app.is_busy("flush_dns"), |ui| btn_sm(ui, theme, "Flush DNS"))
                .inner
                .clicked()
            {
                app.flush_dns_cache();
            }
            if !elevated && elevate_button(ui, theme, "Elevate Now (UAC)").clicked() {
                app.request_elevation();
            }
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Network);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Network) {
        app.active_view_legend = None;
    }

    // 1) 4 KPI Cards
    ui.columns(4, |cols| {
        // Throughput
        glass_card(&mut cols[0], theme, 12, |ui| {
            eyebrow(ui, theme, "Live Throughput");
            ui.label(RichText::new(format!("↓ {}", fmt_kb_s(net.rx_kb_s))).size(17.0).monospace().strong().color(theme.fg));
            ui.label(RichText::new(format!("↑ {}", fmt_kb_s(net.tx_kb_s))).size(13.0).monospace().color(theme.fg_muted));
            let ad = nic
                .as_ref()
                .map(|n| n.adapter_name.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| {
                    if net.active_adapter.is_empty() {
                        "Detecting adapter...".into()
                    } else {
                        net.active_adapter.clone()
                    }
                });
            let spd = if net.link_speed_mbps > 0 {
                format!(" · {} Mbps", net.link_speed_mbps)
            } else {
                String::new()
            };
            ui.label(RichText::new(format!("{ad}{spd}")).size(10.5).color(theme.fg_subtle));
        });

        // Latency & Bufferbloat
        glass_card(&mut cols[1], theme, 12, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "Latency & Bufferbloat");
                help_tip(
                    ui,
                    theme,
                    "Ping measures round-trip delay in ms. Jitter measures how much ping fluctuates. Grade A/Crisp = responsive and steady.",
                );
            });
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(
                        net.ping_ms
                            .map(|p| format!("{p:.1} ms"))
                            .unwrap_or_else(|| "Probe Off".into()),
                    )
                    .size(18.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
                );
                let g = if net.bufferbloat_grade.is_empty() { "-" } else { &net.bufferbloat_grade };
                badge(ui, theme, &format!("Grade {g}"), bloat_tone(&net.bufferbloat_grade), false);
            });
            ui.label(
                RichText::new(format!(
                    "Jitter: {}",
                    net.jitter_ms.map(|j| format!("{j:.1} ms")).unwrap_or_else(|| "-".into())
                ))
                .size(11.0)
                .monospace()
                .color(theme.fg_muted),
            );
        });

        // Active TCP Sockets
        glass_card(&mut cols[2], theme, 12, |ui| {
            eyebrow(ui, theme, "Active TCP Sockets");
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("{}", net.established_sockets)).size(18.0).monospace().strong().color(theme.fg));
                ui.label(RichText::new(format!("estab / {} total", net.total_tcp_sockets)).size(11.0).color(theme.fg_muted));
            });
            ui.label(
                RichText::new(format!("Errors: {} RX/TX", net.rx_errors + net.tx_errors))
                    .size(11.0)
                    .monospace()
                    .color(theme.fg_subtle),
            );
        });

        // Stack & Dual-Stack DoH
        glass_card(&mut cols[3], theme, 12, |ui| {
            eyebrow(ui, theme, "Stack & Dual-Stack DoH");
            let cc = tcp
                .as_ref()
                .map(|t| t.congestion_provider.to_uppercase())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "CUBIC".into());
            let ecn = tcp
                .as_ref()
                .map(|t| t.ecn.clone())
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "Off".into());
            ui.horizontal_wrapped(|ui| {
                badge(ui, theme, &cc, Tone::Accent, false);
                badge(
                    ui,
                    theme,
                    &format!("ECN {ecn}"),
                    if ecn.eq_ignore_ascii_case("enabled") { Tone::Ok } else { Tone::Neutral },
                    false,
                );
                let (doh_lbl, doh_tone) = match nic.as_ref() {
                    Some(n) if n.doh_enabled && n.doh_ipv6_enabled => ("DoH IPv4 + IPv6", Tone::Ok),
                    Some(n) if n.doh_enabled => ("DoH IPv4", Tone::Ok),
                    Some(n) if n.doh_ipv6_enabled => ("DoH IPv6", Tone::Info),
                    _ => ("Plain DNS", Tone::Warn),
                };
                badge(ui, theme, doh_lbl, doh_tone, true);
            });
            let dns_list = nic
                .as_ref()
                .map(|n| n.active_dns_servers.join(", "))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| "DHCP Automatic".into());
            ui.label(RichText::new(format!("DNS: {dns_list}")).size(10.5).monospace().color(theme.fg_subtle));
        });
    });

    ui.add_space(14.0);

    // 2) Live Multi-Provider DNS Benchmark & Dual-Stack DoH
    glass_card(ui, theme, 14, |ui| {
        let dns_busy = app.is_busy("dns_bench");
        card_header(
            ui,
            theme,
            None,
            "Live Multi-Provider DNS Speed Benchmark & Dual-Stack DoH",
            Some("Races live resolvers and applies native Windows 11 IPv4 + IPv6 DNS-over-HTTPS by numeric InterfaceIndex."),
            |ui| {
                if ui
                    .add_enabled_ui(!dns_busy, |ui| {
                        btn_primary_sm(ui, theme, if dns_busy { "Racing..." } else { "Run Live DNS Race" })
                    })
                    .inner
                    .clicked()
                {
                    app.benchmark_dns();
                }
                if ui
                    .add_enabled_ui(!app.is_busy("dns-dhcp"), |ui| btn_sm(ui, theme, "Revert DHCP"))
                    .inner
                    .clicked()
                {
                    app.set_dns_doh("dhcp");
                }
                if !elevated && elevate_button(ui, theme, "Elevate").clicked() {
                    app.request_elevation();
                }
            },
        );

        if app.dns_results.is_empty() {
            empty_state(
                ui,
                theme,
                "Ready to Benchmark Resolvers",
                "Run a live DNS race across Cloudflare (1.1.1.1), Quad9 (9.9.9.9), Google (8.8.8.8), AdGuard, and your current DNS to find the lowest-latency dual-stack encrypted DoH provider.",
                |ui| {
                    if ui
                        .add_enabled_ui(!dns_busy, |ui| btn_primary_sm(ui, theme, "Run Live DNS Race"))
                        .inner
                        .clicked()
                    {
                        app.benchmark_dns();
                    }
                },
            );
        } else {
            let mut rows = app.dns_results.clone();
            rows.sort_by(|a, b| {
                a.median_ms
                    .unwrap_or(9999.0)
                    .total_cmp(&b.median_ms.unwrap_or(9999.0))
            });
            let fastest_id = rows
                .iter()
                .find(|r| r.median_ms.is_some())
                .map(|r| r.id.clone());
            let mut apply_id: Option<String> = None;

            egui::Grid::new("dns_race_grid")
                .num_columns(6)
                .striped(true)
                .spacing(Vec2::new(14.0, 7.0))
                .show(ui, |ui| {
                    for hdr in ["Provider", "Resolvers", "Median", "Jitter", "Loss", "Action"] {
                        ui.label(RichText::new(hdr).size(11.0).strong().color(theme.fg_subtle));
                    }
                    ui.end_row();
                    for row in &rows {
                        let is_fast = fastest_id.as_deref() == Some(row.id.as_str());
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&row.name).size(12.0).strong().color(theme.fg));
                            if is_fast {
                                badge(ui, theme, "Fastest", Tone::Ok, true);
                            } else if row.recommended {
                                badge(ui, theme, "Recommended", Tone::Accent, false);
                            }
                        });
                        let res_s = if row.secondary_ip.is_empty() {
                            row.primary_ip.clone()
                        } else {
                            format!("{} / {}", row.primary_ip, row.secondary_ip)
                        };
                        ui.label(RichText::new(res_s).size(11.0).monospace().color(theme.fg_muted));
                        ui.label(
                            RichText::new(row.median_ms.map(|m| format!("{m:.1} ms")).unwrap_or_else(|| "Timeout".into()))
                                .size(11.5)
                                .monospace()
                                .strong()
                                .color(if is_fast { theme.ok } else { theme.fg }),
                        );
                        ui.label(
                            RichText::new(row.jitter_ms.map(|j| format!("{j:.1} ms")).unwrap_or_else(|| "-".into()))
                                .size(11.0)
                                .monospace()
                                .color(theme.fg_muted),
                        );
                        ui.label(RichText::new(format!("{:.0}%", row.loss_pct)).size(11.0).monospace().color(theme.fg_muted));
                        if row.id == "current" {
                            badge(ui, theme, "Active", Tone::Neutral, false);
                        } else {
                            let bk = format!("dns-{}", row.id);
                            let r = ui
                                .add_enabled_ui(!app.is_busy(&bk), |ui| {
                                    if is_fast {
                                        btn_primary_sm(ui, theme, "Apply Encrypted DoH")
                                    } else {
                                        btn_sm(ui, theme, "Apply Encrypted DoH")
                                    }
                                })
                                .inner;
                            if r.clicked() {
                                apply_id = Some(row.id.clone());
                            }
                        }
                        ui.end_row();
                    }
                });
            if let Some(id) = apply_id {
                app.set_dns_doh(&id);
            }
        }
    });

    ui.add_space(14.0);

    // 3) Windows 11 TCP Stack Controls
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Windows 11 TCP Stack Controls",
            Some("All TCP global and congestion settings are logged to the Decision Ledger and reversible to stock Windows defaults."),
            |ui| {
                if app.network_ui.confirm_reset {
                    if btn_danger(ui, theme, "Confirm Reset").clicked() {
                        app.network_ui.confirm_reset = false;
                        app.reset_tcp_defaults();
                    }
                    if btn_sm(ui, theme, "Cancel").clicked() {
                        app.network_ui.confirm_reset = false;
                    }
                } else if btn_danger(ui, theme, "Reset Windows TCP Defaults").clicked() {
                    app.network_ui.confirm_reset = true;
                }
                if !elevated && elevate_button(ui, theme, "Elevate").clicked() {
                    app.request_elevation();
                }
            },
        );

        let cc_raw = tcp.as_ref().map(|t| t.congestion_provider.to_lowercase()).unwrap_or_default();
        let cc_cur = if cc_raw.contains("bbr") {
            "bbr2"
        } else if cc_raw.contains("ctcp") {
            "ctcp"
        } else {
            "cubic"
        };
        setting_row(
            ui,
            theme,
            "TCP Congestion Control Provider",
            "BBR2 delivers lower tail latency and bufferbloat; Quasar automatically includes the Win11 loopback safety fix.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Controls how Windows paces uploads/downloads when a link fills up. CUBIC is stock Windows; BBR2 keeps ping lower and recovers faster on modern broadband.",
                );
            },
            |ui| {
                if let Some(next) = segmented(
                    ui,
                    theme,
                    cc_cur,
                    &[
                        ("cubic", "CUBIC"),
                        ("bbr2", "BBR2 (+ Loopback Fix)"),
                        ("ctcp", "CTCP"),
                    ],
                    !app.is_busy("tcp_cc"),
                ) {
                    app.set_congestion_provider(next);
                }
            },
        );

        let ecn_cur = if tcp
            .as_ref()
            .map(|t| t.ecn.eq_ignore_ascii_case("enabled"))
            .unwrap_or(false)
        {
            "enabled"
        } else {
            "disabled"
        };
        setting_row(
            ui,
            theme,
            "Explicit Congestion Notification (ECN)",
            "Signals router congestion before packet drops occur.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Allows routers to mark packets when busy instead of dropping them, reducing stutters and retransmits.",
                );
            },
            |ui| {
                if let Some(next) = segmented(
                    ui,
                    theme,
                    ecn_cur,
                    &[("enabled", "Enabled"), ("disabled", "Disabled")],
                    !app.is_busy("tcp-ecn"),
                ) {
                    app.set_tcp_option("ecn", next);
                }
            },
        );

        let at_raw = tcp.as_ref().map(|t| t.auto_tuning.to_lowercase()).unwrap_or_default();
        let at_cur = if at_raw.contains("disabled") {
            "disabled"
        } else if at_raw.contains("restricted") {
            "highlyrestricted"
        } else {
            "normal"
        };
        setting_row(
            ui,
            theme,
            "Receive Window Auto-Tuning",
            "Dynamically scales TCP receive buffers for high-bandwidth connections.",
            |_| {},
            |ui| {
                if let Some(next) = segmented(
                    ui,
                    theme,
                    at_cur,
                    &[
                        ("normal", "Normal"),
                        ("highlyrestricted", "Restricted"),
                        ("disabled", "Disabled"),
                    ],
                    !app.is_busy("tcp-autotuninglevel"),
                ) {
                    app.set_tcp_option("autotuninglevel", next);
                }
            },
        );

        let pace_raw = tcp.as_ref().map(|t| t.pacing.to_lowercase()).unwrap_or_default();
        let pace_cur = if pace_raw.contains("off") || pace_raw.contains("disabled") || pace_raw.is_empty() {
            "off"
        } else {
            "initialwindow"
        };
        setting_row(
            ui,
            theme,
            "TCP Packet Pacing",
            "Smooths micro-bursts across the initial congestion window.",
            |_| {},
            |ui| {
                if let Some(next) = segmented(
                    ui,
                    theme,
                    pace_cur,
                    &[("initialwindow", "Initial Window"), ("off", "Off")],
                    !app.is_busy("tcp-pacingprofile"),
                ) {
                    app.set_tcp_option("pacingprofile", next);
                }
            },
        );

        let mut throt_dis = tcp
            .as_ref()
            .and_then(|t| t.network_throttling_index)
            .map(|v| v == 0xFFFF_FFFF)
            .unwrap_or(false);
        setting_row(
            ui,
            theme,
            "Disable MMCSS Network Throttling",
            "Removes Windows multimedia packet cap (NetworkThrottlingIndex = 0xFFFFFFFF).",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Windows throttles non-multimedia background traffic whenever audio/video plays. Disabling this removes that artificial ceiling.",
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut throt_dis, !app.is_busy("tcp_throt")) {
                    app.set_network_throttling(throt_dis);
                }
            },
        );
    });

    ui.add_space(14.0);

    // 4) Dynamic NIC Hardware Properties
    glass_card(ui, theme, 14, |ui| {
        let (ad_name, if_idx, media, is_wifi, rss, props) = match nic.as_ref() {
            Some(n) => (
                n.adapter_name.clone(),
                n.interface_index,
                n.media_type.clone(),
                n.is_wifi,
                n.rss_enabled,
                n.properties.clone(),
            ),
            None => (String::new(), None, String::new(), false, None, Vec::new()),
        };
        let sub = if !ad_name.is_empty() {
            let idx_s = if_idx.map(|i| format!(" (IfIndex {i})")).unwrap_or_default();
            format!("Live driver properties queried from {ad_name}{idx_s}. Only supported settings are displayed.")
        } else {
            "Querying live active adapter advanced properties...".into()
        };
        let gen_badge = wifi_generation_badge(&ad_name, &media, is_wifi);
        card_header(
            ui,
            theme,
            None,
            "Dynamic NIC Hardware Properties",
            Some(&sub),
            |ui| {
                if !elevated && elevate_button(ui, theme, "Elevate").clicked() {
                    app.request_elevation();
                }
                if let Some(r) = rss {
                    badge(
                        ui,
                        theme,
                        if r { "RSS On" } else { "RSS Off" },
                        if r { Tone::Ok } else { Tone::Neutral },
                        false,
                    );
                }
                badge(
                    ui,
                    theme,
                    &gen_badge,
                    if is_wifi { Tone::Info } else { Tone::Accent },
                    true,
                );
            },
        );

        if props.is_empty() {
            notice(
                ui,
                theme,
                Tone::Neutral,
                "",
                &if !ad_name.is_empty() {
                    format!("No curated latency or throughput advanced properties were reported by {ad_name}.")
                } else {
                    "Discovering live adapter properties...".into()
                },
                |_| {},
            );
        } else {
            let mut change_prop: Option<(String, String)> = None;
            for prop in &props {
                let bk = format!("nic-{}", prop.registry_keyword);
                let busy = app.is_busy(&bk);
                let vals = &prop.valid_values;
                let cur_disp = if prop.current_display_value.is_empty() {
                    &prop.current_value
                } else {
                    &prop.current_display_value
                };
                setting_row(
                    ui,
                    theme,
                    &prop.display_name,
                    &prop.explanation,
                    |ui| kbd_tag(ui, theme, &prop.registry_keyword),
                    |ui| {
                        let is_bool = vals.len() == 2
                            && vals.iter().any(|v| matches!(v.to_lowercase().as_str(), "enabled" | "enable" | "on" | "true" | "1"))
                            && vals.iter().any(|v| matches!(v.to_lowercase().as_str(), "disabled" | "disable" | "off" | "false" | "0"));
                        if is_bool {
                            let on_v = vals.iter().find(|v| matches!(v.to_lowercase().as_str(), "enabled" | "enable" | "on" | "true" | "1")).unwrap();
                            let off_v = vals.iter().find(|v| matches!(v.to_lowercase().as_str(), "disabled" | "disable" | "off" | "false" | "0")).unwrap();
                            let mut checked = cur_disp.eq_ignore_ascii_case(on_v) || prop.current_value == "1";
                            if toggle_switch(ui, theme, &mut checked, !busy) {
                                change_prop = Some((
                                    prop.registry_keyword.clone(),
                                    if checked { on_v.clone() } else { off_v.clone() },
                                ));
                            }
                        } else if vals.len() >= 2 && vals.len() <= 3 && vals.iter().all(|v| v.len() <= 16) {
                            let cur_i = vals
                                .iter()
                                .position(|v| v.eq_ignore_ascii_case(cur_disp))
                                .unwrap_or(0);
                            let opts: Vec<(usize, &str)> = vals.iter().enumerate().map(|(i, s)| (i, s.as_str())).collect();
                            if let Some(next_i) = segmented(ui, theme, cur_i, &opts, !busy) {
                                change_prop = Some((prop.registry_keyword.clone(), vals[next_i].clone()));
                            }
                        } else if !vals.is_empty() {
                            egui::ComboBox::from_id_salt(("nic_prop", &prop.registry_keyword))
                                .selected_text(cur_disp)
                                .width(190.0)
                                .show_ui(ui, |ui| {
                                    for v in vals {
                                        if ui.selectable_label(v.eq_ignore_ascii_case(cur_disp), v).clicked() {
                                            change_prop = Some((prop.registry_keyword.clone(), v.clone()));
                                        }
                                    }
                                });
                        }
                    },
                );
            }
            if let Some((kw, val)) = change_prop {
                app.set_nic_property(&kw, &val);
            }
        }
    });

    ui.add_space(14.0);

    // 5) Bottom 2-Column Split: Per-App QoS DSCP Prioritizer | Active Process TCP Sockets
    ui.columns(2, |cols| {
        // Left: QoS DSCP
        glass_card(&mut cols[0], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Per-App QoS DSCP Prioritizer",
                Some("Tags voice/game/realtime packets with DSCP EF (46) or AF41 (34) via Windows Policy-Based QoS."),
                |ui| {
                    if !elevated && elevate_button(ui, theme, "Elevate").clicked() {
                        app.request_elevation();
                    }
                },
            );

            glass_well(ui, theme, 9, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut app.network_ui.qos_name)
                            .hint_text("Policy name (e.g. Quasar-Voice)")
                            .desired_width(155.0),
                    );
                    ui.add(
                        egui::TextEdit::singleline(&mut app.network_ui.qos_app)
                            .hint_text("App exe (e.g. discord.exe)")
                            .desired_width(145.0),
                    );
                    egui::ComboBox::from_id_salt("qos_dscp_sel")
                        .selected_text(if app.network_ui.qos_dscp == 46 { "46 EF" } else { "34 AF41" })
                        .width(80.0)
                        .show_ui(ui, |ui| {
                            ui.selectable_value(&mut app.network_ui.qos_dscp, 46, "46 EF");
                            ui.selectable_value(&mut app.network_ui.qos_dscp, 34, "34 AF41");
                        });
                    if ui
                        .add_enabled_ui(!app.is_busy("qos_add"), |ui| btn_primary_sm(ui, theme, "+ Add"))
                        .inner
                        .clicked()
                    {
                        let n = app.network_ui.qos_name.trim().to_string();
                        let a = app.network_ui.qos_app.trim().to_string();
                        if n.is_empty() || a.is_empty() {
                            app.push_toast(
                                ToastKind::Info,
                                "Policy name and app executable are required",
                                Some("Example: VoiceCall + discord.exe".into()),
                            );
                        } else {
                            let dscp = app.network_ui.qos_dscp;
                            app.network_ui.qos_name.clear();
                            app.network_ui.qos_app.clear();
                            app.add_qos_policy(&n, &a, dscp);
                        }
                    }
                });
            });

            ui.add_space(8.0);
            if app.qos_policies.is_empty() {
                notice(
                    ui,
                    theme,
                    Tone::Neutral,
                    "",
                    "No Windows QoS DSCP policies configured yet. Add an app above to prioritize its packets.",
                    |_| {},
                );
            } else {
                let mut remove_name: Option<String> = None;
                for pol in &app.qos_policies {
                    glass_well(ui, theme, 8, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&pol.name).size(12.0).strong().color(theme.fg));
                            ui.label(RichText::new(&pol.app_name).size(11.0).monospace().color(theme.fg_muted));
                            let tag = match pol.dscp_value {
                                46 => "DSCP 46 EF".into(),
                                34 => "DSCP 34 AF41".into(),
                                v => format!("DSCP {v}"),
                            };
                            badge(
                                ui,
                                theme,
                                &tag,
                                if pol.dscp_value == 46 { Tone::Accent } else { Tone::Info },
                                false,
                            );
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                let bk = format!("qos-del-{}", pol.name);
                                if ui
                                    .add_enabled_ui(!app.is_busy(&bk), |ui| btn_ghost(ui, theme, "Remove"))
                                    .inner
                                    .clicked()
                                {
                                    remove_name = Some(pol.name.clone());
                                }
                            });
                        });
                    });
                    ui.add_space(4.0);
                }
                if let Some(rn) = remove_name {
                    app.remove_qos_policy(&rn);
                }
            }
        });

        // Right: Active Process TCP Sockets
        glass_card(&mut cols[1], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Active Process TCP Sockets",
                Some("Top networked executables by socket count. Click Inspect to control its process."),
                |_| {},
            );
            if net.top_processes.is_empty() {
                empty_state(ui, theme, "No Active Process Sockets", "No open TCP connections detected.", |_| {});
            } else {
                let mut inspect_pid: Option<u32> = None;
                egui::Grid::new("net_procs_grid")
                    .num_columns(5)
                    .striped(true)
                    .spacing(Vec2::new(10.0, 6.0))
                    .show(ui, |ui| {
                        for h in ["Process", "Estab.", "Listen", "Total", ""] {
                            ui.label(RichText::new(h).size(11.0).strong().color(theme.fg_subtle));
                        }
                        ui.end_row();
                        for p in &net.top_processes {
                            ui.horizontal(|ui| {
                                ui.label(RichText::new(&p.name).size(12.0).strong().color(theme.fg));
                                ui.label(RichText::new(format!("PID {}", p.pid)).size(10.0).monospace().color(theme.fg_subtle));
                            });
                            ui.label(RichText::new(format!("{}", p.established)).size(11.5).monospace().color(theme.ok));
                            ui.label(RichText::new(format!("{}", p.listening)).size(11.5).monospace().color(theme.fg_muted));
                            ui.label(RichText::new(format!("{}", p.total_sockets)).size(11.5).monospace().strong().color(theme.fg));
                            if btn_ghost(ui, theme, "Inspect ↗").clicked() {
                                inspect_pid = Some(p.pid);
                            }
                            ui.end_row();
                        }
                    });
                if let Some(pid) = inspect_pid {
                    app.inspect_process(pid);
                }
            }
        });
    });
}
