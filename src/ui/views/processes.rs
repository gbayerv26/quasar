//! Processes & Kernel Control View + Embedded Kernel Process Inspector.

use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, ScrollArea, Sense, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::app::{ProcessLens, ProcessSortKey, QuasarApp, ViewId};
use crate::sys::types::{ProcessActionRequest, ProcessEntry, ProcessRule};
use crate::ui::format::{fmt_kb_s, fmt_mb, fmt_pct, now_ms, smart_trim_guard, TrimGuard};
use crate::ui::icons::{paint_icon, Icon};
use crate::ui::theme::{load_tone, with_alpha, QuasarTheme, Tone, R_BUTTON, R_TAG};
use crate::ui::widgets::{
    badge, btn_ghost, btn_primary, btn_primary_sm, btn_sm, chip, empty_state, eyebrow, glass_card,
    glass_well, help_tip, legend_popover_button, meter, notice, page_header, segmented,
};

const ROW_H: f32 = 34.0;

fn prio_rank(p: &str) -> u8 {
    match p {
        "Idle" => 1,
        "BelowNormal" => 2,
        "Normal" => 3,
        "AboveNormal" => 4,
        "High" => 5,
        "Realtime" => 6,
        _ => 0,
    }
}

fn guard_tone(g: TrimGuard) -> Tone {
    match g {
        TrimGuard::Cold => Tone::Ok,
        TrimGuard::Warm => Tone::Warn,
        TrimGuard::Game => Tone::Accent,
        TrimGuard::Protected | TrimGuard::Foreground => Tone::Info,
        TrimGuard::Excluded | TrimGuard::BelowMinWs => Tone::Neutral,
    }
}

