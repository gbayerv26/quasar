//! Reusable Dark Obsidian Liquid Glass UI primitives for Quasar (100% pure Rust / egui).

use std::f32::consts::{PI, TAU};

use egui::{
    Align, Color32, CornerRadius, Frame, Layout, Margin, Pos2, Rect, Response, RichText, Sense,
    Shadow, Shape, Stroke, StrokeKind, Ui, Vec2,
};

use super::icons::{icon, paint_icon, Icon};
use super::theme::{with_alpha, QuasarTheme, SurfaceMaterial, Tone};

/// Paint the bespoke Quasar Singularity emblem (tilted cyan/gold accretion ring + polar jets + black horizon).
pub fn paint_quasar_logo(painter: &egui::Painter, rect: Rect) {
    let s = rect.width().min(rect.height());
    let c = rect.center();
    let k = s / 32.0;

    // Rounded dark obsidian emblem plate
    let plate = Rect::from_center_size(c, Vec2::splat(29.0 * k));
    painter.rect(
        plate,
        CornerRadius::same((7.5 * k).round() as u8),
        Color32::from_rgb(13, 19, 32),
        Stroke::new(1.0 * k, Color32::from_rgba_unmultiplied(186, 214, 255, 76)),
        StrokeKind::Inside,
    );

    // Relativistic polar jets (top & bottom cyan needles)
    let jet_col = Color32::from_rgba_unmultiplied(200, 238, 255, 220);
    let top_jet = vec![
        Pos2::new(c.x, c.y - 12.5 * k),
        Pos2::new(c.x + 1.5 * k, c.y - 4.6 * k),
        Pos2::new(c.x - 1.5 * k, c.y - 4.6 * k),
    ];
    let bot_jet = vec![
        Pos2::new(c.x, c.y + 12.5 * k),
        Pos2::new(c.x - 1.5 * k, c.y + 4.6 * k),
        Pos2::new(c.x + 1.5 * k, c.y + 4.6 * k),
    ];
    painter.add(Shape::convex_polygon(top_jet, jet_col, Stroke::NONE));
    painter.add(Shape::convex_polygon(bot_jet, jet_col, Stroke::NONE));

    // Back lensed accretion halo
    painter.circle_stroke(
        c,
        6.2 * k,
        Stroke::new(1.7 * k, Color32::from_rgb(248, 196, 86)),
    );

    // Pitch-black Event Horizon
    painter.circle_filled(c, 4.9 * k, Color32::from_rgb(4, 6, 11));

    // Tilted front accretion ellipse (-26 deg)
    let rot = -26.0f32.to_radians();
    let (sr, cr) = rot.sin_cos();
    let rx = 11.4 * k;
    let ry = 3.5 * k;
    let steps = 28;
    let mut pts = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = (i as f32 / steps as f32) * TAU;
        let lx = a.cos() * rx;
        let ly = a.sin() * ry;
        pts.push(Pos2::new(c.x + lx * cr - ly * sr, c.y + lx * sr + ly * cr));
    }
    for seg in pts.windows(2) {
        // Blend cyan on edges -> gold across core
        let mid_x = (seg[0].x + seg[1].x) * 0.5 - c.x;
        let t = (mid_x.abs() / (11.5 * k)).clamp(0.0, 1.0);
        let col = Color32::from_rgb(
            (253.0 + (56.0 - 253.0) * t) as u8,
            (210.0 + (189.0 - 210.0) * t) as u8,
            (110.0 + (248.0 - 110.0) * t) as u8,
        );
        painter.line_segment([seg[0], seg[1]], Stroke::new(1.85 * k, col));
    }
}

pub fn quasar_logo(ui: &mut Ui, size: f32) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if ui.is_rect_visible(rect) {
        paint_quasar_logo(ui.painter(), rect);
    }
    resp
}

/// Sculpted 16px Glass Card container (supports Obsidian Liquid Glass, iOS 26 Refractive Glass, Mica, Solid).
pub fn glass_card<R>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    padding: i8,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let is_ios = theme.material == SurfaceMaterial::IosGlass;
    let rounding = if is_ios { 18u8 } else { 16u8 };
    let shadow = if theme.is_dark {
        Shadow {
            offset: [0, if is_ios { 12 } else { 10 }],
            blur: if is_ios { 28 } else { 24 },
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, if is_ios { 132 } else { 118 }),
        }
    } else {
        Shadow {
            offset: [0, 8],
            blur: if is_ios { 24 } else { 20 },
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 34),
        }
    };
    let resp = Frame::NONE
        .fill(theme.surface)
        .stroke(Stroke::new(1.0, theme.border))
        .shadow(shadow)
        .corner_radius(CornerRadius::same(rounding))
        .inner_margin(Margin::same(padding))
        .show(ui, add_contents);

    paint_glass_specular_bevel(ui.painter(), resp.response.rect, rounding, theme);
    resp
}

