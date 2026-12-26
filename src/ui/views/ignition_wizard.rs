//! First-Launch 4-Step Smart Calibration Wizard (1:1 port of IgnitionWizard.tsx).

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, RichText, ScrollArea, Sense, Stroke,
    Ui, Vec2, ViewportCommand,
};

use crate::app::QuasarApp;
use crate::sys::types::CalibrationAnswers;
use crate::ui::format::{fmt_mb, intent_label};
use crate::ui::theme::{
    parse_hex_rgb, QuasarTheme, SurfaceMaterial, Tone, ACCENT_PRESETS, R_PILL, R_WELL,
};
use crate::ui::widgets::{
    badge, btn_ghost, btn_primary, btn_sm, elevate_button, eyebrow, glass_card, glass_well,
    holographic_dial, notice, quasar_logo, toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let ctx = ui.ctx().clone();

    // Frameless Wizard Top Bar (44px)
    let (bar_rect, bar_resp) =
        ui.allocate_exact_size(Vec2::new(ui.available_width(), 44.0), Sense::click_and_drag());
    ui.painter().rect_filled(bar_rect, 0.0, theme.chrome);
    ui.painter().line_segment(
        [Pos2::new(bar_rect.left(), bar_rect.bottom()), Pos2::new(bar_rect.right(), bar_rect.bottom())],
        Stroke::new(1.0, theme.border),
    );
    if bar_resp.drag_started_by(egui::PointerButton::Primary) {
        ctx.send_viewport_cmd(ViewportCommand::StartDrag);
    }

    let mut bar_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar_rect.shrink2(Vec2::new(14.0, 0.0)))
            .layout(Layout::left_to_right(Align::Center)),
    );
    bar_ui.horizontal(|ui| {
        quasar_logo(ui, 22.0);
        ui.label(RichText::new("Quasar Calibration").size(13.5).strong().color(theme.fg));
        badge(ui, theme, &format!("{}/4", app.wizard_ui.step), Tone::Accent, false);
    });
    bar_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        if btn_ghost(ui, theme, "×").clicked() {
            app.minimize_to_tray();
        }
        if btn_ghost(ui, theme, "—").clicked() {
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true));
        }
        if btn_ghost(ui, theme, "Skip for now").clicked() {
            let mut next = app.config.clone();
            next.onboarding_completed = true;
            app.update_config(next);
            app.force_wizard = false;
        }
    });

    // Centered Stage (max 940px)
    ScrollArea::vertical().show(ui, |ui| {
        let avail_w = ui.available_width();
        let stage_w = avail_w.min(920.0);
        let side_pad = ((avail_w - stage_w) * 0.5).max(16.0);

        Frame::NONE
            .inner_margin(Margin {
                left: side_pad as i8,
                right: side_pad as i8,
                top: 22,
                bottom: 24,
            })
            .show(ui, |ui| {
                ui.set_max_width(stage_w);

                // Step progress pills
                ui.horizontal(|ui| {
                    let steps = [
                        (1u8, "1 Persona"),
                        (2, "2 Acoustics & Glass"),
                        (3, "3 Net & SSD"),
                        (4, "4 Blueprint"),
                    ];
                    for (idx, lbl) in steps {
                        let cur = app.wizard_ui.step;
                        let (bg, fg) = if cur == idx {
                            (theme.accent_soft_strong, theme.accent_text)
                        } else if cur > idx {
                            (theme.ok_soft, theme.ok)
                        } else {
                            (theme.surface_2, theme.fg_muted)
                        };
                        if ui
                            .add(
                                egui::Button::new(RichText::new(lbl).size(11.5).strong().color(fg))
                                    .fill(bg)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(R_PILL)),
                            )
                            .clicked()
                        {
                            go_to_step(app, idx);
                        }
                    }
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let cpu = if app.topology.cpu_name.is_empty() {
                            "Detecting hardware..."
                        } else {
                            &app.topology.cpu_name
                        };
                        ui.label(RichText::new(cpu).size(11.5).monospace().color(theme.fg_subtle));
                    });
                });

                ui.add_space(12.0);

                // Main Step Card
                glass_card(ui, theme, 20, |ui| {
                    ui.set_min_height(430.0);
                    match app.wizard_ui.step {
                        1 => step1_persona(app, ui, theme),
                        2 => step2_acoustics(app, ui, theme),
                        3 => step3_net_ssd(app, ui, theme),
                        _ => step4_blueprint(app, ui, theme),
                    }

                    ui.add_space(18.0);
                    ui.separator();
                    ui.add_space(10.0);

                    // Footer buttons
                    ui.horizontal(|ui| {
                        if app.wizard_ui.step > 1 && btn_sm(ui, theme, "← Back").clicked() {
                            go_to_step(app, app.wizard_ui.step - 1);
                        }
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if app.wizard_ui.step < 4 {
                                if btn_primary(ui, theme, "Continue →").clicked() {
                                    go_to_step(app, app.wizard_ui.step + 1);
                                }
                            } else {
                                let applying = app.wizard_ui.applying;
                                if ui
                                    .add_enabled_ui(!applying, |ui| {
                                        btn_primary(
                                            ui,
                                            theme,
                                            if applying {
                                                "Applying Calibration..."
                                            } else {
                                                "Apply Optimal Setup & Enter Command Deck"
                                            },
                                        )
                                    })
                                    .inner
                                    .clicked()
                                {
                                    let ans = build_answers(app);
                                    app.apply_calibration(ans);
                                }
                            }
                        });
                    });
                });
            });
    });
}

