//! Energy, Power Overlays & Hardware PERFEPP View (1:1 port of EnergyView.tsx).

use egui::{Align, CornerRadius, Layout, Margin, RichText, Sense, Stroke, Ui};

use crate::app::{QuasarApp, ViewId};
use crate::ui::format::{fmt_duration, intent_label, workload_label};
use crate::ui::theme::{QuasarTheme, Tone, R_WELL};
use crate::ui::widgets::{
    badge, btn_sm, card_header, eyebrow, glass_card, glass_well, help_tip, legend_popover_button,
    page_header, segmented, setting_row, toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let pwr = app.snap.power.clone();

    let mut guide_open = app.active_view_legend == Some(ViewId::Energy);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · Silicon Power & EPP",
        "Energy, Power Overlays & Hardware EPP",
        "Control Windows 11 Effective Power Overlays, hardware PERFEPP (Intel HWP / AMD CPPC2), power schemes, IdleSaver, and Keep-Awake.",
        |ui| {
            let items = [
                (theme.accent, "Power Overlay", "Modern Windows 11 slider (Efficiency / Balanced / Performance) that guides CPU boost behavior without legacy power-plan quirks."),
                (theme.info, "Hardware EPP (0–100%)", "Energy Performance Preference sent straight to Intel/AMD silicon. 0 = fastest turbo ramp; 100 = max battery life & quietest fans."),
                (theme.warn, "Keep-Awake", "Prevents your screen and PC from sleeping (useful during large downloads, renders, or presentations)."),
                (theme.ok, "Adaptive Workload Classifier", "Watches what you're doing (gaming, compiling, calling, idle) so Quasar shifts power profiles automatically."),
                (theme.violet, "Intent Modes", "Adaptive reacts live · Focus boosts the active window · Throughput maximizes sustained work · Quiet cuts heat & noise."),
                (theme.fg_muted, "IdleSaver", "Drops into a cooler, lower-power profile automatically after you step away for the configured delay."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "energy_guide", "Energy & Power Guide", &items);
            badge(ui, theme, workload_label(&app.snap.detected_workload), Tone::Info, false);
            badge(ui, theme, intent_label(&app.snap.active_intent_mode), Tone::Accent, false);
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Energy);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Energy) {
        app.active_view_legend = None;
    }

    // 1) 4 KPI Cards
    ui.columns(4, |cols| {
        // Power Source
        glass_card(&mut cols[0], theme, 12, |ui| {
            eyebrow(ui, theme, "Power Source");
            ui.label(
                RichText::new(if pwr.on_ac_power { "AC Plugged In" } else { "On Battery (DC)" })
                    .size(14.5)
                    .strong()
                    .color(if pwr.on_ac_power { theme.ok } else { theme.warn }),
            );
            ui.horizontal(|ui| {
                if let Some(bp) = pwr.battery_pct {
                    ui.label(RichText::new(format!("{bp}%")).size(12.0).monospace().color(theme.fg_muted));
                    if pwr.battery_saver {
                        badge(ui, theme, "Battery Saver", Tone::Warn, false);
                    }
                } else {
                    ui.label(RichText::new("Desktop PSU (No Battery)").size(11.0).color(theme.fg_subtle));
                }
            });
        });

        // Active Overlay
        glass_card(&mut cols[1], theme, 12, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "Active Overlay");
                help_tip(
                    ui,
                    theme,
                    "Windows 11's modern power mode hint (Efficiency, Balanced, Performance). Works cleanly with hybrid P/E-Core CPUs.",
                );
            });
            let ov = if pwr.active_overlay.is_empty() {
                "Balanced"
            } else {
                &pwr.active_overlay
            };
            ui.label(RichText::new(ov).size(15.0).strong().color(theme.fg));
            ui.label(
                RichText::new(format!(
                    "Plan: {}",
                    if pwr.active_scheme_name.is_empty() { "Balanced" } else { &pwr.active_scheme_name }
                ))
                .size(11.0)
                .color(theme.fg_muted),
            );
        });

        // User Idle Timer
        glass_card(&mut cols[2], theme, 12, |ui| {
            eyebrow(ui, theme, "User Idle Timer");
            ui.label(
                RichText::new(fmt_duration(pwr.idle_seconds))
                    .size(16.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
            );
            ui.label(
                RichText::new(format!(
                    "IdleSaver threshold: {}",
                    fmt_duration(app.config.idle_saver_seconds)
                ))
                .size(11.0)
                .color(theme.fg_muted),
            );
        });

        // Keep-Awake
        glass_card(&mut cols[3], theme, 12, |ui| {
            eyebrow(ui, theme, "Keep-Awake");
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(if pwr.keep_awake_active { "Awake Locked" } else { "Normal Sleep" })
                        .size(14.0)
                        .strong()
                        .color(if pwr.keep_awake_active { theme.warn } else { theme.fg }),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let mut ka = pwr.keep_awake_active;
                    if toggle_switch(ui, theme, &mut ka, !app.is_busy("keep_awake")) {
                        app.set_keep_awake(ka);
                    }
                });
            });
            ui.label(RichText::new("Uses PowerSetRequest (system + display).").size(10.5).color(theme.fg_subtle));
        });
    });

    ui.add_space(14.0);

    // 2) Windows 11 Effective Power Overlay (3 cards)
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Windows 11 Effective Power Overlay",
            Some("Modern Windows 11 scheduling overlays that tune Intel Thread Director / AMD CPPC2 without switching legacy power plans."),
            |_| {},
        );
        let cur_ov = pwr.active_overlay.to_lowercase();
        let overlays = [
            ("efficiency", "Best Power Efficiency", "Prioritizes C-states, cooler acoustics, and extended battery runtime.", "High EPP (70–90)", theme.ok),
            ("balanced", "Balanced", "Dynamic Intel HWP / AMD CPPC2 scaling that bursts on demand and idles quietly.", "Mid EPP (35–55)", theme.accent_text),
            ("performance", "Best Performance", "Aggressive clock ramp and minimal scheduling latency for heavy builds or renders.", "Low EPP (0–20)", theme.danger),
        ];
        ui.columns(3, |cols| {
            for (i, (id, title, desc, hint, col)) in overlays.into_iter().enumerate() {
                let active = cur_ov.contains(id) || (id == "balanced" && cur_ov.is_empty());
                let card = egui::Frame::NONE
                    .fill(if active { theme.accent_soft } else { theme.surface_2 })
                    .stroke(Stroke::new(1.0, if active { theme.accent } else { theme.border }))
                    .corner_radius(CornerRadius::same(R_WELL))
                    .inner_margin(Margin::same(12))
                    .show(&mut cols[i], |ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(title).size(13.0).strong().color(col));
                            if active {
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    badge(ui, theme, "Active", Tone::Accent, true);
                                });
                            }
                        });
                        ui.add_space(4.0);
                        ui.label(RichText::new(desc).size(11.5).color(theme.fg_muted));
                        ui.add_space(6.0);
                        ui.label(RichText::new(hint).size(10.5).monospace().color(theme.fg_subtle));
                    });
                if card.response.interact(Sense::click()).clicked() {
                    app.set_power_overlay(id);
                }
            }
        });
    });

    ui.add_space(14.0);

    // 3) 2-Column Row: Hardware PERFEPP | Adaptive Energy & IdleSaver Governor
    ui.columns(2, |cols| {
        // Left: PERFEPP
        glass_card(&mut cols[0], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Hardware Energy Performance Preference (PERFEPP)",
                Some("Direct hardware hint to Intel HWP / AMD CPPC2 P-state governor (0 = Max Turbo, 100 = Max Efficiency)."),
                |_| {},
            );

            // AC Power
            glass_well(ui, theme, 10, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("AC Power (Plugged In)").size(12.5).strong().color(theme.fg));
                        ui.label(RichText::new("Applied immediately to active scheme").size(10.5).color(theme.fg_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}", app.energy_ui.epp_ac_draft))
                                .size(16.0)
                                .monospace()
                                .strong()
                                .color(theme.accent_text),
                        );
                    });
                });
                let r = ui.add(egui::Slider::new(&mut app.energy_ui.epp_ac_draft, 0..=100).show_value(false));
                if r.drag_stopped() || r.lost_focus() {
                    app.set_epp_value(app.energy_ui.epp_ac_draft, true);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("0 · Max Turbo Ramp").size(10.0).color(theme.fg_subtle));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("100 · Max Efficiency").size(10.0).color(theme.fg_subtle));
                    });
                });
            });

            ui.add_space(8.0);

            // DC Power
            glass_well(ui, theme, 10, |ui| {
                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("DC Power (Battery)").size(12.5).strong().color(theme.fg));
                        ui.label(RichText::new("Protects battery runtime when unplugged").size(10.5).color(theme.fg_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("{}", app.energy_ui.epp_dc_draft))
                                .size(16.0)
                                .monospace()
                                .strong()
                                .color(theme.accent_text),
                        );
                    });
                });
                let r = ui.add(egui::Slider::new(&mut app.energy_ui.epp_dc_draft, 0..=100).show_value(false));
                if r.drag_stopped() || r.lost_focus() {
                    app.set_epp_value(app.energy_ui.epp_dc_draft, false);
                }
                ui.horizontal(|ui| {
                    ui.label(RichText::new("0 · Performance").size(10.0).color(theme.fg_subtle));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new("100 · Whisper Battery").size(10.0).color(theme.fg_subtle));
                    });
                });
            });
        });

        // Right: Adaptive Energy & IdleSaver Governor
        glass_card(&mut cols[1], theme, 14, |ui| {
            card_header(
                ui,
                theme,
                None,
                "Adaptive Energy & IdleSaver Governor",
                Some("Automatically adapts power overlay & EPP to live workload, idle duration, and acoustics preference."),
                |_| {},
            );

            let mut cfg = app.config.clone();
            let mut dirty = false;

            setting_row(
                ui,
                theme,
                "Adaptive Energy Governor",
                "Dynamically tunes power overlay based on foreground workload and idle state.",
                |_| {},
                |ui| {
                    if toggle_switch(ui, theme, &mut cfg.energy_governor_enabled, true) {
                        dirty = true;
                    }
                },
            );

            ui.horizontal(|ui| {
                ui.label(RichText::new("Governor Intent Mode").size(12.0).strong().color(theme.fg));
                help_tip(
                    ui,
                    theme,
                    "Adaptive switches automatically by workload. Focus favors your active app. Throughput sustains heavy builds. Quiet prioritizes low heat and fan noise.",
                );
            });
            ui.add_space(4.0);
            if let Some(m) = segmented(
                ui,
                theme,
                cfg.intent_mode.as_str(),
                &[
                    ("adaptive", "Adaptive"),
                    ("focus", "Focus"),
                    ("throughput", "Throughput"),
                    ("quiet", "Quiet"),
                ],
                true,
            ) {
                app.set_intent_mode(m);
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("IdleSaver Delay").size(12.0).color(theme.fg));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(fmt_duration(cfg.idle_saver_seconds)).size(12.0).monospace().strong().color(theme.accent_text));
                });
            });
            if ui.add(egui::Slider::new(&mut cfg.idle_saver_seconds, 60..=900).step_by(30.0).show_value(false)).changed() {
                dirty = true;
            }

            ui.add_space(10.0);
            ui.horizontal(|ui| {
                ui.label(RichText::new("Acoustics vs. Responsiveness Bias").size(12.0).color(theme.fg));
                help_tip(
                    ui,
                    theme,
                    "Tilts Adaptive mode toward cooler/quieter fans (left) or snappier instant clock ramps (right).",
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new(format!("{}/100", cfg.acoustics_bias)).size(12.0).monospace().strong().color(theme.accent_text));
                });
            });
            if ui.add(egui::Slider::new(&mut cfg.acoustics_bias, 0..=100).step_by(5.0).show_value(false)).changed() {
                dirty = true;
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new("0 · Whisper Quiet").size(10.0).color(theme.fg_subtle));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(RichText::new("100 · Max Responsiveness").size(10.0).color(theme.fg_subtle));
                });
            });

            if dirty {
                app.update_config(cfg);
            }
        });
    });

    ui.add_space(14.0);

    // 4) Windows Power Plans
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Windows Power Plans",
            Some("Installed Windows power schemes available on this system."),
            |_| {},
        );
        let plans = app.power_plans.clone();
        if plans.is_empty() {
            ui.label(RichText::new("Querying Windows power plans...").size(12.0).color(theme.fg_muted));
        } else {
            let mut activate_guid: Option<String> = None;
            for row in plans.chunks(3) {
                ui.columns(row.len().max(1), |cols| {
                    for (ci, plan) in row.iter().enumerate() {
                        glass_well(&mut cols[ci], theme, 10, |ui| {
                            ui.horizontal(|ui| {
                                ui.vertical(|ui| {
                                    ui.label(RichText::new(&plan.name).size(12.5).strong().color(theme.fg));
                                    ui.label(RichText::new(&plan.guid).size(10.0).monospace().color(theme.fg_subtle));
                                });
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if plan.is_active {
                                        badge(ui, theme, "Active", Tone::Ok, true);
                                    } else {
                                        let bk = format!("plan-{}", plan.guid);
                                        if ui
                                            .add_enabled_ui(!app.is_busy(&bk), |ui| btn_sm(ui, theme, "Activate"))
                                            .inner
                                            .clicked()
                                        {
                                            activate_guid = Some(plan.guid.clone());
                                        }
                                    }
                                });
                            });
                        });
                    }
                });
                ui.add_space(6.0);
            }
            if let Some(g) = activate_guid {
                app.set_power_scheme(&g);
            }
        }
    });
}