/// Nesting-safe flat inner well (12px radius).
pub fn glass_well<R>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    padding: i8,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    Frame::NONE
        .fill(theme.surface_2)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::same(padding))
        .show(ui, add_contents)
}

/// High-frost floating menu / popover / modal card so overlaid controls stay crisp over busy content.
pub fn popover_card<R>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    padding: i8,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let is_ios = theme.material == SurfaceMaterial::IosGlass;
    let rounding = if is_ios { 16u8 } else { 14u8 };
    let fill = if theme.is_dark {
        Color32::from_rgba_unmultiplied(15, 20, 30, 246)
    } else {
        Color32::from_rgba_unmultiplied(252, 253, 255, 250)
    };
    let border = if theme.is_dark {
        Color32::from_rgba_unmultiplied(255, 255, 255, 42)
    } else {
        Color32::from_rgba_unmultiplied(15, 23, 42, 36)
    };
    let shadow = if theme.is_dark {
        Shadow {
            offset: [0, 14],
            blur: 32,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, 185),
        }
    } else {
        Shadow {
            offset: [0, 10],
            blur: 26,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 56),
        }
    };
    let resp = Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .shadow(shadow)
        .corner_radius(CornerRadius::same(rounding))
        .inner_margin(Margin::same(padding))
        .show(ui, add_contents);

    paint_glass_specular_bevel(ui.painter(), resp.response.rect, rounding, theme);
    resp
}

/// Floating HUD card/pill overlaid on top of live GPU stages.
/// When `SurfaceMaterial::IosGlass` is active over the Singularity stage, pass `gpu_refracted = true`
/// via [`hud_card_stage`] so the live WGSL Snell-refraction lens shines cleanly underneath.
pub fn hud_card<R>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    rounding: u8,
    padding: Margin,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    hud_card_inner(ui, theme, rounding, padding, false, add_contents)
}

/// Floating stage HUD card paired with the live GPU iOS Liquid Glass refraction pass.
pub fn hud_card_stage<R>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    rounding: u8,
    padding: Margin,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    hud_card_inner(ui, theme, rounding, padding, true, add_contents)
}

fn hud_card_inner<R>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    rounding: u8,
    padding: Margin,
    gpu_refracted: bool,
    add_contents: impl FnOnce(&mut Ui) -> R,
) -> egui::InnerResponse<R> {
    let is_ios = theme.material == SurfaceMaterial::IosGlass;
    let fill = if is_ios && gpu_refracted {
        // Real GPU iOS Glass shader renders frosted/refracted backdrop underneath; keep egui fill ultra-clear!
        if theme.is_dark {
            Color32::from_rgba_unmultiplied(12, 16, 28, 34)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 58)
        }
    } else {
        theme.hud_pill_bg
    };
    let shadow = if theme.is_dark {
        Shadow {
            offset: [0, 12],
            blur: if is_ios { 30 } else { 26 },
            spread: 0,
            color: Color32::from_rgba_unmultiplied(0, 0, 0, if is_ios { 128 } else { 155 }),
        }
    } else {
        Shadow {
            offset: [0, 8],
            blur: 22,
            spread: 0,
            color: Color32::from_rgba_unmultiplied(15, 23, 42, 42),
        }
    };
    let resp = Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(
            1.0,
            if is_ios && gpu_refracted {
                Color32::from_rgba_unmultiplied(255, 255, 255, 58)
            } else {
                theme.hud_pill_border
            },
        ))
        .shadow(shadow)
        .corner_radius(CornerRadius::same(rounding))
        .inner_margin(padding)
        .show(ui, add_contents);

    paint_glass_specular_bevel(ui.painter(), resp.response.rect, rounding, theme);
    resp
}

/// Paints top specular rim highlight (and prismatic dual-bevel Fresnel sheen in `IosGlass` mode).
fn paint_glass_specular_bevel(
    painter: &egui::Painter,
    r: Rect,
    rounding: u8,
    theme: &QuasarTheme,
) {
    if theme.rim_top == Color32::TRANSPARENT {
        return;
    }
    let inset = (rounding as f32).min(r.width() * 0.28).max(8.0);
    // Top specular glass highlight
    painter.line_segment(
        [Pos2::new(r.left() + inset, r.top() + 1.0), Pos2::new(r.right() - inset, r.top() + 1.0)],
        Stroke::new(1.0, theme.rim_top),
    );
    if theme.material == SurfaceMaterial::IosGlass {
        // Inner refracted crystal bevel ring + subtle prismatic accent caustic along bottom edge
        let inner_col = if theme.is_dark {
            Color32::from_rgba_unmultiplied(255, 255, 255, 22)
        } else {
            Color32::from_rgba_unmultiplied(255, 255, 255, 110)
        };
        painter.rect_stroke(
            r.shrink(1.5),
            CornerRadius::same(rounding.saturating_sub(1)),
            Stroke::new(1.0, inner_col),
            StrokeKind::Inside,
        );
        // Subtle prismatic bottom-right Fresnel bounce (iOS 26 liquid meniscus edge)
        let [ar, ag, ab] = theme.accent_rgb;
        let caustic = Color32::from_rgba_unmultiplied(ar, ag, ab, if theme.is_dark { 66 } else { 44 });
        painter.line_segment(
            [
                Pos2::new(r.left() + inset, r.bottom() - 1.0),
                Pos2::new(r.right() - inset, r.bottom() - 1.0),
            ],
            Stroke::new(1.0, caustic),
        );
    }
}