fn build_answers(app: &QuasarApp) -> CalibrationAnswers {
    CalibrationAnswers {
        persona: app.wizard_ui.persona.clone(),
        acoustics_bias: app.wizard_ui.acoustics_bias,
        auto_dns_doh: app.wizard_ui.auto_dns_doh,
        enable_bbr2: app.wizard_ui.enable_bbr2,
        verify_ssd_care: app.wizard_ui.verify_ssd_care,
        surface_material: app.config.surface_material.clone(),
        accent_preset: app.config.accent_preset.clone(),
    }
}

fn go_to_step(app: &mut QuasarApp, next: u8) {
    app.wizard_ui.step = next.clamp(1, 4);
    if app.wizard_ui.step == 4 {
        app.refresh_storage();
        let ans = build_answers(app);
        app.preview_calibration(ans);
    }
}

fn step1_persona(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    eyebrow(ui, theme, "Step 1 of 4 — Workload Intent");
    ui.label(
        RichText::new("How do you use this Windows 11 PC?")
            .size(20.0)
            .strong()
            .color(theme.fg),
    );
    ui.label(
        RichText::new("Pick your primary workload so Quasar calibrates ProBalance, SmartTrim, and PERFEPP automatically.")
            .size(12.5)
            .color(theme.fg_muted),
    );
    ui.add_space(14.0);

    let personas: [(&str, &str, u8, &[&str]); 5] = [
        ("balanced", "Adaptive Balanced", 55, &["Adaptive ProBalance 3.5", "SmartTrim cold pages", "Balanced EPP curve"]),
        ("developer", "Developer & Workstation", 72, &["Restrain background build spikes", "Protect foreground IDE", "BBR2 + DoH ready"]),
        ("creative", "Creative & Media", 82, &["Throughput bias", "Call & audio protection", "NVMe TRIM verified"]),
        ("productivity", "Focus & Productivity", 48, &["Background browser EcoQoS", "Call-Aware ProBalance", "Standby headroom"]),
        ("quiet", "Whisper Quiet", 20, &["Efficiency EPP ceiling", "Aggressive IdleSaver", "Low acoustic profile"]),
    ];

    egui::Grid::new("wizard_personas")
        .num_columns(3)
        .spacing(Vec2::splat(10.0))
        .show(ui, |ui| {
            let cw = (ui.available_width() - 20.0) / 3.0;
            for (i, (id, title, rec_bias, bullets)) in personas.into_iter().enumerate() {
                let active = app.wizard_ui.persona == id;
                let card = Frame::NONE
                    .fill(if active { theme.accent_soft } else { theme.surface_2 })
                    .stroke(Stroke::new(1.0, if active { theme.accent } else { theme.border }))
                    .corner_radius(CornerRadius::same(R_WELL))
                    .inner_margin(Margin::same(12))
                    .show(ui, |ui| {
                        ui.set_width(cw - 26.0);
                        ui.set_min_height(112.0);
                        ui.label(
                            RichText::new(title)
                                .size(13.0)
                                .strong()
                                .color(if active { theme.accent_text } else { theme.fg }),
                        );
                        ui.add_space(6.0);
                        for b in bullets {
                            ui.label(RichText::new(format!("• {b}")).size(11.5).color(theme.fg_muted));
                        }
                    });
                if card.response.interact(Sense::click()).clicked() {
                    app.wizard_ui.persona = id.into();
                    app.wizard_ui.acoustics_bias = rec_bias;
                }
                if i % 3 == 2 {
                    ui.end_row();
                }
            }
        });
}

