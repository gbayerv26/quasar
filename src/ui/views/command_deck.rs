//! Quasar Flagship Command Deck (1:1 port of CommandDeckView.tsx).
//!
//! - Standard Mode: Full-viewport Orbital Singularity Cockpit — Gargantua × 5D Bulk at center,
//!   framed by 6 synchronized floating glass orbital telemetry pods (Compute, Memory, GPU,
//!   NVMe Storage, Network, Governor Pulse), Event Horizon Reclamation Core, Top Load pill,
//!   Active Process pill, Mode/Camera controls, and collapsible Legend popover.
//! - Pro Mode: 62/38 Asymmetric Engineering Bento — Singularity stage + 5 Detailed Subsystem Cards,
//!   Synchronized 4-Panel Telemetry Waveform Deck, and Recent Governor Activity Ledger with 1-click Undo.

use egui::{
    Align, Area, Color32, CornerRadius, Layout, Margin, Order, Pos2, Rect, RichText, Sense,
    Stroke, StrokeKind, Ui, Vec2,
};

use crate::app::{QuasarApp, ViewId};
use crate::gpu::singularity::{InfallKind, SingularityMode};
use crate::ui::format::{
    fmt_ago, fmt_kb_s, fmt_mb, fmt_mb_s, fmt_mhz, fmt_pct, intent_label, persona_label,
    short_cpu_name, short_gpu_name, workload_label,
};
use crate::ui::icons::{icon, paint_icon, Icon};
use crate::ui::theme::{
    load_tone, with_alpha, QuasarTheme, SurfaceMaterial, Tone, H_BTN_SM, H_STAGE_INNER, R_CARD,
    R_PILL, R_STAGE, R_WELL,
};
use crate::ui::widgets::{
    badge, btn_ghost, btn_glass_pill, btn_sm, card_header, empty_state, glass_card, help_tip,
    hud_card, hud_card_stage, meter_colored, mini_sparkline, radial_ring, stacked_bar,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let is_pro = app.config.pro_mode;
    if !is_pro {
        let stage_h = ui.available_height().max(380.0);
        let stage_w = ui.available_width().max(320.0);
        show_singularity_stage(app, ui, theme, Vec2::new(stage_w, stage_h), false);
    } else {
        // Pro Mode Top Bento: Responsive 61/39 Asymmetric Engineering Bento (zero overflow!)
        let total_w = ui.available_width();
        let gap = 14.0;
        let bento_h = 468.0;

        if total_w >= 780.0 {
            let left_w = ((total_w - gap) * 0.61).floor();
            let right_w = (total_w - gap - left_w).max(260.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = gap;
                ui.allocate_ui_with_layout(
                    Vec2::new(left_w, bento_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        show_singularity_stage(app, ui, theme, Vec2::new(left_w, bento_h), true);
                    },
                );
                ui.allocate_ui_with_layout(
                    Vec2::new(right_w, bento_h),
                    Layout::top_down(Align::Min),
                    |ui| {
                        show_pro_subsystem_stack(app, ui, theme);
                    },
                );
            });
        } else {
            show_singularity_stage(app, ui, theme, Vec2::new(total_w, 380.0), true);
            ui.add_space(12.0);
            show_pro_subsystem_stack(app, ui, theme);
        }

        ui.add_space(16.0);

        // Synchronized 4-Panel Live Telemetry Charts
        crate::ui::charts::show(app, ui, theme);

        ui.add_space(16.0);

        // Recent Governor Activity Ledger
        show_recent_ledger(app, ui, theme);
    }
}