fn short_prio(p: &str) -> &str {
    match p {
        "BelowNormal" => "Below",
        "AboveNormal" => "Above",
        other => other,
    }
}

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    let procs = app.snap.processes.clone();
    let cfg = app.config.clone();

    let total = procs.len();
    let restrained_cnt = procs.iter().filter(|p| p.restrained_by_probalance).count();
    let eco_cnt = procs.iter().filter(|p| p.eco_qos).count();
    let ruled_cnt = procs.iter().filter(|p| p.matched_rule_id.is_some()).count();

    let mut guide_open = app.active_view_legend == Some(ViewId::Processes);
    let mut guide_opened = false;
    page_header(
        ui,
        theme,
        "Pro Mode · Process Governor",
        "Processes & Kernel Control",
        "Search, filter, and tune live Windows processes with Priority, EcoQoS, soft CPU Sets, Job Caps, and persistent Rules.",
        |ui| {
            let items = [
                (theme.danger, "PB (Restrained)", "ProBalance temporarily lowered this background hog's priority so your active app stays snappy."),
                (theme.accent, "Rule / FG / Shielded", "Rule = persistent rule applied · FG (accent dot) = foreground window · Shielded = protected Windows/audio/security app."),
                (theme.ok, "EcoQoS (Efficiency Mode)", "Hints Windows to run this app on lower-power cores & lower clocks to cut heat, fan noise, and battery drain."),
                (theme.info, "CPU & I/O Priority", "Controls how urgently an app gets CPU time or disk access. Realtime is blocked to prevent freezing Windows."),
                (theme.violet, "Memory Priority (M1–M5)", "Tells Windows whose RAM to keep under pressure: M5 = normal/keep, M1–M2 = trim/evict first when RAM gets tight."),
                (theme.warn, "Soft CPU Sets & Job Cap", "Soft CPU Sets gently steer an app toward P-Cores, E-Cores, or one CCD without hard lock-in. Job Rate Cap sets a hard max % CPU ceiling."),
                (theme.fg_muted, "Working Set vs. Private", "Working Set = RAM currently in use (includes shared DLLs). Private = RAM owned exclusively by this app."),
                (theme.ok, "SmartTrim Cold / Warm", "Cold = low page-fault activity (safe to trim). Warm = actively reading RAM (left untouched to avoid stutter)."),
            ];
            guide_opened = legend_popover_button(ui, theme, &mut guide_open, "processes_guide", "Processes & Controls Guide", &items);
            if let Some(next_lens) = segmented(
                ui,
                theme,
                app.processes_ui.lens,
                &[
                    (ProcessLens::All, "Performance"),
                    (ProcessLens::Memory, "Memory"),
                ],
                true,
            ) {
                app.processes_ui.lens = next_lens;
                if next_lens == ProcessLens::Memory
                    && matches!(
                        app.processes_ui.sort_key,
                        ProcessSortKey::CpuPct | ProcessSortKey::Io | ProcessSortKey::Priority
                    )
                {
                    app.processes_ui.sort_key = ProcessSortKey::WorkingSetMb;
                    app.processes_ui.sort_desc = true;
                }
            }
            if restrained_cnt > 0 {
                badge(
                    ui,
                    theme,
                    &format!("{restrained_cnt} restrained"),
                    Tone::Danger,
                    true,
                );
            }
            badge(ui, theme, &format!("{total} active"), Tone::Neutral, false);
        },
    );
    if guide_opened {
        app.palette_open = false;
        app.quick_tune_open = false;
        app.legend_open = false;
        app.active_view_legend = Some(ViewId::Processes);
    } else if !guide_open && app.active_view_legend == Some(ViewId::Processes) {
        app.active_view_legend = None;
    }

    // Search & Composable Filter Chips
    glass_card(ui, theme, 10, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.add(
                egui::TextEdit::singleline(&mut app.processes_ui.search)
                    .hint_text("Search executable or PID...")
                    .desired_width(220.0),
            );
            if !app.processes_ui.search.is_empty() && btn_ghost(ui, theme, "×").clicked() {
                app.processes_ui.search.clear();
            }

            let any_filter = app.processes_ui.filter_high_cpu
                || app.processes_ui.filter_restrained
                || app.processes_ui.filter_eco_qos
                || app.processes_ui.filter_rule_active
                || app.processes_ui.filter_hide_protected;

            if chip(ui, theme, "All", !any_filter).clicked() {
                app.processes_ui.filter_high_cpu = false;
                app.processes_ui.filter_restrained = false;
                app.processes_ui.filter_eco_qos = false;
                app.processes_ui.filter_rule_active = false;
                app.processes_ui.filter_hide_protected = false;
            }
            if chip(ui, theme, "High CPU (>5%)", app.processes_ui.filter_high_cpu).clicked() {
                app.processes_ui.filter_high_cpu = !app.processes_ui.filter_high_cpu;
            }
            if chip(
                ui,
                theme,
                &format!("Restrained ({restrained_cnt})"),
                app.processes_ui.filter_restrained,
            )
            .on_hover_text("Apps temporarily lowered by ProBalance to protect responsiveness")
            .clicked()
            {
                app.processes_ui.filter_restrained = !app.processes_ui.filter_restrained;
            }
            if chip(
                ui,
                theme,
                &format!("EcoQoS ({eco_cnt})"),
                app.processes_ui.filter_eco_qos,
            )
            .on_hover_text("Apps running in Windows 11 Efficiency Mode (lower power & heat)")
            .clicked()
            {
                app.processes_ui.filter_eco_qos = !app.processes_ui.filter_eco_qos;
            }
            if chip(
                ui,
                theme,
                &format!("Ruled ({ruled_cnt})"),
                app.processes_ui.filter_rule_active,
            )
            .on_hover_text("Apps matched by a saved persistent rule")
            .clicked()
            {
                app.processes_ui.filter_rule_active = !app.processes_ui.filter_rule_active;
            }
            if chip(
                ui,
                theme,
                "Hide System",
                app.processes_ui.filter_hide_protected,
            )
            .on_hover_text("Hide shielded Windows, security, and audio system processes")
            .clicked()
            {
                app.processes_ui.filter_hide_protected = !app.processes_ui.filter_hide_protected;
            }
        });
    });

    ui.add_space(10.0);

    // Filter & sort process list
    let q = app.processes_ui.search.trim().to_lowercase();
    let mut filtered: Vec<ProcessEntry> = procs
        .iter()
        .filter(|p| {
            if !q.is_empty()
                && !p.name.to_lowercase().contains(&q)
                && !p.pid.to_string().contains(&q)
            {
                return false;
            }
            if app.processes_ui.filter_high_cpu && p.cpu_pct < 5.0 {
                return false;
            }
            if app.processes_ui.filter_restrained && !p.restrained_by_probalance {
                return false;
            }
            if app.processes_ui.filter_eco_qos && !p.eco_qos {
                return false;
            }
            if app.processes_ui.filter_rule_active && p.matched_rule_id.is_none() {
                return false;
            }
            if app.processes_ui.filter_hide_protected && (p.is_protected || p.pid <= 4) {
                return false;
            }
            true
        })
        .cloned()
        .collect();

    let sk = app.processes_ui.sort_key;
    let desc = app.processes_ui.sort_desc;
    filtered.sort_by(|a, b| {
        let ord = match sk {
            ProcessSortKey::Name => a.name.to_lowercase().cmp(&b.name.to_lowercase()),
            ProcessSortKey::CpuPct => a.cpu_pct.total_cmp(&b.cpu_pct),
            ProcessSortKey::WorkingSetMb => a.working_set_mb.total_cmp(&b.working_set_mb),
            ProcessSortKey::PrivateMb => a.private_mb.total_cmp(&b.private_mb),
            ProcessSortKey::Io => {
                (a.io_read_kb_s + a.io_write_kb_s).total_cmp(&(b.io_read_kb_s + b.io_write_kb_s))
            }
            ProcessSortKey::Priority => prio_rank(&a.priority).cmp(&prio_rank(&b.priority)),
            ProcessSortKey::PageFaults => a.page_faults_per_sec.total_cmp(&b.page_faults_per_sec),
            ProcessSortKey::MemoryPriority => a.memory_priority.cmp(&b.memory_priority),
        };
        let ord = if desc { ord.reverse() } else { ord };
        ord.then_with(|| a.pid.cmp(&b.pid))
    });

    // Clear stale selection if the process exited.
    let selected_proc = app
        .processes_ui
        .selected_pid
        .and_then(|pid| procs.iter().find(|p| p.pid == pid))
        .cloned();
    if app.processes_ui.selected_pid.is_some() && selected_proc.is_none() {
        app.processes_ui.selected_pid = None;
    }

    let total_w = ui.available_width();
    let docked_inspector = total_w >= 920.0;
    let show_side_inspector = docked_inspector || selected_proc.is_some();
    let insp_w = if show_side_inspector {
        (total_w * 0.34).clamp(300.0, 384.0)
    } else {
        0.0
    };
    let gap = if show_side_inspector { 14.0 } else { 0.0 };
    let table_w = (total_w - insp_w - gap).max(320.0);

    // Compute a real non-zero viewport height for the virtualized process table.
    // Never pass height 0.0 to `allocate_ui_with_layout` around a `ScrollArea::show_rows`,
    // otherwise `show_rows` computes an empty visible range and renders zero rows.
    let viewport_h = (ui.ctx().content_rect().height() - 265.0).clamp(400.0, 680.0);
    let mut quick_action: Option<ProcessActionRequest> = None;

    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = gap;

        // Left: Live Virtualized Process Table
        ui.allocate_ui_with_layout(
            Vec2::new(table_w, viewport_h + 96.0),
            Layout::top_down(Align::Min),
            |ui| {
                glass_card(ui, theme, 12, |ui| {
                    let inner_w = (table_w - 26.0).max(280.0);
                    ui.set_width(inner_w);

                    if filtered.is_empty() {
                        empty_state(
                            ui,
                            theme,
                            "No matching processes",
                            "Adjust your search query or clear active filter chips to view running processes.",
                            |ui| {
                                if btn_sm(ui, theme, "Reset Filters").clicked() {
                                    app.processes_ui.search.clear();
                                    app.processes_ui.filter_high_cpu = false;
                                    app.processes_ui.filter_restrained = false;
                                    app.processes_ui.filter_eco_qos = false;
                                    app.processes_ui.filter_rule_active = false;
                                    app.processes_ui.filter_hide_protected = false;
                                }
                            },
                        );
                        return;
                    }

                    // Column geometry shared by both header and rows (leave 14px for scrollbar)
                    let row_w = (inner_w - 14.0).max(260.0);
                    let lens = app.processes_ui.lens;
                    let cols = TableCols::new(row_w, lens);

                    // Header row
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        sort_hdr(
                            ui,
                            theme,
                            &mut app.processes_ui.sort_key,
                            &mut app.processes_ui.sort_desc,
                            "Process",
                            ProcessSortKey::Name,
                            cols.name,
                        );
                        if lens == ProcessLens::All {
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "CPU",
                                ProcessSortKey::CpuPct,
                                cols.c1,
                            );
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "Memory",
                                ProcessSortKey::WorkingSetMb,
                                cols.c2,
                            );
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "I/O",
                                ProcessSortKey::Io,
                                cols.c3,
                            );
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "Priority",
                                ProcessSortKey::Priority,
                                cols.c4,
                            );
                        } else {
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "Working Set",
                                ProcessSortKey::WorkingSetMb,
                                cols.c1,
                            );
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "Private",
                                ProcessSortKey::PrivateMb,
                                cols.c2,
                            );
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "Faults/s",
                                ProcessSortKey::PageFaults,
                                cols.c3,
                            );
                            sort_hdr(
                                ui,
                                theme,
                                &mut app.processes_ui.sort_key,
                                &mut app.processes_ui.sort_desc,
                                "Guard",
                                ProcessSortKey::MemoryPriority,
                                cols.c4,
                            );
                        }
                        ui.allocate_ui_with_layout(
                            Vec2::new(cols.actions, 22.0),
                            Layout::right_to_left(Align::Center),
                            |ui| {
                                ui.label(
                                    RichText::new("Quick Actions")
                                        .size(11.0)
                                        .strong()
                                        .color(theme.fg_subtle),
                                );
                            },
                        );
                    });
                    ui.separator();

                    // Virtualized Process Rows
                    ScrollArea::vertical()
                        .id_salt("proc_table_scroll")
                        .auto_shrink([false, false])
                        .min_scrolled_height(viewport_h)
                        .max_height(viewport_h)
                        .show_rows(ui, ROW_H, filtered.len(), |ui, row_range| {
                            ui.spacing_mut().item_spacing.y = 0.0;
                            for (idx_offset, p) in filtered[row_range.clone()].iter().enumerate() {
                                let row_idx = row_range.start + idx_offset;
                                let is_sel = app.processes_ui.selected_pid == Some(p.pid);
                                let locked = p.is_protected || p.pid <= 4;

                                let (row_rect, _) = ui.allocate_exact_size(
                                    Vec2::new(row_w, ROW_H),
                                    Sense::hover(),
                                );
                                let click_rect = Rect::from_min_max(
                                    row_rect.min,
                                    Pos2::new(row_rect.right() - cols.actions, row_rect.bottom()),
                                );
                                let row_resp = ui.interact(
                                    click_rect,
                                    ui.scope_id().with(("proc_row", p.pid)),
                                    Sense::click(),
                                );

                                // Row fill: selected accent, hover lift, or subtle zebra tint
                                let bg = if is_sel {
                                    theme.accent_soft
                                } else if row_resp.hovered() {
                                    theme.surface_2_hover
                                } else if row_idx % 2 == 1 {
                                    if theme.is_dark {
                                        Color32::from_rgba_unmultiplied(255, 255, 255, 6)
                                    } else {
                                        Color32::from_rgba_unmultiplied(15, 23, 42, 7)
                                    }
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let painter = ui.painter();
                                let inner_row = row_rect.shrink2(Vec2::new(0.0, 1.5));
                                if bg != Color32::TRANSPARENT {
                                    painter.rect_filled(inner_row, CornerRadius::same(8), bg);
                                }
                                if is_sel {
                                    painter.rect_stroke(
                                        inner_row,
                                        CornerRadius::same(8),
                                        Stroke::new(1.0, with_alpha(theme.accent_rgb, 0.45)),
                                        StrokeKind::Inside,
                                    );
                                    painter.rect_filled(
                                        Rect::from_min_size(
                                            Pos2::new(inner_row.left() + 2.0, inner_row.top() + 5.0),
                                            Vec2::new(3.0, inner_row.height() - 10.0),
                                        ),
                                        CornerRadius::same(2),
                                        theme.accent,
                                    );
                                }

                                // Paint process cells directly for guaranteed crispness & exact alignment
                                paint_process_cells(
                                    painter,
                                    row_rect,
                                    &cols,
                                    lens,
                                    p,
                                    &cfg,
                                    theme,
                                );

                                if row_resp.clicked() {
                                    app.processes_ui.selected_pid = Some(p.pid);
                                }

                                // Rightmost column: 1-click inline Quick Actions (Eco & Trim)
                                let act_rect = Rect::from_min_max(
                                    Pos2::new(row_rect.right() - cols.actions, row_rect.top()),
                                    row_rect.max,
                                );
                                ui.scope_builder(
                                    egui::UiBuilder::new()
                                        .max_rect(act_rect)
                                        .layout(Layout::right_to_left(Align::Center)),
                                    |ui| {
                                        ui.spacing_mut().item_spacing.x = 4.0;
                                        if locked {
                                            ui.label(
                                                RichText::new("Shielded")
                                                    .size(10.0)
                                                    .color(theme.fg_subtle),
                                            );
                                        } else {
                                            if inline_action_pill(
                                                ui,
                                                theme,
                                                "Trim",
                                                false,
                                                Tone::Neutral,
                                            )
                                            .on_hover_text("Trim working set (safe)")
                                            .clicked()
                                            {
                                                quick_action = Some(ProcessActionRequest {
                                                    pid: p.pid,
                                                    trim_working_set: Some(true),
                                                    ..Default::default()
                                                });
                                            }
                                            if inline_action_pill(
                                                ui,
                                                theme,
                                                "Eco",
                                                p.eco_qos,
                                                Tone::Ok,
                                            )
                                            .on_hover_text(if p.eco_qos {
                                                "Disable EcoQoS Efficiency Mode"
                                            } else {
                                                "Enable EcoQoS Efficiency Mode"
                                            })
                                            .clicked()
                                            {
                                                quick_action = Some(ProcessActionRequest {
                                                    pid: p.pid,
                                                    eco_qos: Some(
                                                        if p.eco_qos { "off" } else { "on" }.into(),
                                                    ),
                                                    ..Default::default()
                                                });
                                            }
                                        }
                                    },
                                );
                            }
                        });

                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(format!(
                                "Showing {} of {} processes",
                                filtered.len(),
                                total
                            ))
                            .size(11.0)
                            .color(theme.fg_subtle),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            ui.label(
                                RichText::new("Click any row to inspect & tune · Eco / Trim apply immediately")
                                    .size(11.0)
                                    .color(theme.fg_subtle),
                            );
                        });
                    });
                });
            },
        );

        // Right: Kernel Process Inspector (docked or empty prompt)
        if show_side_inspector {
            ui.allocate_ui_with_layout(
                Vec2::new(insp_w, viewport_h + 96.0),
                Layout::top_down(Align::Min),
                |ui| {
                    if let Some(proc_entry) = selected_proc {
                        show_process_inspector(app, ui, theme, &proc_entry);
                    } else {
                        show_inspector_placeholder(app, ui, theme, &filtered);
                    }
                },
            );
        }
    });

    if let Some(req) = quick_action {
        app.apply_process_action(Some("proc_quick"), req);
    }
}