fn step2_acoustics(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    eyebrow(ui, theme, "Step 2 of 4 — Acoustics & Atmosphere");
    ui.label(
        RichText::new("Dial in Acoustics vs Responsiveness")
            .size(20.0)
            .strong()
            .color(theme.fg),
    );
    ui.add_space(12.0);

    ui.columns(2, |cols| {
        // Left: 270° Holographic Dial + Slider
        cols[0].vertical_centered(|ui| {
            holographic_dial(ui, theme, app.wizard_ui.acoustics_bias);
            ui.add_space(8.0);
            ui.add(egui::Slider::new(&mut app.wizard_ui.acoustics_bias, 0..=100).show_value(false));
            let est_epp = 100u8.saturating_sub(app.wizard_ui.acoustics_bias);
            ui.horizontal(|ui| {
                ui.label(RichText::new("0 — Whisper Quiet").size(10.5).color(theme.fg_subtle));
                ui.label(RichText::new(format!("Est. EPP {est_epp}")).size(11.0).monospace().strong().color(theme.accent_text));
                ui.label(RichText::new("100 — Max Speed").size(10.5).color(theme.fg_subtle));
            });
        });

        // Right: Live Surface Material + Accent Color
        cols[1].vertical(|ui| {
            eyebrow(ui, theme, "Surface Material (Live Preview)");
            ui.add_space(6.0);
            let cur_mat = app.material();
            for (m, lbl, desc) in [
                (SurfaceMaterial::LiquidGlass, "Liquid Glass", "Smoky Dark Obsidian frosted glass + Win11 Acrylic"),
                (SurfaceMaterial::Mica, "Mica", "Subtle native Windows 11 Mica surface"),
                (SurfaceMaterial::Solid, "Solid", "Maximum contrast, zero transparency"),
            ] {
                let active = cur_mat == m;
                let r = Frame::NONE
                    .fill(if active { theme.accent_soft } else { theme.surface_2 })
                    .stroke(Stroke::new(1.0, if active { theme.accent } else { theme.border }))
                    .corner_radius(CornerRadius::same(R_WELL))
                    .inner_margin(Margin::same(10))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(lbl).size(12.5).strong().color(if active { theme.accent_text } else { theme.fg }));
                        ui.label(RichText::new(desc).size(11.0).color(theme.fg_muted));
                    });
                if r.response.interact(Sense::click()).clicked() {
                    app.set_surface_material(m.as_str());
                }
                ui.add_space(6.0);
            }

            ui.add_space(8.0);
            eyebrow(ui, theme, "Accent Color");
            ui.add_space(6.0);
            let is_dark = app.is_dark();
            let cur_ac = app.config.accent_preset.clone();
            ui.horizontal_wrapped(|ui| {
                for p in ACCENT_PRESETS {
                    let rgb = parse_hex_rgb(if is_dark { p.dark_hex } else { p.light_hex });
                    let col = Color32::from_rgb(rgb[0], rgb[1], rgb[2]);
                    let active = cur_ac == p.id;
                    let r = ui.add(
                        egui::Button::new(
                            RichText::new(format!("● {}", p.label.replace(" Accent", "")))
                                .size(11.5)
                                .color(if active { theme.fg } else { theme.fg_muted }),
                        )
                        .fill(if active { theme.accent_soft } else { theme.surface_2 })
                        .stroke(Stroke::new(1.0, if active { col } else { theme.border }))
                        .corner_radius(CornerRadius::same(R_PILL)),
                    );
                    if r.clicked() {
                        let mut next = app.config.clone();
                        next.accent_preset = p.id.into();
                        app.update_config(next);
                    }
                }
            });
        });
    });
}