fn show_singularity_stage(
    app: &mut QuasarApp,
    ui: &mut Ui,
    theme: &QuasarTheme,
    size: Vec2,
    is_pro: bool,
) {
    let (stage_rect, _) = ui.allocate_exact_size(size, Sense::hover());

    // Rounded dark stage frame backdrop (matches WGSL stage corner radius)
    ui.painter().rect(
        stage_rect,
        CornerRadius::same(R_STAGE),
        Color32::from_rgb(5, 6, 10),
        Stroke::new(1.0, theme.border),
        StrokeKind::Inside,
    );

    // 1) Native wgpu Gargantua × 5D Bulk canvas (clipped inside stage_rect)
    let inner_rect = stage_rect.shrink(1.0);
    let accent_hex = app.accent_hex();
    let is_dark = app.is_dark();
    app.singularity.ios_glass_enabled = theme.material == SurfaceMaterial::IosGlass;
    let snap_clone = app.snap.clone();
    if let Some(clicked_pid) =
        app.singularity
            .show(ui, inner_rect, Some(&snap_clone), &accent_hex, is_dark)
    {
        app.inspect_process(clicked_pid);
    }

    let mut stage_lenses: Vec<(Rect, u8)> = Vec::with_capacity(14);

    // 2) Event Horizon Reclamation Core centered inside pitch-black shadow
    if app.singularity.horizon_core.visible {
        paint_event_horizon_core(app, ui, stage_rect);
    }

    // 3) Floating Process Satellite Hover Tooltip
    if let Some(hp) = app.singularity.hovered_proc.clone() {
        let tip_x = (stage_rect.left() + hp.local_pos.x + 14.0)
            .clamp(stage_rect.left() + 12.0, (stage_rect.right() - 210.0).max(stage_rect.left() + 12.0));
        let tip_y = (stage_rect.top() + hp.local_pos.y - 38.0)
            .clamp(stage_rect.top() + 12.0, (stage_rect.bottom() - 60.0).max(stage_rect.top() + 12.0));
        Area::new(egui::Id::unique("singularity_proc_tooltip"))
            .order(Order::Tooltip)
            .fixed_pos(Pos2::new(tip_x, tip_y))
            .interactable(false)
            .show(ui.ctx(), |ui| {
                hud_card(ui, theme, R_WELL, Margin::symmetric(10, 6), |ui| {
                    ui.horizontal(|ui| {
                        ui.label(RichText::new(&hp.name).size(11.5).strong().color(theme.fg));
                        let st_tone = match hp.status {
                            "Restrained" => Tone::Warn,
                            "EcoQoS" => Tone::Ok,
                            _ => Tone::Accent,
                        };
                        badge(ui, theme, hp.status, st_tone, false);
                    });
                    ui.label(
                        RichText::new(format!(
                            "CPU {} · {} · Click",
                            fmt_pct(hp.cpu_pct, 1),
                            fmt_mb(hp.working_set_mb, 0)
                        ))
                        .size(10.5)
                        .monospace()
                        .color(theme.fg_muted),
                    );
                });
            });
    }

    // 4) Top HUD Row: Top-Left Vitality Pill + Top-Right Mode/Camera/Legend Pills
    let pad = 14.0;
    let top_rect = Rect::from_min_max(
        Pos2::new(stage_rect.left() + pad, stage_rect.top() + pad),
        Pos2::new(stage_rect.right() - pad, stage_rect.top() + 68.0),
    );
    let mut top_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(top_rect)
            .layout(Layout::left_to_right(Align::Min)),
    );

    // Top-Left Vitality Ring Pill (compact in narrow Pro stage so it never collides with mode controls)
    let compact_top = stage_rect.width() < 860.0;
    if compact_top && is_pro {
        // Pro Mode already displays Vitality + CPU/RAM/GPU in the TitleBar; keep stage HUD clean
        let vit_r = hud_card_stage(&mut top_ui, theme, R_PILL, Margin::symmetric(8, 3), |ui| {
            ui.set_min_height(H_STAGE_INNER);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 6.0;
                let vit = app.snap.vitality_score;
                let vit_col = if vit >= 75 {
                    theme.ok
                } else if vit >= 45 {
                    theme.warn
                } else {
                    theme.danger
                };
                radial_ring(ui, theme, 24.0, vit as f32, 2.5, vit_col, &format!("{vit}"));
                ui.label(
                    RichText::new(intent_label(&app.snap.active_intent_mode))
                        .size(11.0)
                        .strong()
                        .color(theme.fg),
                );
            });
        });
        stage_lenses.push((vit_r.response.rect, R_PILL));
    } else {
        let vit_r = hud_card_stage(&mut top_ui, theme, R_PILL, Margin::symmetric(10, 6), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                let vit = app.snap.vitality_score;
                let vit_col = if vit >= 75 {
                    theme.ok
                } else if vit >= 45 {
                    theme.warn
                } else {
                    theme.danger
                };
                radial_ring(ui, theme, 34.0, vit as f32, 3.0, vit_col, &format!("{vit}"));
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(intent_label(&app.snap.active_intent_mode))
                                .size(11.5)
                                .strong()
                                .color(theme.fg),
                        );
                        ui.label(
                            RichText::new(format!("· {}", persona_label(&app.config.persona)))
                                .size(10.5)
                                .color(theme.fg_subtle),
                        );
                        help_tip(
                            ui,
                            theme,
                            "Vitality (0–100) summarizes overall PC smoothness from CPU, RAM, DPC latency, and I/O. Intent Modes tune how Quasar balances speed vs. silence (Adaptive, Focus, Throughput, Quiet).",
                        );
                    });
                    let gpu_str = app
                        .snap
                        .gpu
                        .util_pct
                        .map(|g| format!("  GPU {g:.0}%"))
                        .unwrap_or_default();
                    ui.label(
                        RichText::new(format!(
                            "CPU {:.0}%  RAM {}%{gpu_str}",
                            app.snap.total_cpu_pct, app.snap.memory.load_pct
                        ))
                        .size(10.5)
                        .monospace()
                        .color(theme.fg_muted),
                    );
                });
            });
        });
        stage_lenses.push((vit_r.response.rect, R_PILL));
    }

    // Top-Right Stage Mode + Camera + Legend
    let mut legend_anchor = Pos2::new(stage_rect.right() - 350.0, stage_rect.top() + 62.0);
    let mut legend_trigger_rect = egui::Rect::NOTHING;
    top_ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;

        // ? Legend Pill (exact same 30px height, capsule arc & GPU glass pass as Mode/Camera pills)
        let leg_card = hud_card_stage(ui, theme, R_PILL, Margin::symmetric(4, 3), |ui| {
            stage_pill_btn(ui, theme, "? Legend", app.legend_open)
        });
        let leg_r = leg_card.inner;
        legend_trigger_rect = leg_card.response.rect;
        legend_anchor = Pos2::new(
            (leg_card.response.rect.right() - 336.0).max(10.0),
            leg_card.response.rect.bottom() + 6.0,
        );
        stage_lenses.push((leg_card.response.rect, R_PILL));
        if leg_r.clicked() {
            app.legend_open = !app.legend_open;
            if app.legend_open {
                app.palette_open = false;
                app.quick_tune_open = false;
                app.active_view_legend = None;
            }
        }

        // Camera / Auto-Orbit / Reset / Pause Pill (inside RTL parent -> list right-to-left so it displays LTR cleanly!)
        let cam_r = hud_card_stage(ui, theme, R_PILL, Margin::symmetric(5, 3), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 3.0;
                let paused = app.singularity.paused;
                if stage_icon_label_btn(
                    ui,
                    theme,
                    if paused { Icon::Play } else { Icon::Pause },
                    None,
                    paused,
                )
                .on_hover_text(if paused {
                    "Resume GPU stage"
                } else {
                    "Pause GPU stage (0% GPU)"
                })
                .clicked()
                {
                    app.singularity.paused = !paused;
                }
                if stage_icon_label_btn(ui, theme, Icon::Reset, None, false)
                    .on_hover_text("Reset camera angle")
                    .clicked()
                {
                    app.singularity.reset_camera();
                }
                if stage_icon_label_btn(ui, theme, Icon::Orbit, None, app.singularity.auto_orbit)
                    .on_hover_text("Toggle Auto-Orbit")
                    .clicked()
                {
                    app.singularity.auto_orbit = !app.singularity.auto_orbit;
                }
                if stage_icon_label_btn(
                    ui,
                    theme,
                    Icon::Camera,
                    Some(app.singularity.camera_preset.label()),
                    false,
                )
                .on_hover_text("Cycle camera preset (Horizon / Vortex / 5D Inside)")
                .clicked()
                {
                    let next = app.singularity.camera_preset.next();
                    app.singularity.apply_preset(next);
                }
            });
        });
        stage_lenses.push((cam_r.response.rect, R_PILL));

        // Mode Radio Pill: Singularity × 5D | Gargantua | 5D Bulk (inside RTL parent -> reversed order displays LTR!)
        let mode_r = hud_card_stage(ui, theme, R_PILL, Margin::symmetric(4, 3), |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let labels = if compact_top {
                    [
                        (SingularityMode::Bulk, "5D"),
                        (SingularityMode::Gargantua, "Gargantua"),
                        (SingularityMode::Fusion, "Fusion"),
                    ]
                } else {
                    [
                        (SingularityMode::Bulk, "5D Bulk"),
                        (SingularityMode::Gargantua, "Gargantua"),
                        (SingularityMode::Fusion, "Singularity × 5D"),
                    ]
                };
                for (m, lbl) in labels {
                    if stage_pill_btn(ui, theme, lbl, app.singularity.mode == m).clicked() {
                        app.singularity.mode = m;
                    }
                }
            });
        });
        stage_lenses.push((mode_r.response.rect, R_PILL));
    });

    // Collapsible Legend Popover
    if app.legend_open {
        let leg_pop = Area::new(egui::Id::unique("singularity_legend_popover"))
            .order(Order::Foreground)
            .fixed_pos(legend_anchor)
            .show(ui.ctx(), |ui| {
                crate::ui::widgets::popover_card(ui, theme, 14, |ui| {
                    ui.set_width(326.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("READING THE SINGULARITY")
                                .size(11.0)
                                .strong()
                                .color(theme.accent_text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_ghost(ui, theme, "×").clicked() {
                                app.legend_open = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    let items = [
                        (Color32::from_rgb(245, 194, 107), "Accretion Disk", "Spin speed, turbulence & heat mirror live CPU load and boost clocks."),
                        (theme.accent, "Photon Ring", "Calm thin rim = low kernel DPC; rapid shimmer = DPC latency spike."),
                        (theme.info, "Shockwave Ripple", "Expands from the core whenever Quasar applies a governor action."),
                        (theme.violet, "5D Bulk Lattice", "5 synchronized telemetry axes: CPU · RAM · GPU · NVMe · Network."),
                        (Color32::from_rgb(125, 211, 252), "Orbiting Processes", "Apps orbit the Singularity (heaviest glow brightest & closest). Exited, trimmed, or restrained apps spiral into the Event Horizon — hover or click any star to inspect."),
                        (theme.ok, "Vitality Score (0–100)", "Single live health score blending CPU headroom, RAM pressure, DPC latency, and disk/network smoothness."),
                        (theme.warn, "Intent Modes", "Adaptive reacts automatically · Focus prioritizes the foreground app · Throughput maximizes sustained speed · Quiet favors cool, silent efficiency."),
                    ];
                    for (dot, title, detail) in items {
                        ui.horizontal_top(|ui| {
                            let (dr, _) = ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                            ui.painter().circle_filled(dr.center(), 4.0, dot);
                            ui.vertical(|ui| {
                                ui.label(RichText::new(title).size(11.5).strong().color(theme.fg));
                                ui.label(RichText::new(detail).size(11.0).color(theme.fg_muted));
                            });
                        });
                        ui.add_space(4.0);
                    }
                });
            });
        let dismiss = ui.ctx().input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !leg_pop.response.rect.contains(p) && !legend_trigger_rect.contains(p)
                    }))
        });
        if dismiss {
            app.legend_open = false;
        }
    }

    // 5) Standard Mode Orbital Telemetry Pods (Left Wing & Right Wing)
    if !is_pro && stage_rect.width() >= 820.0 {
        show_orbital_wings(app, ui, theme, stage_rect, &mut stage_lenses);
    }

    // 6) Bottom HUD Row: Hardware Signature | Top Load Orbiters | Foreground App & Workload Status
    let bot_rect = Rect::from_min_max(
        Pos2::new(stage_rect.left() + pad, stage_rect.bottom() - 42.0),
        Pos2::new(stage_rect.right() - pad, stage_rect.bottom() - 12.0),
    );
    show_bottom_hud_row(app, ui, theme, bot_rect, &mut stage_lenses);

    // Feed exact floating HUD rects to the live GPU iOS 26 Liquid Glass refraction pass!
    app.singularity.set_glass_lenses(inner_rect, &stage_lenses);
}

