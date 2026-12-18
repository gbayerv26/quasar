//! Synchronized 4-panel live telemetry waveform deck (pure Rust `egui::Painter`).
//!
//! Features:
//! - Clipped plot canvas (zero stroke or glow bleed over axes/borders)
//! - Smooth Catmull-Rom cubic interpolation clamped safely within plot bounds
//! - True per-vertex alpha-gradient `Mesh` area fills (zero seam bands or bowtie quads)
//! - Arc-length pixel-accurate dashed polylines (crisp 5px/4px dashes at any sample count)
//! - Clean human-scaled Y-axis ticks (0/25/50/75/100% or rounded units) + X-axis time ticks
//! - Live pulsing endpoint beacon + synchronized 4-chart hover crosshair & value tooltip.

use egui::epaint::{Mesh, Vertex};
use egui::{
    Align, Color32, CornerRadius, FontId, Layout, Pos2, Rect, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, Vec2,
};

use crate::app::{QuasarApp, TelemetryHistoryPoint};
use crate::ui::format::{fmt_kb_s, fmt_mb_s, fmt_pct};
use crate::ui::icons::Icon;
use crate::ui::theme::{QuasarTheme, Tone};
use crate::ui::widgets::{badge, btn_glass_pill, card_header, glass_card, glass_well};

#[derive(Default)]
pub struct ChartDeckState {
    pub paused: bool,
    pub hover_idx: Option<usize>,
    pub frozen_snapshot: Vec<TelemetryHistoryPoint>,
}

