//! Crisp, DPI-independent monochrome vector icon painter (Lucide-style 1.4px strokes).
//!
//! Zero emoji or symbol fonts needed — saves ~5 MB RAM and guarantees uniform, razor-sharp
//! icons across Dark Obsidian and Light Frost at any DPI.

use std::f32::consts::{PI, TAU};

use egui::{Color32, CornerRadius, Painter, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, Ui, Vec2};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    Grid,
    Cpu,
    Processes,
    Memory,
    Gpu,
    Storage,
    Network,
    Energy,
    Startup,
    Rules,
    Settings,
    Sliders,
    PanelLeft,
    Shield,
    Contrast,
    Camera,
    Orbit,
    Reset,
    Pause,
    Play,
    Sparkle,
    Alert,
    ArrowUpRight,
    Close,
    Minimize,
    Maximize,
    Restore,
    Pulse,
    Check,
    Info,
}

pub fn icon(ui: &mut Ui, kind: Icon, size: f32, color: Color32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_icon(ui.painter(), rect, kind, color);
    }
    resp
}

pub fn paint_icon(p: &Painter, rect: Rect, kind: Icon, color: Color32) {
    let c = rect.center();
    let s = rect.width().min(rect.height());
    let u = s / 16.0;
    let sw = (1.35 * u).max(1.1);
    let st = Stroke::new(sw, color);
    let pt = |x: f32, y: f32| Pos2::new(c.x + x * u, c.y + y * u);

    match kind {
        Icon::Grid => {
            let box_sz = Vec2::splat(4.6 * u);
            let r = CornerRadius::same((1.2 * u).round() as u8);
            for (dx, dy) in [(-3.2, -3.2), (3.2, -3.2), (-3.2, 3.2), (3.2, 3.2)] {
                p.rect_stroke(Rect::from_center_size(pt(dx, dy), box_sz), r, st, StrokeKind::Middle);
            }
        }
        Icon::Cpu => {
            let body = Rect::from_center_size(c, Vec2::splat(8.2 * u));
            p.rect_stroke(body, CornerRadius::same((1.6 * u).round() as u8), st, StrokeKind::Middle);
            let core = Rect::from_center_size(c, Vec2::splat(3.4 * u));
            p.rect_filled(core, CornerRadius::same(1), Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 95));
            for d in [-2.2, 2.2] {
                p.line_segment([pt(d, -4.3), pt(d, -6.6)], st);
                p.line_segment([pt(d, 4.3), pt(d, 6.6)], st);
                p.line_segment([pt(-4.3, d), pt(-6.6, d)], st);
                p.line_segment([pt(4.3, d), pt(6.6, d)], st);
            }
        }
        Icon::Processes => {
            // Crisp gear ring + 6 radial teeth
            p.circle_stroke(c, 3.6 * u, st);
            p.circle_filled(c, 1.35 * u, color);
            for i in 0..6 {
                let a = (i as f32 / 6.0) * TAU;
                p.line_segment(
                    [
                        Pos2::new(c.x + a.cos() * 4.2 * u, c.y + a.sin() * 4.2 * u),
                        Pos2::new(c.x + a.cos() * 6.2 * u, c.y + a.sin() * 6.2 * u),
                    ],
                    Stroke::new(sw * 1.15, color),
                );
            }
        }
        Icon::Memory => {
            let r = Rect::from_center_size(pt(0.0, -0.5), Vec2::new(12.0 * u, 6.8 * u));
            p.rect_stroke(r, CornerRadius::same((1.4 * u).round() as u8), st, StrokeKind::Middle);
            for dx in [-3.4, 0.0, 3.4] {
                p.rect_filled(Rect::from_center_size(pt(dx, -0.5), Vec2::new(2.0 * u, 3.0 * u)), 0.5, color);
                p.line_segment([pt(dx, 3.0), pt(dx, 5.4)], st);
            }
        }
        Icon::Gpu => {
            let r = Rect::from_center_size(pt(0.0, -0.8), Vec2::new(12.2 * u, 8.2 * u));
            p.rect_stroke(r, CornerRadius::same((1.6 * u).round() as u8), st, StrokeKind::Middle);
            p.line_segment([pt(-3.0, 5.4), pt(3.0, 5.4)], st);
            p.line_segment([pt(0.0, 3.4), pt(0.0, 5.4)], st);
            p.circle_stroke(pt(-2.5, -0.8), 1.8 * u, st);
            p.circle_stroke(pt(2.6, -0.8), 1.8 * u, st);
        }
        Icon::Storage => {
            let r = Rect::from_center_size(c, Vec2::new(11.6 * u, 9.2 * u));
            p.rect_stroke(r, CornerRadius::same((1.8 * u).round() as u8), st, StrokeKind::Middle);
            p.line_segment([pt(-5.6, 1.2), pt(5.6, 1.2)], st);
            p.circle_filled(pt(-3.0, 2.9), 0.9 * u, color);
            p.line_segment([pt(0.5, 2.9), pt(3.6, 2.9)], st);
        }
        Icon::Network => {
            // 3 connected topology nodes
            let a = pt(0.0, -4.4);
            let b = pt(-4.5, 3.6);
            let d = pt(4.5, 3.6);
            p.line_segment([a, b], st);
            p.line_segment([a, d], st);
            p.line_segment([b, d], Stroke::new(sw * 0.85, Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 150)));
            for n in [a, b, d] {
                p.circle_filled(n, 1.75 * u, color);
            }
        }
        Icon::Energy => {
            let bolt = vec![
                pt(1.2, -6.2),
                pt(-4.2, 0.8),
                pt(-0.4, 0.8),
                pt(-1.4, 6.2),
                pt(4.2, -0.8),
                pt(0.4, -0.8),
                pt(1.2, -6.2),
            ];
            p.add(Shape::line(bolt, st));
        }
        Icon::Startup => {
            // Clean upward launch arrow / rocket chevron
            p.line_segment([pt(0.0, -5.8), pt(0.0, 4.6)], st);
            p.line_segment([pt(-4.0, -1.6), pt(0.0, -5.8)], st);
            p.line_segment([pt(4.0, -1.6), pt(0.0, -5.8)], st);
            p.line_segment([pt(-4.6, 5.6), pt(4.6, 5.6)], st);
        }
        Icon::Rules => {
            for dy in [-3.8, 0.0, 3.8] {
                p.circle_filled(pt(-4.6, dy), 0.95 * u, color);
                p.line_segment([pt(-2.0, dy), pt(5.4, dy)], st);
            }
        }
        Icon::Settings => {
            // 3 horizontal slider bars with knobs
            for (dy, kx) in [(-4.0, -1.8), (0.0, 2.2), (4.0, -1.0)] {
                p.line_segment([pt(-5.6, dy), pt(5.6, dy)], st);
                p.circle_filled(pt(kx, dy), 1.65 * u, color);
            }
        }
        Icon::Sliders => {
            for (dy, kx) in [(-3.8, -2.0), (0.0, 2.4), (3.8, -0.5)] {
                p.line_segment([pt(-5.4, dy), pt(5.4, dy)], st);
                p.circle_filled(pt(kx, dy), 1.55 * u, color);
            }
        }
        Icon::PanelLeft => {
            let r = Rect::from_center_size(c, Vec2::new(11.6 * u, 9.6 * u));
            p.rect_stroke(r, CornerRadius::same((1.6 * u).round() as u8), st, StrokeKind::Middle);
            p.line_segment([pt(-1.8, -4.6), pt(-1.8, 4.6)], st);
        }
        Icon::Shield => {
            let poly = vec![
                pt(0.0, -5.8),
                pt(5.0, -3.6),
                pt(4.6, 1.2),
                pt(0.0, 5.8),
                pt(-4.6, 1.2),
                pt(-5.0, -3.6),
                pt(0.0, -5.8),
            ];
            p.add(Shape::line(poly, st));
        }
        Icon::Contrast => {
            p.circle_stroke(c, 5.2 * u, st);
            // Filled right half moon
            let mut semi = Vec::with_capacity(14);
            for i in 0..=12 {
                let a = -PI * 0.5 + (i as f32 / 12.0) * PI;
                semi.push(Pos2::new(c.x + a.cos() * 4.2 * u, c.y + a.sin() * 4.2 * u));
            }
            p.add(Shape::convex_polygon(semi, color, Stroke::NONE));
        }
        Icon::Camera => {
            let body = Rect::from_center_size(pt(0.0, 0.8), Vec2::new(11.6 * u, 7.6 * u));
            p.rect_stroke(body, CornerRadius::same((1.5 * u).round() as u8), st, StrokeKind::Middle);
            p.line_segment([pt(-2.5, -3.0), pt(-1.4, -4.8)], st);
            p.line_segment([pt(-1.4, -4.8), pt(1.4, -4.8)], st);
            p.line_segment([pt(1.4, -4.8), pt(2.5, -3.0)], st);
            p.circle_stroke(pt(0.0, 0.8), 2.1 * u, st);
        }
        Icon::Orbit => {
            // Circular sweep arrow
            let mut arc = Vec::with_capacity(18);
            for i in 0..=16 {
                let a = -0.3 + (i as f32 / 16.0) * (TAU * 0.78);
                arc.push(Pos2::new(c.x + a.cos() * 4.8 * u, c.y + a.sin() * 4.8 * u));
            }
            p.add(Shape::line(arc, st));
            p.line_segment([pt(4.5, -1.6), pt(5.8, -4.0)], st);
            p.line_segment([pt(4.5, -1.6), pt(2.1, -2.6)], st);
        }
        Icon::Reset => {
            let mut arc = Vec::with_capacity(18);
            for i in 0..=16 {
                let a = PI * 0.15 + (i as f32 / 16.0) * (TAU * 0.72);
                arc.push(Pos2::new(c.x + a.cos() * 4.6 * u, c.y + a.sin() * 4.6 * u));
            }
            p.add(Shape::line(arc, st));
            p.line_segment([pt(-4.6, -0.5), pt(-5.6, -3.2)], st);
            p.line_segment([pt(-4.6, -0.5), pt(-2.2, -1.8)], st);
        }
        Icon::Pause => {
            p.rect_filled(Rect::from_center_size(pt(-2.4, 0.0), Vec2::new(2.2 * u, 8.6 * u)), 1.0, color);
            p.rect_filled(Rect::from_center_size(pt(2.4, 0.0), Vec2::new(2.2 * u, 8.6 * u)), 1.0, color);
        }
        Icon::Play => {
            let tri = vec![pt(-3.2, -4.6), pt(4.8, 0.0), pt(-3.2, 4.6)];
            p.add(Shape::convex_polygon(tri, color, Stroke::NONE));
        }
        Icon::Sparkle => {
            // 4-point star
            p.line_segment([pt(0.0, -5.6), pt(0.0, 5.6)], st);
            p.line_segment([pt(-5.6, 0.0), pt(5.6, 0.0)], st);
            let thin = Stroke::new(sw * 0.85, color);
            p.line_segment([pt(-2.8, -2.8), pt(2.8, 2.8)], thin);
            p.line_segment([pt(2.8, -2.8), pt(-2.8, 2.8)], thin);
        }
        Icon::Alert => {
            let tri = vec![pt(0.0, -5.4), pt(5.6, 4.6), pt(-5.6, 4.6), pt(0.0, -5.4)];
            p.add(Shape::line(tri, st));
            p.line_segment([pt(0.0, -1.6), pt(0.0, 1.4)], st);
            p.circle_filled(pt(0.0, 3.1), 0.75 * u, color);
        }
        Icon::ArrowUpRight => {
            p.line_segment([pt(-3.4, 3.4), pt(3.6, -3.6)], st);
            p.line_segment([pt(-0.6, -3.6), pt(3.6, -3.6)], st);
            p.line_segment([pt(3.6, -3.6), pt(3.6, 0.6)], st);
        }
        Icon::Close => {
            let cs = Stroke::new((1.2 * u).max(1.1), color);
            p.line_segment([pt(-4.0, -4.0), pt(4.0, 4.0)], cs);
            p.line_segment([pt(4.0, -4.0), pt(-4.0, 4.0)], cs);
        }
        Icon::Minimize => {
            let cs = Stroke::new((1.2 * u).max(1.1), color);
            p.line_segment([pt(-4.5, 0.5), pt(4.5, 0.5)], cs);
        }
        Icon::Maximize => {
            let cs = Stroke::new((1.15 * u).max(1.05), color);
            p.rect_stroke(Rect::from_center_size(c, Vec2::splat(8.2 * u)), CornerRadius::same(1), cs, StrokeKind::Middle);
        }
        Icon::Restore => {
            let cs = Stroke::new((1.1 * u).max(1.0), color);
            let front = Rect::from_center_size(pt(-1.0, 1.0), Vec2::splat(6.6 * u));
            p.rect_stroke(front, CornerRadius::same(1), cs, StrokeKind::Middle);
            p.line_segment([pt(-1.8, -2.6), pt(-1.8, -4.2)], cs);
            p.line_segment([pt(-1.8, -4.2), pt(4.4, -4.2)], cs);
            p.line_segment([pt(4.4, -4.2), pt(4.4, 2.0)], cs);
            p.line_segment([pt(4.4, 2.0), pt(2.6, 2.0)], cs);
        }
        Icon::Pulse => {
            let wave = vec![
                pt(-6.0, 0.4),
                pt(-3.2, 0.4),
                pt(-1.6, -4.4),
                pt(1.2, 4.4),
                pt(3.0, -1.2),
                pt(6.0, -1.2),
            ];
            p.add(Shape::line(wave, st));
        }
        Icon::Check => {
            p.line_segment([pt(-4.2, 0.2), pt(-1.2, 3.4)], st);
            p.line_segment([pt(-1.2, 3.4), pt(4.6, -3.4)], st);
        }
        Icon::Info => {
            p.circle_stroke(c, 5.4 * u, st);
            p.circle_filled(pt(0.0, -2.2), 0.85 * u, color);
            p.line_segment([pt(0.0, -0.2), pt(0.0, 3.0)], st);
        }
    }
}