fn show_orbital_wings(
    app: &mut QuasarApp,
    ui: &mut Ui,
    theme: &QuasarTheme,
    stage: Rect,
    lenses: &mut Vec<(Rect, u8)>,
) {
    let pod_w = (stage.width() * 0.178).clamp(206.0, 236.0);
    let pod_inner_w = pod_w - 22.0;
    let pod_inner_h: f32 = 86.0;
    let pod_outer_h = pod_inner_h + 22.0;
    let pod_gap: f32 = 10.0;
    let safe_top = stage.top() + 72.0;
    let safe_bot = stage.bottom() - 56.0;
    let avail_h = (safe_bot - safe_top).max(260.0);
    let wing_h = (pod_outer_h * 3.0 + pod_gap * 2.0).min(avail_h);
    let mid_y = (safe_top + (avail_h - wing_h) * 0.5).max(safe_top);

    // Slice last 45 history points for sparklines
    let hist: Vec<_> = app
        .history
        .iter()
        .rev()
        .take(45)
        .cloned()
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    let cpu_sp: Vec<f32> = hist.iter().map(|p| p.cpu).collect();
    let gpu_sp: Vec<f32> = hist.iter().map(|p| p.gpu_util).collect();
    let disk_sp: Vec<f32> = hist.iter().map(|p| p.disk_read_mb + p.disk_write_mb).collect();
    let net_sp: Vec<f32> = hist.iter().map(|p| p.net_rx_kb + p.net_tx_kb).collect();

    let avg_mhz = if app.snap.cores.is_empty() {
        0
    } else {
        (app.snap.cores.iter().map(|c| c.current_mhz as u64).sum::<u64>()
            / app.snap.cores.len() as u64) as u32
    };

    // LEFT WING: Compute · Memory · GPU
    let left_rect = Rect::from_min_size(Pos2::new(stage.left() + 16.0, mid_y), Vec2::new(pod_w, wing_h));
    let mut left_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(left_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    left_ui.spacing_mut().item_spacing.y = 10.0;

    // Pod 1: Compute
    let cpu_tone = load_tone(app.snap.total_cpu_pct, 65.0, 85.0);
    let cpu_col = match cpu_tone {
        Tone::Danger => theme.danger,
        Tone::Warn => theme.warn,
        _ => theme.accent,
    };
    let comp_card = hud_card_stage(&mut left_ui, theme, R_CARD, Margin::same(11), |ui| {
        ui.set_width(pod_inner_w);
        ui.set_min_height(pod_inner_h);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(pod_inner_w, H_BTN_SM),
            Layout::left_to_right(Align::Center),
            |ui| {
                icon(ui, Icon::Cpu, 13.0, theme.accent_text);
                ui.label(RichText::new("Compute").size(11.0).strong().color(theme.fg_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    ui.label(
                        RichText::new(fmt_mhz(avg_mhz))
                            .size(10.5)
                            .monospace()
                            .color(theme.accent_text),
                    );
                });
            },
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(fmt_pct(app.snap.total_cpu_pct, 1))
                    .size(18.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let dpc_col = if app.snap.dpc_alert {
                    theme.danger
                } else if app.snap.total_dpc_pct >= 2.0 {
                    theme.warn
                } else {
                    theme.ok
                };
                ui.label(
                    RichText::new(format!("● DPC {}", fmt_pct(app.snap.total_dpc_pct, 1)))
                        .size(10.5)
                        .monospace()
                        .color(dpc_col),
                );
            });
        });
        mini_sparkline(ui, &cpu_sp, Some(100.0), cpu_col, 24.0);
    });
    lenses.push((comp_card.response.rect, R_CARD));
    if comp_card
        .response
        .interact(Sense::click())
        .on_hover_text("Click to inspect architectural 3D CPU Micro-Die")
        .clicked()
    {
        app.navigate(ViewId::Lab);
    }

    // Pod 2: Memory
    let mem_card = hud_card_stage(&mut left_ui, theme, R_CARD, Margin::same(11), |ui| {
        ui.set_width(pod_inner_w);
        ui.set_min_height(pod_inner_h);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(pod_inner_w, H_BTN_SM),
            Layout::left_to_right(Align::Center),
            |ui| {
                icon(ui, Icon::Memory, 13.0, theme.violet);
                ui.label(RichText::new("Memory").size(11.0).strong().color(theme.fg_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let busy = app.is_busy("pod_relieve");
                    if ui
                        .add_enabled_ui(!busy, |ui| {
                            btn_glass_pill(
                                ui,
                                theme,
                                Some(Icon::Sparkle),
                                if busy { "…" } else { "Relieve" },
                                Tone::Accent,
                            )
                        })
                        .inner
                        .clicked()
                    {
                        app.run_memory_reclaim("pod_relieve", "smartTrimCold");
                    }
                });
            },
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!("{}%", app.snap.memory.load_pct))
                    .size(18.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("{} free", fmt_mb(app.snap.memory.available_mb as f64, 0)))
                        .size(10.5)
                        .monospace()
                        .color(theme.fg_muted),
                );
            });
        });
        let m = &app.snap.memory;
        let (act_f, st_f) = if m.total_mb > 0 {
            let a = (m.used_mb as f32 / m.total_mb as f32).clamp(0.0, 1.0);
            let s = (m.cached_standby_mb as f32 / m.total_mb as f32).clamp(0.0, (1.0 - a).max(0.0));
            (a, s)
        } else {
            (0.0, 0.0)
        };
        ui.add_space(9.0);
        stacked_bar(ui, theme, &[(act_f, theme.violet), (st_f, theme.info)], 6.0);
        ui.add_space(9.0);
    });
    lenses.push((mem_card.response.rect, R_CARD));

    // Pod 3: GPU & Thermals
    let gpu_card = hud_card_stage(&mut left_ui, theme, R_CARD, Margin::same(11), |ui| {
        ui.set_width(pod_inner_w);
        ui.set_min_height(pod_inner_h);
        ui.spacing_mut().item_spacing.y = 4.0;
        let g = &app.snap.gpu;
        let gname = short_gpu_name(&g.name);
        ui.allocate_ui_with_layout(
            Vec2::new(pod_inner_w, H_BTN_SM),
            Layout::left_to_right(Align::Center),
            |ui| {
                icon(ui, Icon::Gpu, 13.0, theme.gpu_pink);
                ui.label(
                    RichText::new(if gname.is_empty() { "GPU" } else { gname.as_str() })
                        .size(11.0)
                        .strong()
                        .color(theme.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if let Some(t) = g.temp_c {
                        ui.label(
                            RichText::new(format!("{t}°C"))
                                .size(10.5)
                                .monospace()
                                .strong()
                                .color(theme.temp_color(Some(t), 68, 82)),
                        );
                    }
                });
            },
        );
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(
                    g.util_pct
                        .map(|u| fmt_pct(u, 0))
                        .unwrap_or_else(|| "DXGI".into()),
                )
                .size(18.0)
                .monospace()
                .strong()
                .color(theme.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let vram_str = match (g.vram_used_mb, g.vram_total_mb) {
                    (Some(u), Some(t)) => format!("{} / {}", fmt_mb(u as f64, 0), fmt_mb(t as f64, 0)),
                    _ => g.power_w.map(|w| format!("{w:.0}W")).unwrap_or_else(|| "--".into()),
                };
                ui.label(RichText::new(vram_str).size(10.0).monospace().color(theme.fg_muted));
            });
        });
        mini_sparkline(ui, &gpu_sp, Some(100.0), theme.gpu_pink, 24.0);
    });
    lenses.push((gpu_card.response.rect, R_CARD));

    // RIGHT WING: NVMe Storage · Network · Governor Pulse
    let right_rect = Rect::from_min_size(
        Pos2::new(stage.right() - 16.0 - pod_w, mid_y),
        Vec2::new(pod_w, wing_h),
    );
    let mut right_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(right_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    right_ui.spacing_mut().item_spacing.y = 10.0;

    // Pod 4: NVMe Storage
    let st_card = hud_card_stage(&mut right_ui, theme, R_CARD, Margin::same(11), |ui| {
        ui.set_width(pod_inner_w);
        ui.set_min_height(pod_inner_h);
        ui.spacing_mut().item_spacing.y = 4.0;
        let st = app.snap.storage.clone();
        let is_hdd = st.primary_media_type == "HDD";
        ui.allocate_ui_with_layout(
            Vec2::new(pod_inner_w, H_BTN_SM),
            Layout::left_to_right(Align::Center),
            |ui| {
                icon(ui, Icon::Storage, 13.0, theme.ok);
                ui.label(RichText::new("NVMe Storage").size(11.0).strong().color(theme.fg_muted));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let busy = app.is_busy("pod_retrim");
                    if ui
                        .add_enabled_ui(!busy, |ui| {
                            btn_glass_pill(
                                ui,
                                theme,
                                None,
                                if busy {
                                    "…"
                                } else if is_hdd {
                                    "Optimize"
                                } else {
                                    "ReTrim"
                                },
                                Tone::Ok,
                            )
                        })
                        .inner
                        .clicked()
                    {
                        app.optimize_volume("pod_retrim", "C:");
                    }
                });
            },
        );
        ui.horizontal(|ui| {
            let t_col = theme.temp_color(st.primary_temp_c, 52, 68);
            ui.label(
                RichText::new(
                    st.primary_temp_c
                        .map(|t| format!("{t}°C"))
                        .unwrap_or_else(|| "SMART".into()),
                )
                .size(18.0)
                .monospace()
                .strong()
                .color(t_col),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(fmt_mb_s(st.read_mb_s + st.write_mb_s))
                        .size(10.5)
                        .monospace()
                        .color(theme.fg_muted),
                );
            });
        });
        mini_sparkline(ui, &disk_sp, None, theme.ok, 24.0);
    });
    lenses.push((st_card.response.rect, R_CARD));

    // Pod 5: Network
    let net_card = hud_card_stage(&mut right_ui, theme, R_CARD, Margin::same(11), |ui| {
        ui.set_width(pod_inner_w);
        ui.set_min_height(pod_inner_h);
        ui.spacing_mut().item_spacing.y = 4.0;
        let doh = app
            .nic_advanced
            .as_ref()
            .map(|n| n.doh_enabled || n.doh_ipv6_enabled)
            .unwrap_or(false);
        ui.allocate_ui_with_layout(
            Vec2::new(pod_inner_w, H_BTN_SM),
            Layout::left_to_right(Align::Center),
            |ui| {
                icon(ui, Icon::Network, 13.0, theme.info);
                ui.label(RichText::new("Network").size(11.0).strong().color(theme.fg_muted));
                if doh {
                    badge(ui, theme, "DoH", Tone::Ok, false);
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let busy = app.is_busy("dns_bench");
                    if ui
                        .add_enabled_ui(!busy, |ui| {
                            btn_glass_pill(
                                ui,
                                theme,
                                Some(Icon::Sparkle),
                                if busy { "…" } else { "Race" },
                                Tone::Info,
                            )
                        })
                        .inner
                        .clicked()
                    {
                        app.benchmark_dns();
                    }
                });
            },
        );
        let net = &app.snap.network;
        let grade_col = net_grade_color(&net.bufferbloat_grade, theme);
        let algo = tcp_algo_label(app).unwrap_or_else(|| {
            if net.bufferbloat_grade.is_empty() {
                "Live"
            } else {
                net.bufferbloat_grade.as_str()
            }
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(
                    net.ping_ms
                        .map(|p| format!("{p:.0} ms"))
                        .unwrap_or_else(|| "-- ms".into()),
                )
                .size(18.0)
                .monospace()
                .strong()
                .color(theme.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("● {algo}"))
                        .size(10.5)
                        .monospace()
                        .color(grade_col),
                );
            });
        });
        mini_sparkline(ui, &net_sp, None, theme.info, 24.0);
    });
    lenses.push((net_card.response.rect, R_CARD));

    // Pod 6: Governor Pulse
    let pulse_card = hud_card_stage(&mut right_ui, theme, R_CARD, Margin::same(11), |ui| {
        ui.set_width(pod_inner_w);
        ui.set_min_height(pod_inner_h);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.allocate_ui_with_layout(
            Vec2::new(pod_inner_w, H_BTN_SM),
            Layout::left_to_right(Align::Center),
            |ui| {
                icon(ui, Icon::Pulse, 13.0, theme.accent_text);
                ui.label(
                    RichText::new("Governor Pulse")
                        .size(11.0)
                        .strong()
                        .color(theme.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("Pro Details ↗")
                                    .size(10.5)
                                    .strong()
                                    .color(theme.accent_text),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        app.set_pro_mode(true);
                        app.navigate(ViewId::Deck);
                    }
                });
            },
        );
        if let Some(entry) = app.ledger.first().cloned() {
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(RichText::new(&entry.action).size(11.5).strong().color(theme.fg));
                    ui.label(
                        RichText::new(format!("{} · {}", entry.target_name, fmt_ago(entry.timestamp_ms)))
                            .size(10.0)
                            .monospace()
                            .color(theme.fg_subtle),
                    );
                });
                if entry.undoable {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let bk = format!("undo-{}", entry.id);
                        if ui
                            .add_enabled_ui(!app.is_busy(&bk), |ui| {
                                btn_glass_pill(ui, theme, Some(Icon::Reset), "Undo", Tone::Neutral)
                            })
                            .inner
                            .clicked()
                        {
                            app.undo_ledger_entry(entry.id);
                        }
                    });
                }
            });
        } else {
            ui.label(
                RichText::new("Cruising smoothly — shockwaves pulse here on intervention.")
                    .size(11.0)
                    .color(theme.fg_muted),
            );
        }
    });
    lenses.push((pulse_card.response.rect, R_CARD));
}