/// Translucent lucent tinted glass pill button (matches `Relieve`, `ReTrim`, `Race` in cockpit).
pub fn btn_glass_pill(
    ui: &mut Ui,
    theme: &QuasarTheme,
    icon_opt: Option<Icon>,
    label: &str,
    tone: Tone,
) -> Response {
    let fg = match tone {
        Tone::Accent => theme.accent_text,
        Tone::Ok => theme.ok,
        Tone::Warn => theme.warn,
        Tone::Danger => theme.danger,
        Tone::Info => theme.info,
        Tone::Neutral => theme.fg_muted,
    };
    let bg = match tone {
        Tone::Neutral => theme.surface_2,
        _ => theme.tone_soft(tone),
    };
    let border = match tone {
        Tone::Accent => with_alpha(theme.accent_rgb, 0.34),
        Tone::Neutral => theme.border,
        _ => Color32::from_rgba_unmultiplied(fg.r(), fg.g(), fg.b(), 86),
    };
    let font_id = egui::FontId::proportional(11.0);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let icon_w = if icon_opt.is_some() { 15.0 } else { 0.0 };
    let desired = Vec2::new((galley.size().x + icon_w + 16.0).max(46.0), 23.0);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if resp.hovered() {
            Color32::from_rgba_unmultiplied(
                bg.r().saturating_add(14),
                bg.g().saturating_add(14),
                bg.b().saturating_add(14),
                bg.a().saturating_add(36),
            )
        } else {
            bg
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(8),
            fill,
            Stroke::new(1.0, border),
            StrokeKind::Inside,
        );
        let mut x = rect.left() + 8.0;
        if let Some(ic) = icon_opt {
            let ic_rect = Rect::from_center_size(Pos2::new(x + 5.5, rect.center().y), Vec2::splat(11.5));
            paint_icon(ui.painter(), ic_rect, ic, fg);
            x += 15.0;
        }
        let text_pos = Pos2::new(x, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(text_pos, galley, fg);
    }
    resp
}

/// Crisp vector-icon + text pill button for nav rail, dock, and stage toolbar.
pub fn icon_pill_btn(
    ui: &mut Ui,
    theme: &QuasarTheme,
    ic: Icon,
    label: &str,
    active: bool,
    accent_label: bool,
    height: f32,
    rounding: u8,
) -> Response {
    let fg = if active || accent_label {
        theme.accent_text
    } else {
        theme.fg_muted
    };
    let font_id = egui::FontId::proportional(12.2);
    let galley = ui.painter().layout_no_wrap(label.to_string(), font_id, fg);
    let desired = Vec2::new(galley.size().x + 42.0, height);
    let (rect, resp) = ui.allocate_exact_size(desired, Sense::click());
    if ui.is_rect_visible(rect) {
        let fill = if active {
            theme.accent_soft_strong
        } else if resp.hovered() {
            theme.surface_2_hover
        } else {
            Color32::TRANSPARENT
        };
        let stroke = if active {
            Stroke::new(1.0, with_alpha(theme.accent_rgb, 0.40))
        } else {
            Stroke::NONE
        };
        ui.painter().rect(
            rect,
            CornerRadius::same(rounding),
            fill,
            stroke,
            StrokeKind::Inside,
        );
        let ic_col = if active || accent_label || resp.hovered() { fg } else { theme.fg_subtle };
        let ic_rect = Rect::from_center_size(Pos2::new(rect.left() + 18.0, rect.center().y), Vec2::splat(14.0));
        paint_icon(ui.painter(), ic_rect, ic, ic_col);
        let txt_col = if resp.hovered() && !active && !accent_label { theme.fg } else { fg };
        let text_pos = Pos2::new(rect.left() + 31.0, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(text_pos, galley, txt_col);
    }
    resp
}

pub fn eyebrow(ui: &mut Ui, theme: &QuasarTheme, text: &str) {
    ui.label(
        RichText::new(text.to_uppercase())
            .size(10.5)
            .strong()
            .color(theme.fg_subtle),
    );
}

pub fn page_header(
    ui: &mut Ui,
    theme: &QuasarTheme,
    eyebrow_text: &str,
    title: &str,
    subtitle: &str,
    actions: impl FnOnce(&mut Ui),
) {
    let left_max = (ui.available_width() * 0.66).clamp(220.0, 740.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(left_max);
            eyebrow(ui, theme, eyebrow_text);
            ui.label(RichText::new(title).size(21.0).strong().color(theme.fg));
            if !subtitle.is_empty() {
                ui.label(RichText::new(subtitle).size(12.5).color(theme.fg_muted));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
        });
    });
    ui.add_space(10.0);
}