struct TableCols {
    name: f32,
    c1: f32,
    c2: f32,
    c3: f32,
    c4: f32,
    actions: f32,
}

impl TableCols {
    fn new(total_w: f32, _lens: ProcessLens) -> Self {
        let actions = 92.0;
        let rest = (total_w - actions).max(200.0);
        Self {
            name: rest * 0.42,
            c1: rest * 0.145,
            c2: rest * 0.155,
            c3: rest * 0.14,
            c4: rest * 0.14,
            actions,
        }
    }
}

fn paint_process_cells(
    painter: &egui::Painter,
    row: Rect,
    cols: &TableCols,
    lens: ProcessLens,
    p: &ProcessEntry,
    cfg: &crate::sys::types::ArbiterConfig,
    theme: &QuasarTheme,
) {
    let cy = row.center().y;
    let mut x = row.left() + 10.0;
    let name_right = row.left() + cols.name - 6.0;

    // 1. Process Name + Shield + PID + compact status pills
    if p.is_protected || p.pid <= 4 {
        paint_icon(
            painter,
            Rect::from_center_size(Pos2::new(x + 5.5, cy), Vec2::splat(11.5)),
            Icon::Shield,
            theme.warn,
        );
        x += 15.0;
    } else if p.is_foreground {
        painter.circle_filled(Pos2::new(x + 4.0, cy), 3.5, theme.accent);
        x += 12.0;
    }

    let max_chars = ((name_right - x - 62.0) / 6.8).clamp(8.0, 26.0) as usize;
    let display_name: String = if p.name.chars().count() > max_chars {
        let mut s: String = p.name.chars().take(max_chars.saturating_sub(1)).collect();
        s.push('…');
        s
    } else {
        p.name.clone()
    };
    let name_galley = painter.layout_no_wrap(display_name, FontId::proportional(12.2), theme.fg);
    let name_w = name_galley.size().x;
    painter.galley(
        Pos2::new(x, cy - name_galley.size().y * 0.5),
        name_galley,
        theme.fg,
    );
    x += name_w + 5.0;

    let pid_galley =
        painter.layout_no_wrap(format!("#{}", p.pid), FontId::monospace(10.0), theme.fg_subtle);
    if x + pid_galley.size().x < name_right {
        let pw = pid_galley.size().x;
        painter.galley(
            Pos2::new(x, cy - pid_galley.size().y * 0.5),
            pid_galley,
            theme.fg_subtle,
        );
        x += pw + 5.0;
    }

    if p.is_game {
        x = paint_mini_tag(painter, x, cy, name_right, "GAME", theme.accent_text, theme.accent_soft);
    }
    if p.restrained_by_probalance {
        x = paint_mini_tag(painter, x, cy, name_right, "PB", theme.danger, theme.danger_soft);
    }
    if p.matched_rule_id.is_some() {
        x = paint_mini_tag(painter, x, cy, name_right, "Rule", theme.accent_text, theme.accent_soft);
    }
    if let Some(cap) = p.cpu_cap_pct {
        let _ = paint_mini_tag(
            painter,
            x,
            cy,
            name_right,
            &format!("{cap}%"),
            theme.info,
            theme.info_soft,
        );
    }

    let mut cx = row.left() + cols.name;
    if lens == ProcessLens::All {
        // CPU % with subtle inline load bar
        let cpu_col = if p.cpu_pct >= 25.0 {
            theme.danger
        } else if p.cpu_pct >= 8.0 {
            theme.warn
        } else {
            theme.fg
        };
        if p.cpu_pct >= 0.5 {
            let frac = (p.cpu_pct / 100.0).clamp(0.04, 1.0);
            let bar = Rect::from_min_size(
                Pos2::new(cx, row.bottom() - 5.5),
                Vec2::new((cols.c1 - 12.0) * frac, 2.5),
            );
            painter.rect_filled(bar, CornerRadius::same(2), cpu_col);
        }
        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            fmt_pct(p.cpu_pct, 1),
            FontId::monospace(11.5),
            cpu_col,
        );
        cx += cols.c1;

        // Memory
        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            fmt_mb(p.working_set_mb, 0),
            FontId::monospace(11.5),
            theme.fg,
        );
        cx += cols.c2;

        // I/O
        let io = p.io_read_kb_s + p.io_write_kb_s;
        let io_s = if io > 0.5 { fmt_kb_s(io) } else { "—".into() };
        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            io_s,
            FontId::monospace(11.0),
            theme.fg_muted,
        );
        cx += cols.c3;

        // Priority
        let pr_col = match p.priority.as_str() {
            "High" | "AboveNormal" => theme.accent_text,
            "BelowNormal" | "Idle" => theme.warn,
            _ => theme.fg_muted,
        };
        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            short_prio(&p.priority),
            FontId::proportional(11.2),
            pr_col,
        );
    } else {
        // Memory Lens
        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            fmt_mb(p.working_set_mb, 0),
            FontId::monospace(11.5),
            theme.fg,
        );
        cx += cols.c1;

        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            fmt_mb(p.private_mb, 0),
            FontId::monospace(11.2),
            theme.fg_muted,
        );
        cx += cols.c2;

        painter.text(
            Pos2::new(cx, cy),
            egui::Align2::LEFT_CENTER,
            format!("{:.0}/s", p.page_faults_per_sec),
            FontId::monospace(11.0),
            theme.fg_muted,
        );
        cx += cols.c3;

        let g = smart_trim_guard(p, cfg);
        let tone = guard_tone(g);
        let _ = paint_mini_tag(
            painter,
            cx,
            cy,
            cx + cols.c4 - 4.0,
            &format!("M{} · {}", p.memory_priority, g.label()),
            theme.tone_color(tone),
            theme.tone_soft(tone),
        );
    }
}