pub fn show(app: &mut QuasarApp, ui: &mut Ui, theme: &QuasarTheme) {
    if !app.charts.paused {
        app.charts.frozen_snapshot = app.history.iter().cloned().collect();
    }
    let pts = &app.charts.frozen_snapshot;
    let active_pt = app
        .charts
        .hover_idx
        .and_then(|i| pts.get(i))
        .or_else(|| pts.last());

    let mut next_hover: Option<usize> = None;
    let mut any_hovered = false;

    glass_card(ui, theme, 14, |ui| {
        card_header(
            ui,
            theme,
            Some("Synchronized Native Telemetry"),
            "Live Subsystem Waveforms",
            Some("Hover any waveform to lock the synchronized crosshair across Compute, Memory, Storage + GPU, and Network."),
            |ui| {
                let paused = app.charts.paused;
                if btn_glass_pill(
                    ui,
                    theme,
                    Some(if paused { Icon::Play } else { Icon::Pause }),
                    if paused { "Resume" } else { "Pause" },
                    if paused { Tone::Accent } else { Tone::Neutral },
                )
                .clicked()
                {
                    app.charts.paused = !paused;
                }
                badge(
                    ui,
                    theme,
                    &if paused {
                        "Paused".to_string()
                    } else {
                        format!("{}s Window", pts.len())
                    },
                    if paused { Tone::Warn } else { Tone::Ok },
                    true,
                );
                if app.charts.hover_idx.is_some() {
                    badge(ui, theme, "Cursor Sync", Tone::Accent, false);
                }
            },
        );

        let cur_hover = app.charts.hover_idx;
        let has_gpu = app.snap.gpu.util_pct.is_some()
            || active_pt.map(|p| p.gpu_util > 0.0).unwrap_or(false);

        let cpu_series: Vec<f32> = pts.iter().map(|p| p.cpu).collect();
        let dpc_series: Vec<f32> = pts.iter().map(|p| p.dpc).collect();
        let ram_series: Vec<f32> = pts.iter().map(|p| p.ram).collect();
        let standby_series: Vec<f32> = pts.iter().map(|p| p.standby_pct).collect();
        let disk_r: Vec<f32> = pts.iter().map(|p| p.disk_read_mb).collect();
        let disk_w: Vec<f32> = pts.iter().map(|p| p.disk_write_mb).collect();
        let gpu_s: Vec<f32> = pts.iter().map(|p| p.gpu_util).collect();
        let net_rx: Vec<f32> = pts.iter().map(|p| p.net_rx_kb).collect();
        let net_tx: Vec<f32> = pts.iter().map(|p| p.net_tx_kb).collect();
        let ping_s: Vec<f32> = pts.iter().map(|p| p.ping_ms).collect();

        let span_secs = if pts.len() >= 2 {
            (pts.last().unwrap().timestamp_sec - pts.first().unwrap().timestamp_sec)
                .round()
                .max(1.0) as u32
        } else {
            pts.len() as u32
        };

        let stacked = ui.available_width() < 760.0;
        let chart_h = 136.0;

        // Row 1: Compute | Memory
        let render_compute = |ui: &mut Ui, any_hov: &mut bool, next_hov: &mut Option<usize>| {
            glass_well(ui, theme, 10, |ui| {
                chart_title_row(
                    ui,
                    theme,
                    "Compute & Kernel DPC",
                    &[
                        (
                            format!("CPU {}", fmt_pct(active_pt.map(|p| p.cpu).unwrap_or(0.0), 1)),
                            theme.accent_text,
                            true,
                        ),
                        (
                            format!("DPC {}", fmt_pct(active_pt.map(|p| p.dpc).unwrap_or(0.0), 1)),
                            theme.warn,
                            false,
                        ),
                    ],
                );
                ui.add_space(4.0);
                if let Some(h) = draw_waveform(
                    ui,
                    theme,
                    chart_h,
                    cur_hover,
                    100.0,
                    "%",
                    None,
                    span_secs,
                    &[
                        SeriesSpec {
                            label: "CPU",
                            values: &cpu_series,
                            color: theme.accent,
                            dashed: false,
                            fill: true,
                            secondary: false,
                            unit: "%",
                        },
                        SeriesSpec {
                            label: "DPC",
                            values: &dpc_series,
                            color: theme.warn,
                            dashed: true,
                            fill: false,
                            secondary: false,
                            unit: "%",
                        },
                    ],
                ) {
                    *any_hov = true;
                    *next_hov = Some(h);
                }
            });
        };

        let render_memory = |ui: &mut Ui, any_hov: &mut bool, next_hov: &mut Option<usize>| {
            glass_well(ui, theme, 10, |ui| {
                chart_title_row(
                    ui,
                    theme,
                    "Memory & Standby Cache",
                    &[
                        (
                            format!("RAM {}", fmt_pct(active_pt.map(|p| p.ram).unwrap_or(0.0), 0)),
                            theme.violet,
                            true,
                        ),
                        (
                            format!(
                                "Standby {}",
                                fmt_pct(active_pt.map(|p| p.standby_pct).unwrap_or(0.0), 0)
                            ),
                            theme.info,
                            false,
                        ),
                    ],
                );
                ui.add_space(4.0);
                if let Some(h) = draw_waveform(
                    ui,
                    theme,
                    chart_h,
                    cur_hover,
                    100.0,
                    "%",
                    None,
                    span_secs,
                    &[
                        SeriesSpec {
                            label: "RAM",
                            values: &ram_series,
                            color: theme.violet,
                            dashed: false,
                            fill: true,
                            secondary: false,
                            unit: "%",
                        },
                        SeriesSpec {
                            label: "Standby",
                            values: &standby_series,
                            color: theme.info,
                            dashed: true,
                            fill: false,
                            secondary: false,
                            unit: "%",
                        },
                    ],
                ) {
                    *any_hov = true;
                    *next_hov = Some(h);
                }
            });
        };

        if stacked {
            render_compute(ui, &mut any_hovered, &mut next_hover);
            ui.add_space(8.0);
            render_memory(ui, &mut any_hovered, &mut next_hover);
        } else {
            ui.columns(2, |cols| {
                render_compute(&mut cols[0], &mut any_hovered, &mut next_hover);
                render_memory(&mut cols[1], &mut any_hovered, &mut next_hover);
            });
        }

        ui.add_space(8.0);

        // Row 2: Storage + GPU | Network + Ping
        let disk_max = nice_axis_max(
            disk_r
                .iter()
                .chain(disk_w.iter())
                .copied()
                .fold(0.0f32, f32::max),
            12.0,
        );
        let net_max = nice_axis_max(
            net_rx
                .iter()
                .chain(net_tx.iter())
                .copied()
                .fold(0.0f32, f32::max),
            120.0,
        );
        let ping_max = nice_axis_max(ping_s.iter().copied().fold(0.0f32, f32::max), 40.0);

        let render_storage = |ui: &mut Ui, any_hov: &mut bool, next_hov: &mut Option<usize>| {
            glass_well(ui, theme, 10, |ui| {
                chart_title_row(
                    ui,
                    theme,
                    "Storage I/O & GPU",
                    &[
                        (
                            format!(
                                "R {}",
                                fmt_mb_s(active_pt.map(|p| p.disk_read_mb as f64).unwrap_or(0.0))
                            ),
                            theme.ok,
                            true,
                        ),
                        (
                            format!(
                                "W {}",
                                fmt_mb_s(active_pt.map(|p| p.disk_write_mb as f64).unwrap_or(0.0))
                            ),
                            theme.warn,
                            false,
                        ),
                        (
                            if has_gpu {
                                format!(
                                    "GPU {}",
                                    fmt_pct(active_pt.map(|p| p.gpu_util).unwrap_or(0.0), 0)
                                )
                            } else {
                                "GPU --".into()
                            },
                            theme.gpu_pink,
                            true,
                        ),
                    ],
                );
                ui.add_space(4.0);
                if let Some(h) = draw_waveform(
                    ui,
                    theme,
                    chart_h,
                    cur_hover,
                    disk_max,
                    "M",
                    Some((100.0, "%", theme.gpu_pink)),
                    span_secs,
                    &[
                        SeriesSpec {
                            label: "Read",
                            values: &disk_r,
                            color: theme.ok,
                            dashed: false,
                            fill: true,
                            secondary: false,
                            unit: "M",
                        },
                        SeriesSpec {
                            label: "Write",
                            values: &disk_w,
                            color: theme.warn,
                            dashed: false,
                            fill: false,
                            secondary: false,
                            unit: "M",
                        },
                        SeriesSpec {
                            label: "GPU",
                            values: &gpu_s,
                            color: theme.gpu_pink,
                            dashed: true,
                            fill: false,
                            secondary: true,
                            unit: "%",
                        },
                    ],
                ) {
                    *any_hov = true;
                    *next_hov = Some(h);
                }
            });
        };

        let render_network = |ui: &mut Ui, any_hov: &mut bool, next_hov: &mut Option<usize>| {
            glass_well(ui, theme, 10, |ui| {
                let pms = active_pt.map(|p| p.ping_ms).unwrap_or(0.0);
                chart_title_row(
                    ui,
                    theme,
                    "Network & Latency",
                    &[
                        (
                            format!(
                                "RX {}",
                                fmt_kb_s(active_pt.map(|p| p.net_rx_kb as f64).unwrap_or(0.0))
                            ),
                            theme.info,
                            true,
                        ),
                        (
                            format!(
                                "TX {}",
                                fmt_kb_s(active_pt.map(|p| p.net_tx_kb as f64).unwrap_or(0.0))
                            ),
                            theme.violet,
                            false,
                        ),
                        (
                            if pms > 0.0 {
                                format!("{pms:.0}ms")
                            } else {
                                "--".into()
                            },
                            theme.warn,
                            false,
                        ),
                    ],
                );
                ui.add_space(4.0);
                if let Some(h) = draw_waveform(
                    ui,
                    theme,
                    chart_h,
                    cur_hover,
                    net_max,
                    "K",
                    Some((ping_max, "ms", theme.warn)),
                    span_secs,
                    &[
                        SeriesSpec {
                            label: "RX",
                            values: &net_rx,
                            color: theme.info,
                            dashed: false,
                            fill: true,
                            secondary: false,
                            unit: "K",
                        },
                        SeriesSpec {
                            label: "TX",
                            values: &net_tx,
                            color: theme.violet,
                            dashed: false,
                            fill: false,
                            secondary: false,
                            unit: "K",
                        },
                        SeriesSpec {
                            label: "Ping",
                            values: &ping_s,
                            color: theme.warn,
                            dashed: true,
                            fill: false,
                            secondary: true,
                            unit: "ms",
                        },
                    ],
                ) {
                    *any_hov = true;
                    *next_hov = Some(h);
                }
            });
        };

        if stacked {
            render_storage(ui, &mut any_hovered, &mut next_hover);
            ui.add_space(8.0);
            render_network(ui, &mut any_hovered, &mut next_hover);
        } else {
            ui.columns(2, |cols| {
                render_storage(&mut cols[0], &mut any_hovered, &mut next_hover);
                render_network(&mut cols[1], &mut any_hovered, &mut next_hover);
            });
        }
    });

    app.charts.hover_idx = if any_hovered { next_hover } else { None };
}

