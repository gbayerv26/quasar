//! Settings, Dark Obsidian Liquid Glass & Recovery View (1:1 port of SettingsView.tsx).

use egui::{Align, Color32, CornerRadius, Layout, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{QuasarApp, ToastKind, UpdateStatus, ViewId};
use crate::sys::updater::CURRENT_VERSION;
use crate::ui::format::{fmt_kb_s, fmt_mb, fmt_pct};
use crate::ui::theme::{parse_hex_rgb, QuasarTheme, SurfaceMaterial, Tone, ACCENT_PRESETS, R_WELL};
use crate::ui::widgets::{
    badge, btn_danger, btn_primary_sm, btn_sm, card_header, elevate_button, glass_card,
    glass_well, help_tip, legend_popover_button, notice, page_header, segmented, setting_row,
    toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    if !app.settings_ui.loaded_once {
        app.settings_ui.loaded_once = true;
        app.refresh_autostart();
    }

    let elevated = app.privilege.is_elevated;
    let privs = app.privilege.clone();

    let mut guide_open = app.active_view_legend == Some(ViewId::Settings);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · System & Appearance",
        "Settings, Dark Obsidian Liquid Glass & Recovery",
        "Configure Windows privilege elevation, silent Auto-Elevate at login, Dark Obsidian Liquid Glass surfaces, ProBalance 3.5 thresholds, and one-click Windows default recovery.",
        |ui| {
            let items = [
                (theme.ok, "Ring-3 Privileges (No Kernel Driver)", "Standard Windows Administrator tokens — safe, transparent, and never installs risky Ring-0 drivers."),
                (theme.info, "SeDebug / IncreaseBase / WorkingSet / Profile", "SeDebug inspects elevated apps · IncreaseBase sets High priority · WorkingSet trims idle RAM · Profile reads/purges Standby P0–P7."),
                (theme.accent, "Surface Materials", "iOS Liquid Glass = live GPU refraction over the 3D stage · Obsidian Glass = translucent dark frost · Mica = native Win11 blur · Solid = opaque & lightest."),
                (theme.warn, "Call-Aware ProBalance", "Detects live Teams, Zoom, Discord, or OBS activity and shields them so audio/video calls never stutter."),
                (theme.violet, "Foreground Boost & Instance Balancer", "Foreground Boost protects your active window under load. Instance Balancer shares CPU fairly across compiler/worker swarms."),
                (theme.ok, "Browser EcoQoS", "Tucks unfocused browser tabs/renderers into Efficiency Mode to cut background battery and fan spin."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "settings_guide", "Settings & Privileges Guide", &items);
            if btn_primary_sm(ui, theme, "Re-run Smart Calibration Wizard").clicked() {
                app.wizard_ui.step = 1;
                app.wizard_ui.blueprint = None;
                app.force_wizard = true;
            }
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Settings);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Settings) {
        app.active_view_legend = None;
    }

    // 1) Ring-3 Privilege Matrix & Silent Auto-Elevate
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Ring-3 Privilege Matrix & Silent Auto-Elevate",
            Some("Quasar requests Administrator privileges automatically via its Windows manifest to unlock Standby P0–P7, TCP/DoH, and cross-session kernel controls without any Ring-0 driver."),
            |ui| {
                if elevated {
                    badge(ui, theme, "Running Elevated (Admin)", Tone::Ok, true);
                } else if btn_primary_sm(ui, theme, "Restart Elevated (UAC)").clicked() {
                    app.request_elevation();
                }
            },
        );

        let matrix = [
            ("Administrator Elevation (UAC)", privs.is_elevated, "Cross-session services, TCP/DoH, Standby P0–P7"),
            ("SeDebugPrivilege", privs.se_debug, "Inspect & govern elevated background services"),
            ("SeIncreaseBasePriorityPrivilege", privs.se_increase_base_priority, "Assign High CPU/I/O priority classes"),
            ("SeIncreaseWorkingSetPrivilege", privs.se_inc_working_set, "Guarded working-set trimming across sessions"),
            ("SeProfileSingleProcessPrivilege", privs.se_profile_single_process, "Query & purge 8-priority Standby List buckets"),
        ];
        for pair in matrix.chunks(2) {
            ui.columns(2, |cols| {
                for (col_idx, &(title, granted, desc)) in pair.iter().enumerate() {
                    glass_well(&mut cols[col_idx], theme, 9, |ui| {
                        let left_max = (ui.available_width() - 88.0).max(120.0);
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_max_width(left_max);
                                ui.label(RichText::new(title).size(12.0).strong().color(theme.fg));
                                ui.label(RichText::new(desc).size(10.5).color(theme.fg_muted));
                            });
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                badge(
                                    ui,
                                    theme,
                                    if granted { "Granted" } else { "Standard" },
                                    if granted { Tone::Ok } else { Tone::Neutral },
                                    granted,
                                );
                            });
                        });
                    });
                }
            });
            ui.add_space(6.0);
        }

        ui.add_space(8.0);
        let ea_cur = app.elevated_autostart;
        let mut ea = ea_cur;
        let ea_busy = app.is_busy("elev_autostart");
        setting_row(
            ui,
            theme,
            "Auto-Elevate at Login (Zero UAC Prompts)",
            "Registers a Windows Task Scheduler logon task (HighestAvailable) so Quasar starts elevated silently.",
            |ui| {
                badge(
                    ui,
                    theme,
                    if ea_cur { "Scheduled" } else { "Opt-In" },
                    if ea_cur { Tone::Ok } else { Tone::Neutral },
                    ea_cur,
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut ea, elevated && !ea_busy) {
                    app.set_elevated_autostart_async(ea);
                }
                if !elevated && elevate_button(ui, theme, "Elevate").clicked() {
                    app.request_elevation();
                }
            },
        );
    });

    ui.add_space(14.0);

    // 2) Appearance & Dark Obsidian Liquid Glass
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Appearance & Dark Obsidian Liquid Glass",
            Some("Native Windows 11 DWM Mica / Acrylic surfaces paired with WCAG-verified contrast synthesis."),
            |ui| {
                if btn_sm(ui, theme, "Calibration Wizard").clicked() {
                    app.wizard_ui.step = 1;
                    app.wizard_ui.blueprint = None;
                    app.force_wizard = true;
                }
            },
        );

        let cur_mat = app.material();
        setting_row(
            ui,
            theme,
            "Window Surface Material",
            "Controls GPU iOS 26 Liquid Glass optical refraction, Obsidian Glass, Win11 Mica, or Solid.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "iOS Liquid Glass uses real GPU refraction over the 3D scene; Solid turns off translucency for max simplicity and lowest GPU draw.",
                );
            },
            |ui| {
                if let Some(m) = segmented(
                    ui,
                    theme,
                    cur_mat,
                    &[
                        (SurfaceMaterial::IosGlass, "iOS Liquid Glass"),
                        (SurfaceMaterial::LiquidGlass, "Obsidian Glass"),
                        (SurfaceMaterial::Mica, "Mica"),
                        (SurfaceMaterial::Solid, "Solid"),
                    ],
                    true,
                ) {
                    app.set_surface_material(m.as_str());
                }
            },
        );

        let pref = app.config.theme_preference.clone();
        setting_row(
            ui,
            theme,
            "Theme Mode",
            "Follow Windows light/dark theme or lock to Dark Obsidian or Light Frost.",
            |_| {},
            |ui| {
                if let Some(t) = segmented(
                    ui,
                    theme,
                    pref.as_str(),
                    &[
                        ("system", "Follow Windows"),
                        ("dark", "Dark Obsidian"),
                        ("light", "Light Frost"),
                    ],
                    true,
                ) {
                    let mut next = app.config.clone();
                    next.theme_preference = t.into();
                    app.update_config(next);
                }
            },
        );

        ui.label(RichText::new("Accent Color Swatches").size(12.5).strong().color(theme.fg));
        ui.add_space(6.0);
        let is_dark = app.is_dark();
        let cur_accent = app.config.accent_preset.clone();
        ui.columns(6, |cols| {
            for (i, p) in ACCENT_PRESETS.iter().enumerate() {
                let rgb = parse_hex_rgb(if is_dark { p.dark_hex } else { p.light_hex });
                let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                let active = cur_accent == p.id;
                let frame = egui::Frame::NONE
                    .fill(if active { theme.accent_soft } else { theme.surface_2 })
                    .stroke(Stroke::new(1.0, if active { theme.accent } else { theme.border }))
                    .corner_radius(CornerRadius::same(R_WELL))
                    .inner_margin(egui::Margin::same(8))
                    .show(&mut cols[i], |ui| {
                        ui.vertical_centered(|ui| {
                            let (r, _) = ui.allocate_exact_size(Vec2::splat(26.0), Sense::hover());
                            ui.painter().circle_filled(r.center(), 12.0, col);
                            if active {
                                ui.painter().text(
                                    r.center(),
                                    egui::Align2::CENTER_CENTER,
                                    "✓",
                                    egui::FontId::proportional(13.0),
                                    Color32::WHITE,
                                );
                            }
                            ui.add_space(2.0);
                            ui.label(RichText::new(p.label.replace(" Accent", "")).size(10.5).color(theme.fg));
                        });
                    });
                if frame.response.interact(Sense::click()).clicked() {
                    let mut next = app.config.clone();
                    next.accent_preset = p.id.into();
                    app.update_config(next);
                }
            }
        });
        ui.add_space(8.0);

        let mut pro = app.config.pro_mode;
        setting_row(
            ui,
            theme,
            "Pro Mode Engineering Workbench",
            "Exposes the 10-view sidebar rail, live telemetry waveforms, process controls, and full Decision Ledger.",
            |_| {},
            |ui| {
                if toggle_switch(ui, theme, &mut pro, true) {
                    app.set_pro_mode(pro);
                }
            },
        );
    });

    ui.add_space(14.0);

    // 3) ProBalance 3.5 & Governor Tuning
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "ProBalance 3.5 & Governor Tuning",
            Some("Fine-tune adaptive restraint thresholds, browser EcoQoS, sampling cadence, and startup behavior."),
            |_| {},
        );

        let mut cfg = app.config.clone();
        let mut dirty = false;
        let mut live_preview = false;

        setting_row(
            ui,
            theme,
            "Enable ProBalance 3.5",
            "Restrains runaway background CPU/I/O hogs automatically to preserve foreground responsiveness.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Watches for background apps spiking CPU or disk I/O and gently lowers their priority while you're using another window — then restores them automatically once idle.",
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.probalance_enabled, true) {
                    dirty = true;
                }
            },
        );

        let pb_en = cfg.probalance_enabled;
        ui.columns(3, |cols| {
            glass_well(&mut cols[0], theme, 9, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Per-Process CPU Threshold").size(11.5).color(theme.fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{:.0}%", cfg.probalance_cpu_threshold_pct)).size(11.5).monospace().strong().color(theme.accent_text));
                    });
                });
                let r = ui.add_enabled(pb_en, egui::Slider::new(&mut cfg.probalance_cpu_threshold_pct, 10.0..=80.0).step_by(5.0).show_value(false));
                if r.changed() {
                    live_preview = true;
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    dirty = true;
                }
            });
            glass_well(&mut cols[1], theme, 9, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("System Load Trigger").size(11.5).color(theme.fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{:.0}%", cfg.probalance_system_load_pct)).size(11.5).monospace().strong().color(theme.accent_text));
                    });
                });
                let r = ui.add_enabled(pb_en, egui::Slider::new(&mut cfg.probalance_system_load_pct, 20.0..=90.0).step_by(5.0).show_value(false));
                if r.changed() {
                    live_preview = true;
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    dirty = true;
                }
            });
            glass_well(&mut cols[2], theme, 9, |ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("I/O Flood Threshold").size(11.5).color(theme.fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(fmt_kb_s(cfg.probalance_io_threshold_kb_s)).size(11.5).monospace().strong().color(theme.accent_text));
                    });
                });
                let r = ui.add_enabled(pb_en, egui::Slider::new(&mut cfg.probalance_io_threshold_kb_s, 5000.0..=200_000.0).step_by(5000.0).show_value(false));
                if r.changed() {
                    live_preview = true;
                }
                if r.drag_stopped() || (r.changed() && !r.dragged()) {
                    dirty = true;
                }
            });
        });
        ui.add_space(8.0);

        setting_row(
            ui,
            theme,
            "Apply EcoQoS & Low I/O During Restraint",
            "Engages Efficiency Mode and Low I/O priority while a process is restrained.",
            |_| {},
            |ui| {
                // Inside RTL container: add right-most pair first so visual order is `EcoQoS [toggle]   Low I/O [toggle]`.
                if toggle_switch(ui, theme, &mut cfg.probalance_apply_io_low, pb_en) {
                    dirty = true;
                }
                ui.label(RichText::new("Low I/O").size(11.5).color(theme.fg_muted));
                ui.add_space(10.0);
                if toggle_switch(ui, theme, &mut cfg.probalance_apply_eco_qos, pb_en) {
                    dirty = true;
                }
                ui.label(RichText::new("EcoQoS").size(11.5).color(theme.fg_muted));
            },
        );

        let call_aware = cfg.call_aware_probalance;
        setting_row(
            ui,
            theme,
            "Call-Aware ProBalance",
            "Automatically shields Teams, Zoom, Discord, and OBS during active calls/streams.",
            |ui| {
                if call_aware {
                    badge(ui, theme, "Active", Tone::Ok, false);
                } else {
                    badge(ui, theme, "Off", Tone::Neutral, false);
                }
                help_tip(
                    ui,
                    theme,
                    "Prevents video calls, screen shares, and live streams from being throttled even if they run in the background.",
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.call_aware_probalance, true) {
                    dirty = true;
                }
            },
        );

        setting_row(
            ui,
            theme,
            "Foreground Responsiveness Boost",
            "Prioritizes the active foreground window when the system is under contention.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Gives whichever window you're actively clicking or typing in a slight scheduling edge while your PC is busy.",
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.foreground_boost_enabled, true) {
                    dirty = true;
                }
            },
        );

        setting_row(
            ui,
            theme,
            "Background Browser EcoQoS",
            "Applies Efficiency Mode to unfocused browser renderer processes.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Places background Chrome/Edge/Firefox tabs in Efficiency Mode so they sip power and stop stealing CPU from your active app.",
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.background_browser_eco_enabled, true) {
                    dirty = true;
                }
            },
        );

        setting_row(
            ui,
            theme,
            "Multi-Instance Balancer",
            "Balances CPU share across multi-process compiler/build swarms.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "When many identical worker processes spawn at once (e.g. compilers), this spreads CPU fairly so your desktop stays responsive.",
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.instance_balancer_enabled, true) {
                    dirty = true;
                }
            },
        );

        setting_row(
            ui,
            theme,
            "Live Network Latency & Bufferbloat Probe",
            "Samples lightweight ICMP ping/jitter for live bufferbloat grading.",
            |_| {},
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.network_probe_enabled, true) {
                    dirty = true;
                }
            },
        );

        setting_row(
            ui,
            theme,
            "Telemetry Sample Interval",
            "Controls how frequently Quasar samples Windows performance counters while visible.",
            |_| {},
            |ui| {
                if let Some(ms) = segmented(
                    ui,
                    theme,
                    cfg.sample_interval_ms,
                    &[(500, "500 ms"), (1000, "1.0 s"), (2000, "2.0 s"), (3000, "3.0 s")],
                    true,
                ) {
                    cfg.sample_interval_ms = ms;
                    dirty = true;
                }
            },
        );

        let auto_cur = app.autostart || app.elevated_autostart;
        let mut auto = auto_cur;
        setting_row(
            ui,
            theme,
            "Start with Windows",
            "Starts Quasar silently in the tray on every Windows login (AC & battery, zero UAC prompts) — works for both Portable and Installed builds.",
            |ui| {
                badge(
                    ui,
                    theme,
                    if auto_cur { "Active" } else { "Off" },
                    if auto_cur { Tone::Ok } else { Tone::Neutral },
                    auto_cur,
                );
            },
            |ui| {
                if toggle_switch(ui, theme, &mut auto, !app.is_busy("autostart")) {
                    app.set_autostart_async(auto);
                }
            },
        );

        setting_row(
            ui,
            theme,
            "Start Minimized to System Tray",
            "Starts silently in the Windows System Tray at 0% GPU.",
            |_| {},
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.start_minimized, true) {
                    dirty = true;
                }
            },
        );

        let upd_status = app.update_status.clone();
        let upd_busy = app.is_busy("update_check") || app.is_busy("update_apply");
        setting_row(
            ui,
            theme,
            "Automatic GitHub Updates (On Open & Startup)",
            "Checks GitHub Releases every time Quasar opens or starts with Windows, verifies SHA-256, swaps the binary atomically, and relaunches.",
            |ui| {
                help_tip(
                    ui,
                    theme,
                    "Works identically for both Installed and Portable builds. Downloads strictly over HTTPS from GitHub Releases and refuses to install unless SHA-256 matches 100%.",
                );
                match &upd_status {
                    UpdateStatus::Checking => badge(ui, theme, "Checking...", Tone::Info, false),
                    UpdateStatus::UpToDate => badge(ui, theme, &format!("Up to date · v{CURRENT_VERSION}"), Tone::Ok, true),
                    UpdateStatus::Available(info) => badge(ui, theme, &format!("v{} ready", info.version), Tone::Accent, true),
                    UpdateStatus::Applying(v) => badge(ui, theme, &format!("Updating v{v}..."), Tone::Accent, true),
                    UpdateStatus::Error(_) => badge(ui, theme, "Check failed", Tone::Warn, false),
                    UpdateStatus::Idle => badge(ui, theme, &format!("v{CURRENT_VERSION}"), Tone::Neutral, false),
                }
            },
            |ui| {
                if toggle_switch(ui, theme, &mut cfg.auto_update_enabled, true) {
                    dirty = true;
                }
                if let UpdateStatus::Available(info) = upd_status.clone() {
                    if ui
                        .add_enabled_ui(!upd_busy, |ui| {
                            btn_primary_sm(ui, theme, &format!("Install v{}", info.version))
                        })
                        .inner
                        .clicked()
                    {
                        app.apply_available_update(info);
                    }
                } else if ui
                    .add_enabled_ui(!upd_busy, |ui| {
                        btn_sm(ui, theme, if upd_busy { "Checking..." } else { "Check Now" })
                    })
                    .inner
                    .clicked()
                {
                    app.check_for_updates(true, cfg.auto_update_enabled);
                }
            },
        );

        if dirty {
            app.update_config(cfg);
        } else if live_preview {
            app.config = cfg;
        }
    });

    ui.add_space(14.0);

    // 4) Bottom 2-Column Row: Quasar Self-Efficiency | Global Safety Recovery
    ui.columns(2, |cols| {
        glass_card(&mut cols[0], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Quasar Self-Efficiency Monitor",
                Some("100% pure Rust native runtime — zero WebView2, zero Chromium, minimal footprint."),
                |_| {},
            );
            ui.columns(3, |kpis| {
                glass_well(&mut kpis[0], theme, 9, |ui| {
                    ui.label(RichText::new("Quasar CPU").size(10.5).color(theme.fg_subtle));
                    ui.label(RichText::new(fmt_pct(app.snap.arbiter_cpu_pct, 2)).size(15.0).monospace().strong().color(theme.ok));
                });
                glass_well(&mut kpis[1], theme, 9, |ui| {
                    ui.label(RichText::new("Quasar RAM").size(10.5).color(theme.fg_subtle));
                    ui.label(RichText::new(fmt_mb(app.snap.arbiter_ram_mb, 1)).size(15.0).monospace().strong().color(theme.fg));
                });
                glass_well(&mut kpis[2], theme, 9, |ui| {
                    ui.label(RichText::new("PC Vitality").size(10.5).color(theme.fg_subtle));
                    ui.label(RichText::new(format!("{}/100", app.snap.vitality_score)).size(15.0).monospace().strong().color(theme.accent_text));
                });
            });
            ui.add_space(10.0);
            ui.horizontal(|ui| {
                if btn_sm(ui, theme, "Copy Diagnostics JSON").clicked() {
                    let diag = app.build_diagnostics_json();
                    ui.ctx().copy_text(diag);
                    app.push_toast(ToastKind::Success, "Diagnostics copied to clipboard", None);
                }
                if btn_sm(ui, theme, "Export Diagnostics JSON").clicked() {
                    let diag = app.build_diagnostics_json();
                    if let Some(path) = rfd::FileDialog::new()
                        .set_file_name("quasar-diagnostics.json")
                        .add_filter("JSON", &["json"])
                        .save_file()
                    {
                        match std::fs::write(&path, diag) {
                            Ok(()) => app.push_toast(
                                ToastKind::Success,
                                "Diagnostics exported",
                                Some(path.display().to_string()),
                            ),
                            Err(e) => app.push_toast(ToastKind::Error, "Export failed", Some(e.to_string())),
                        }
                    }
                }
            });
        });

        glass_card(&mut cols[1], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Global Safety Recovery",
                Some("Instantly reverts TCP stack, DNS, power overlay, Keep-Awake, and governor config back to stock Windows defaults."),
                |_| {},
            );
            if app.settings_ui.confirm_restore {
                let busy = app.is_busy("restore_defaults");
                notice(
                    ui,
                    theme,
                    Tone::Danger,
                    "Confirm Restore Windows Defaults?",
                    "Releases all active ProBalance restraints, resets TCP & DNS to DHCP/default, and resets Quasar config.",
                    |ui| {
                        if ui
                            .add_enabled_ui(!busy, |ui| btn_danger(ui, theme, if busy { "Restoring..." } else { "Restore Now" }))
                            .inner
                            .clicked()
                        {
                            app.restore_windows_defaults();
                        }
                        if btn_sm(ui, theme, "Cancel").clicked() {
                            app.settings_ui.confirm_restore = false;
                        }
                    },
                );
            } else if btn_danger(ui, theme, "Restore Windows Defaults").clicked() {
                app.settings_ui.confirm_restore = true;
            }
            ui.add_space(12.0);
            ui.label(
                RichText::new(format!(
                    "Quasar v{CURRENT_VERSION} — 100% Pure Rust Native Windows 11 Governor · {}",
                    app.topology.os_version
                ))
                .size(11.0)
                .color(theme.fg_subtle),
            );
        });
    });
}