fn paint_mini_tag(
    painter: &egui::Painter,
    x: f32,
    cy: f32,
    max_x: f32,
    label: &str,
    fg: Color32,
    bg: Color32,
) -> f32 {
    let g = painter.layout_no_wrap(label.to_string(), FontId::proportional(9.5), fg);
    let w = g.size().x + 8.0;
    if x + w > max_x {
        return x;
    }
    let r = Rect::from_min_size(Pos2::new(x, cy - 8.5), Vec2::new(w, 17.0));
    painter.rect_filled(r, CornerRadius::same(5), bg);
    painter.galley(Pos2::new(x + 4.0, cy - g.size().y * 0.5), g, fg);
    x + w + 4.0
}

fn inline_action_pill(
    ui: &mut Ui,
    theme: &QuasarTheme,
    label: &str,
    active: bool,
    tone: Tone,
) -> egui::Response {
    let fg = if active {
        theme.tone_color(tone)
    } else {
        theme.fg_muted
    };
    let bg = if active {
        theme.tone_soft(tone)
    } else {
        theme.surface_2
    };
    let border = if active {
        Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 110)
    } else {
        theme.border
    };
    let g = ui
        .painter()
        .layout_no_wrap(label.to_string(), FontId::proportional(10.5), fg);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(g.size().x + 12.0, 22.0), Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            theme.surface_2_hover
        } else {
            bg
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(R_BUTTON),
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        ui.painter().galley(
            Pos2::new(rect.left() + 6.0, rect.center().y - g.size().y * 0.5),
            g,
            if resp.hovered() { theme.fg } else { fg },
        );
    }
    resp
}