pub fn card_header(
    ui: &mut Ui,
    theme: &QuasarTheme,
    eyebrow_opt: Option<&str>,
    title: &str,
    subtitle_opt: Option<&str>,
    actions: impl FnOnce(&mut Ui),
) {
    let left_max = (ui.available_width() * 0.68).clamp(180.0, 680.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(left_max);
            if let Some(eb) = eyebrow_opt {
                eyebrow(ui, theme, eb);
            }
            ui.label(RichText::new(title).size(14.0).strong().color(theme.fg));
            if let Some(sub) = subtitle_opt {
                ui.label(RichText::new(sub).size(11.5).color(theme.fg_muted));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui);
        });
    });
    ui.add_space(6.0);
}

pub fn badge(ui: &mut Ui, theme: &QuasarTheme, text: &str, tone: Tone, dot: bool) {
    let fg = theme.tone_color(tone);
    let bg = theme.tone_soft(tone);
    let stroke = if tone == Tone::Neutral {
        Stroke::new(1.0, theme.border)
    } else {
        Stroke::NONE
    };
    Frame::NONE
        .fill(bg)
        .stroke(stroke)
        .corner_radius(CornerRadius::same(20))
        .inner_margin(Margin::symmetric(9, 3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 5.0;
                if dot {
                    let (r, _) = ui.allocate_exact_size(Vec2::splat(6.0), Sense::hover());
                    ui.painter().circle_filled(r.center(), 3.0, fg);
                }
                ui.label(RichText::new(text).size(11.0).strong().color(fg));
            });
        });
}

pub fn kbd_tag(ui: &mut Ui, theme: &QuasarTheme, text: &str) {
    Frame::NONE
        .fill(theme.surface_2)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::symmetric(6, 2))
        .show(ui, |ui| {
            ui.label(
                RichText::new(text)
                    .size(10.5)
                    .monospace()
                    .color(theme.fg_muted),
            );
        });
}

pub fn chip(ui: &mut Ui, theme: &QuasarTheme, label: &str, active: bool) -> Response {
    let bg = if active {
        theme.accent_soft_strong
    } else {
        theme.surface_2
    };
    let fg = if active {
        theme.accent_text
    } else {
        theme.fg_muted
    };
    let border = if active {
        with_alpha(theme.accent_rgb, 0.45)
    } else {
        theme.border
    };
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(fg))
            .fill(bg)
            .stroke(Stroke::new(1.0, border))
            .corner_radius(CornerRadius::same(20))
            .min_size(Vec2::new(0.0, 26.0)),
    )
}

pub fn btn(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.5).color(theme.fg))
            .fill(theme.surface_2)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(9))
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

pub fn btn_sm(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).color(theme.fg))
            .fill(theme.surface_2)
            .stroke(Stroke::new(1.0, theme.border))
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(0.0, 26.0)),
    )
}

pub fn btn_primary(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.5).strong().color(theme.accent_fg))
            .fill(theme.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(9))
            .min_size(Vec2::new(0.0, 30.0)),
    )
}

pub fn btn_primary_sm(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(11.5).strong().color(theme.accent_fg))
            .fill(theme.accent)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(0.0, 26.0)),
    )
}

pub fn btn_danger(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).strong().color(theme.danger))
            .fill(theme.danger_soft)
            .stroke(Stroke::new(1.0, theme.danger_soft))
            .corner_radius(CornerRadius::same(9))
            .min_size(Vec2::new(0.0, 28.0)),
    )
}

pub fn btn_ghost(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    ui.add(
        egui::Button::new(RichText::new(label).size(12.0).color(theme.fg_muted))
            .fill(Color32::TRANSPARENT)
            .stroke(Stroke::NONE)
            .corner_radius(CornerRadius::same(8))
            .min_size(Vec2::new(0.0, 26.0)),
    )
}

pub fn elevate_button(ui: &mut Ui, theme: &QuasarTheme, label: &str) -> Response {
    btn_glass_pill(ui, theme, Some(Icon::Shield), label, Tone::Warn)
}