fn show_bottom_hud_row(
    app: &mut QuasarApp,
    ui: &mut Ui,
    theme: &QuasarTheme,
    bot_rect: Rect,
    lenses: &mut Vec<(Rect, u8)>,
) {
    let mut bot_ui = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bot_rect)
            .layout(Layout::left_to_right(Align::Center)),
    );

    // Bottom-Left: Hardware Signature Pill
    let mut sig_parts = Vec::new();
    let cpu_s = short_cpu_name(&app.topology.cpu_name);
    if !cpu_s.is_empty() {
        sig_parts.push(cpu_s);
    }
    let gpu_s = short_gpu_name(&app.snap.gpu.name);
    if !gpu_s.is_empty() {
        sig_parts.push(gpu_s);
    }
    let st = &app.snap.storage;
    let media = if st.primary_media_type.contains("NVMe") {
        "NVMe"
    } else if st.primary_media_type.contains("SSD") {
        "SSD"
    } else if !st.primary_media_type.is_empty() {
        st.primary_media_type.as_str()
    } else {
        "Disk"
    };
    sig_parts.push(match st.primary_temp_c {
        Some(t) => format!("{media} {t}°C"),
        None => media.into(),
    });
    let sig_str = sig_parts.join(" · ");

    let sig_r = hud_card_stage(&mut bot_ui, theme, R_PILL, Margin::symmetric(12, 3), |ui| {
        ui.set_min_height(H_STAGE_INNER);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            icon(ui, Icon::Cpu, 13.0, theme.accent_text);
            ui.label(
                RichText::new(&sig_str)
                    .size(11.0)
                    .monospace()
                    .color(theme.fg),
            );
        });
    });
    lenses.push((sig_r.response.rect, R_PILL));

    // Bottom-Right: Foreground Process + Live Workload Status (exact same 30px height & GPU glass)
    bot_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let wk_r = hud_card_stage(ui, theme, R_PILL, Margin::symmetric(12, 3), |ui| {
            ui.set_min_height(H_STAGE_INNER);
            ui.horizontal(|ui| {
                let is_gaming = app.snap.detected_workload == "Gaming";
                let label = if is_gaming {
                    match app.snap.active_game_name.as_deref() {
                        Some(n) if !n.is_empty() => {
                            let short: String = n
                                .strip_suffix(".exe")
                                .or_else(|| n.strip_suffix(".EXE"))
                                .unwrap_or(n)
                                .chars()
                                .take(16)
                                .collect();
                            format!("● Gaming · {short}")
                        }
                        _ => "● Gaming".into(),
                    }
                } else {
                    format!("● {}", workload_label(&app.snap.detected_workload))
                };
                ui.label(
                    RichText::new(label)
                        .size(11.0)
                        .color(if is_gaming { theme.accent_text } else { theme.ok }),
                );
            });
        });
        lenses.push((wk_r.response.rect, R_PILL));
        if app.snap.foreground_pid > 0 && !app.snap.foreground_name.is_empty() {
            let fg_pid = app.snap.foreground_pid;
            let fg_name = app.snap.foreground_name.clone();
            let fg_card = hud_card_stage(ui, theme, R_PILL, Margin::symmetric(4, 3), |ui| {
                stage_pill_btn(ui, theme, &format!("{fg_name} ↗"), false)
            });
            lenses.push((fg_card.response.rect, R_PILL));
            if fg_card.inner.clicked() {
                app.inspect_process(fg_pid);
            }
        }
    });

    // Bottom-Center: Top 3 Load Consumers Pill (when stage wide enough)
    if bot_rect.width() >= 920.0 {
        let mut top3: Vec<_> = app
            .snap
            .processes
            .iter()
            .filter(|p| p.pid > 4 && p.name != "System Idle Process")
            .cloned()
            .collect();
        top3.sort_by(|a, b| {
            let sa = a.cpu_pct * 9.0 + a.working_set_mb as f32 * 0.012;
            let sb = b.cpu_pct * 9.0 + b.working_set_mb as f32 * 0.012;
            sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
        });
        top3.truncate(3);

        if !top3.is_empty() {
            let mut hovered_top: Option<u32> = None;
            let mut clicked_top: Option<u32> = None;
            let top_area = Area::new(egui::Id::unique("top_load_center_pill"))
                .order(Order::Middle)
                .pivot(egui::Align2::CENTER_CENTER)
                .fixed_pos(bot_rect.center())
                .show(ui.ctx(), |ui| {
                    hud_card_stage(ui, theme, R_PILL, Margin::symmetric(10, 3), |ui| {
                        ui.set_min_height(H_STAGE_INNER);
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 6.0;
                            ui.label(
                                RichText::new("TOP LOAD")
                                    .size(9.5)
                                    .strong()
                                    .color(theme.fg_subtle),
                            );
                            for p in &top3 {
                                let dot_col = if p.restrained_by_probalance || p.cpu_cap_pct.is_some() {
                                    Color32::from_rgb(255, 159, 67)
                                } else if p.is_foreground {
                                    Color32::from_rgb(255, 243, 214)
                                } else if p.eco_qos {
                                    Color32::from_rgb(52, 211, 153)
                                } else {
                                    theme.accent
                                };
                                let short_n: String = p.name.chars().take(13).collect();
                                let r = ui.add(
                                    egui::Button::new(
                                        RichText::new(format!(
                                            "● {short_n} {:.0}% {}",
                                            p.cpu_pct,
                                            fmt_mb(p.working_set_mb, 0)
                                        ))
                                        .size(10.5)
                                        .monospace()
                                        .color(dot_col),
                                    )
                                    .fill(Color32::TRANSPARENT)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(R_PILL))
                                    .min_size(Vec2::new(0.0, 22.0)),
                                );
                                if r.hovered() {
                                    hovered_top = Some(p.pid);
                                }
                                if r.clicked() {
                                    clicked_top = Some(p.pid);
                                }
                            }
                        });
                    });
                });
            lenses.push((top_area.response.rect, R_PILL));
            app.singularity.highlighted_pid = hovered_top;
            if let Some(pid) = clicked_top {
                app.inspect_process(pid);
            }
        }
    }
}