fn chart_title_row(
    ui: &mut Ui,
    theme: &QuasarTheme,
    title: &str,
    metrics: &[(String, Color32, bool)],
) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(12.0).strong().color(theme.fg));
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            // Render reversed so metrics read naturally left-to-right!
            for (txt, col, strong) in metrics.iter().rev() {
                let mut rt = RichText::new(txt).size(10.5).monospace().color(*col);
                if *strong {
                    rt = rt.strong();
                }
                ui.label(rt);
            }
        });
    });
}

/// Round chart axis maximum to clean 4-step human numbers (e.g., 12, 20, 40, 80, 100, 200, 400, 1000).
pub fn nice_axis_max(peak: f32, floor: f32) -> f32 {
    let raw = (peak * 1.18).max(floor);
    let mag = 10f32.powf(raw.log10().floor());
    let norm = raw / mag;
    let nice = if norm <= 1.2 {
        1.2
    } else if norm <= 1.6 {
        1.6
    } else if norm <= 2.0 {
        2.0
    } else if norm <= 4.0 {
        4.0
    } else if norm <= 6.0 {
        6.0
    } else if norm <= 8.0 {
        8.0
    } else {
        10.0
    };
    (nice * mag).max(floor)
}

fn format_axis_tick(val: f32, unit: &str) -> String {
    if val >= 1000.0 && unit == "K" {
        format!("{:.1}M", val / 1000.0)
    } else if val >= 1000.0 && unit == "M" {
        format!("{:.1}G", val / 1000.0)
    } else {
        format!("{}{unit}", val.round() as i32)
    }
}