/// Smooth pill toggle switch matching `.switch`.
pub fn toggle_switch(ui: &mut Ui, theme: &QuasarTheme, checked: &mut bool, enabled: bool) -> bool {
    let desired = Vec2::new(38.0, 21.0);
    let sense = if enabled { Sense::click() } else { Sense::hover() };
    let (rect, resp) = ui.allocate_exact_size(desired, sense);
    let mut changed = false;
    if enabled && resp.clicked() {
        *checked = !*checked;
        changed = true;
    }
    if ui.is_rect_visible(rect) {
        let how_on = ui.ctx().animate_bool_responsive(resp.id, *checked);
        let bg = if *checked {
            theme.accent
        } else {
            theme.switch_off
        };
        let bg = if enabled { bg } else { bg.gamma_multiply(0.5) };
        let radius = rect.height() * 0.5;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(radius as u8), bg);
        let knob_x = egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on);
        let knob_c = Pos2::new(knob_x, rect.center().y);
        ui.painter()
            .circle_filled(knob_c, radius - 3.0, Color32::WHITE);
    }
    changed
}

/// Segmented control returning `Some(new_value)` when clicked.
/// Always displays options left-to-right even when placed inside a right-to-left parent layout.
pub fn segmented<T: Copy + PartialEq>(
    ui: &mut Ui,
    theme: &QuasarTheme,
    current: T,
    options: &[(T, &str)],
    enabled: bool,
) -> Option<T> {
    let mut picked = None;
    let is_rtl = ui.layout().main_dir() == egui::Direction::RightToLeft;
    Frame::NONE
        .fill(theme.surface_2)
        .stroke(Stroke::new(1.0, theme.border))
        .corner_radius(CornerRadius::same(10))
        .inner_margin(Margin::same(3))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                let mut draw_opt = |&(val, lbl): &(T, &str)| {
                    let active = current == val;
                    let fill = if active {
                        theme.surface_strong
                    } else {
                        Color32::TRANSPARENT
                    };
                    let fg = if active { theme.fg } else { theme.fg_muted };
                    let r = ui.add_enabled(
                        enabled,
                        egui::Button::new(RichText::new(lbl).size(11.5).strong().color(fg))
                            .fill(fill)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(7))
                            .min_size(Vec2::new(0.0, 24.0)),
                    );
                    if r.clicked() && !active {
                        picked = Some(val);
                    }
                };
                if is_rtl {
                    for opt in options.iter().rev() {
                        draw_opt(opt);
                    }
                } else {
                    for opt in options {
                        draw_opt(opt);
                    }
                }
            });
        });
    picked
}

/// Rounded horizontal progress meter matching `.meter`.
pub fn meter(ui: &mut Ui, theme: &QuasarTheme, value: f32, max: f32, tone: Tone, height: f32) {
    let pct = if max > 0.0 {
        (value / max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let width = ui.available_width().max(24.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let r = (height * 0.5).ceil() as u8;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(r), theme.surface_2_hover);
        if pct > 0.005 {
            let fill_w = (rect.width() * pct).max(height);
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), height));
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(r), theme.tone_color(tone));
        }
    }
}

/// Color-filled horizontal meter with explicit fill color.
pub fn meter_colored(
    ui: &mut Ui,
    theme: &QuasarTheme,
    pct_0_100: f32,
    fill_color: Color32,
    height: f32,
) {
    let pct = (pct_0_100 / 100.0).clamp(0.0, 1.0);
    let width = ui.available_width().max(24.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let r = (height * 0.5).ceil() as u8;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(r), theme.surface_2_hover);
        if pct > 0.005 {
            let fill_w = (rect.width() * pct).max(height);
            let fill_rect = Rect::from_min_size(rect.min, Vec2::new(fill_w.min(rect.width()), height));
            ui.painter()
                .rect_filled(fill_rect, CornerRadius::same(r), fill_color);
        }
    }
}

/// Multi-segment proportional bar (for Memory Active/Standby/Free etc.).
pub fn stacked_bar(ui: &mut Ui, theme: &QuasarTheme, segments: &[(f32, Color32)], height: f32) {
    let width = ui.available_width().max(24.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if ui.is_rect_visible(rect) {
        let r = (height * 0.5).ceil() as u8;
        ui.painter()
            .rect_filled(rect, CornerRadius::same(r), theme.surface_2_hover);
        let mut x = rect.left();
        let total_w = rect.width();
        for &(frac, col) in segments {
            let w = (frac.clamp(0.0, 1.0) * total_w).min(rect.right() - x);
            if w > 1.0 {
                let seg = Rect::from_min_size(Pos2::new(x, rect.top()), Vec2::new(w - 1.0, height));
                ui.painter().rect_filled(seg, CornerRadius::same(2), col);
                x += w;
            }
        }
    }
}

/// Circular progress ring (Vitality 0-100, Compute CPU % radial arc).
pub fn radial_ring(
    ui: &mut Ui,
    theme: &QuasarTheme,
    size: f32,
    pct_0_100: f32,
    stroke_w: f32,
    color: Color32,
    center_text: &str,
) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let c = rect.center();
    let radius = (size * 0.5) - stroke_w;
    painter.circle_stroke(c, radius, Stroke::new(stroke_w, theme.surface_strong));

    let frac = (pct_0_100 / 100.0).clamp(0.0, 1.0);
    if frac > 0.005 {
        let steps = (36.0 * frac).ceil().max(4.0) as usize;
        let start = -PI * 0.5;
        let sweep = TAU * frac;
        let mut pts = Vec::with_capacity(steps + 1);
        for i in 0..=steps {
            let a = start + sweep * (i as f32 / steps as f32);
            pts.push(Pos2::new(c.x + a.cos() * radius, c.y + a.sin() * radius));
        }
        painter.add(Shape::line(pts, Stroke::new(stroke_w, color)));
    }
    if !center_text.is_empty() {
        painter.text(
            c,
            egui::Align2::CENTER_CENTER,
            center_text,
            egui::FontId::monospace(11.0),
            color,
        );
    }
}