fn paint_event_horizon_core(app: &QuasarApp, ui: &Ui, stage_rect: Rect) {
    let center = Pos2::new(
        stage_rect.center().x,
        stage_rect.center().y + app.singularity.horizon_core.offset_y - 10.0,
    );
    let painter = ui.painter();

    if let Some(ref ev) = app.singularity.last_absorbed {
        let accent = match ev.kind {
            InfallKind::Trimmed => Color32::from_rgb(125, 211, 252),
            InfallKind::Restrained => Color32::from_rgb(252, 211, 77),
            InfallKind::Exited => Color32::from_rgb(216, 180, 254),
        };
        painter.text(
            Pos2::new(center.x, center.y - 18.0),
            egui::Align2::CENTER_CENTER,
            "● ABSORBED",
            egui::FontId::proportional(9.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 145),
        );
        painter.text(
            center,
            egui::Align2::CENTER_CENTER,
            &ev.name,
            egui::FontId::proportional(13.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 240),
        );
        painter.text(
            Pos2::new(center.x, center.y + 16.0),
            egui::Align2::CENTER_CENTER,
            &ev.detail,
            egui::FontId::monospace(10.0),
            accent,
        );
        return;
    }

    // Parse reclaimed MB & absorbed count from ledger
    let mut reclaimed_mb = app.singularity.session_reclaimed_mb as f64;
    let mut absorbed = app.singularity.session_absorbed;
    for e in &app.ledger {
        if !e.success {
            continue;
        }
        let low = e.action.to_lowercase();
        if e.subsystem == "SmartTrim"
            || low.contains("trim")
            || low.contains("reclaim")
            || low.contains("relieve")
            || low.contains("standby")
        {
            absorbed += 1;
            reclaimed_mb += parse_mb_from_text(&format!("{} {}", e.action, e.detail));
        } else if e.subsystem == "ProBalance"
            || e.subsystem == "JobCap"
            || low.contains("restrain")
            || low.contains("cap")
            || low.contains("ecoqos")
        {
            absorbed += 1;
        }
    }
    let restrained_now = app
        .snap
        .processes
        .iter()
        .filter(|p| p.restrained_by_probalance || p.cpu_cap_pct.is_some())
        .count();

    painter.text(
        Pos2::new(center.x, center.y - 22.0),
        egui::Align2::CENTER_CENTER,
        "EVENT HORIZON",
        egui::FontId::proportional(8.5),
        Color32::from_rgba_unmultiplied(255, 255, 255, 102),
    );

    if reclaimed_mb >= 1.0 {
        painter.text(
            Pos2::new(center.x, center.y - 2.0),
            egui::Align2::CENTER_CENTER,
            fmt_mb(reclaimed_mb, 0),
            egui::FontId::monospace(20.0),
            Color32::from_rgb(248, 250, 252),
        );
        painter.text(
            Pos2::new(center.x, center.y + 15.0),
            egui::Align2::CENTER_CENTER,
            "RECLAIMED",
            egui::FontId::proportional(9.5),
            Color32::from_rgba_unmultiplied(251, 191, 36, 210),
        );
    } else if restrained_now > 0 {
        painter.text(
            Pos2::new(center.x, center.y - 2.0),
            egui::Align2::CENTER_CENTER,
            format!("{restrained_now}"),
            egui::FontId::monospace(20.0),
            Color32::from_rgb(252, 211, 77),
        );
        painter.text(
            Pos2::new(center.x, center.y + 15.0),
            egui::Align2::CENTER_CENTER,
            if restrained_now == 1 {
                "HOG RESTRAINED"
            } else {
                "HOGS RESTRAINED"
            },
            egui::FontId::proportional(9.5),
            Color32::from_rgba_unmultiplied(253, 230, 138, 175),
        );
    } else {
        painter.text(
            Pos2::new(center.x, center.y - 2.0),
            egui::Align2::CENTER_CENTER,
            format!("{}", app.snap.vitality_score),
            egui::FontId::monospace(22.0),
            Color32::from_rgba_unmultiplied(255, 255, 255, 224),
        );
        painter.text(
            Pos2::new(center.x, center.y + 15.0),
            egui::Align2::CENTER_CENTER,
            "HORIZON CALM",
            egui::FontId::proportional(9.5),
            Color32::from_rgba_unmultiplied(255, 255, 255, 122),
        );
    }

    let sub = if absorbed > 0 {
        format!(
            "{absorbed} absorbed · {} DPC",
            fmt_pct(app.snap.total_dpc_pct, 1)
        )
    } else {
        format!(
            "Auto-governing · {} DPC",
            fmt_pct(app.snap.total_dpc_pct, 1)
        )
    };
    painter.text(
        Pos2::new(center.x, center.y + 30.0),
        egui::Align2::CENTER_CENTER,
        sub,
        egui::FontId::monospace(9.5),
        Color32::from_rgba_unmultiplied(255, 255, 255, 110),
    );
}