struct SeriesSpec<'a> {
    label: &'a str,
    values: &'a [f32],
    color: Color32,
    dashed: bool,
    fill: bool,
    secondary: bool,
    unit: &'a str,
}

#[allow(clippy::too_many_arguments)]
fn draw_waveform(
    ui: &mut Ui,
    theme: &QuasarTheme,
    height: f32,
    sync_hover: Option<usize>,
    primary_max: f32,
    primary_unit: &str,
    secondary_axis: Option<(f32, &str, Color32)>,
    span_secs: u32,
    series: &[SeriesSpec<'_>],
) -> Option<usize> {
    let avail_w = ui.available_width().max(160.0);
    let (outer, resp) = ui.allocate_exact_size(Vec2::new(avail_w, height), Sense::hover());
    if !ui.is_rect_visible(outer) {
        return None;
    }

    let left_pad = 40.0;
    let right_pad = if secondary_axis.is_some() { 42.0 } else { 10.0 };
    let top_pad = 8.0;
    let bot_pad = 18.0;
    let plot = Rect::from_min_max(
        Pos2::new(outer.left() + left_pad, outer.top() + top_pad),
        Pos2::new(outer.right() - right_pad, outer.bottom() - bot_pad),
    );
    if plot.width() < 24.0 || plot.height() < 24.0 {
        return None;
    }

    let painter = ui.painter();
    let grid_col = if theme.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 16)
    } else {
        Color32::from_rgba_unmultiplied(15, 23, 42, 20)
    };
    let vgrid_col = if theme.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 10)
    } else {
        Color32::from_rgba_unmultiplied(15, 23, 42, 12)
    };

    // Subtle vertical time-grid hairlines + X-axis labels (-Ns, -N/2s, Now)
    for (frac, lbl) in [
        (0.0f32, format!("-{}s", span_secs.max(1))),
        (0.5f32, format!("-{}s", (span_secs / 2).max(1))),
        (1.0f32, "Now".to_string()),
    ] {
        let x = plot.left() + frac * plot.width();
        painter.line_segment(
            [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
            Stroke::new(1.0, vgrid_col),
        );
        let align = if frac <= 0.01 {
            egui::Align2::LEFT_TOP
        } else if frac >= 0.99 {
            egui::Align2::RIGHT_TOP
        } else {
            egui::Align2::CENTER_TOP
        };
        painter.text(
            Pos2::new(x, plot.bottom() + 4.0),
            align,
            lbl,
            FontId::monospace(9.0),
            theme.fg_subtle,
        );
    }

    // Clean 4-step Horizontal Grid + Y labels (0 / 25 / 50 / 75 / 100%)
    for step in 0..=4 {
        let frac = step as f32 / 4.0;
        let y = plot.bottom() - frac * plot.height();
        let line_c = if step == 0 {
            theme.border
        } else {
            grid_col
        };
        painter.line_segment(
            [Pos2::new(plot.left(), y), Pos2::new(plot.right(), y)],
            Stroke::new(1.0, line_c),
        );
        // Label 0%, 50%, 100% (plus 25/75 on taller plots) cleanly without crowding
        if step % 2 == 0 {
            let val = primary_max * frac;
            painter.text(
                Pos2::new(plot.left() - 6.0, y),
                egui::Align2::RIGHT_CENTER,
                format_axis_tick(val, primary_unit),
                FontId::monospace(9.5),
                theme.fg_subtle,
            );
            if let Some((sec_max, sec_unit, sec_col)) = secondary_axis {
                let sval = sec_max * frac;
                painter.text(
                    Pos2::new(plot.right() + 6.0, y),
                    egui::Align2::LEFT_CENTER,
                    format_axis_tick(sval, sec_unit),
                    FontId::monospace(9.5),
                    sec_col,
                );
            }
        }
    }

    let n = series.first().map(|s| s.values.len()).unwrap_or(0);
    if n < 2 {
        painter.text(
            plot.center(),
            egui::Align2::CENTER_CENTER,
            "Sampling live hardware telemetry...",
            FontId::proportional(11.0),
            theme.fg_subtle,
        );
        return None;
    }

    // Strict clip rect inside plot so curves/glow never bleed over axis labels
    let clip_painter = ui.painter_at(plot.expand(1.5));
    let step_x = plot.width() / (n - 1) as f32;

    for s in series {
        let max_v = if s.secondary {
            secondary_axis.map(|a| a.0).unwrap_or(100.0)
        } else {
            primary_max
        }
        .max(1e-3);

        let mut raw_pts = Vec::with_capacity(n);
        for (i, &v) in s.values.iter().enumerate() {
            let x = plot.left() + i as f32 * step_x;
            let norm = (v / max_v).clamp(0.0, 1.0);
            let y = plot.bottom() - norm * (plot.height() - 2.0) - 1.0;
            raw_pts.push(Pos2::new(x, y));
        }

        let smooth = subdivide_catmull_rom(&raw_pts, plot.top() + 1.0, plot.bottom() - 1.0);

        if s.fill {
            paint_gradient_area_mesh(&clip_painter, &smooth, plot.bottom(), s.color, 72);
        }

        if s.dashed {
            draw_dashed_polyline(&clip_painter, &smooth, 5.0, 4.0, Stroke::new(1.5, s.color));
        } else {
            let glow = Color32::from_rgba_unmultiplied(s.color.r(), s.color.g(), s.color.b(), 56);
            clip_painter.add(Shape::line(smooth.clone(), Stroke::new(4.2, glow)));
            clip_painter.add(Shape::line(smooth.clone(), Stroke::new(1.8, s.color)));
            // Subtle glowing live endpoint beacon on the newest sample
            if let Some(&tip) = raw_pts.last() {
                clip_painter.circle_filled(
                    tip,
                    4.5,
                    Color32::from_rgba_unmultiplied(s.color.r(), s.color.g(), s.color.b(), 65),
                );
                clip_painter.circle_filled(tip, 2.3, s.color);
            }
        }
    }

    // Hover crosshair + synchronized sample points + compact value readout pill
    let mut hovered_out = None;
    if let Some(pos) = resp.hover_pos() {
        if plot.contains(pos) {
            let idx = (((pos.x - plot.left()) / step_x).round() as usize).min(n - 1);
            hovered_out = Some(idx);
        }
    }

    if let Some(idx) = hovered_out.or(sync_hover) {
        if idx < n {
            let x = plot.left() + idx as f32 * step_x;
            painter.line_segment(
                [Pos2::new(x, plot.top()), Pos2::new(x, plot.bottom())],
                Stroke::new(
                    1.0,
                    Color32::from_rgba_unmultiplied(
                        theme.accent_rgb[0],
                        theme.accent_rgb[1],
                        theme.accent_rgb[2],
                        140,
                    ),
                ),
            );
            let mut tip_parts = Vec::with_capacity(series.len());
            for s in series {
                let max_v = if s.secondary {
                    secondary_axis.map(|a| a.0).unwrap_or(100.0)
                } else {
                    primary_max
                }
                .max(1e-3);
                let v = s.values[idx];
                let norm = (v / max_v).clamp(0.0, 1.0);
                let y = plot.bottom() - norm * (plot.height() - 2.0) - 1.0;
                painter.circle(
                    Pos2::new(x, y),
                    3.5,
                    s.color,
                    Stroke::new(1.5, theme.fg),
                );
                tip_parts.push(format!("{} {:.1}{}", s.label, v, s.unit));
            }

            // Compact inline hover readout badge inside the plot corner (never overflows)
            if hovered_out.is_some() {
                let txt = tip_parts.join(" · ");
                let galley = painter.layout_no_wrap(txt, FontId::monospace(9.5), theme.fg);
                let pill_w = galley.size().x + 12.0;
                let pill_h = galley.size().y + 6.0;
                let px = if x + 10.0 + pill_w < plot.right() {
                    x + 8.0
                } else {
                    (x - 8.0 - pill_w).max(plot.left() + 2.0)
                };
                let pill_rect = Rect::from_min_size(Pos2::new(px, plot.top() + 2.0), Vec2::new(pill_w, pill_h));
                painter.rect(
                    pill_rect,
                    CornerRadius::same(6),
                    theme.hud_pill_bg,
                    Stroke::new(1.0, theme.hud_pill_border),
                    StrokeKind::Inside,
                );
                painter.galley(
                    Pos2::new(pill_rect.left() + 6.0, pill_rect.top() + 3.0),
                    galley,
                    theme.fg,
                );
            }
        }
    }

    hovered_out
}