fn step3_net_ssd(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    eyebrow(ui, theme, "Step 3 of 4 — Network & Storage Safety");
    ui.label(
        RichText::new("Enable Zero-Risk Network & SSD Intelligence")
            .size(20.0)
            .strong()
            .color(theme.fg),
    );
    ui.add_space(12.0);

    glass_well(ui, theme, 12, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Live DNS Benchmark & Encrypted DoH").size(13.0).strong().color(theme.fg));
                    badge(ui, theme, "Encrypted", Tone::Info, false);
                });
                ui.label(RichText::new("Benchmarks resolvers and configures native Windows 11 IPv4 + IPv6 DNS-over-HTTPS.").size(11.5).color(theme.fg_muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                toggle_switch(ui, theme, &mut app.wizard_ui.auto_dns_doh, true);
            });
        });
    });
    ui.add_space(8.0);

    glass_well(ui, theme, 12, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("BBR2 Congestion Control + Win11 Loopback Safety Fix").size(13.0).strong().color(theme.fg));
                    badge(ui, theme, "Low Jitter", Tone::Accent, false);
                });
                ui.label(RichText::new("Reduces tail latency and bufferbloat while preserving local loopback throughput.").size(11.5).color(theme.fg_muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                toggle_switch(ui, theme, &mut app.wizard_ui.enable_bbr2, true);
            });
        });
    });
    ui.add_space(8.0);

    glass_well(ui, theme, 12, |ui| {
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("NVMe / SSD TRIM Verification & ReTrim-Only Guard").size(13.0).strong().color(theme.fg));
                    badge(ui, theme, "SSD Safe", Tone::Ok, false);
                });
                ui.label(RichText::new("Ensures NTFS DisableDeleteNotify is active and strictly forbids defragmentation on SSDs.").size(11.5).color(theme.fg_muted));
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                toggle_switch(ui, theme, &mut app.wizard_ui.verify_ssd_care, true);
            });
        });
    });
}

