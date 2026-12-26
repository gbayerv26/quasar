//! Memory & Standby List Governance View (1:1 port of MemoryView.tsx).

use egui::{Align, Color32, CornerRadius, Layout, Pos2, Rect, RichText, Sense, Ui, Vec2};

use crate::app::{ProcessSortKey, QuasarApp, ViewId};
use crate::sys::types::ProcessActionRequest;
use crate::ui::format::{fmt_mb, fmt_pct, smart_trim_guard, TrimGuard};
use crate::ui::theme::{load_tone, QuasarTheme, Tone};
use crate::ui::widgets::{
    badge, btn_danger, btn_ghost, btn_primary_sm, btn_sm, card_header, glass_card, glass_well,
    help_tip, legend_popover_button, meter, notice, page_header, stacked_bar, toggle_switch,
};

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let m = app.snap.memory.clone();

    let mut mem_guide_open = app.active_view_legend == Some(ViewId::Memory);
    let mut mem_guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · SmartTrim 2.5",
        "Memory & Standby List Governance",
        "Anti-thrash memory management: demotes cold background processes to MEMORY_PRIORITY_LOW before guarded working-set reclamation.",
        |ui| {
            let items = [
                (theme.accent, "Active Working Set", "RAM actively being used by running apps right now."),
                (theme.info, "Standby Cache (P0–P7)", "Recently closed files/apps kept in RAM so reopening feels instant. P0–P4 are cold/safe to clear; P5–P7 are warm active caches."),
                (theme.warn, "Modified Pages", "RAM changes waiting to be saved to your SSD before being freed."),
                (theme.fg_muted, "Commit Charge", "Total memory promised to apps (Physical RAM + Pagefile on disk). Staying below 80% avoids slowdowns."),
                (theme.ok, "Page Faults/s (Anti-Thrash)", "How often an app asks Windows for data not in RAM. Low = Cold (safe to trim). High = Warm (left alone to prevent lag)."),
                (theme.danger, "SmartTrim vs. Standby Purge", "SmartTrim gently trims idle background apps first. Standby Purge clears Windows' file cache directly (Low P0–P4 is safe; Full P0–P7 is emergency-only)."),
            ];
            mem_guide_opened = legend_popover_button(ui, theme, &mut mem_guide_open, "memory_guide", "Memory & Standby Guide", &items);
            badge(
                ui,
                theme,
                &format!(
                    "{}% Physical Load ({} / {})",
                    m.load_pct,
                    fmt_mb(m.used_mb as f64, 0),
                    fmt_mb(m.total_mb as f64, 0)
                ),
                load_tone(m.load_pct as f32, 75.0, 88.0),
                true,
            );
        },
    );
    if mem_guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Memory);
    } else if !mem_guide_open && app.active_view_legend == Some(ViewId::Memory) {
        app.active_view_legend = None;
    }

    // 1) Physical RAM & Commit Composition
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Physical RAM & Commit Composition",
            Some(&format!(
                "Available: {} · Commit Charge: {} / {}",
                fmt_mb(m.available_mb as f64, 0),
                fmt_mb(m.commit_used_mb as f64, 0),
                fmt_mb(m.commit_limit_mb as f64, 0)
            )),
            |ui| {
                ui.label(
                    RichText::new(fmt_pct(m.load_pct as f32, 0))
                        .size(18.0)
                        .monospace()
                        .strong()
                        .color(theme.fg),
                );
            },
        );

        let total = m.total_mb.max(1) as f32;
        let kernel = (m.kernel_paged_mb + m.kernel_nonpaged_mb) as f32;
        let active_ws = (m.used_mb as f32 - kernel).max(0.0);
        let segs = [
            ("Active Working Set", active_ws, theme.accent),
            ("Kernel Pool", kernel, theme.info),
            ("Modified", m.modified_mb as f32, theme.warn),
            ("Cached Standby", m.cached_standby_mb as f32, theme.ok),
            ("Free / Zeroed", m.free_zero_mb as f32, theme.surface_strong),
        ];
        let bar_segs: Vec<(f32, Color32)> = segs.iter().map(|&(_, v, c)| (v / total, c)).collect();
        stacked_bar(ui, theme, &bar_segs, 14.0);
        ui.add_space(10.0);

        ui.columns(5, |cols| {
            for (i, (lbl, mb, col)) in segs.into_iter().enumerate() {
                glass_well(&mut cols[i], theme, 8, |ui| {
                    ui.horizontal(|ui| {
                        let (dr, _) = ui.allocate_exact_size(Vec2::splat(8.0), Sense::hover());
                        ui.painter().circle_filled(dr.center(), 4.0, col);
                        ui.label(RichText::new(lbl).size(10.5).color(theme.fg_muted));
                    });
                    ui.label(
                        RichText::new(fmt_mb(mb as f64, 0))
                            .size(12.5)
                            .monospace()
                            .strong()
                            .color(theme.fg),
                    );
                });
            }
        });

        ui.add_space(10.0);
        let commit_pct = if m.commit_limit_mb > 0 {
            (m.commit_used_mb as f32 / m.commit_limit_mb as f32 * 100.0).clamp(0.0, 100.0)
        } else {
            0.0
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new("Virtual Commit Charge (RAM + Pagefile)").size(11.5).color(theme.fg_muted));
            help_tip(
                ui,
                theme,
                "Total memory reserved for apps across physical RAM and your SSD pagefile. If this hits 100%, apps can crash or freeze even when free RAM appears.",
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(
                    RichText::new(format!(
                        "{} / {} ({})",
                        fmt_mb(m.commit_used_mb as f64, 0),
                        fmt_mb(m.commit_limit_mb as f64, 0),
                        fmt_pct(commit_pct, 0)
                    ))
                    .size(11.5)
                    .monospace()
                    .color(theme.fg),
                );
            });
        });
        meter(ui, theme, commit_pct, 100.0, load_tone(commit_pct, 75.0, 90.0), 6.0);
    });

    ui.add_space(14.0);

    // 2) Middle Grid: 8-Priority Standby List (58%) | SmartTrim 2.5 Policy (42%)
    let total_w = ui.available_width();
    let gap = 14.0;
    let left_w = ((total_w - gap) * 0.58).max(260.0);
    let right_w = (total_w - gap - left_w).max(220.0);

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // Left: 8-Priority Standby List
        ui.allocate_ui_with_layout(Vec2::new(left_w, 0.0), Layout::top_down(Align::Min), |ui| {
            glass_card(ui, theme, 14, |ui| {
                let low_standby: u64 = m.standby_by_priority_mb[0..5].iter().sum();
                card_header(
                    ui,
                    theme,
                    None,
                    "Windows 8-Priority Standby List (P0–P7)",
                    Some("Pages P0–P4 are cold/demoted caches safe to reclaim; P5–P7 hold active warm file caches."),
                    |ui| {
                        if m.standby_breakdown_available {
                            badge(ui, theme, &format!("Low P0–P4: {}", fmt_mb(low_standby as f64, 0)), Tone::Ok, false);
                        }
                    },
                );

                if !m.standby_breakdown_available {
                    notice(
                        ui,
                        theme,
                        Tone::Info,
                        "Per-Priority Standby Telemetry Requires Elevation",
                        &format!(
                            "Total Standby Cache is {}. Querying individual P0–P7 buckets via NtQuerySystemInformation(80) requires Administrator elevation.",
                            fmt_mb(m.cached_standby_mb as f64, 0)
                        ),
                        |ui| {
                            if !app.privilege.is_elevated
                                && btn_primary_sm(ui, theme, "Restart Elevated (UAC)").clicked()
                            {
                                app.request_elevation();
                            }
                        },
                    );
                } else {
                    let max_mb = m
                        .standby_by_priority_mb
                        .iter()
                        .copied()
                        .max()
                        .unwrap_or(64)
                        .max(64) as f32;
                    let (chart_rect, _) = ui.allocate_exact_size(
                        Vec2::new(ui.available_width(), 156.0),
                        Sense::hover(),
                    );
                    let painter = ui.painter();
                    let col_w = chart_rect.width() / 8.0;
                    for (prio, &mb) in m.standby_by_priority_mb.iter().enumerate() {
                        let frac = (mb as f32 / max_mb).clamp(0.04, 1.0);
                        let bar_h = frac * (chart_rect.height() - 36.0);
                        let x0 = chart_rect.left() + prio as f32 * col_w + 8.0;
                        let x1 = chart_rect.left() + (prio + 1) as f32 * col_w - 8.0;
                        let y_bot = chart_rect.bottom() - 20.0;
                        let bar_rect = Rect::from_min_max(Pos2::new(x0, y_bot - bar_h), Pos2::new(x1, y_bot));
                        let fill = if prio <= 4 { theme.ok } else { theme.accent };
                        painter.rect_filled(bar_rect, CornerRadius::same(6), fill);
                        let top_lbl = if mb >= 1024 {
                            format!("{:.1}G", mb as f32 / 1024.0)
                        } else {
                            format!("{mb}M")
                        };
                        painter.text(
                            Pos2::new(bar_rect.center().x, bar_rect.top() - 8.0),
                            egui::Align2::CENTER_CENTER,
                            top_lbl,
                            egui::FontId::monospace(10.0),
                            theme.fg_muted,
                        );
                        painter.text(
                            Pos2::new(bar_rect.center().x, y_bot + 10.0),
                            egui::Align2::CENTER_CENTER,
                            format!("P{prio}"),
                            egui::FontId::monospace(10.5),
                            theme.fg,
                        );
                    }
                }

                ui.add_space(10.0);
                notice(
                    ui,
                    theme,
                    Tone::Neutral,
                    "Anti-Thrash Principle",
                    "SmartTrim 2.5 demotes cold idle apps to M2 first and trims only when page-fault velocity stays below your guard threshold.",
                    |_| {},
                );
                ui.add_space(10.0);

                ui.horizontal_wrapped(|ui| {
                    let b1 = app.is_busy("mem_cold");
                    if ui
                        .add_enabled_ui(!b1, |ui| btn_primary_sm(ui, theme, "SmartTrim Cold Processes"))
                        .inner
                        .clicked()
                    {
                        app.run_memory_reclaim("mem_cold", "smartTrimCold");
                    }
                    let b2 = app.is_busy("mem_low");
                    if ui
                        .add_enabled_ui(!b2, |ui| btn_sm(ui, theme, "Purge Low Standby (P0–P4)"))
                        .inner
                        .clicked()
                    {
                        app.run_memory_reclaim("mem_low", "purgeLowPriorityStandby");
                    }
                    if !app.memory_ui.confirm_emergency
                        && btn_danger(ui, theme, "Emergency Full Standby Purge").clicked()
                    {
                        app.memory_ui.confirm_emergency = true;
                    }
                });

                if app.memory_ui.confirm_emergency {
                    ui.add_space(8.0);
                    notice(
                        ui,
                        theme,
                        Tone::Danger,
                        "Confirm Emergency Full Standby Purge?",
                        "Flushes all P0–P7 standby pages immediately. Active apps may experience temporary disk reads while rebuilding warm file caches.",
                        |ui| {
                            if btn_danger(ui, theme, "Confirm Purge").clicked() {
                                app.memory_ui.confirm_emergency = false;
                                app.run_memory_reclaim("mem_emerg", "purgeStandbyEmergency");
                            }
                            if btn_sm(ui, theme, "Cancel").clicked() {
                                app.memory_ui.confirm_emergency = false;
                            }
                        },
                    );
                }
            });
        });

        // Right: SmartTrim 2.5 Policy
        ui.allocate_ui_with_layout(Vec2::new(right_w, 0.0), Layout::top_down(Align::Min), |ui| {
            glass_card(ui, theme, 14, |ui| {
                card_header(
                    ui,
                    theme,
                    None,
                    "SmartTrim 2.5 Policy",
                    Some("Automated cold-memory governance with page-fault velocity protection."),
                    |_| {},
                );

                let mut cfg = app.config.clone();
                let mut dirty = false;
                let mut live_preview = false;

                ui.horizontal(|ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new("Enable SmartTrim 2.5").size(12.5).strong().color(theme.fg));
                        ui.label(RichText::new("Automatically demote & trim cold background hogs under RAM pressure.").size(11.0).color(theme.fg_muted));
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if toggle_switch(ui, theme, &mut cfg.smart_trim_enabled, true) {
                            dirty = true;
                        }
                    });
                });
                ui.add_space(10.0);

                let en = cfg.smart_trim_enabled;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("RAM Pressure Threshold").size(12.0).color(theme.fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{}%", cfg.smart_trim_pressure_pct)).size(12.0).monospace().strong().color(theme.accent_text));
                    });
                });
                let r1 = ui.add_enabled(en, egui::Slider::new(&mut cfg.smart_trim_pressure_pct, 50..=95).show_value(false));
                if r1.changed() {
                    live_preview = true;
                }
                if r1.drag_stopped() || (r1.changed() && !r1.dragged()) {
                    dirty = true;
                }
                ui.label(RichText::new("Stage 1 demotion starts here; Stage 2 guarded trims activate at +5%.").size(10.5).color(theme.fg_subtle));
                ui.add_space(10.0);

                let mut min_ws = cfg.smart_trim_min_working_set_mb as u32;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Minimum Working Set").size(12.0).color(theme.fg));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{min_ws} MB")).size(12.0).monospace().strong().color(theme.accent_text));
                    });
                });
                let r2 = ui.add_enabled(en, egui::Slider::new(&mut min_ws, 64..=2048).step_by(64.0).show_value(false));
                if r2.changed() {
                    cfg.smart_trim_min_working_set_mb = min_ws as f64;
                    live_preview = true;
                }
                if r2.drag_stopped() || (r2.changed() && !r2.dragged()) {
                    cfg.smart_trim_min_working_set_mb = min_ws as f64;
                    dirty = true;
                }
                ui.label(RichText::new("Processes smaller than this are left untouched.").size(10.5).color(theme.fg_subtle));
                ui.add_space(10.0);

                let mut max_flt = cfg.smart_trim_max_faults_per_sec as u32;
                ui.horizontal(|ui| {
                    ui.label(RichText::new("Max Page Faults/s (Anti-Thrash Guard)").size(12.0).color(theme.fg));
                    help_tip(
                        ui,
                        theme,
                        "Prevents trimming apps that are actively pulling data into RAM. Lower values are safer/gentler; higher values trim more aggressively.",
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(RichText::new(format!("{max_flt}/s")).size(12.0).monospace().strong().color(theme.accent_text));
                    });
                });
                let r3 = ui.add_enabled(en, egui::Slider::new(&mut max_flt, 1..=50).show_value(false));
                if r3.changed() {
                    cfg.smart_trim_max_faults_per_sec = max_flt as f64;
                    live_preview = true;
                }
                if r3.drag_stopped() || (r3.changed() && !r3.dragged()) {
                    cfg.smart_trim_max_faults_per_sec = max_flt as f64;
                    dirty = true;
                }
                ui.label(RichText::new("Processes faulting faster than this are classified Warm and never trimmed.").size(10.5).color(theme.fg_subtle));

                if dirty {
                    app.update_config(cfg);
                } else if live_preview {
                    app.config = cfg;
                }
            });
        });
    });

    ui.add_space(14.0);

    // 3) Process Memory Explorer (Top 25)
    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            None,
            "Process Memory Explorer (Top 25)",
            Some("Demote cold bloat, trim working sets, or jump straight into the Process Inspector."),
            |ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut app.memory_ui.search)
                        .hint_text("Search memory consumers...")
                        .desired_width(210.0),
                );
            },
        );

        let q = app.memory_ui.search.trim().to_lowercase();
        let cfg = app.config.clone();
        let mut list: Vec<_> = app
            .snap
            .processes
            .iter()
            .filter(|p| {
                q.is_empty()
                    || p.name.to_lowercase().contains(&q)
                    || p.pid.to_string().contains(&q)
            })
            .cloned()
            .collect();
        let sk = app.memory_ui.sort_key;
        let desc = app.memory_ui.sort_desc;
        list.sort_by(|a, b| {
            let ord = match sk {
                ProcessSortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
                ProcessSortKey::PrivateMb => a.private_mb.total_cmp(&b.private_mb),
                ProcessSortKey::PageFaults => a.page_faults_per_sec.total_cmp(&b.page_faults_per_sec),
                ProcessSortKey::MemoryPriority => a.memory_priority.cmp(&b.memory_priority),
                _ => a.working_set_mb.total_cmp(&b.working_set_mb),
            };
            let ord = if desc { ord.reverse() } else { ord };
            ord.then_with(|| b.working_set_mb.total_cmp(&a.working_set_mb))
        });
        list.truncate(25);

        let mut inspect_pid: Option<u32> = None;
        let mut demote_pid: Option<u32> = None;
        let mut trim_pid: Option<u32> = None;

        egui::Grid::new("mem_explorer_grid")
            .num_columns(7)
            .striped(true)
            .spacing(Vec2::new(10.0, 6.0))
            .show(ui, |ui| {
                for lbl in ["Process", "Working Set", "Private", "Faults/s", "Prio", "Guard", "Actions"] {
                    ui.label(RichText::new(lbl).size(11.0).strong().color(theme.fg_subtle));
                }
                ui.end_row();

                for p in &list {
                    let locked = p.is_protected || p.pid <= 4;
                    let g = smart_trim_guard(p, &cfg);
                    let g_tone = match g {
                        TrimGuard::Cold => Tone::Ok,
                        TrimGuard::Warm => Tone::Warn,
                        TrimGuard::Game => Tone::Accent,
                        TrimGuard::Protected | TrimGuard::Foreground => Tone::Info,
                        _ => Tone::Neutral,
                    };
                    ui.horizontal(|ui| {
                        let nm: String = p.name.chars().take(24).collect();
                        ui.label(RichText::new(nm).size(12.0).strong().color(theme.fg));
                        ui.label(RichText::new(format!("PID {}", p.pid)).size(10.0).monospace().color(theme.fg_subtle));
                    });
                    ui.label(RichText::new(fmt_mb(p.working_set_mb, 0)).size(11.5).monospace().strong().color(theme.fg));
                    ui.label(RichText::new(fmt_mb(p.private_mb, 0)).size(11.5).monospace().color(theme.fg_muted));
                    ui.label(RichText::new(format!("{:.1}/s", p.page_faults_per_sec)).size(11.5).monospace().color(theme.fg_muted));
                    ui.label(RichText::new(format!("M{}", p.memory_priority)).size(11.5).monospace().color(theme.fg_muted));
                    badge(ui, theme, g.label(), g_tone, false);
                    ui.horizontal(|ui| {
                        if ui.add_enabled_ui(!locked, |ui| btn_sm(ui, theme, "Demote")).inner.clicked() {
                            demote_pid = Some(p.pid);
                        }
                        if ui.add_enabled_ui(!locked, |ui| btn_sm(ui, theme, "Trim")).inner.clicked() {
                            trim_pid = Some(p.pid);
                        }
                        if btn_ghost(ui, theme, "Inspect ↗").clicked() {
                            inspect_pid = Some(p.pid);
                        }
                    });
                    ui.end_row();
                }
            });

        if let Some(pid) = demote_pid {
            app.apply_process_action(
                Some("mem_demote"),
                ProcessActionRequest {
                    pid,
                    memory_priority: Some(2),
                    ..Default::default()
                },
            );
        }
        if let Some(pid) = trim_pid {
            app.apply_process_action(
                Some("mem_trim"),
                ProcessActionRequest {
                    pid,
                    trim_working_set: Some(true),
                    ..Default::default()
                },
            );
        }
        if let Some(pid) = inspect_pid {
            app.inspect_process(pid);
        }
    });
}
