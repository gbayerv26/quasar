//! Dark Obsidian Liquid Glass & Light Frost design system tokens, WCAG accent synthesis,
//! and egui Visuals configuration.

use egui::{Color32, CornerRadius, Stroke, Visuals};

// Shared corner-radius ("arc") scale — outer_r - padding == inner_r for concentric curves.
pub const R_STAGE: u8 = 18;
pub const R_CARD: u8 = 16;
pub const R_WELL: u8 = 12;
pub const R_CONTROL: u8 = 10;
pub const R_BUTTON: u8 = 8;
pub const R_INNER: u8 = 7;
pub const R_TAG: u8 = 6;
pub const R_PILL: u8 = 99;

// Shared control heights so adjacent buttons and pills align across headers, toolbars, and pods.
pub const H_BTN: f32 = 30.0;
pub const H_BTN_SM: f32 = 26.0;
pub const H_STAGE_INNER: f32 = 24.0;
pub const H_STAGE_BAR: f32 = 30.0;

#[derive(Debug, Clone, Copy)]
pub struct AccentPreset {
    pub id: &'static str,
    pub label: &'static str,
    pub dark_hex: &'static str,
    pub light_hex: &'static str,
}

pub const ACCENT_PRESETS: &[AccentPreset] = &[
    AccentPreset {
        id: "windows",
        label: "Windows Accent",
        dark_hex: "#4CC2FF",
        light_hex: "#005FB8",
    },
    AccentPreset {
        id: "cyberCyan",
        label: "Cyber Cyan",
        dark_hex: "#22D3EE",
        light_hex: "#0E7490",
    },
    AccentPreset {
        id: "cobalt",
        label: "Cobalt",
        dark_hex: "#6EA8FF",
        light_hex: "#1D4ED8",
    },
    AccentPreset {
        id: "emerald",
        label: "Emerald",
        dark_hex: "#34D399",
        light_hex: "#047857",
    },
    AccentPreset {
        id: "plasmaViolet",
        label: "Plasma Violet",
        dark_hex: "#B79CFF",
        light_hex: "#6D28D9",
    },
    AccentPreset {
        id: "solarAmber",
        label: "Solar Amber",
        dark_hex: "#FBBF24",
        light_hex: "#B45309",
    },
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceMaterial {
    IosGlass,
    LiquidGlass,
    Mica,
    Solid,
}

impl SurfaceMaterial {
    pub fn from_str_key(s: &str) -> Self {
        match s {
            "iosGlass" => Self::IosGlass,
            "mica" => Self::Mica,
            "solid" => Self::Solid,
            _ => Self::LiquidGlass,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::IosGlass => "iosGlass",
            Self::LiquidGlass => "liquidGlass",
            Self::Mica => "mica",
            Self::Solid => "solid",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Accent,
    Ok,
    Warn,
    Danger,
    Info,
}

pub fn load_tone(pct: f32, warn_at: f32, danger_at: f32) -> Tone {
    if pct >= danger_at {
        Tone::Danger
    } else if pct >= warn_at {
        Tone::Warn
    } else {
        Tone::Ok
    }
}

pub fn parse_hex_rgb(hex: &str) -> [u8; 3] {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 6 {
        if let (Ok(r), Ok(g), Ok(b)) = (
            u8::from_str_radix(&s[0..2], 16),
            u8::from_str_radix(&s[2..4], 16),
            u8::from_str_radix(&s[4..6], 16),
        ) {
            return [r, g, b];
        }
    }
    [76, 194, 255]
}

pub fn rgb_to_f32(rgb: [u8; 3]) -> [f32; 3] {
    [
        rgb[0] as f32 / 255.0,
        rgb[1] as f32 / 255.0,
        rgb[2] as f32 / 255.0,
    ]
}

pub fn rgb_to_linear(rgb: [u8; 3]) -> [f32; 3] {
    fn srgb_to_lin(c: u8) -> f32 {
        let v = c as f32 / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    }
    [srgb_to_lin(rgb[0]), srgb_to_lin(rgb[1]), srgb_to_lin(rgb[2])]
}

pub fn resolve_accent_hex(preset_id: &str, is_dark: bool, windows_accent_hex: &str) -> String {
    if preset_id == "windows" {
        let trimmed = windows_accent_hex.trim();
        if trimmed.len() == 7
            && trimmed.starts_with('#')
            && trimmed[1..].chars().all(|c| c.is_ascii_hexdigit())
        {
            return trimmed.to_string();
        }
    }
    let preset = ACCENT_PRESETS
        .iter()
        .find(|p| p.id == preset_id)
        .unwrap_or(&ACCENT_PRESETS[0]);
    if is_dark {
        preset.dark_hex.to_string()
    } else {
        preset.light_hex.to_string()
    }
}

fn rel_luminance(rgb: [u8; 3]) -> f64 {
    fn ch(v: u8) -> f64 {
        let c = v as f64 / 255.0;
        if c <= 0.03928 {
            c / 12.92
        } else {
            ((c + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * ch(rgb[0]) + 0.7152 * ch(rgb[1]) + 0.0722 * ch(rgb[2])
}

fn contrast_ratio(a: [u8; 3], b: [u8; 3]) -> f64 {
    let la = rel_luminance(a);
    let lb = rel_luminance(b);
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

pub fn mix_rgb(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        (a[0] as f32 + (b[0] as f32 - a[0] as f32) * t).round() as u8,
        (a[1] as f32 + (b[1] as f32 - a[1] as f32) * t).round() as u8,
        (a[2] as f32 + (b[2] as f32 - a[2] as f32) * t).round() as u8,
    ]
}

pub fn with_alpha(rgb: [u8; 3], alpha: f32) -> Color32 {
    Color32::from_rgba_unmultiplied(
        rgb[0],
        rgb[1],
        rgb[2],
        (alpha.clamp(0.0, 1.0) * 255.0).round() as u8,
    )
}

pub fn load_color(load_pct: f32, accent_rgb: [u8; 3]) -> Color32 {
    let t = (load_pct / 100.0).clamp(0.0, 1.0);
    let amber = [255, 176, 0];
    let crimson = [232, 17, 35];
    let rgb = if t < 0.55 {
        mix_rgb(accent_rgb, amber, t / 0.55)
    } else {
        mix_rgb(amber, crimson, (t - 0.55) / 0.45)
    };
    Color32::from_rgb(rgb[0], rgb[1], rgb[2])
}

/// Complete resolved Quasar color palette for the current frame.
#[derive(Debug, Clone)]
pub struct QuasarTheme {
    pub is_dark: bool,
    pub material: SurfaceMaterial,
    pub accent_hex: String,
    pub accent_rgb: [u8; 3],
    pub accent: Color32,
    pub accent_hover: Color32,
    pub accent_fg: Color32,
    pub accent_text: Color32,
    pub accent_soft: Color32,
    pub accent_soft_strong: Color32,

    pub fg: Color32,
    pub fg_muted: Color32,
    pub fg_subtle: Color32,

    pub ok: Color32,
    pub warn: Color32,
    pub danger: Color32,
    pub info: Color32,
    pub violet: Color32,
    pub gpu_pink: Color32,

    pub ok_soft: Color32,
    pub warn_soft: Color32,
    pub danger_soft: Color32,
    pub info_soft: Color32,

    pub window_bg: Color32,
    pub chrome: Color32,
    pub surface: Color32,
    pub surface_2: Color32,
    pub surface_2_hover: Color32,
    pub surface_strong: Color32,
    pub hud_pill_bg: Color32,
    pub hud_pill_border: Color32,
    pub border: Color32,
    pub rim_top: Color32,
    pub switch_off: Color32,
}

impl QuasarTheme {
    pub fn build(is_dark: bool, material: SurfaceMaterial, accent_hex: &str) -> Self {
        let base = parse_hex_rgb(accent_hex);
        let white = [255, 255, 255];
        let black = [0, 0, 0];
        let worst_surface = if is_dark { [43, 49, 64] } else { [238, 241, 247] };

        let accent_fg_rgb = if contrast_ratio(base, white) >= 4.5 {
            white
        } else {
            black
        };

        let target_text = if is_dark { white } else { black };
        let mut text_rgb = base;
        let mut step = 0.0f32;
        while step <= 1.001 {
            let cand = mix_rgb(base, target_text, step);
            if contrast_ratio(cand, worst_surface) >= 4.6 {
                text_rgb = cand;
                break;
            }
            step += 0.04;
        }

        let hover_target = if accent_fg_rgb == white { black } else { white };
        let hover_rgb = mix_rgb(base, hover_target, 0.12);

        let accent = Color32::from_rgb(base[0], base[1], base[2]);
        let accent_hover = Color32::from_rgb(hover_rgb[0], hover_rgb[1], hover_rgb[2]);
        let accent_fg = Color32::from_rgb(accent_fg_rgb[0], accent_fg_rgb[1], accent_fg_rgb[2]);
        let accent_text = Color32::from_rgb(text_rgb[0], text_rgb[1], text_rgb[2]);
        let accent_soft = with_alpha(base, if is_dark { 0.20 } else { 0.12 });
        let accent_soft_strong = with_alpha(base, if is_dark { 0.34 } else { 0.22 });

        let (
            fg,
            fg_muted,
            fg_subtle,
            ok,
            warn,
            danger,
            info,
            violet,
            gpu_pink,
            ok_soft,
            warn_soft,
            danger_soft,
            info_soft,
            switch_off,
        ) = if is_dark {
            (
                Color32::from_rgb(244, 247, 252),
                Color32::from_rgb(181, 192, 212),
                Color32::from_rgb(144, 158, 183),
                Color32::from_rgb(74, 222, 128),
                Color32::from_rgb(251, 191, 36),
                Color32::from_rgb(255, 138, 128),
                Color32::from_rgb(124, 196, 255),
                Color32::from_rgb(183, 156, 255),
                Color32::from_rgb(244, 114, 182),
                Color32::from_rgba_unmultiplied(74, 222, 128, 42),
                Color32::from_rgba_unmultiplied(251, 191, 36, 42),
                Color32::from_rgba_unmultiplied(255, 138, 128, 42),
                Color32::from_rgba_unmultiplied(124, 196, 255, 42),
                Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            )
        } else {
            (
                Color32::from_rgb(15, 23, 42),
                Color32::from_rgb(61, 74, 96),
                Color32::from_rgb(78, 91, 114),
                Color32::from_rgb(15, 110, 58),
                Color32::from_rgb(138, 83, 0),
                Color32::from_rgb(196, 43, 28),
                Color32::from_rgb(11, 95, 168),
                Color32::from_rgb(109, 40, 217),
                Color32::from_rgb(190, 24, 93),
                Color32::from_rgba_unmultiplied(15, 110, 58, 32),
                Color32::from_rgba_unmultiplied(138, 83, 0, 34),
                Color32::from_rgba_unmultiplied(196, 43, 28, 28),
                Color32::from_rgba_unmultiplied(11, 95, 168, 28),
                Color32::from_rgba_unmultiplied(15, 23, 42, 72),
            )
        };

        let (
            window_bg,
            chrome,
            surface,
            surface_2,
            surface_2_hover,
            surface_strong,
            hud_pill_bg,
            hud_pill_border,
            border,
            rim_top,
        ) = match (is_dark, material) {
            (true, SurfaceMaterial::IosGlass) => (
                Color32::from_rgb(7, 8, 12),
                Color32::from_rgba_unmultiplied(18, 21, 30, 198),
                Color32::from_rgba_unmultiplied(24, 28, 38, 166),
                Color32::from_rgba_unmultiplied(255, 255, 255, 16),
                Color32::from_rgba_unmultiplied(255, 255, 255, 30),
                Color32::from_rgba_unmultiplied(255, 255, 255, 48),
                Color32::from_rgba_unmultiplied(22, 26, 36, 148),
                Color32::from_rgba_unmultiplied(255, 255, 255, 62),
                Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                Color32::from_rgba_unmultiplied(255, 255, 255, 128),
            ),
            (true, SurfaceMaterial::LiquidGlass) => (
                Color32::from_rgb(6, 8, 13),
                Color32::from_rgba_unmultiplied(9, 11, 17, 232),
                Color32::from_rgba_unmultiplied(13, 16, 25, 218),
                Color32::from_rgba_unmultiplied(255, 255, 255, 13),
                Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                Color32::from_rgba_unmultiplied(8, 11, 20, 206),
                Color32::from_rgba_unmultiplied(255, 255, 255, 38),
                Color32::from_rgba_unmultiplied(255, 255, 255, 26),
                Color32::from_rgba_unmultiplied(255, 255, 255, 58),
            ),
            (true, SurfaceMaterial::Mica) => (
                Color32::from_rgb(9, 11, 17),
                Color32::from_rgba_unmultiplied(13, 16, 24, 242),
                Color32::from_rgba_unmultiplied(17, 20, 29, 236),
                Color32::from_rgba_unmultiplied(255, 255, 255, 12),
                Color32::from_rgba_unmultiplied(255, 255, 255, 22),
                Color32::from_rgba_unmultiplied(255, 255, 255, 34),
                Color32::from_rgba_unmultiplied(13, 16, 24, 224),
                Color32::from_rgba_unmultiplied(255, 255, 255, 32),
                Color32::from_rgba_unmultiplied(255, 255, 255, 24),
                Color32::from_rgba_unmultiplied(255, 255, 255, 24),
            ),
            (true, SurfaceMaterial::Solid) => (
                Color32::from_rgb(7, 9, 14),
                Color32::from_rgb(12, 15, 23),
                Color32::from_rgb(18, 21, 31),
                Color32::from_rgb(26, 30, 44),
                Color32::from_rgb(35, 41, 58),
                Color32::from_rgb(48, 56, 76),
                Color32::from_rgb(18, 21, 31),
                Color32::from_rgba_unmultiplied(255, 255, 255, 56),
                Color32::from_rgba_unmultiplied(255, 255, 255, 44),
                Color32::TRANSPARENT,
            ),
            (false, SurfaceMaterial::IosGlass) => (
                Color32::from_rgb(236, 240, 247),
                Color32::from_rgba_unmultiplied(250, 252, 255, 206),
                Color32::from_rgba_unmultiplied(255, 255, 255, 176),
                Color32::from_rgba_unmultiplied(15, 23, 42, 13),
                Color32::from_rgba_unmultiplied(15, 23, 42, 22),
                Color32::from_rgba_unmultiplied(255, 255, 255, 246),
                Color32::from_rgba_unmultiplied(252, 253, 255, 168),
                Color32::from_rgba_unmultiplied(255, 255, 255, 224),
                Color32::from_rgba_unmultiplied(15, 23, 42, 28),
                Color32::from_rgba_unmultiplied(255, 255, 255, 240),
            ),
            (false, SurfaceMaterial::LiquidGlass) => (
                Color32::from_rgb(233, 238, 248),
                Color32::from_rgba_unmultiplied(248, 250, 254, 236),
                Color32::from_rgba_unmultiplied(255, 255, 255, 220),
                Color32::from_rgba_unmultiplied(15, 23, 42, 12),
                Color32::from_rgba_unmultiplied(15, 23, 42, 22),
                Color32::from_rgba_unmultiplied(255, 255, 255, 245),
                Color32::from_rgba_unmultiplied(252, 253, 255, 228),
                Color32::from_rgba_unmultiplied(15, 23, 42, 36),
                Color32::from_rgba_unmultiplied(15, 23, 42, 28),
                Color32::from_rgba_unmultiplied(255, 255, 255, 220),
            ),
            (false, SurfaceMaterial::Mica) => (
                Color32::from_rgb(235, 240, 248),
                Color32::from_rgba_unmultiplied(244, 247, 252, 245),
                Color32::from_rgba_unmultiplied(255, 255, 255, 232),
                Color32::from_rgba_unmultiplied(15, 23, 42, 12),
                Color32::from_rgba_unmultiplied(15, 23, 42, 22),
                Color32::from_rgba_unmultiplied(255, 255, 255, 245),
                Color32::from_rgba_unmultiplied(255, 255, 255, 236),
                Color32::from_rgba_unmultiplied(15, 23, 42, 32),
                Color32::from_rgba_unmultiplied(15, 23, 42, 24),
                Color32::from_rgba_unmultiplied(255, 255, 255, 220),
            ),
            (false, SurfaceMaterial::Solid) => (
                Color32::from_rgb(236, 239, 246),
                Color32::from_rgb(243, 245, 249),
                Color32::from_rgb(255, 255, 255),
                Color32::from_rgb(238, 242, 248),
                Color32::from_rgb(226, 232, 242),
                Color32::from_rgb(212, 220, 234),
                Color32::from_rgb(255, 255, 255),
                Color32::from_rgba_unmultiplied(15, 23, 42, 56),
                Color32::from_rgba_unmultiplied(15, 23, 42, 50),
                Color32::TRANSPARENT,
            ),
        };

        Self {
            is_dark,
            material,
            accent_hex: accent_hex.to_string(),
            accent_rgb: base,
            accent,
            accent_hover,
            accent_fg,
            accent_text,
            accent_soft,
            accent_soft_strong,
            fg,
            fg_muted,
            fg_subtle,
            ok,
            warn,
            danger,
            info,
            violet,
            gpu_pink,
            ok_soft,
            warn_soft,
            danger_soft,
            info_soft,
            window_bg,
            chrome,
            surface,
            surface_2,
            surface_2_hover,
            surface_strong,
            hud_pill_bg,
            hud_pill_border,
            border,
            rim_top,
            switch_off,
        }
    }

    pub fn tone_color(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Neutral => self.fg_muted,
            Tone::Accent => self.accent_text,
            Tone::Ok => self.ok,
            Tone::Warn => self.warn,
            Tone::Danger => self.danger,
            Tone::Info => self.info,
        }
    }

    pub fn tone_soft(&self, tone: Tone) -> Color32 {
        match tone {
            Tone::Neutral => self.surface_2_hover,
            Tone::Accent => self.accent_soft,
            Tone::Ok => self.ok_soft,
            Tone::Warn => self.warn_soft,
            Tone::Danger => self.danger_soft,
            Tone::Info => self.info_soft,
        }
    }

    pub fn temp_color(&self, temp_c: Option<i32>, warn_at: i32, danger_at: i32) -> Color32 {
        match temp_c {
            None => self.fg_muted,
            Some(t) if t >= danger_at => self.danger,
            Some(t) if t >= warn_at => self.warn,
            Some(_) => self.ok,
        }
    }

    pub fn apply_to_egui(&self, ctx: &egui::Context) {
        let mut visuals = if self.is_dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };

        visuals.override_text_color = Some(self.fg);
        visuals.panel_fill = self.window_bg;
        visuals.window_fill = self.chrome;
        visuals.faint_bg_color = self.surface_2;
        visuals.extreme_bg_color = if self.is_dark {
            Color32::from_rgb(7, 9, 15)
        } else {
            Color32::from_rgb(245, 248, 253)
        };
        visuals.selection.bg_fill = self.accent_soft_strong;
        visuals.selection.stroke = Stroke::new(1.0, self.accent);
        visuals.hyperlink_color = self.accent_text;
        visuals.window_stroke = Stroke::new(1.0, self.border);
        visuals.window_corner_radius = CornerRadius::same(R_CARD);

        visuals.widgets.noninteractive.bg_fill = self.surface_2;
        visuals.widgets.noninteractive.weak_bg_fill = self.surface_2;
        visuals.widgets.noninteractive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.noninteractive.fg_stroke = Stroke::new(1.0, self.fg);
        visuals.widgets.noninteractive.corner_radius = CornerRadius::same(R_CONTROL);

        visuals.widgets.inactive.bg_fill = self.surface_2;
        visuals.widgets.inactive.weak_bg_fill = self.surface_2;
        visuals.widgets.inactive.bg_stroke = Stroke::new(1.0, self.border);
        visuals.widgets.inactive.fg_stroke = Stroke::new(1.0, self.fg);
        visuals.widgets.inactive.corner_radius = CornerRadius::same(R_CONTROL);

        visuals.widgets.hovered.bg_fill = self.surface_2_hover;
        visuals.widgets.hovered.weak_bg_fill = self.surface_2_hover;
        visuals.widgets.hovered.bg_stroke = Stroke::new(1.0, with_alpha(self.accent_rgb, 0.45));
        visuals.widgets.hovered.fg_stroke = Stroke::new(1.0, self.fg);
        visuals.widgets.hovered.corner_radius = CornerRadius::same(R_CONTROL);

        visuals.widgets.active.bg_fill = self.accent_soft_strong;
        visuals.widgets.active.weak_bg_fill = self.accent_soft_strong;
        visuals.widgets.active.bg_stroke = Stroke::new(1.0, self.accent);
        visuals.widgets.active.fg_stroke = Stroke::new(1.0, self.fg);
        visuals.widgets.active.corner_radius = CornerRadius::same(R_CONTROL);

        ctx.set_visuals(visuals);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accent_text_meets_wcag_contrast() {
        for preset in ACCENT_PRESETS {
            for is_dark in [true, false] {
                let hex = resolve_accent_hex(preset.id, is_dark, "#4CC2FF");
                let theme = QuasarTheme::build(is_dark, SurfaceMaterial::LiquidGlass, &hex);
                let text_rgb = [
                    theme.accent_text.r(),
                    theme.accent_text.g(),
                    theme.accent_text.b(),
                ];
                let surf = if is_dark { [43, 49, 64] } else { [238, 241, 247] };
                assert!(
                    contrast_ratio(text_rgb, surf) >= 4.5,
                    "Contrast failed for {} dark={}",
                    preset.id,
                    is_dark
                );
            }
        }
    }
}