fn step4_blueprint(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    eyebrow(ui, theme, "Step 4 of 4 — Live Hardware Blueprint");
    ui.label(
        RichText::new("Ready to Calibrate Your Machine")
            .size(20.0)
            .strong()
            .color(theme.fg),
    );
    ui.add_space(10.0);

    // 4-card Hardware Strip
    ui.columns(4, |cols| {
        glass_well(&mut cols[0], theme, 9, |ui| {
            ui.label(RichText::new("Processor").size(10.5).color(theme.accent_text));
            ui.label(RichText::new(&app.topology.cpu_name).size(11.5).strong().color(theme.fg));
            let kind = if app.topology.is_hybrid {
                "Hybrid".into()
            } else {
                format!("{} CCD", app.topology.cache_domains)
            };
            ui.label(
                RichText::new(format!("{}C / {}T {kind}", app.topology.physical_cores, app.topology.logical_processors))
                    .size(10.5)
                    .monospace()
                    .color(theme.fg_muted),
            );
        });
        glass_well(&mut cols[1], theme, 9, |ui| {
            ui.label(RichText::new("Memory").size(10.5).color(theme.violet));
            ui.label(RichText::new(fmt_mb(app.topology.total_memory_mb as f64, 0)).size(13.0).monospace().strong().color(theme.fg));
            ui.label(RichText::new(format!("{}% active load", app.snap.memory.load_pct)).size(10.5).monospace().color(theme.fg_muted));
        });
        glass_well(&mut cols[2], theme, 9, |ui| {
            ui.label(RichText::new("Primary Drive").size(10.5).color(theme.ok));
            let dn = if app.snap.storage.primary_drive_name.is_empty() {
                "System Volume"
            } else {
                &app.snap.storage.primary_drive_name
            };
            ui.label(RichText::new(dn).size(11.5).strong().color(theme.fg));
            let temp = app.snap.storage.primary_temp_c.map(|t| format!(" · {t}°C")).unwrap_or_default();
            ui.label(RichText::new(format!("{}{temp}", app.snap.storage.primary_media_type)).size(10.5).monospace().color(theme.fg_muted));
        });
        glass_well(&mut cols[3], theme, 9, |ui| {
            ui.label(RichText::new("Network NIC").size(10.5).color(theme.info));
            let ad = if app.snap.network.active_adapter.is_empty() {
                "Active Adapter"
            } else {
                &app.snap.network.active_adapter
            };
            ui.label(RichText::new(ad).size(11.5).strong().color(theme.fg));
            let ping = app.snap.network.ping_ms.map(|p| format!(" · {p:.0}ms")).unwrap_or_default();
            ui.label(RichText::new(format!("{} Mbps{ping}", app.snap.network.link_speed_mbps)).size(10.5).monospace().color(theme.fg_muted));
        });
    });

    ui.add_space(10.0);

    if app.wizard_ui.loading_blueprint {
        ui.label(RichText::new("Generating hardware calibration blueprint...").size(12.5).color(theme.fg_muted));
        return;
    }

    if let Some(bp) = app.wizard_ui.blueprint.clone() {
        ui.horizontal(|ui| {
            ui.label(RichText::new("Recommended Posture:").size(12.0).color(theme.fg_muted));
            badge(ui, theme, intent_label(&bp.recommended_intent_mode), Tone::Accent, false);
            badge(ui, theme, &format!("Target AC EPP: {}", bp.target_epp_ac), Tone::Neutral, false);
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(RichText::new(format!("{} actions queued", bp.steps.len())).size(11.5).monospace().color(theme.fg_subtle));
            });
        });

        let needs_elev = bp.steps.iter().any(|s| s.requires_elevation);
        if !app.privilege.is_elevated && needs_elev {
            ui.add_space(8.0);
            notice(
                ui,
                theme,
                Tone::Warn,
                "Running in Standard User Mode",
                "User-mode steps will apply immediately; Admin steps (TCP/DoH/TRIM) can be applied after elevating.",
                |ui| {
                    if elevate_button(ui, theme, "Elevate (UAC)").clicked() {
                        app.request_elevation();
                    }
                },
            );
        }

        ui.add_space(8.0);
        ScrollArea::vertical().max_height(210.0).show(ui, |ui| {
            for s in &bp.steps {
                glass_well(ui, theme, 8, |ui| {
                    ui.horizontal(|ui| {
                        badge(ui, theme, &s.category, Tone::Neutral, false);
                        ui.vertical(|ui| {
                            ui.label(RichText::new(&s.title).size(12.0).strong().color(theme.fg));
                            ui.label(RichText::new(&s.description).size(11.0).color(theme.fg_muted));
                        });
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if s.requires_elevation && !app.privilege.is_elevated {
                                badge(ui, theme, "Admin", Tone::Warn, false);
                            } else {
                                badge(ui, theme, "Ready", Tone::Ok, false);
                            }
                        });
                    });
                });
                ui.add_space(4.0);
            }
        });
    }
}