/// Smooth anti-aliased mini sparkline with translucent fill (for Standard Mode orbital HUD pods).
pub fn mini_sparkline(
    ui: &mut Ui,
    values: &[f32],
    fixed_max: Option<f32>,
    color: Color32,
    height: f32,
) {
    let width = ui.available_width().max(40.0);
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, height), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    if values.len() < 2 {
        let y = rect.bottom() - 2.0;
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.5, color),
        );
        return;
    }
    let ceil = fixed_max.unwrap_or_else(|| {
        let m = values.iter().copied().fold(0.0f32, f32::max);
        (m * 1.15).max(1.0)
    });
    let n = values.len();
    let step_x = rect.width() / (n - 1) as f32;
    let mut line_pts = Vec::with_capacity(n);
    for (i, &v) in values.iter().enumerate() {
        let norm = (v / ceil).clamp(0.0, 1.0);
        let x = rect.left() + i as f32 * step_x;
        let y = rect.bottom() - 2.0 - norm * (rect.height() - 4.0);
        line_pts.push(Pos2::new(x, y));
    }

    let clip = ui.painter_at(rect.expand(1.0));
    let smooth = crate::ui::charts::subdivide_catmull_rom(&line_pts, rect.top() + 1.5, rect.bottom() - 1.5);
    crate::ui::charts::paint_gradient_area_mesh(&clip, &smooth, rect.bottom(), color, 74);
    let glow_col = Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), 68);
    clip.add(Shape::line(smooth.clone(), Stroke::new(4.0, glow_col)));
    clip.add(Shape::line(smooth, Stroke::new(1.65, color)));
    if let Some(&tip) = line_pts.last() {
        clip.circle_filled(tip, 2.2, color);
    }
}

/// Notice banner matching `Notice`.
pub fn notice(
    ui: &mut Ui,
    theme: &QuasarTheme,
    tone: Tone,
    title: &str,
    body: &str,
    action: impl FnOnce(&mut Ui),
) {
    let fill = theme.tone_soft(tone);
    let border = if tone == Tone::Neutral {
        theme.border
    } else if tone == Tone::Accent {
        with_alpha(theme.accent_rgb, 0.35)
    } else {
        Color32::TRANSPARENT
    };
    Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0, border))
        .corner_radius(CornerRadius::same(12))
        .inner_margin(Margin::symmetric(12, 10))
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                let ic = match tone {
                    Tone::Ok => Icon::Check,
                    Tone::Warn => Icon::Alert,
                    Tone::Danger => Icon::Close,
                    _ => Icon::Info,
                };
                icon(ui, ic, 15.0, theme.tone_color(tone));
                ui.vertical(|ui| {
                    if !title.is_empty() {
                        ui.label(RichText::new(title).size(12.5).strong().color(theme.fg));
                    }
                    if !body.is_empty() {
                        ui.label(RichText::new(body).size(11.5).color(theme.fg_muted));
                    }
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    action(ui);
                });
            });
        });
}

pub fn empty_state(
    ui: &mut Ui,
    theme: &QuasarTheme,
    title: &str,
    description: &str,
    action: impl FnOnce(&mut Ui),
) {
    ui.vertical_centered(|ui| {
        ui.add_space(20.0);
        ui.label(RichText::new(title).size(14.0).strong().color(theme.fg));
        ui.add_space(4.0);
        ui.label(RichText::new(description).size(12.0).color(theme.fg_muted));
        ui.add_space(10.0);
        action(ui);
        ui.add_space(20.0);
    });
}