/// Smooth Catmull-Rom curve subdivision clamped strictly within `[y_min, y_max]` (no overshoot spikes).
pub fn subdivide_catmull_rom(pts: &[Pos2], y_min: f32, y_max: f32) -> Vec<Pos2> {
    if pts.len() < 3 {
        return pts.to_vec();
    }
    let steps = 4usize;
    let mut out = Vec::with_capacity((pts.len() - 1) * steps + 1);
    for i in 0..pts.len() - 1 {
        let p0 = if i == 0 { pts[0] } else { pts[i - 1] };
        let p1 = pts[i];
        let p2 = pts[i + 1];
        let p3 = if i + 2 < pts.len() { pts[i + 2] } else { pts[pts.len() - 1] };
        let seg_min_y = p1.y.min(p2.y).max(y_min);
        let seg_max_y = p1.y.max(p2.y).min(y_max);
        out.push(p1);
        for s in 1..steps {
            let t = s as f32 / steps as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = p1.x + (p2.x - p1.x) * t;
            let y_raw = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            // Clamp to segment's monotone envelope so flat plateaus never ring/overshoot!
            let y = y_raw.clamp(seg_min_y, seg_max_y);
            out.push(Pos2::new(x, y));
        }
    }
    out.push(*pts.last().unwrap());
    out
}

