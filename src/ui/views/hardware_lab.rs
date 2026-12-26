//! CPU Micro-Die Hardware Lab View (1:1 port of HardwareLabView.tsx).

use std::collections::{BTreeMap, HashMap};

use egui::{Align, Area, Color32, CornerRadius, Layout, Margin, Order, Pos2, RichText, Sense, Stroke, Ui, Vec2};

use crate::app::{QuasarApp, ViewId};
use crate::gpu::silicon_die::DieCameraPreset;
use crate::sys::types::CoreTelemetry;
use crate::ui::format::{fmt_cache_kb, fmt_mb, fmt_mb_s, fmt_mhz, fmt_pct};
use crate::ui::icons::Icon;
use crate::ui::theme::{load_color, load_tone, with_alpha, QuasarTheme, Tone, R_CONTROL, R_WELL};
use crate::ui::widgets::{
    badge, btn_glass_pill, btn_sm, card_header, chip, empty_state, eyebrow, glass_card, glass_well,
    help_tip, hud_card, legend_popover_button, meter, page_header,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let topo = app.topology.clone();
    let snap = app.snap.clone();

    if app.selected_core_id.is_none() {
        app.selected_core_id = topo.cores.first().map(|c| c.id);
    }

    let mut guide_open = app.active_view_legend == Some(ViewId::Lab);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "CPU Micro-Die Hardware Lab",
        if topo.cpu_name.is_empty() {
            "Discovering Processor Topology..."
        } else {
            &topo.cpu_name
        },
        "",
        |ui| {
            let items = [
                (theme.accent, "P-Core (Performance)", "High-speed main cores built for games, active apps, and heavy single-thread bursts."),
                (theme.ok, "E-Core (Efficiency)", "Smaller, low-power cores ideal for background tasks, downloads, and multitasking."),
                (theme.info, "CCD / Cache Domain", "A group of cores sharing ultra-fast L3 cache. Keeping an app inside one domain reduces memory delay."),
                (theme.fg_muted, "SMT (Hyper-Threading)", "A second virtual thread sharing the same physical core. Useful for multitasking; disabling it can lower jitter for some apps."),
                (theme.danger, "DPC Latency", "Time a core spends handling hardware driver interrupts. Low is smooth; sustained >2–4% can cause audio pops or frame stutter."),
                (theme.warn, "Core Heat / Load", "Brighter bars and taller 3D pillars show busier cores. Parked cores are temporarily asleep in a power-saving state."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "lab_guide", "CPU Micro-Die Guide", &items);
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Lab);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Lab) {
        app.active_view_legend = None;
    }

    // Topology badge strip
    ui.horizontal_wrapped(|ui| {
        if !topo.vendor.is_empty() {
            badge(ui, theme, &topo.vendor, Tone::Accent, false);
        }
        badge(
            ui,
            theme,
            &format!("{}C / {}T", topo.physical_cores, topo.logical_processors),
            Tone::Neutral,
            false,
        );
        if topo.is_hybrid {
            badge(ui, theme, "Hybrid Architecture", Tone::Info, true);
        }
        badge(
            ui,
            theme,
            &format!(
                "L2 {} · L3 {}",
                fmt_cache_kb(topo.l2_cache_kb),
                fmt_cache_kb(topo.l3_cache_kb)
            ),
            Tone::Neutral,
            false,
        );
        badge(
            ui,
            theme,
            &format!(
                "{} {}",
                topo.cache_domains,
                if topo.cache_domains == 1 {
                    "Cache Domain"
                } else {
                    "Cache Domains"
                }
            ),
            Tone::Neutral,
            false,
        );
        if topo.numa_nodes > 1 {
            badge(ui, theme, &format!("{} NUMA Nodes", topo.numa_nodes), Tone::Neutral, false);
        }
        if !snap.gpu.name.is_empty() {
            badge(ui, theme, &snap.gpu.name, Tone::Info, false);
        }
        ui.label(
            RichText::new(format!("{} RAM", fmt_mb(topo.total_memory_mb as f64, 0)))
                .size(11.5)
                .monospace()
                .color(theme.fg_muted),
        );
    });
    ui.add_space(12.0);

    // 1) 3D Silicon Micro-Die Card
    let total_w = ui.available_width().floor().max(320.0);
    let win_h = ui.ctx().viewport_rect().height();
    let stage_h = if app.config.pro_mode {
        (win_h - 330.0).clamp(300.0, 430.0)
    } else {
        (win_h - 355.0).clamp(280.0, 410.0)
    };
    let stage_card_inner_w = (total_w - 2.0).max(318.0);

    glass_card(ui, theme, 0, |ui| {
        ui.set_width(stage_card_inner_w);
        ui.set_max_width(stage_card_inner_w);

        // Top control bar
        egui::Frame::NONE
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                let bar_w = (stage_card_inner_w - 28.0).max(260.0);
                ui.set_width(bar_w);
                ui.set_max_width(bar_w);
                let render_presets = |app: &mut QuasarApp, ui: &mut Ui| {
                    crate::ui::icons::icon(ui, Icon::Camera, 13.0, theme.accent_text);
                    eyebrow(ui, theme, "Camera");
                    ui.add_space(6.0);
                    for (preset, lbl) in [
                        (DieCameraPreset::Hero, "Hero Iso"),
                        (DieCameraPreset::Top, "Top-Down"),
                        (DieCameraPreset::Horizon, "Horizon"),
                    ] {
                        if chip(ui, theme, lbl, app.silicon_die.camera_preset == preset).clicked() {
                            app.silicon_die.apply_preset(preset);
                        }
                    }
                };
                let render_actions = |app: &mut QuasarApp, ui: &mut Ui| {
                    let paused = app.silicon_die.paused;
                    if btn_glass_pill(
                        ui,
                        theme,
                        Some(if paused { Icon::Play } else { Icon::Pause }),
                        if paused { "Resume" } else { "Pause" },
                        if paused { Tone::Accent } else { Tone::Neutral },
                    )
                    .clicked()
                    {
                        app.silicon_die.paused = !paused;
                    }
                    if btn_glass_pill(ui, theme, Some(Icon::Reset), "Reset Camera", Tone::Neutral)
                        .clicked()
                    {
                        app.silicon_die.reset_camera();
                    }
                    if btn_glass_pill(
                        ui,
                        theme,
                        Some(Icon::Orbit),
                        "Auto-Orbit",
                        if app.silicon_die.auto_orbit { Tone::Accent } else { Tone::Neutral },
                    )
                    .clicked()
                    {
                        app.silicon_die.auto_orbit = !app.silicon_die.auto_orbit;
                    }
                };
                if bar_w >= 720.0 {
                    ui.horizontal(|ui| {
                        render_presets(app, ui);
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            render_actions(app, ui);
                        });
                    });
                } else {
                    ui.horizontal_wrapped(|ui| render_presets(app, ui));
                    ui.add_space(6.0);
                    ui.horizontal_wrapped(|ui| render_actions(app, ui));
                }
            });

        // 3D wgpu Viewport
        let (stage_rect, _) = ui.allocate_exact_size(
            Vec2::new(stage_card_inner_w, stage_h),
            Sense::hover(),
        );
        let aura = with_alpha(theme.accent_rgb, if theme.is_dark { 0.08 } else { 0.07 });
        ui.painter().rect_filled(stage_rect, 0.0, Color32::from_rgb(7, 9, 15));
        ui.painter()
            .circle_filled(stage_rect.center(), stage_h * 0.55, aura);

        let accent_hex = app.accent_hex();
        let is_dark = app.is_dark();
        if let Some(clicked) = app.silicon_die.show(
            ui,
            stage_rect,
            Some(&topo),
            Some(&snap),
            app.selected_core_id,
            &accent_hex,
            is_dark,
        ) {
            app.selected_core_id = Some(clicked);
        }

        // Bottom-left lithography legend overlay
        let leg_rect = egui::Rect::from_min_size(
            Pos2::new(stage_rect.left() + 12.0, stage_rect.bottom() - 32.0),
            Vec2::new((stage_rect.width() - 24.0).max(120.0), 26.0),
        );
        let mut leg_ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(leg_rect)
                .layout(Layout::left_to_right(Align::Center)),
        );
        badge(&mut leg_ui, theme, "P-Core / Primary", Tone::Accent, true);
        badge(&mut leg_ui, theme, "E-Core", Tone::Ok, true);
        badge(&mut leg_ui, theme, "Thermal / Fabric", Tone::Warn, true);
        badge(&mut leg_ui, theme, "SMT / Parked", Tone::Neutral, true);
        if app.silicon_die.paused {
            leg_ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                badge(ui, theme, "Micro-Die Paused · 0% GPU", Tone::Warn, false);
            });
        }

        // Floating Core Hover HUD
        if let Some(hud) = app.silicon_die.hover_hud.clone() {
            let hx = (stage_rect.left() + hud.local_pos.x + 14.0)
                .clamp(stage_rect.left() + 10.0, (stage_rect.right() - 216.0).max(stage_rect.left() + 10.0));
            let hy = (stage_rect.top() + hud.local_pos.y - 12.0)
                .clamp(stage_rect.top() + 10.0, (stage_rect.bottom() - 96.0).max(stage_rect.top() + 10.0));
            Area::new(egui::Id::unique("silicon_die_hover_hud"))
                .order(Order::Tooltip)
                .fixed_pos(Pos2::new(hx, hy))
                .interactable(false)
                .show(ui.ctx(), |ui| {
                    hud_card(ui, theme, R_WELL, Margin::same(10), |ui| {
                        ui.set_width(196.0);
                        ui.label(RichText::new(&hud.title).size(11.5).strong().color(theme.fg));
                        ui.label(RichText::new(&hud.subtitle).size(10.0).color(theme.fg_muted));
                        ui.add_space(4.0);
                        ui.columns(3, |cols| {
                            cols[0].label(RichText::new("Load").size(9.5).color(theme.fg_subtle));
                            cols[0].label(
                                RichText::new(&hud.load_str)
                                    .size(11.5)
                                    .monospace()
                                    .strong()
                                    .color(theme.tone_color(hud.load_tone)),
                            );
                            cols[1].label(RichText::new("Clock").size(9.5).color(theme.fg_subtle));
                            cols[1].label(
                                RichText::new(&hud.clock_str)
                                    .size(11.5)
                                    .monospace()
                                    .strong()
                                    .color(theme.ok),
                            );
                            cols[2].label(RichText::new("DPC").size(9.5).color(theme.fg_subtle));
                            cols[2].label(
                                RichText::new(&hud.dpc_str)
                                    .size(11.5)
                                    .monospace()
                                    .strong()
                                    .color(theme.tone_color(hud.dpc_tone)),
                            );
                        });
                    });
                });
        }

        // Bottom Stage Telemetry Bar
        egui::Frame::NONE
            .inner_margin(Margin::symmetric(14, 10))
            .show(ui, |ui| {
                let bar_w = (stage_card_inner_w - 28.0).max(260.0);
                ui.set_width(bar_w);
                ui.set_max_width(bar_w);
                let ping = snap
                    .network
                    .ping_ms
                    .map(|p| format!("{} ms", p.round() as i32))
                    .unwrap_or_else(|| "—".into());
                let render_metrics_rtl = |ui: &mut Ui| {
                    ui.spacing_mut().item_spacing.x = 12.0;
                    ui.label(RichText::new(format!("Ping {ping}")).size(11.0).monospace().color(theme.fg_muted));
                    ui.label(
                        RichText::new(format!("I/O {}", fmt_mb_s(snap.storage.read_mb_s + snap.storage.write_mb_s)))
                            .size(11.0)
                            .monospace()
                            .color(theme.fg_muted),
                    );
                    if !snap.gpu.name.is_empty() {
                        let gs = snap.gpu.util_pct.map(|u| fmt_pct(u, 0)).unwrap_or_else(|| "—".into());
                        let ts = snap.gpu.temp_c.map(|t| format!(" · {t}°C")).unwrap_or_default();
                        ui.label(RichText::new(format!("GPU {gs}{ts}")).size(11.0).monospace().color(theme.fg_muted));
                    }
                    ui.label(RichText::new(format!("RAM {}%", snap.memory.load_pct)).size(11.0).monospace().color(theme.fg_muted));
                    ui.label(
                        RichText::new(format!("DPC {}", fmt_pct(snap.total_dpc_pct, 1)))
                            .size(11.0)
                            .monospace()
                            .color(if snap.dpc_alert { theme.danger } else { theme.fg }),
                    );
                    ui.label(
                        RichText::new(format!("CPU {}", fmt_pct(snap.total_cpu_pct, 1)))
                            .size(11.0)
                            .monospace()
                            .strong()
                            .color(theme.fg),
                    );
                };
                if bar_w >= 860.0 {
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new("Drag to orbit · Scroll to zoom · Click any core to inspect")
                                .size(11.5)
                                .color(theme.fg_muted),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), render_metrics_rtl);
                    });
                } else {
                    ui.label(
                        RichText::new("Drag to orbit · Scroll to zoom · Click any core to inspect")
                            .size(11.0)
                            .color(theme.fg_muted),
                    );
                    ui.add_space(4.0);
                    ui.horizontal_wrapped(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        ui.label(
                            RichText::new(format!("CPU {}", fmt_pct(snap.total_cpu_pct, 1)))
                                .size(11.0)
                                .monospace()
                                .strong()
                                .color(theme.fg),
                        );
                        ui.label(
                            RichText::new(format!("DPC {}", fmt_pct(snap.total_dpc_pct, 1)))
                                .size(11.0)
                                .monospace()
                                .color(if snap.dpc_alert { theme.danger } else { theme.fg }),
                        );
                        ui.label(RichText::new(format!("RAM {}%", snap.memory.load_pct)).size(11.0).monospace().color(theme.fg_muted));
                        if !snap.gpu.name.is_empty() {
                            let gs = snap.gpu.util_pct.map(|u| fmt_pct(u, 0)).unwrap_or_else(|| "—".into());
                            let ts = snap.gpu.temp_c.map(|t| format!(" · {t}°C")).unwrap_or_default();
                            ui.label(RichText::new(format!("GPU {gs}{ts}")).size(11.0).monospace().color(theme.fg_muted));
                        }
                        ui.label(
                            RichText::new(format!("I/O {}", fmt_mb_s(snap.storage.read_mb_s + snap.storage.write_mb_s)))
                                .size(11.0)
                                .monospace()
                                .color(theme.fg_muted),
                        );
                        ui.label(RichText::new(format!("Ping {ping}")).size(11.0).monospace().color(theme.fg_muted));
                    });
                }
            });
    });

    ui.add_space(16.0);

    // 2) Bottom Split: Logical Core Matrix (57%) | Selected Core Detail Panel (43%)
    // Stacks vertically when narrow so neither card ever clips off-screen.
    let core_map: HashMap<u32, &CoreTelemetry> = snap.cores.iter().map(|c| (c.id, c)).collect();
    let gap = 14.0;
    let stacked = total_w < 900.0;
    let left_w = if stacked {
        total_w
    } else {
        ((total_w - gap) * 0.57).floor().max(320.0)
    };
    let right_w = if stacked {
        total_w
    } else {
        (total_w - gap - left_w).floor().max(280.0)
    };

    let render_matrix_card = |app: &mut QuasarApp, ui: &mut Ui, box_w: f32| {
        let card_inner_w = (box_w - 30.0).max(240.0);
        glass_card(ui, theme, 14, |ui| {
            ui.set_width(card_inner_w);
            ui.set_max_width(card_inner_w);
            let p_count = topo.cores.iter().filter(|c| c.core_kind == "P-Core").count();
            let e_count = topo.cores.iter().filter(|c| c.core_kind == "E-Core").count();
            let pk_count = topo.cores.iter().filter(|c| c.parked).count();
            card_header(
                ui,
                theme,
                Some("2D Accessible Topology Map"),
                "Logical Core Matrix",
                Some("Grouped by L3 / CCD cache domain. Click any logical processor to inspect telemetry."),
                |ui| {
                    if pk_count > 0 {
                        badge(ui, theme, &format!("{pk_count} Parked"), Tone::Neutral, false);
                    }
                    if e_count > 0 {
                        badge(ui, theme, &format!("{e_count} E-Core"), Tone::Ok, false);
                    }
                    if p_count > 0 {
                        badge(ui, theme, &format!("{p_count} P-Core"), Tone::Accent, false);
                    }
                },
            );

            let mut by_dom: BTreeMap<u32, Vec<_>> = BTreeMap::new();
            for c in &topo.cores {
                by_dom.entry(c.cache_domain_id).or_default().push(c);
            }

            if by_dom.is_empty() {
                empty_state(
                    ui,
                    theme,
                    "Awaiting Processor Topology",
                    "Logical core enumeration has not returned yet.",
                    |_| {},
                );
            } else {
                let well_inner_w = (card_inner_w - 22.0).max(210.0);
                for (dom_id, list) in by_dom {
                    let avg_load = if list.is_empty() {
                        0.0
                    } else {
                        list.iter()
                            .map(|c| core_map.get(&c.id).map(|t| t.usage_pct).unwrap_or(0.0))
                            .sum::<f32>()
                            / list.len() as f32
                    };
                    let max_dpc = list
                        .iter()
                        .map(|c| core_map.get(&c.id).map(|t| t.dpc_pct).unwrap_or(0.0))
                        .fold(0.0f32, f32::max);

                    glass_well(ui, theme, 10, |ui| {
                        ui.set_width(well_inner_w);
                        ui.set_max_width(well_inner_w);
                        ui.horizontal(|ui| {
                            ui.label(
                                RichText::new(format!("Cache Domain {dom_id}"))
                                    .size(12.5)
                                    .strong()
                                    .color(theme.fg),
                            );
                            help_tip(
                                ui,
                                theme,
                                "A Cache Domain (CCD / L3 cluster) groups cores that share the same fast L3 memory pool. Threads staying in the same domain communicate faster.",
                            );
                            badge(ui, theme, &format!("{} threads", list.len()), Tone::Neutral, false);
                            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                if max_dpc >= 2.0 {
                                    badge(
                                        ui,
                                        theme,
                                        &format!("Peak DPC {}", fmt_pct(max_dpc, 1)),
                                        if max_dpc >= 4.0 { Tone::Danger } else { Tone::Warn },
                                        false,
                                    );
                                }
                                ui.label(
                                    RichText::new(format!("Avg {}", fmt_pct(avg_load, 0)))
                                        .size(11.0)
                                        .monospace()
                                        .color(theme.fg_muted),
                                );
                            });
                        });
                        ui.add_space(6.0);

                        // Fixed-size custom-painted core tiles so egui::Grid never inflates past well_inner_w.
                        let tile_gap = 6.0;
                        let cols = ((well_inner_w + tile_gap) / 106.0)
                            .floor()
                            .clamp(2.0, 6.0) as usize;
                        let tile_w = ((well_inner_w - (cols - 1) as f32 * tile_gap) / cols as f32)
                            .floor()
                            .max(76.0);
                        let tile_h = 54.0;

                        for row in list.chunks(cols) {
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = tile_gap;
                                for c in row {
                                    let ct = core_map.get(&c.id).copied();
                                    let usage = ct.map(|t| t.usage_pct).unwrap_or(0.0);
                                    let mhz = ct.map(|t| t.current_mhz).unwrap_or(0);
                                    let sel = app.selected_core_id == Some(c.id);
                                    let kind_lbl = if c.parked {
                                        "PARK"
                                    } else if c.core_kind == "E-Core" {
                                        "E"
                                    } else if c.core_kind == "P-Core" {
                                        if c.smt_sibling { "P·SMT" } else { "P" }
                                    } else if c.smt_sibling {
                                        "SMT"
                                    } else {
                                        "C"
                                    };

                                    let (rect, resp) = ui.allocate_exact_size(
                                        Vec2::new(tile_w, tile_h),
                                        Sense::click(),
                                    );
                                    if ui.is_rect_visible(rect) {
                                        let bg = if sel {
                                            theme.accent_soft
                                        } else if resp.hovered() {
                                            theme.surface
                                        } else {
                                            theme.surface_2
                                        };
                                        let stroke = Stroke::new(
                                            1.0,
                                            if sel {
                                                theme.accent
                                            } else if resp.hovered() {
                                                theme.hud_pill_border
                                            } else {
                                                theme.border
                                            },
                                        );
                                        let p = ui.painter();
                                        p.rect(
                                            rect,
                                            CornerRadius::same(R_CONTROL),
                                            bg,
                                            stroke,
                                            egui::StrokeKind::Inside,
                                        );

                                        let pad_x = 8.0;
                                        let left_x = rect.left() + pad_x;
                                        let right_x = rect.right() - pad_x;

                                        // Row 1: Core ID (left) + Kind tag (right)
                                        let id_g = p.layout_no_wrap(
                                            format!("C{}", c.id),
                                            egui::FontId::monospace(11.0),
                                            theme.fg,
                                        );
                                        p.galley(Pos2::new(left_x, rect.top() + 6.0), id_g, theme.fg);

                                        let kind_col = if c.core_kind == "E-Core" {
                                            theme.ok
                                        } else if c.parked {
                                            theme.fg_subtle
                                        } else {
                                            theme.accent_text
                                        };
                                        let kind_g = p.layout_no_wrap(
                                            kind_lbl.to_string(),
                                            egui::FontId::proportional(9.5),
                                            kind_col,
                                        );
                                        p.galley(
                                            Pos2::new(right_x - kind_g.size().x, rect.top() + 7.0),
                                            kind_g,
                                            kind_col,
                                        );

                                        // Row 2: Utilization % (left) + Clock GHz (right)
                                        let use_g = p.layout_no_wrap(
                                            fmt_pct(usage, 0),
                                            egui::FontId::monospace(10.5),
                                            theme.fg,
                                        );
                                        p.galley(Pos2::new(left_x, rect.top() + 23.0), use_g, theme.fg);

                                        let clk_txt = if mhz > 0 {
                                            format!("{:.1}G", mhz as f32 / 1000.0)
                                        } else {
                                            "—".into()
                                        };
                                        let clk_g = p.layout_no_wrap(
                                            clk_txt,
                                            egui::FontId::monospace(10.0),
                                            theme.fg_subtle,
                                        );
                                        p.galley(
                                            Pos2::new(right_x - clk_g.size().x, rect.top() + 23.5),
                                            clk_g,
                                            theme.fg_subtle,
                                        );

                                        // Row 3: Load meter bar
                                        let bar_rect = egui::Rect::from_min_max(
                                            Pos2::new(left_x, rect.bottom() - 10.0),
                                            Pos2::new(right_x, rect.bottom() - 5.0),
                                        );
                                        p.rect_filled(bar_rect, CornerRadius::same(3), theme.switch_off);
                                        let fill_frac = (usage.max(if c.parked { 6.0 } else { 4.0 }) / 100.0)
                                            .clamp(0.0, 1.0);
                                        let fill_col = if c.parked {
                                            Color32::from_rgba_unmultiplied(148, 163, 184, 115)
                                        } else {
                                            load_color(usage, theme.accent_rgb)
                                        };
                                        let fill_rect = egui::Rect::from_min_size(
                                            bar_rect.min,
                                            Vec2::new(bar_rect.width() * fill_frac, bar_rect.height()),
                                        );
                                        p.rect_filled(fill_rect, CornerRadius::same(3), fill_col);
                                    }
                                    if resp.clicked() {
                                        app.selected_core_id = Some(c.id);
                                    }
                                }
                            });
                            ui.add_space(tile_gap);
                        }
                    });
                    ui.add_space(8.0);
                }
            }
        });
    };

    let render_detail_card = |app: &mut QuasarApp, ui: &mut Ui, box_w: f32| {
        let card_inner_w = (box_w - 30.0).max(240.0);
        glass_card(ui, theme, 14, |ui| {
            ui.set_width(card_inner_w);
            ui.set_max_width(card_inner_w);
            let sel_info = app
                .selected_core_id
                .and_then(|id| topo.cores.iter().find(|c| c.id == id))
                .cloned();
            let Some(core) = sel_info else {
                empty_state(
                    ui,
                    theme,
                    "No Core Selected",
                    "Select a logical core in the 3D Silicon Die or the 2D Logical Core Matrix to inspect its live telemetry and topology attributes.",
                    |_| {},
                );
                return;
            };

            let ct = core_map.get(&core.id).copied();
            let usage = ct.map(|c| c.usage_pct).unwrap_or(0.0);
            let dpc = ct.map(|c| c.dpc_pct).unwrap_or(0.0);
            let cur_mhz = ct.map(|c| c.current_mhz).unwrap_or(0);
            let max_mhz = ct.map(|c| c.max_mhz).unwrap_or(0);

            card_header(
                ui,
                theme,
                Some("Selected Processor Telemetry"),
                &format!("Logical Core #{}", core.id),
                None,
                |ui| {
                    let cur_idx = topo.cores.iter().position(|c| c.id == core.id).unwrap_or(0);
                    if btn_sm(ui, theme, ">").clicked() && !topo.cores.is_empty() {
                        app.selected_core_id = Some(topo.cores[(cur_idx + 1) % topo.cores.len()].id);
                    }
                    if btn_sm(ui, theme, "<").clicked() && !topo.cores.is_empty() {
                        let prev = if cur_idx == 0 { topo.cores.len() - 1 } else { cur_idx - 1 };
                        app.selected_core_id = Some(topo.cores[prev].id);
                    }
                },
            );

            ui.horizontal_wrapped(|ui| {
                badge(
                    ui,
                    theme,
                    &core.core_kind,
                    if core.core_kind == "E-Core" { Tone::Ok } else { Tone::Accent },
                    false,
                );
                if core.smt_sibling {
                    badge(ui, theme, "SMT Sibling", Tone::Info, false);
                }
                badge(
                    ui,
                    theme,
                    if core.parked { "Parked" } else { "Active" },
                    if core.parked { Tone::Neutral } else { Tone::Ok },
                    true,
                );
            });
            ui.add_space(10.0);

            // Telemetry Meters
            let well_inner_w = (card_inner_w - 22.0).max(210.0);
            glass_well(ui, theme, 10, |ui| {
                ui.set_width(well_inner_w);
                ui.set_max_width(well_inner_w);
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Core Utilization").size(11.5).color(theme.fg_muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(fmt_pct(usage, 1)).size(12.0).monospace().strong().color(theme.fg));
                    });
                });
                meter(ui, theme, usage, 100.0, load_tone(usage, 65.0, 85.0), 6.0);
                ui.add_space(6.0);

                let dpc_tone = if dpc >= 4.0 { Tone::Danger } else if dpc >= 2.0 { Tone::Warn } else { Tone::Ok };
                ui.horizontal(|ui| {
                    ui.label(RichText::new("DPC / Interrupt Latency").size(11.5).color(theme.fg_muted));
                    help_tip(
                        ui,
                        theme,
                        "Deferred Procedure Call (DPC) time measures how busy this core is servicing hardware drivers (GPU, network, audio). Under 2% is healthy.",
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(fmt_pct(dpc, 2)).size(12.0).monospace().strong().color(theme.tone_color(dpc_tone)));
                    });
                });
                meter(ui, theme, dpc, 15.0, dpc_tone, 6.0);
                ui.add_space(6.0);

                ui.horizontal(|ui| {
                    ui.label(RichText::new("Clock Frequency").size(11.5).color(theme.fg_muted));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!(
                                "{} / {}",
                                if cur_mhz > 0 { fmt_mhz(cur_mhz) } else { "—".into() },
                                if max_mhz > 0 { fmt_mhz(max_mhz) } else { "—".into() }
                            ))
                            .size(11.5)
                            .monospace()
                            .color(theme.accent_text),
                        );
                    });
                });
                let clk_pct = if max_mhz > 0 {
                    (cur_mhz as f32 / max_mhz as f32 * 100.0).min(100.0)
                } else {
                    0.0
                };
                meter(ui, theme, clk_pct, 100.0, Tone::Accent, 6.0);
            });

            ui.add_space(10.0);

            // 2-Column 10-cell Topology Spec Grid (strictly width-clamped)
            let specs = [
                ("Core ID", format!("#{}", core.id)),
                ("Win32 CPU Set ID", format!("{} (0x{:X})", core.cpu_set_id, core.cpu_set_id)),
                ("Physical Core", format!("Core {}", core.physical_core_index)),
                ("SMT Thread", if core.smt_sibling { "Secondary (SMT)".into() } else { "Primary".into() }),
                ("Efficiency Class", format!("Class {} ({})", core.efficiency_class, core.core_kind)),
                ("Cache Domain", format!("Domain {}", core.cache_domain_id)),
                ("NUMA Node", format!("Node {}", core.numa_node)),
                ("Core Parking", if core.parked { "Parked (C-State)".into() } else { "Unparked (Active)".into() }),
                ("Current / Max MHz", if cur_mhz > 0 { format!("{cur_mhz} / {max_mhz} MHz") } else { "—".into() }),
                ("Load / DPC %", format!("{} / {}", fmt_pct(usage, 1), fmt_pct(dpc, 1))),
            ];
            let cell_gap = 8.0;
            let cell_outer_w = ((card_inner_w - cell_gap) * 0.5).floor().max(110.0);
            let cell_inner_w = (cell_outer_w - 18.0).max(92.0);
            for pair in specs.chunks(2) {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = cell_gap;
                    for (k, v) in pair {
                        ui.allocate_ui_with_layout(
                            Vec2::new(cell_outer_w, 0.0),
                            Layout::top_down(Align::Min),
                            |ui| {
                                ui.set_max_width(cell_outer_w);
                                glass_well(ui, theme, 8, |ui| {
                                    ui.set_width(cell_inner_w);
                                    ui.set_max_width(cell_inner_w);
                                    ui.label(RichText::new(*k).size(10.0).color(theme.fg_subtle));
                                    ui.label(
                                        RichText::new(v)
                                            .size(11.0)
                                            .monospace()
                                            .strong()
                                            .color(theme.fg),
                                    );
                                });
                            },
                        );
                    }
                });
                ui.add_space(cell_gap);
            }
        });
    };

    if stacked {
        render_matrix_card(app, ui, left_w);
        ui.add_space(gap);
        render_detail_card(app, ui, right_w);
    } else {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = gap;
            ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_max_width(left_w);
                render_matrix_card(app, ui, left_w);
            });
            ui.allocate_ui_with_layout(Vec2::new(right_w, 0.0), Layout::top_down(Align::Min), |ui| {
                ui.set_max_width(right_w);
                render_detail_card(app, ui, right_w);
            });
        });
    }
}