fn show_inspector_placeholder(
    app: &mut QuasarApp,
    ui: &mut Ui,
    theme: &QuasarTheme,
    filtered: &[ProcessEntry],
) {
    glass_card(ui, theme, 14, |ui| {
        eyebrow(ui, theme, "Kernel Process Inspector");
        ui.add_space(4.0);
        ui.label(
            RichText::new("Select a process to tune")
                .size(15.0)
                .strong()
                .color(theme.fg),
        );
        ui.add_space(4.0);
        ui.label(
            RichText::new(
                "Click any row in the table to adjust CPU Priority, EcoQoS, I/O & Memory Page Priority, Soft CPU Sets, Job Rate Caps, DirectX GPU routing, or save a persistent Rule.",
            )
            .size(11.5)
            .color(theme.fg_muted),
        );

        let top_picks: Vec<ProcessEntry> = filtered
            .iter()
            .filter(|p| !p.is_protected && p.pid > 4)
            .take(5)
            .cloned()
            .collect();
        if !top_picks.is_empty() {
            ui.add_space(12.0);
            glass_well(ui, theme, 10, |ui| {
                eyebrow(ui, theme, "Quick Pick Top Processes");
                ui.add_space(6.0);
                for p in top_picks {
                    let btn = ui.add_sized(
                        Vec2::new(ui.available_width(), 28.0),
                        egui::Button::new(
                            RichText::new(format!(
                                "{}  ·  {}  ·  {}",
                                p.name,
                                fmt_pct(p.cpu_pct, 1),
                                fmt_mb(p.working_set_mb, 0)
                            ))
                            .size(11.2)
                            .color(theme.fg),
                        )
                        .fill(theme.surface)
                        .stroke(Stroke::new(1.0, theme.border))
                        .corner_radius(CornerRadius::same(R_BUTTON)),
                    );
                    if btn.clicked() {
                        app.processes_ui.selected_pid = Some(p.pid);
                    }
                    ui.add_space(3.0);
                }
            });
        }
    });
}