/// Single-draw-call smooth per-vertex vertical alpha gradient under a waveform curve.
pub fn paint_gradient_area_mesh(
    painter: &egui::Painter,
    pts: &[Pos2],
    baseline_y: f32,
    color: Color32,
    top_alpha: u8,
) {
    if pts.len() < 2 {
        return;
    }
    let top_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), top_alpha);
    let bot_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 0);
    let mut mesh = Mesh::default();
    mesh.vertices.reserve(pts.len() * 2);
    mesh.indices.reserve((pts.len() - 1) * 6);
    for (i, &p) in pts.iter().enumerate() {
        let base_idx = (i * 2) as u32;
        mesh.vertices.push(Vertex {
            pos: p,
            uv: Pos2::ZERO,
            color: top_col,
        });
        mesh.vertices.push(Vertex {
            pos: Pos2::new(p.x, baseline_y),
            uv: Pos2::ZERO,
            color: bot_col,
        });
        if i + 1 < pts.len() {
            mesh.indices.extend_from_slice(&[
                base_idx,
                base_idx + 2,
                base_idx + 1,
                base_idx + 1,
                base_idx + 2,
                base_idx + 3,
            ]);
        }
    }
    painter.add(Shape::mesh(mesh));
}

/// Arc-length pixel-accurate dashed polyline (consistent crisp dashes regardless of sample count).
pub fn draw_dashed_polyline(
    painter: &egui::Painter,
    pts: &[Pos2],
    dash_len: f32,
    gap_len: f32,
    stroke: Stroke,
) {
    if pts.len() < 2 {
        return;
    }
    let cycle = (dash_len + gap_len).max(1.0);
    let mut dist_accum = 0.0f32;
    for w in pts.windows(2) {
        let a = w[0];
        let b = w[1];
        let seg_vec = b - a;
        let seg_len = seg_vec.length();
        if seg_len < 1e-4 {
            continue;
        }
        let dir = seg_vec / seg_len;
        let mut cursor = 0.0f32;
        while cursor < seg_len {
            let phase = dist_accum % cycle;
            let in_dash = phase < dash_len;
            let remain_in_phase = if in_dash {
                dash_len - phase
            } else {
                cycle - phase
            };
            let step = remain_in_phase.min(seg_len - cursor);
            if in_dash && step > 0.25 {
                let p0 = a + dir * cursor;
                let p1 = a + dir * (cursor + step);
                painter.line_segment([p0, p1], stroke);
            }
            cursor += step;
            dist_accum += step;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nice_axis_scaling_is_monotonic_and_clean() {
        assert_eq!(nice_axis_max(0.0, 12.0), 12.0);
        assert!(nice_axis_max(45.0, 10.0) >= 45.0 * 1.18);
        assert!(nice_axis_max(820.0, 100.0) >= 950.0);
    }

    #[test]
    fn catmull_rom_respects_monotone_envelope() {
        let pts = vec![
            Pos2::new(0.0, 100.0),
            Pos2::new(10.0, 100.0),
            Pos2::new(20.0, 20.0),
            Pos2::new(30.0, 20.0),
        ];
        let sub = subdivide_catmull_rom(&pts, 0.0, 100.0);
        assert!(sub.len() > pts.len());
        for p in &sub {
            assert!(p.y >= 20.0 && p.y <= 100.0, "overshoot y={}", p.y);
        }
    }
}