pub fn setting_row(
    ui: &mut Ui,
    theme: &QuasarTheme,
    label: &str,
    description: &str,
    badge_fn: impl FnOnce(&mut Ui),
    control: impl FnOnce(&mut Ui),
) {
    let left_max = (ui.available_width() * 0.56).clamp(180.0, 560.0);
    ui.horizontal(|ui| {
        ui.vertical(|ui| {
            ui.set_max_width(left_max);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(label).size(12.5).strong().color(theme.fg));
                badge_fn(ui);
            });
            if !description.is_empty() {
                ui.label(RichText::new(description).size(11.5).color(theme.fg_muted));
            }
        });
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            control(ui);
        });
    });
    ui.add_space(4.0);
    let r = ui.available_rect_before_wrap();
    ui.painter().line_segment(
        [Pos2::new(r.left(), r.top()), Pos2::new(r.right(), r.top())],
        Stroke::new(1.0, theme.border),
    );
    ui.add_space(6.0);
}

/// 270-degree holographic acoustics dial (for Ignition Wizard Step 2).
pub fn holographic_dial(ui: &mut Ui, theme: &QuasarTheme, bias: u8) {
    let size = 196.0;
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), Sense::hover());
    if !ui.is_rect_visible(rect) {
        return;
    }
    let painter = ui.painter();
    let c = rect.center();
    let r_main = 74.0;
    let r_outer = 88.0;

    // Outer dashed ring
    for i in 0..36 {
        let a0 = (i as f32 / 36.0) * TAU;
        let a1 = a0 + 0.055;
        painter.line_segment(
            [
                Pos2::new(c.x + a0.cos() * r_outer, c.y + a0.sin() * r_outer),
                Pos2::new(c.x + a1.cos() * r_outer, c.y + a1.sin() * r_outer),
            ],
            Stroke::new(1.2, theme.border),
        );
    }

    // Track arc (135 deg to 405 deg = 270 deg sweep)
    let start_rad = 135.0f32.to_radians();
    let sweep_rad = 270.0f32.to_radians();
    let segs = 54;
    let mut track = Vec::with_capacity(segs + 1);
    for i in 0..=segs {
        let a = start_rad + sweep_rad * (i as f32 / segs as f32);
        track.push(Pos2::new(c.x + a.cos() * r_main, c.y + a.sin() * r_main));
    }
    painter.add(Shape::line(track, Stroke::new(8.0, theme.surface_2_hover)));

    // Gradient active arc: ok -> accent -> warn
    let frac = (bias as f32 / 100.0).clamp(0.0, 1.0);
    let active_segs = ((segs as f32) * frac).ceil().max(1.0) as usize;
    for i in 0..active_segs {
        let t0 = i as f32 / segs as f32;
        let t1 = (i + 1) as f32 / segs as f32;
        let a0 = start_rad + sweep_rad * t0;
        let a1 = start_rad + sweep_rad * t1;
        let col = if t0 < 0.5 {
            let k = t0 * 2.0;
            Color32::from_rgb(
                (theme.ok.r() as f32 + (theme.accent.r() as f32 - theme.ok.r() as f32) * k) as u8,
                (theme.ok.g() as f32 + (theme.accent.g() as f32 - theme.ok.g() as f32) * k) as u8,
                (theme.ok.b() as f32 + (theme.accent.b() as f32 - theme.ok.b() as f32) * k) as u8,
            )
        } else {
            let k = (t0 - 0.5) * 2.0;
            Color32::from_rgb(
                (theme.accent.r() as f32 + (theme.warn.r() as f32 - theme.accent.r() as f32) * k) as u8,
                (theme.accent.g() as f32 + (theme.warn.g() as f32 - theme.accent.g() as f32) * k) as u8,
                (theme.accent.b() as f32 + (theme.warn.b() as f32 - theme.accent.b() as f32) * k) as u8,
            )
        };
        painter.line_segment(
            [
                Pos2::new(c.x + a0.cos() * r_main, c.y + a0.sin() * r_main),
                Pos2::new(c.x + a1.cos() * r_main, c.y + a1.sin() * r_main),
            ],
            Stroke::new(8.0, col),
        );
    }

    // Indicator knob
    let knob_a = start_rad + sweep_rad * frac;
    let knob_c = Pos2::new(c.x + knob_a.cos() * r_main, c.y + knob_a.sin() * r_main);
    painter.circle(knob_c, 6.5, Color32::WHITE, Stroke::new(2.5, theme.accent));

    // Center readout
    let label = if bias <= 25 {
        "Whisper Quiet"
    } else if bias <= 55 {
        "Balanced Acoustics"
    } else if bias <= 80 {
        "Responsive Boost"
    } else {
        "Maximum Speed"
    };
    painter.text(
        Pos2::new(c.x, c.y - 24.0),
        egui::Align2::CENTER_CENTER,
        "BIAS",
        egui::FontId::proportional(10.0),
        theme.fg_subtle,
    );
    painter.text(
        Pos2::new(c.x, c.y + 2.0),
        egui::Align2::CENTER_CENTER,
        format!("{bias}"),
        egui::FontId::monospace(32.0),
        theme.fg,
    );
    painter.text(
        Pos2::new(c.x, c.y + 28.0),
        egui::Align2::CENTER_CENTER,
        label,
        egui::FontId::proportional(11.5),
        theme.accent_text,
    );
}