fn show_process_inspector(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme, p: &ProcessEntry) {
    // Reset inspector drafts when switching PID
    if app.processes_ui.inspector_pid != Some(p.pid) {
        app.processes_ui.inspector_pid = Some(p.pid);
        app.processes_ui.cap_draft = p.cpu_cap_pct.unwrap_or(0);
        app.processes_ui.selected_preset = "default".into();
        app.processes_ui.selected_cores.clear();
    }

    let is_locked = p.is_protected || p.pid <= 4;

    glass_card(ui, theme, 14, |ui| {
        // Header
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.label(RichText::new(&p.name).size(14.5).strong().color(theme.fg));
                ui.label(
                    RichText::new(format!("PID {} · Parent #{}", p.pid, p.parent_pid))
                        .size(11.0)
                        .monospace()
                        .color(theme.fg_subtle),
                );
            });
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                if btn_ghost(ui, theme, "×").clicked() {
                    app.processes_ui.selected_pid = None;
                }
            });
        });

        ui.horizontal_wrapped(|ui| {
            if p.is_foreground {
                badge(ui, theme, "Foreground", Tone::Accent, true);
            }
            if p.is_protected {
                badge(ui, theme, "Protected Shield", Tone::Warn, false);
            }
            if p.restrained_by_probalance {
                badge(ui, theme, "Restrained", Tone::Danger, false);
            }
            if p.eco_qos {
                badge(ui, theme, "EcoQoS", Tone::Ok, false);
            }
            if let Some(c) = p.cpu_cap_pct {
                badge(ui, theme, &format!("Cap {c}%"), Tone::Info, false);
            }
            if p.matched_rule_id.is_some() {
                badge(ui, theme, "Rule Active", Tone::Accent, false);
            }
        });
        ui.add_space(8.0);

        if is_locked {
            notice(
                ui,
                theme,
                Tone::Warn,
                "Protected Process Shield Active",
                "Critical Windows, audio, security, anti-cheat, and Quasar processes are immutably shielded in Ring 3.",
                |_| {},
            );
            ui.add_space(8.0);
        }

        // 1) Live Telemetry & SmartTrim
        let g = smart_trim_guard(p, &app.config);
        glass_well(ui, theme, 10, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "Live Telemetry & SmartTrim");
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    badge(ui, theme, g.label(), guard_tone(g), false);
                });
            });
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("CPU Load").size(10.0).color(theme.fg_subtle));
                cols[0].label(
                    RichText::new(fmt_pct(p.cpu_pct, 1))
                        .size(13.0)
                        .monospace()
                        .strong()
                        .color(theme.fg),
                );
                meter(
                    &mut cols[0],
                    theme,
                    p.cpu_pct,
                    100.0,
                    load_tone(p.cpu_pct, 25.0, 60.0),
                    4.0,
                );

                cols[1].label(RichText::new("Working Set").size(10.0).color(theme.fg_subtle));
                cols[1].label(
                    RichText::new(fmt_mb(p.working_set_mb, 0))
                        .size(13.0)
                        .monospace()
                        .strong()
                        .color(theme.fg),
                );
                cols[1].label(
                    RichText::new(format!("Private {}", fmt_mb(p.private_mb, 0)))
                        .size(10.0)
                        .monospace()
                        .color(theme.fg_muted),
                );
            });
            ui.add_space(6.0);
            ui.columns(2, |cols| {
                cols[0].label(RichText::new("Page Faults/s").size(10.0).color(theme.fg_subtle));
                cols[0].label(
                    RichText::new(format!(
                        "{:.1}/s · M{}",
                        p.page_faults_per_sec, p.memory_priority
                    ))
                    .size(11.5)
                    .monospace()
                    .color(theme.fg),
                );

                cols[1].label(RichText::new("Disk I/O & Kernel").size(10.0).color(theme.fg_subtle));
                cols[1].label(
                    RichText::new(format!(
                        "{} · {} thr / {} hdl",
                        fmt_kb_s(p.io_read_kb_s + p.io_write_kb_s),
                        p.threads,
                        p.handles
                    ))
                    .size(10.5)
                    .monospace()
                    .color(theme.fg),
                );
            });
            ui.add_space(8.0);
            ui.columns(2, |cols| {
                if cols[0]
                    .add_enabled_ui(!is_locked && !app.is_busy("insp_demote"), |ui| {
                        btn_sm(ui, theme, "Demote Low (M2)")
                    })
                    .inner
                    .clicked()
                {
                    app.apply_process_action(
                        Some("insp_demote"),
                        ProcessActionRequest {
                            pid: p.pid,
                            memory_priority: Some(2),
                            ..Default::default()
                        },
                    );
                }
                if cols[1]
                    .add_enabled_ui(!is_locked && !app.is_busy("insp_trim"), |ui| {
                        btn_sm(ui, theme, "Trim Working Set")
                    })
                    .inner
                    .clicked()
                {
                    app.apply_process_action(
                        Some("insp_trim"),
                        ProcessActionRequest {
                            pid: p.pid,
                            trim_working_set: Some(true),
                            ..Default::default()
                        },
                    );
                }
            });
        });

        ui.add_space(8.0);

        // 2) CPU Priority Class
        ui.horizontal(|ui| {
            eyebrow(ui, theme, "CPU Priority Class  (Realtime blocked)");
            help_tip(
                ui,
                theme,
                "Higher classes get CPU turns sooner when your PC is busy. Idle/BelowNormal keep background tasks from lagging your active window.",
            );
        });
        ui.add_space(4.0);
        ui.horizontal_wrapped(|ui| {
            for (val, lbl) in [
                ("Idle", "Idle"),
                ("BelowNormal", "Below"),
                ("Normal", "Normal"),
                ("AboveNormal", "Above"),
                ("High", "High"),
            ] {
                let active = p.priority == val;
                if ui
                    .add_enabled(
                        !is_locked,
                        egui::Button::new(
                            RichText::new(lbl)
                                .size(11.0)
                                .strong()
                                .color(if active {
                                    theme.accent_text
                                } else {
                                    theme.fg_muted
                                }),
                        )
                        .fill(if active {
                            theme.accent_soft_strong
                        } else {
                            theme.surface_2
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if active { theme.accent } else { theme.border },
                        ))
                        .corner_radius(CornerRadius::same(R_BUTTON)),
                    )
                    .clicked()
                {
                    app.apply_process_action(
                        Some("insp_prio"),
                        ProcessActionRequest {
                            pid: p.pid,
                            priority: Some(val.into()),
                            ..Default::default()
                        },
                    );
                }
            }
        });

        ui.add_space(8.0);

        // 3) Efficiency Mode (EcoQoS)
        ui.horizontal(|ui| {
            eyebrow(ui, theme, "Efficiency Mode (EcoQoS)");
            help_tip(
                ui,
                theme,
                "Windows 11 power-saving scheduler hint. Prefers E-Cores and lower frequencies to save power, heat, and noise for background apps.",
            );
        });
        ui.add_space(4.0);
        if let Some(val) = segmented(
            ui,
            theme,
            if p.eco_qos { "on" } else { "off" },
            &[("on", "On"), ("off", "Off"), ("auto", "Auto (OS)")],
            !is_locked,
        ) {
            app.apply_process_action(
                Some("insp_eco"),
                ProcessActionRequest {
                    pid: p.pid,
                    eco_qos: Some(val.into()),
                    ..Default::default()
                },
            );
        }

        ui.add_space(8.0);

        // 4) I/O Priority & Memory Page Priority
        eyebrow(ui, theme, "I/O Priority");
        ui.add_space(3.0);
        ui.horizontal_wrapped(|ui| {
            for (val, lbl) in [
                ("VeryLow", "Very Low"),
                ("Low", "Low"),
                ("Normal", "Normal"),
                ("High", "High"),
            ] {
                let active = p.io_priority == val;
                if ui
                    .add_enabled(
                        !is_locked,
                        egui::Button::new(
                            RichText::new(lbl).size(11.0).color(if active {
                                theme.accent_text
                            } else {
                                theme.fg_muted
                            }),
                        )
                        .fill(if active {
                            theme.accent_soft_strong
                        } else {
                            theme.surface_2
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if active { theme.accent } else { theme.border },
                        ))
                        .corner_radius(CornerRadius::same(R_BUTTON)),
                    )
                    .clicked()
                {
                    app.apply_process_action(
                        Some("insp_io"),
                        ProcessActionRequest {
                            pid: p.pid,
                            io_priority: Some(val.into()),
                            ..Default::default()
                        },
                    );
                }
            }
        });

        ui.add_space(6.0);
        ui.horizontal(|ui| {
            eyebrow(ui, theme, "Memory Page Priority (M1–M5)");
            help_tip(
                ui,
                theme,
                "M5 = keep in RAM (default). Lower values (M1–M2) ask Windows to recycle this app's unused memory first when RAM runs low.",
            );
        });
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            for m in 1u8..=5 {
                let active = p.memory_priority == m;
                if ui
                    .add_enabled(
                        !is_locked,
                        egui::Button::new(
                            RichText::new(format!("M{m}"))
                                .size(11.0)
                                .monospace()
                                .color(if active {
                                    theme.accent_text
                                } else {
                                    theme.fg_muted
                                }),
                        )
                        .fill(if active {
                            theme.accent_soft_strong
                        } else {
                            theme.surface_2
                        })
                        .stroke(Stroke::new(
                            1.0,
                            if active { theme.accent } else { theme.border },
                        ))
                        .corner_radius(CornerRadius::same(R_BUTTON)),
                    )
                    .clicked()
                {
                    app.apply_process_action(
                        Some("insp_mp"),
                        ProcessActionRequest {
                            pid: p.pid,
                            memory_priority: Some(m),
                            ..Default::default()
                        },
                    );
                }
            }
        });

        ui.add_space(8.0);

        // 5) Soft CPU Sets (Topology)
        let topo = app.topology.clone();
        glass_well(ui, theme, 9, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "Soft CPU Sets (Thread Director Safe)");
                help_tip(
                    ui,
                    theme,
                    "A gentle preference telling Windows which cores this app should run on (e.g. P-Cores, E-Cores, or one CCD). Unlike hard affinity, Windows can still spill over if needed.",
                );
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let mut presets: Vec<(&str, &str)> = vec![("default", "OS Default")];
                if topo.is_hybrid {
                    presets.push(("pCores", "P-Cores"));
                    presets.push(("eCores", "E-Cores"));
                }
                if topo.cache_domains > 1 {
                    presets.push(("ccd0", "CCD 0"));
                    presets.push(("ccd1", "CCD 1"));
                }
                presets.push(("noSmt", "No-SMT"));

                for (id, lbl) in presets {
                    let active = app.processes_ui.selected_preset == id;
                    if ui
                        .add_enabled(
                            !is_locked,
                            egui::Button::new(
                                RichText::new(lbl).size(10.5).color(if active {
                                    theme.accent_text
                                } else {
                                    theme.fg_muted
                                }),
                            )
                            .fill(if active {
                                theme.accent_soft
                            } else {
                                theme.surface_2
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if active { theme.accent } else { theme.border },
                            ))
                            .corner_radius(CornerRadius::same(R_BUTTON)),
                        )
                        .clicked()
                    {
                        app.processes_ui.selected_preset = id.into();
                        let ids: Vec<u32> = match id {
                            "default" => Vec::new(),
                            "pCores" => topo
                                .cores
                                .iter()
                                .filter(|c| c.core_kind == "P-Core" || c.efficiency_class > 0)
                                .map(|c| c.cpu_set_id)
                                .collect(),
                            "eCores" => topo
                                .cores
                                .iter()
                                .filter(|c| c.core_kind == "E-Core" || c.efficiency_class == 0)
                                .map(|c| c.cpu_set_id)
                                .collect(),
                            "ccd0" => topo
                                .cores
                                .iter()
                                .filter(|c| c.cache_domain_id == 0)
                                .map(|c| c.cpu_set_id)
                                .collect(),
                            "ccd1" => topo
                                .cores
                                .iter()
                                .filter(|c| c.cache_domain_id == 1)
                                .map(|c| c.cpu_set_id)
                                .collect(),
                            "noSmt" => topo
                                .cores
                                .iter()
                                .filter(|c| !c.smt_sibling)
                                .map(|c| c.cpu_set_id)
                                .collect(),
                            _ => Vec::new(),
                        };
                        app.processes_ui.selected_cores = ids.clone();
                        app.apply_process_action(
                            Some("insp_cpuset"),
                            ProcessActionRequest {
                                pid: p.pid,
                                cpu_set_ids: Some(ids),
                                ..Default::default()
                            },
                        );
                    }
                }
            });

            if !topo.cores.is_empty() {
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(3.0);
                    for c in &topo.cores {
                        let picked = app.processes_ui.selected_cores.contains(&c.cpu_set_id);
                        let r = ui.add_enabled(
                            !is_locked,
                            egui::Button::new(
                                RichText::new(format!("{}", c.id))
                                    .size(10.0)
                                    .monospace()
                                    .color(if picked {
                                        theme.accent_text
                                    } else {
                                        theme.fg_muted
                                    }),
                            )
                            .fill(if picked {
                                theme.accent_soft_strong
                            } else {
                                theme.surface_2
                            })
                            .stroke(Stroke::new(
                                1.0,
                                if picked { theme.accent } else { theme.border },
                            ))
                            .corner_radius(CornerRadius::same(R_TAG))
                            .min_size(Vec2::new(22.0, 20.0)),
                        );
                        if r.clicked() {
                            app.processes_ui.selected_preset = "custom".into();
                            if let Some(pos) = app
                                .processes_ui
                                .selected_cores
                                .iter()
                                .position(|x| *x == c.cpu_set_id)
                            {
                                app.processes_ui.selected_cores.remove(pos);
                            } else {
                                app.processes_ui.selected_cores.push(c.cpu_set_id);
                            }
                        }
                    }
                });
                if app.processes_ui.selected_preset == "custom"
                    && !app.processes_ui.selected_cores.is_empty()
                {
                    ui.add_space(5.0);
                    let cnt = app.processes_ui.selected_cores.len();
                    if btn_primary_sm(ui, theme, &format!("Apply {cnt} Core Set(s)")).clicked() {
                        let ids = app.processes_ui.selected_cores.clone();
                        app.apply_process_action(
                            Some("insp_cpuset"),
                            ProcessActionRequest {
                                pid: p.pid,
                                cpu_set_ids: Some(ids),
                                ..Default::default()
                            },
                        );
                    }
                }
            }
        });

        ui.add_space(8.0);

        // 6) Job Object CPU Rate Cap
        glass_well(ui, theme, 9, |ui| {
            ui.horizontal(|ui| {
                eyebrow(ui, theme, "Job Object CPU Rate Cap");
                help_tip(
                    ui,
                    theme,
                    "A hard kernel ceiling limiting the maximum % of total CPU this process may use. Set 0% to remove the cap.",
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let cap = app.processes_ui.cap_draft;
                    ui.label(
                        RichText::new(if cap == 0 {
                            "Uncapped".into()
                        } else {
                            format!("{cap}% max")
                        })
                        .size(11.0)
                        .monospace()
                        .color(theme.accent_text),
                    );
                });
            });
            ui.add_enabled(
                !is_locked,
                egui::Slider::new(&mut app.processes_ui.cap_draft, 0..=100).step_by(5.0),
            );
            ui.horizontal(|ui| {
                let cap = app.processes_ui.cap_draft;
                ui.label(
                    RichText::new(if cap == 0 {
                        "0% clears the hard cap."
                    } else {
                        "Hard NT scheduler ceiling."
                    })
                    .size(10.5)
                    .color(theme.fg_muted),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add_enabled_ui(!is_locked, |ui| {
                            btn_primary_sm(
                                ui,
                                theme,
                                &if cap == 0 {
                                    "Clear Cap".into()
                                } else {
                                    format!("Cap {cap}%")
                                },
                            )
                        })
                        .inner
                        .clicked()
                    {
                        app.apply_process_action(
                            Some("insp_cap"),
                            ProcessActionRequest {
                                pid: p.pid,
                                cpu_cap_pct: Some(cap),
                                ..Default::default()
                            },
                        );
                    }
                });
            });
        });

        ui.add_space(8.0);

        // 7) Per-App GPU Routing
        glass_well(ui, theme, 9, |ui| {
            eyebrow(ui, theme, "Per-App GPU Routing (DirectX)");
            ui.add_space(4.0);
            let cur_pref = app
                .graphics_state
                .as_ref()
                .and_then(|g| {
                    let pl = p.name.to_lowercase();
                    g.app_preferences.iter().find(|a| {
                        let base = a
                            .exe_path
                            .rsplit(['\\', '/'])
                            .next()
                            .unwrap_or(&a.exe_path)
                            .to_lowercase();
                        base == pl || a.exe_path.to_lowercase() == pl
                    })
                })
                .map(|a| a.preference)
                .unwrap_or(0);
            if let Some(next_pref) = segmented(
                ui,
                theme,
                cur_pref,
                &[(0u8, "System"), (1u8, "iGPU Save"), (2u8, "dGPU High")],
                !is_locked,
            ) {
                app.set_app_gpu_preference(&p.name, next_pref);
            }
        });

        ui.add_space(10.0);

        // 8) Save as Persistent Rule + 1-click Reset to Normal
        ui.horizontal(|ui| {
            if ui
                .add_enabled_ui(!is_locked, |ui| btn_primary(ui, theme, "Save as Rule"))
                .inner
                .clicked()
            {
                let existing = app
                    .config
                    .rules
                    .iter()
                    .find(|r| r.process_pattern.eq_ignore_ascii_case(&p.name))
                    .cloned();
                let preset = if app.processes_ui.selected_preset == "default" {
                    None
                } else {
                    Some(app.processes_ui.selected_preset.clone())
                };
                let custom_ids = if app.processes_ui.selected_preset == "custom"
                    && !app.processes_ui.selected_cores.is_empty()
                {
                    Some(app.processes_ui.selected_cores.clone())
                } else {
                    None
                };
                let cap = if app.processes_ui.cap_draft > 0 {
                    Some(app.processes_ui.cap_draft)
                } else {
                    p.cpu_cap_pct
                };
                let rule = ProcessRule {
                    id: existing
                        .as_ref()
                        .map(|r| r.id.clone())
                        .unwrap_or_else(|| format!("rule-{}", now_ms())),
                    process_pattern: p.name.clone(),
                    enabled: true,
                    priority: if p.priority != "Unknown" && p.priority != "Realtime" {
                        Some(p.priority.clone())
                    } else {
                        None
                    },
                    eco_qos: if p.eco_qos { Some("on".into()) } else { None },
                    io_priority: if p.io_priority != "Unknown" {
                        Some(p.io_priority.clone())
                    } else {
                        None
                    },
                    memory_priority: if (1..=5).contains(&p.memory_priority) {
                        Some(p.memory_priority)
                    } else {
                        None
                    },
                    cpu_set_preset: preset,
                    custom_cpu_set_ids: custom_ids,
                    cpu_cap_pct: cap,
                    exclude_probalance: existing
                        .as_ref()
                        .map(|r| r.exclude_probalance)
                        .unwrap_or(false),
                    exclude_smart_trim: existing
                        .as_ref()
                        .map(|r| r.exclude_smart_trim)
                        .unwrap_or(false),
                    notes: existing
                        .map(|r| r.notes)
                        .unwrap_or_else(|| format!("Saved from Process Inspector (PID {})", p.pid)),
                };
                app.upsert_rule(rule);
            }

            if ui
                .add_enabled_ui(!is_locked, |ui| btn_sm(ui, theme, "Reset Normal"))
                .inner
                .on_hover_text("Restore Normal priority, Auto EcoQoS, Normal I/O, M5, OS CPU Sets, and clear Job Cap")
                .clicked()
            {
                app.processes_ui.cap_draft = 0;
                app.processes_ui.selected_preset = "default".into();
                app.processes_ui.selected_cores.clear();
                app.apply_process_action(
                    Some("insp_reset"),
                    ProcessActionRequest {
                        pid: p.pid,
                        priority: Some("Normal".into()),
                        eco_qos: Some("auto".into()),
                        io_priority: Some("Normal".into()),
                        memory_priority: Some(5),
                        cpu_set_ids: Some(Vec::new()),
                        cpu_cap_pct: Some(0),
                        trim_working_set: None,
                    },
                );
            }
        });
    });
}

fn sort_hdr(
    ui: &mut Ui,
    theme: &QuasarTheme,
    cur_key: &mut ProcessSortKey,
    cur_desc: &mut bool,
    label: &str,
    key: ProcessSortKey,
    width: f32,
) {
    let active = *cur_key == key;
    let txt = if active {
        format!("{label} {}", if *cur_desc { "↓" } else { "↑" })
    } else {
        label.to_string()
    };
    ui.allocate_ui_with_layout(
        Vec2::new(width, 22.0),
        Layout::left_to_right(Align::Center),
        |ui| {
            ui.set_min_width(width);
            if ui
                .add(
                    egui::Button::new(
                        RichText::new(txt)
                            .size(11.0)
                            .strong()
                            .color(if active {
                                theme.accent_text
                            } else {
                                theme.fg_subtle
                            }),
                    )
                    .fill(Color32::TRANSPARENT)
                    .stroke(Stroke::NONE),
                )
                .clicked()
            {
                if active {
                    *cur_desc = !*cur_desc;
                } else {
                    *cur_key = key;
                    *cur_desc = key != ProcessSortKey::Name;
                }
            }
        },
    );
}