fn show_pro_subsystem_stack(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    ui.spacing_mut().item_spacing.y = 8.0;

    // 1. Compute
    let avg_mhz = if app.snap.cores.is_empty() {
        0
    } else {
        (app.snap.cores.iter().map(|c| c.current_mhz as u64).sum::<u64>()
            / app.snap.cores.len() as u64) as u32
    };
    let cpu_tone = load_tone(app.snap.total_cpu_pct, 65.0, 85.0);
    let cpu_col = match cpu_tone {
        Tone::Danger => theme.danger,
        Tone::Warn => theme.warn,
        _ => theme.accent,
    };
    glass_card(ui, theme, 12, |ui| {
        ui.horizontal(|ui| {
            let ring_pos = ui.cursor().min;
            radial_ring(ui, theme, 42.0, app.snap.total_cpu_pct, 3.5, cpu_col, "");
            paint_icon(
                ui.painter(),
                Rect::from_center_size(ring_pos + Vec2::splat(21.0), Vec2::splat(16.0)),
                Icon::Cpu,
                cpu_col,
            );
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Compute").size(12.0).strong().color(theme.fg_muted));
                    ui.label(RichText::new(fmt_mhz(avg_mhz)).size(11.0).monospace().color(theme.accent_text));
                });
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(fmt_pct(app.snap.total_cpu_pct, 1))
                            .size(19.0)
                            .monospace()
                            .strong()
                            .color(theme.fg),
                    );
                    ui.label(
                        RichText::new(format!("● DPC {}", fmt_pct(app.snap.total_dpc_pct, 1)))
                            .size(11.0)
                            .monospace()
                            .color(if app.snap.dpc_alert { theme.danger } else { theme.ok }),
                    );
                    help_tip(
                        ui,
                        theme,
                        "DPC (Deferred Procedure Call) is time spent by hardware drivers interrupting the CPU. Lower is smoother; spikes above 2–4% can cause audio crackles or micro-stutter.",
                    );
                });
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if btn_sm(ui, theme, "Micro-Die ↗").clicked() {
                    app.navigate(ViewId::Lab);
                }
            });
        });
    });

    // 2. Memory
    glass_card(ui, theme, 12, |ui| {
        let m = app.snap.memory.clone();
        ui.horizontal(|ui| {
            icon(ui, Icon::Memory, 14.0, theme.violet);
            ui.label(RichText::new("Memory").size(12.0).strong().color(theme.fg_muted));
            ui.label(
                RichText::new(format!("{}%", m.load_pct))
                    .size(17.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
            );
            ui.label(
                RichText::new(format!("{} free", fmt_mb(m.available_mb as f64, 0)))
                    .size(11.0)
                    .monospace()
                    .color(theme.fg_subtle),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.is_busy("pro_relieve");
                if ui
                    .add_enabled_ui(!busy, |ui| {
                        btn_glass_pill(
                            ui,
                            theme,
                            Some(Icon::Sparkle),
                            if busy { "…" } else { "Relieve" },
                            Tone::Accent,
                        )
                    })
                    .inner
                    .clicked()
                {
                    app.run_memory_reclaim("pro_relieve", "smartTrimCold");
                }
            });
        });
        ui.add_space(4.0);
        let (af, sf) = if m.total_mb > 0 {
            let a = (m.used_mb as f32 / m.total_mb as f32).clamp(0.0, 1.0);
            let s = (m.cached_standby_mb as f32 / m.total_mb as f32).clamp(0.0, (1.0 - a).max(0.0));
            (a, s)
        } else {
            (0.0, 0.0)
        };
        stacked_bar(ui, theme, &[(af, theme.violet), (sf, theme.info)], 7.0);
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(RichText::new(format!("● Active {}", fmt_mb(m.used_mb as f64, 0))).size(10.0).monospace().color(theme.violet));
            ui.label(RichText::new(format!("● Standby {}", fmt_mb(m.cached_standby_mb as f64, 0))).size(10.0).monospace().color(theme.info));
            ui.label(RichText::new(format!("● Free {}", fmt_mb(m.free_zero_mb as f64, 0))).size(10.0).monospace().color(theme.fg_muted));
        });
    });

    // 3. GPU & Thermals
    glass_card(ui, theme, 12, |ui| {
        let g = app.snap.gpu.clone();
        ui.horizontal(|ui| {
            let gn = short_gpu_name(&g.name);
            icon(ui, Icon::Gpu, 14.0, theme.gpu_pink);
            ui.label(
                RichText::new(if gn.is_empty() { "GPU & Thermals" } else { gn.as_str() })
                    .size(12.0)
                    .strong()
                    .color(theme.fg),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let Some(t) = g.temp_c {
                    ui.label(
                        RichText::new(format!("{t}°C"))
                            .size(11.5)
                            .monospace()
                            .strong()
                            .color(theme.temp_color(Some(t), 68, 82)),
                    );
                } else {
                    badge(ui, theme, "DXGI", Tone::Neutral, false);
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(g.util_pct.map(|u| fmt_pct(u, 0)).unwrap_or_else(|| "DXGI".into()))
                    .size(17.0)
                    .monospace()
                    .strong()
                    .color(theme.fg),
            );
            if let Some(w) = g.power_w {
                ui.label(RichText::new(format!("{w:.0}W")).size(11.0).monospace().color(theme.fg_muted));
            }
            if let Some(c) = g.clock_mhz {
                ui.label(RichText::new(fmt_mhz(c)).size(11.0).monospace().color(theme.fg_subtle));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if let (Some(u), Some(t)) = (g.vram_used_mb, g.vram_total_mb) {
                    ui.label(
                        RichText::new(format!("VRAM {} / {}", fmt_mb(u as f64, 0), fmt_mb(t as f64, 0)))
                            .size(10.0)
                            .monospace()
                            .color(theme.fg_subtle),
                    );
                }
            });
        });
        let vram_pct = match (g.vram_used_mb, g.vram_total_mb) {
            (Some(u), Some(t)) if t > 0 => (u as f32 / t as f32) * 100.0,
            _ => 0.0,
        };
        meter_colored(ui, theme, vram_pct, theme.gpu_pink, 5.0);
    });

    // 4. Storage & NVMe
    glass_card(ui, theme, 12, |ui| {
        let st = app.snap.storage.clone();
        ui.horizontal(|ui| {
            let name = if st.primary_drive_name.is_empty() {
                "Primary System Drive"
            } else {
                st.primary_drive_name.as_str()
            };
            icon(ui, Icon::Storage, 14.0, theme.ok);
            ui.label(RichText::new(name).size(12.0).strong().color(theme.fg));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.is_busy("pro_retrim");
                if ui
                    .add_enabled_ui(!busy, |ui| {
                        btn_glass_pill(
                            ui,
                            theme,
                            None,
                            if st.primary_media_type == "HDD" { "Optimize" } else { "ReTrim" },
                            Tone::Ok,
                        )
                    })
                    .inner
                    .clicked()
                {
                    app.optimize_volume("pro_retrim", "C:");
                }
            });
        });
        ui.horizontal(|ui| {
            let tc = theme.temp_color(st.primary_temp_c, 52, 68);
            ui.label(
                RichText::new(
                    st.primary_temp_c
                        .map(|t| format!("{t}°C"))
                        .unwrap_or_else(|| "--°C".into()),
                )
                .size(11.5)
                .monospace()
                .strong()
                .color(tc),
            );
            ui.label(
                RichText::new(format!(
                    "R {}  W {}",
                    fmt_mb_s(st.read_mb_s),
                    fmt_mb_s(st.write_mb_s)
                ))
                .size(11.0)
                .monospace()
                .color(theme.fg_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(if st.trim_enabled { "TRIM Active" } else { "TRIM Off" })
                        .size(10.5)
                        .monospace()
                        .color(if st.trim_enabled { theme.ok } else { theme.warn }),
                );
            });
        });
    });

    // 5. Network
    glass_card(ui, theme, 12, |ui| {
        let net = app.snap.network.clone();
        let algo = tcp_algo_label(app);
        let doh = app
            .nic_advanced
            .as_ref()
            .map(|n| n.doh_enabled || n.doh_ipv6_enabled)
            .unwrap_or(false);
        ui.horizontal(|ui| {
            icon(ui, Icon::Network, 14.0, theme.info);
            ui.label(RichText::new("Network").size(12.0).strong().color(theme.fg_muted));
            if let Some(a) = algo {
                badge(ui, theme, a, if a == "BBR2" { Tone::Accent } else { Tone::Neutral }, false);
            }
            if doh {
                badge(ui, theme, "DoH", Tone::Ok, false);
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let busy = app.is_busy("dns_bench");
                if ui
                    .add_enabled_ui(!busy, |ui| {
                        btn_glass_pill(ui, theme, Some(Icon::Energy), "DNS Race", Tone::Info)
                    })
                    .inner
                    .clicked()
                {
                    app.benchmark_dns();
                }
            });
        });
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(
                    net.ping_ms
                        .map(|p| format!("{p:.0} ms"))
                        .unwrap_or_else(|| "-- ms".into()),
                )
                .size(17.0)
                .monospace()
                .strong()
                .color(theme.fg),
            );
            ui.label(
                RichText::new(format!(
                    "±{}",
                    net.jitter_ms
                        .map(|j| format!("{j:.1}ms"))
                        .unwrap_or_else(|| "--".into())
                ))
                .size(11.0)
                .monospace()
                .color(theme.fg_muted),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!("↓{}  ↑{}", fmt_kb_s(net.rx_kb_s), fmt_kb_s(net.tx_kb_s)))
                        .size(11.0)
                        .monospace()
                        .color(theme.info),
                );
            });
        });
    });
}