/// Subtle 14px circular `?` hover badge for plain-English contextual explainers.
pub fn help_tip(ui: &mut Ui, theme: &QuasarTheme, tip: &str) -> Response {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let hovered = resp.hovered();
        let bg = if hovered {
            theme.accent_soft_strong
        } else {
            theme.surface_2
        };
        let border = if hovered {
            with_alpha(theme.accent_rgb, 0.55)
        } else {
            theme.border
        };
        let fg = if hovered {
            theme.accent_text
        } else {
            theme.fg_subtle
        };
        ui.painter()
            .circle(rect.center(), 6.75, bg, Stroke::new(1.0, border));
        ui.painter().text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            "?",
            egui::FontId::proportional(9.5),
            fg,
        );
    }
    resp.on_hover_ui(|ui| {
        ui.set_max_width(300.0);
        ui.label(RichText::new(tip).size(11.5).color(theme.fg));
    })
}

/// Sleek `? Guide` pill button that toggles a high-frost `popover_card` legend for the current view.
/// Returns `true` on the frame the popover transitions from closed to open.
pub fn legend_popover_button(
    ui: &mut Ui,
    theme: &QuasarTheme,
    open: &mut bool,
    id_salt: &str,
    title: &str,
    items: &[(Color32, &str, &str)],
) -> bool {
    let was_open = *open;
    let resp = ui.add(
        egui::Button::new(
            RichText::new("? Guide")
                .size(11.5)
                .strong()
                .color(if *open { theme.accent_text } else { theme.fg }),
        )
        .fill(if *open {
            theme.accent_soft_strong
        } else {
            theme.surface_2
        })
        .stroke(Stroke::new(
            1.0,
            if *open {
                theme.accent
            } else {
                with_alpha(theme.accent_rgb, 0.42)
            },
        ))
        .corner_radius(CornerRadius::same(20))
        .min_size(Vec2::new(0.0, 26.0)),
    );
    if resp.clicked() {
        *open = !*open;
    }

    if *open {
        let screen = ui.ctx().content_rect();
        let pop_w = 344.0f32.min((screen.width() - 24.0).max(220.0));
        let anchor_x = (resp.rect.right() - pop_w).clamp(12.0, (screen.right() - pop_w - 12.0).max(12.0));
        let anchor_y = (resp.rect.bottom() + 6.0).clamp(12.0, (screen.bottom() - 120.0).max(12.0));
        let max_scroll_h = (screen.bottom() - anchor_y - 68.0).clamp(180.0, 480.0);

        let pop_area = egui::Area::new(egui::Id::unique(id_salt))
            .order(egui::Order::Foreground)
            .fixed_pos(Pos2::new(anchor_x, anchor_y))
            .show(ui.ctx(), |ui| {
                popover_card(ui, theme, 14, |ui| {
                    ui.set_width(pop_w - 28.0);
                    ui.horizontal(|ui| {
                        ui.label(
                            RichText::new(title.to_uppercase())
                                .size(11.0)
                                .strong()
                                .color(theme.accent_text),
                        );
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            if btn_ghost(ui, theme, "✕").clicked() {
                                *open = false;
                            }
                        });
                    });
                    ui.add_space(6.0);
                    egui::ScrollArea::vertical()
                        .id_salt((id_salt, "scroll"))
                        .max_height(max_scroll_h)
                        .show(ui, |ui| {
                            for (dot, item_title, detail) in items {
                                ui.horizontal_top(|ui| {
                                    let (dr, _) =
                                        ui.allocate_exact_size(Vec2::new(10.0, 14.0), Sense::hover());
                                    ui.painter().circle_filled(dr.center(), 4.0, *dot);
                                    ui.vertical(|ui| {
                                        ui.label(
                                            RichText::new(*item_title)
                                                .size(11.5)
                                                .strong()
                                                .color(theme.fg),
                                        );
                                        ui.label(
                                            RichText::new(*detail)
                                                .size(11.0)
                                                .color(theme.fg_muted),
                                        );
                                    });
                                });
                                ui.add_space(5.0);
                            }
                        });
                });
            });

        let dismiss = ui.ctx().input(|i| {
            i.key_pressed(egui::Key::Escape)
                || (i.pointer.primary_pressed()
                    && i.pointer.interact_pos().is_some_and(|p| {
                        !pop_area.response.rect.contains(p) && !resp.rect.contains(p)
                    }))
        });
        if dismiss {
            *open = false;
        }
    }

    !was_open && *open
}