fn show_recent_ledger(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            Some("Explainable Decision Ledger"),
            "Recent Governor Activity",
            Some("Every adjustment Quasar makes is recorded in plain English with exact Windows API transparency and 1-click rollback."),
            |ui| {
                if btn_ghost(ui, theme, "Open Full Ledger ↗").clicked() {
                    app.set_pro_mode(true);
                    app.navigate(ViewId::Rules);
                }
            },
        );

        let recent: Vec<_> = app.ledger.iter().take(6).cloned().collect();
        if recent.is_empty() {
            empty_state(
                ui,
                theme,
                "All systems cruising smoothly",
                "Quasar is monitoring in the background. When ProBalance, SmartTrim, or your quick actions engage, they appear here with 1-click Undo.",
                |_| {},
            );
        } else {
            for entry in recent {
                let tone = if !entry.success {
                    Tone::Danger
                } else {
                    match entry.subsystem.as_str() {
                        "ProBalance" => Tone::Warn,
                        "SmartTrim" => Tone::Info,
                        "Energy" => Tone::Ok,
                        _ => Tone::Accent,
                    }
                };
                ui.horizontal(|ui| {
                    badge(ui, theme, &entry.subsystem, tone, false);
                    ui.vertical(|ui| {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&entry.action).size(12.5).strong().color(theme.fg));
                            ui.label(RichText::new("on").size(12.0).color(theme.fg_subtle));
                            ui.label(
                                RichText::new(&entry.target_name)
                                    .size(12.0)
                                    .monospace()
                                    .color(theme.accent_text),
                            );
                        });
                        ui.label(RichText::new(&entry.reason).size(11.5).color(theme.fg_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if entry.undoable {
                            let bk = format!("undo-{}", entry.id);
                            if ui
                                .add_enabled_ui(!app.is_busy(&bk), |ui| {
                                    btn_glass_pill(ui, theme, Some(Icon::Reset), "Undo", Tone::Neutral)
                                })
                                .inner
                                .clicked()
                            {
                                app.undo_ledger_entry(entry.id);
                            }
                        }
                        ui.label(
                            RichText::new(fmt_ago(entry.timestamp_ms))
                                .size(11.0)
                                .monospace()
                                .color(theme.fg_subtle),
                        );
                    });
                });
                ui.separator();
            }
        }
    });
}

fn stage_icon_label_btn(
    ui: &mut Ui,
    theme: &QuasarTheme,
    ic: Icon,
    label: Option<&str>,
    active: bool,
) -> egui::Response {
    let fg = if active { theme.accent_text } else { theme.fg_muted };
    let (galley, w) = if let Some(lbl) = label {
        let g = ui
            .painter()
            .layout_no_wrap(lbl.to_string(), egui::FontId::proportional(11.0), fg);
        let tw = g.size().x + 30.0;
        (Some(g), tw)
    } else {
        (None, 24.0)
    };
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if active {
            theme.accent_soft_strong
        } else if resp.hovered() {
            theme.surface_2_hover
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if active {
            Stroke::new(1.0, with_alpha(theme.accent_rgb, 0.42))
        } else {
            Stroke::NONE
        };
        ui.painter()
            .rect(rect, CornerRadius::same(R_PILL), fill, stroke, StrokeKind::Inside);
        let ic_fg = if active || resp.hovered() { fg } else { theme.fg_muted };
        if let Some(g) = galley {
            paint_icon(
                ui.painter(),
                Rect::from_center_size(Pos2::new(rect.left() + 13.0, rect.center().y), Vec2::splat(12.5)),
                ic,
                ic_fg,
            );
            ui.painter().galley(
                Pos2::new(rect.left() + 23.0, rect.center().y - g.size().y * 0.5),
                g,
                if resp.hovered() { theme.fg } else { fg },
            );
        } else {
            paint_icon(
                ui.painter(),
                Rect::from_center_size(rect.center(), Vec2::splat(12.5)),
                ic,
                ic_fg,
            );
        }
    }
    resp
}

fn stage_pill_btn(ui: &mut Ui, theme: &QuasarTheme, label: &str, active: bool) -> egui::Response {
    ui.add(
        egui::Button::new(
            RichText::new(label)
                .size(11.0)
                .strong()
                .color(if active { theme.accent_text } else { theme.fg_muted }),
        )
        .fill(if active {
            theme.accent_soft_strong
        } else {
            Color32::TRANSPARENT
        })
        .stroke(if active {
            Stroke::new(1.0, with_alpha(theme.accent_rgb, 0.42))
        } else {
            Stroke::NONE
        })
        .corner_radius(CornerRadius::same(R_PILL))
        .min_size(Vec2::new(24.0, H_STAGE_INNER)),
    )
}

fn net_grade_color(grade: &str, theme: &QuasarTheme) -> Color32 {
    let g = grade.to_uppercase();
    if g.starts_with('A') || g == "CRISP" {
        theme.ok
    } else if g == "B" || g == "GOOD" {
        theme.info
    } else if g == "C" || g == "ELEVATED" {
        theme.warn
    } else if g == "D" || g == "F" {
        theme.danger
    } else {
        theme.fg_subtle
    }
}

fn tcp_algo_label(app: &QuasarApp) -> Option<&'static str> {
    let p = app
        .tcp_stack
        .as_ref()?
        .congestion_provider
        .to_lowercase();
    if p.contains("bbr") {
        Some("BBR2")
    } else if p.contains("ctcp") {
        Some("CTCP")
    } else if p.contains("cubic") {
        Some("CUBIC")
    } else {
        None
    }
}

fn parse_mb_from_text(s: &str) -> f64 {
    let tokens: Vec<&str> = s.split_whitespace().collect();
    for w in tokens.windows(2) {
        let unit = w[1].trim_matches(|c: char| !c.is_alphabetic()).to_uppercase();
        if unit == "MB" || unit == "GB" {
            let num_s = w[0].trim_matches(|c: char| !c.is_ascii_digit() && c != '.');
            if let Ok(v) = num_s.parse::<f64>() {
                return if unit == "GB" { v * 1024.0 } else { v };
            }
        }
    }
    0.0
}
