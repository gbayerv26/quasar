//! Quasar — "Singularity × 5D Tesseract Bulk" Native wgpu / WGSL GPU Engine.
//!
//! 100% pure Rust + DirectX 12 / Vulkan via `eframe::wgpu`:
//!   - Pass 1: 84-step Schwarzschild geodesic integrator baked into 3 MRT Rgba16Float targets
//!     with 8-tap Golden-Angle Vogel-Disk SSAA across the Event Horizon & Photon Ring band
//!   - Pass 2: Dual-epoch logarithmic-spiral Keplerian accretion plasma with physical linear-HDR
//!     blackbody radiation, relativistic Doppler beaming & 3D flared volumetric corona
//!   - Passes 3-6: 3-level Dual-Kawase HDR optical bloom pyramid (1/2 -> 1/4 -> 1/8)
//!   - Pass 7: Native high-DPI Composite with analytical Event Horizon, Einstein Photon Ring
//!     (DPC shimmer), gravitationally lensed starfield & nebula, shockwave caustic ring,
//!     IMAX anamorphic streak, vignette, and Troy Sobotka Cinema AgX tone mapping
//!   - Pass 8: 3D Additive overlay — 5D Penteract (80 edges) + Inner 4D Tesseract (32 edges) +
//!     48 Interstellar Bulk light-strings + 32 photonic vertices + Orbiting Process Satellites
//!     & Event Horizon Infall Spirals with glowing curved trails.

use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::{self, Callback, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu;
use egui::{Pos2, Rect, Sense, Ui};
use glam::{Mat4, Vec3, Vec4};

use crate::sys::types::{LedgerEntry, ProcessEntry, TelemetrySnapshot};
use crate::ui::format::{clamp_f32, fmt_mb};
use crate::ui::theme::{parse_hex_rgb, rgb_to_linear};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingularityMode {
    Fusion,
    Gargantua,
    Bulk,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingularityCameraPreset {
    Horizon,
    Vortex,
    Inside,
}

impl SingularityCameraPreset {
    pub fn label(self) -> &'static str {
        match self {
            Self::Horizon => "Horizon",
            Self::Vortex => "Vortex",
            Self::Inside => "5D Inside",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Horizon => Self::Vortex,
            Self::Vortex => Self::Inside,
            Self::Inside => Self::Horizon,
        }
    }

    fn target(self) -> (f32, f32, f32) {
        match self {
            Self::Vortex => (0.22, 0.49, 13.2),
            Self::Inside => (0.84, 1.24, 8.6),
            Self::Horizon => (0.36, 1.325, 12.6),
        }
    }
}

#[derive(Debug, Clone)]
pub struct HoveredProcess {
    pub pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub working_set_mb: f64,
    pub status: &'static str,
    pub local_pos: Pos2,
}

#[derive(Debug, Clone)]
pub struct AbsorbedEvent {
    pub name: String,
    pub detail: String,
    pub kind: InfallKind,
    pub expires_at: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InfallKind {
    Exited,
    Trimmed,
    Restrained,
}

#[derive(Debug, Clone, Copy)]
pub struct HorizonCoreGeom {
    pub radius_px: f32,
    pub offset_y: f32,
    pub visible: bool,
}

/* ============================================================================
   5D Penteract (32 vertices, 80 edges) & Inner 4D Tesseract (16 vertices, 32 edges)
   ============================================================================ */

struct BulkStringDef {
    a: [f32; 3],
    b: [f32; 3],
    phase: f32,
    depth_tag: f32,
}

fn build_penteract_edges() -> Vec<(usize, usize)> {
    let mut edges = Vec::with_capacity(80);
    for i in 0..32usize {
        for bit in 0..5 {
            let j = i ^ (1 << bit);
            if j > i {
                edges.push((i, j));
            }
        }
    }
    edges
}

fn build_inner_tess_edges() -> Vec<(usize, usize)> {
    let mut edges = Vec::with_capacity(32);
    for i in 0..16usize {
        for bit in 0..4 {
            let j = i ^ (1 << bit);
            if j > i {
                edges.push((i, j));
            }
        }
    }
    edges
}

fn build_bulk_strings() -> Vec<BulkStringDef> {
    let mut list = Vec::with_capacity(48);
    for i in 0..28usize {
        let ring = if i < 16 { 0 } else { 1 };
        let count = if ring == 0 { 16 } else { 12 };
        let idx = if ring == 0 { i } else { i - 16 };
        let angle = (idx as f32 / count as f32) * TAU + if ring == 1 { 0.26 } else { 0.08 };
        let radius = if ring == 0 {
            5.9 + (idx % 2) as f32 * 0.65
        } else {
            8.1 + (idx % 3) as f32 * 0.45
        };
        let half_h = if ring == 0 {
            5.6 + (idx % 3) as f32 * 0.55
        } else {
            6.8 + (idx % 2) as f32 * 0.7
        };
        let x = angle.cos() * radius;
        let z = angle.sin() * radius;
        list.push(BulkStringDef {
            a: [x, -half_h, z],
            b: [x, half_h, z],
            phase: idx as f32 / count as f32,
            depth_tag: if ring == 0 { 0.85 } else { 0.45 },
        });
    }
    for i in 0..20usize {
        let side = if i % 2 == 0 { 1.0 } else { -1.0 };
        let tier = (i / 2) as f32;
        let y = (tier - 4.5) * 1.18;
        let offset = (((i / 2) % 3) as f32 - 1.0) * 1.8 + side * 4.9;
        let span = 7.4;
        if (i / 2) % 2 == 0 {
            list.push(BulkStringDef {
                a: [-span, y, offset],
                b: [span, y, offset],
                phase: i as f32 / 20.0,
                depth_tag: 0.55,
            });
        } else {
            list.push(BulkStringDef {
                a: [offset, y, -span],
                b: [offset, y, span],
                phase: i as f32 / 20.0,
                depth_tag: 0.55,
            });
        }
    }
    list
}

/* ============================================================================
   Prebaked 256x256 Seamless 4-Channel Periodic Turbulence Texture
   ============================================================================ */

fn generate_seamless_turbulence_rgba8(size: u32) -> Vec<u8> {
    let hash2 = |ix: i32, iy: i32, period: i32, seed: i32| -> f32 {
        let x = ix.rem_euclid(period) as u32;
        let y = iy.rem_euclid(period) as u32;
        let mut h = x
            .wrapping_add(374_761_393)
            .wrapping_mul(668_265_263)
            ^ y.wrapping_add(1_274_126_177)
                .wrapping_mul(2_246_822_519)
            ^ (seed as u32).wrapping_add(1).wrapping_mul(3_266_489_917);
        h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
        ((h ^ (h >> 16)) as f64 / 4_294_967_295.0) as f32
    };

    let sample_periodic = |u: f32, v: f32, period: i32, seed: i32| -> f32 {
        let fx = u * period as f32;
        let fy = v * period as f32;
        let x0 = fx.floor() as i32;
        let y0 = fy.floor() as i32;
        let tx = fx - x0 as f32;
        let ty = fy - y0 as f32;
        let sx = tx * tx * tx * (tx * (tx * 6.0 - 15.0) + 10.0);
        let sy = ty * ty * ty * (ty * (ty * 6.0 - 15.0) + 10.0);
        let n00 = hash2(x0, y0, period, seed);
        let n10 = hash2(x0 + 1, y0, period, seed);
        let n01 = hash2(x0, y0 + 1, period, seed);
        let n11 = hash2(x0 + 1, y0 + 1, period, seed);
        let nx0 = n00 + (n10 - n00) * sx;
        let nx1 = n01 + (n11 - n01) * sx;
        nx0 + (nx1 - nx0) * sy
    };

    let mut data = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        let v = y as f32 / size as f32;
        for x in 0..size {
            let u = x as f32 / size as f32;
            let r_val = sample_periodic(u, v, 6, 11) * 0.50
                + sample_periodic(u, v, 12, 23) * 0.27
                + sample_periodic(u, v, 24, 37) * 0.15
                + sample_periodic(u, v, 48, 53) * 0.08;
            let g_val = sample_periodic(u, v, 10, 71) * 0.46
                + sample_periodic(u, v, 20, 89) * 0.28
                + sample_periodic(u, v, 40, 107) * 0.17
                + sample_periodic(u, v, 80, 131) * 0.09;
            let r1 = 1.0 - (sample_periodic(u, v, 8, 151) * 2.0 - 1.0).abs();
            let r2 = 1.0 - (sample_periodic(u, v, 16, 173) * 2.0 - 1.0).abs();
            let r3 = 1.0 - (sample_periodic(u, v, 32, 197) * 2.0 - 1.0).abs();
            let b_val = r1 * r1 * 0.52 + r2 * r2 * 0.32 + r3 * r3 * 0.16;
            let a_val =
                sample_periodic(u, v, 4, 211) * 0.65 + sample_periodic(u, v, 8, 239) * 0.35;

            let idx = ((y * size + x) * 4) as usize;
            data[idx] = (r_val.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 1] = (g_val.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 2] = (b_val.clamp(0.0, 1.0) * 255.0).round() as u8;
            data[idx + 3] = (a_val.clamp(0.0, 1.0) * 255.0).round() as u8;
        }
    }
    data
}

/* ============================================================================
   GPU Uniform & Vertex Layouts (16-byte aligned)
   ============================================================================ */

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BakeUniforms {
    cam_pos0: [f32; 4],
    cam_right0: [f32; 4],
    cam_up0: [f32; 4],
    cam_forward0: [f32; 4],
    params: [f32; 4], // x=tan_half_fov, y=aspect, z=inv_w, w=inv_h
    extra: [f32; 4],  // x=ssaa
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct ShadeUniforms {
    cam_params: [f32; 4], // x=theta, y=radius, z=tan_half_fov, w=aspect
    time_energy: [f32; 4], // x=time, y=disk_speed, z=energy, w=dpc_shimmer
    accent_dark: [f32; 4], // xyz=accent_linear, w=is_dark
    fx: [f32; 4],          // x=bh_strength, y=shockwave, z=is_srgb_target, w=0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct KawaseUniforms {
    params: [f32; 4], // x=half_texel_x, y=half_texel_y, z=weight, w=cam_radius
    cam: [f32; 4],    // x=aspect, y=tan_half_fov, z=0, w=0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct OverlayUniforms {
    view_proj: [[f32; 4]; 4],
    params: [f32; 4], // x=time, y=bulk_opacity, z=energy, w=center_clear
    screen: [f32; 4], // x=is_dark, y=aspect, z=inv_width_px, w=inv_height_px
}

const MAX_GLASS_LENSES: usize = 16;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct IosGlassUniforms {
    stage: [f32; 4],                        // x=css_w, y=css_h, z=lens_count, w=is_dark
    flags: [f32; 4],                        // x=stage_corner_px, y=is_srgb_target, z=0, w=0
    lens_rect: [[f32; 4]; MAX_GLASS_LENSES], // cx, cy, half_w, half_h (CSS px relative to stage min)
    lens_meta: [[f32; 4]; MAX_GLASS_LENSES], // x=radius_px, y=bezel_px, z=0, w=0
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct LineVertex {
    pos: [f32; 3],
    depth: f32,
    color: [f32; 3],
    phase: f32, // negative phase => process trail mode (depth stores alpha directly)
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SpriteInstance {
    pos: [f32; 3],
    size_px: f32,
    color: [f32; 3],
    alpha_mode: f32, // abs = alpha, sign < 0 => bulk node (apply center_clear), sign >= 0 => proc star
}

/* ============================================================================
   WGSL Shaders (100% Pure Rust Embedded)
   ============================================================================ */

const FULLSCREEN_VERT_WGSL: &str = r#"
struct VsOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32) -> VsOut {
    var p = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 3.0, -1.0),
        vec2<f32>(-1.0,  3.0)
    );
    let xy = p[vid];
    var out: VsOut;
    out.pos = vec4<f32>(xy, 0.0, 1.0);
    out.uv = vec2<f32>(xy.x * 0.5 + 0.5, 0.5 - xy.y * 0.5);
    return out;
}
"#;

const GEODESIC_BAKE_WGSL: &str = r#"
struct BakeUniforms {
    cam_pos0: vec4<f32>,
    cam_right0: vec4<f32>,
    cam_up0: vec4<f32>,
    cam_forward0: vec4<f32>,
    params: vec4<f32>, // x=tan_half_fov, y=aspect, z=inv_w, w=inv_h
    extra: vec4<f32>,  // x=ssaa
};

@group(0) @binding(0) var<uniform> u: BakeUniforms;

struct FsOut {
    @location(0) g_disk1: vec4<f32>,
    @location(1) g_disk2: vec4<f32>,
    @location(2) g_lens: vec4<f32>,
};

const RS: f32 = 1.0;
const DISK_INNER: f32 = 2.04;
const DISK_OUTER: f32 = 8.45;
const R_BOUND: f32 = 11.8;

struct RayHit {
    hit1_r: f32,
    hit1_phi: f32,
    hit1_doppler: f32,
    hit2_r: f32,
    hit2_phi: f32,
    hit2_doppler: f32,
    corona: f32,
    escape: f32,
    photon: f32,
    dir: vec3<f32>,
};

fn trace_geodesic(ndc: vec2<f32>) -> RayHit {
    var res: RayHit;
    res.hit1_r = 0.0;
    res.hit1_phi = 0.0;
    res.hit1_doppler = 0.0;
    res.hit2_r = 0.0;
    res.hit2_phi = 0.0;
    res.hit2_doppler = 0.0;
    res.corona = 0.0;
    res.escape = 1.0;
    res.photon = 0.0;

    let cam_pos = u.cam_pos0.xyz;
    let rd = normalize(
        u.cam_forward0.xyz +
        u.cam_right0.xyz * (ndc.x * u.params.y * u.params.x) +
        u.cam_up0.xyz * (ndc.y * u.params.x)
    );
    res.dir = rd;

    let cam_r = length(cam_pos);
    let ahead = -dot(cam_pos, rd);
    let b = length(cross(cam_pos, rd));

    if (cam_r > R_BOUND && (ahead <= 0.0 || b >= R_BOUND)) {
        return res;
    }

    var pos = cam_pos;
    if (cam_r > R_BOUND) {
        let t_entry = max(0.0, ahead - sqrt(max(0.0, R_BOUND * R_BOUND - b * b)));
        pos = cam_pos + rd * t_entry;
    }
    var dir = rd;
    var min_r: f32 = 1e6;
    var photon_accum: f32 = 0.0;
    var crossings: i32 = 0;
    var hit_horizon: bool = false;

    for (var i: i32 = 0; i < 84; i = i + 1) {
        let r2 = dot(pos, pos);
        let r = sqrt(r2);
        min_r = min(min_r, r);

        if (r < RS * 1.012) {
            hit_horizon = true;
            break;
        }
        if (r > R_BOUND + 1.4 && dot(pos, dir) > 0.0) {
            break;
        }

        let near_disk = smoothstep(1.35, 0.0, abs(pos.y)) * step(r, DISK_OUTER + 1.1);
        let step_len = clamp(r * mix(0.112, 0.048, near_disk), 0.032, 0.50);

        let ang_mom = cross(pos, dir);
        let h2 = dot(ang_mom, ang_mom);
        let r5 = r2 * r2 * r;
        let acc = (-1.5 * RS * h2 / max(r5, 0.0004)) * pos;

        let prev_pos = pos;
        let mid_dir = normalize(dir + acc * (step_len * 0.5));
        pos = pos + mid_dir * step_len;
        dir = normalize(dir + acc * step_len);

        if (r < 2.30) {
            let ring_prox = exp(-abs(r - 1.505) * 14.0);
            photon_accum = photon_accum + ring_prox * step_len * 0.42;
        }

        if (prev_pos.y * pos.y <= 0.0) {
            let denom = abs(prev_pos.y) + abs(pos.y) + 1e-5;
            let t_hit = abs(prev_pos.y) / denom;
            let hit_pos = mix(prev_pos, pos, t_hit);
            let hit_r = length(hit_pos.xz);
            if (hit_r >= DISK_INNER * 0.88 && hit_r <= DISK_OUTER) {
                let hit_phi = atan2(hit_pos.z, hit_pos.x);
                let orb_vel = normalize(vec3<f32>(-hit_pos.z, 0.0, hit_pos.x));
                let dopp = dot(orb_vel, -dir);
                if (crossings == 0) {
                    res.hit1_r = hit_r;
                    res.hit1_phi = hit_phi;
                    res.hit1_doppler = dopp;
                } else if (crossings == 1) {
                    res.hit2_r = hit_r;
                    res.hit2_phi = hit_phi;
                    res.hit2_doppler = dopp;
                }
                crossings = crossings + 1;
            }
        }

        if (r > DISK_INNER * 0.90 && r < DISK_OUTER) {
            let r_norm = clamp((r - DISK_INNER) / (DISK_OUTER - DISK_INNER), 0.0, 1.0);
            let disk_h = 0.08 + 0.38 * pow(r_norm, 0.78);
            if (abs(pos.y) < disk_h * 2.4) {
                let vert_gauss = exp(-(pos.y * pos.y) / max(disk_h * disk_h, 0.004));
                let rad_env = smoothstep(DISK_INNER * 0.90, DISK_INNER + 0.42, r) * pow(1.0 - r_norm, 1.55);
                res.corona = res.corona + vert_gauss * rad_env * step_len * 0.62;
            }
        }
    }

    let critical_rim = exp(-abs(min_r - 1.502) * 17.5);
    res.escape = select(1.0, 0.0, hit_horizon);
    res.photon = select(photon_accum * 0.78 + critical_rim * 0.68, critical_rim * 0.24, hit_horizon);
    res.dir = dir;
    return res;
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> FsOut {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    var center = trace_geodesic(ndc);

    let rd_c = normalize(
        u.cam_forward0.xyz +
        u.cam_right0.xyz * (ndc.x * u.params.y * u.params.x) +
        u.cam_up0.xyz * (ndc.y * u.params.x)
    );
    let b = length(cross(u.cam_pos0.xyz, rd_c));
    let fw_b = max(fwidth(b), 0.004);

    var escape_frac = center.escape;
    var photon_energy = center.photon;
    var corona_val = center.corona;
    var hit1_cov = select(0.0, 1.0, center.hit1_r > 0.0);

    if (u.extra.x > 0.5 && b > 2.22 && b < 3.02) {
        let step_ndc = vec2<f32>(u.params.z, u.params.w) * 2.0;
        var esc_sum: f32 = 0.0;
        var ph_sum: f32 = 0.0;
        var cor_sum: f32 = 0.0;
        var h1_sum: f32 = 0.0;
        for (var k: i32 = 0; k < 8; k = k + 1) {
            let fk = f32(k);
            let ang = fk * 2.39996323;
            let rad = sqrt((fk + 0.5) / 8.0) * 0.54;
            let off = vec2<f32>(cos(ang), sin(ang)) * rad * step_ndc;
            let s = trace_geodesic(ndc + off);
            esc_sum = esc_sum + s.escape;
            ph_sum = ph_sum + s.photon;
            cor_sum = cor_sum + s.corona;
            if (s.hit1_r > 0.0) { h1_sum = h1_sum + 1.0; }
            if (center.escape < 0.5 && s.escape > 0.5) {
                if (center.hit2_r <= 0.0 && s.hit2_r > 0.0) {
                    center.hit2_r = s.hit2_r;
                    center.hit2_phi = s.hit2_phi;
                    center.hit2_doppler = s.hit2_doppler;
                }
                center.dir = s.dir;
            }
        }
        escape_frac = esc_sum * 0.125;
        photon_energy = ph_sum * 0.125;
        corona_val = cor_sum * 0.125;
        hit1_cov = h1_sum * 0.125;
    }

    let analytic_rim = smoothstep(2.582 - fw_b * 1.15, 2.608 + fw_b * 1.15, b);
    if (b > 2.40 && b < 2.82) {
        escape_frac = mix(escape_frac, analytic_rim, 0.35);
    }

    let bg_phi = atan2(center.dir.z, center.dir.x);
    var out: FsOut;
    out.g_disk1 = vec4<f32>(center.hit1_r, center.hit1_phi, center.hit1_doppler, hit1_cov);
    out.g_disk2 = vec4<f32>(center.hit2_r, center.hit2_phi, center.hit2_doppler, corona_val);
    out.g_lens  = vec4<f32>(escape_frac, photon_energy, bg_phi, center.dir.y);
    return out;
}
"#;

const GARGANTUA_SHADE_WGSL: &str = r#"
struct ShadeUniforms {
    cam_params: vec4<f32>,  // x=theta, y=radius, z=tan_half_fov, w=aspect
    time_energy: vec4<f32>, // x=time, y=disk_speed, z=energy, w=dpc_shimmer
    accent_dark: vec4<f32>, // xyz=accent, w=is_dark
    fx: vec4<f32>,          // x=bh_strength, y=shockwave
};

@group(0) @binding(0) var<uniform> u: ShadeUniforms;
@group(0) @binding(1) var t_geo_disk1: texture_2d<f32>;
@group(0) @binding(2) var t_geo_disk2: texture_2d<f32>;
@group(0) @binding(3) var t_noise: texture_2d<f32>;
@group(0) @binding(4) var s_nearest: sampler;
@group(0) @binding(5) var s_repeat: sampler;

const DISK_INNER: f32 = 2.04;
const DISK_OUTER: f32 = 8.45;
const TAU: f32 = 6.28318530718;

fn blackbody_linear(temp_norm: f32, accent: vec3<f32>) -> vec3<f32> {
    let deep_ruby = vec3<f32>(0.18, 0.015, 0.008);
    let molten_copper = vec3<f32>(1.15, 0.24, 0.032);
    let solar_gold = vec3<f32>(2.40, 1.15, 0.30);
    let blazing_core = vec3<f32>(4.20, 3.35, 2.35);

    let acc_copper = mix(molten_copper, accent * 1.10 + vec3<f32>(0.18, 0.05, 0.01), 0.22);
    let acc_gold = mix(solar_gold, mix(solar_gold, accent * 2.1 + vec3<f32>(0.45), 0.18), 0.42);

    var c = mix(deep_ruby, acc_copper, smoothstep(0.0, 0.34, temp_norm));
    c = mix(c, acc_gold, smoothstep(0.28, 0.72, temp_norm));
    c = mix(c, blazing_core, smoothstep(0.66, 1.0, temp_norm));
    return c;
}

fn sample_disk_epoch(radial_dist: f32, world_phi: f32, phase: f32, omega: f32) -> vec3<f32> {
    let r_log = log(max(radial_dist, 1.0));
    let shear = (phase - 0.5) * omega * 2.15;
    let spiral_angle = world_phi + shear + r_log * 3.15;

    let uv_base = vec2<f32>(spiral_angle / TAU, r_log * 0.72 - phase * 0.22);
    let n_coarse = textureSampleLevel(t_noise, s_repeat, uv_base, 0.0);
    let warp = vec2<f32>(n_coarse.a - 0.5, n_coarse.r - 0.5) * 0.14;
    let n_main = textureSampleLevel(t_noise, s_repeat, uv_base * vec2<f32>(2.0, 1.35) + warp, 0.0);
    let n_fine = textureSampleLevel(t_noise, s_repeat, uv_base * vec2<f32>(4.0, 2.80) - warp * 1.35 + vec2<f32>(0.17, -phase * 0.35), 0.0);

    let clouds = n_main.r * 0.62 + n_coarse.r * 0.38;
    let wisps = n_main.g * 0.55 + n_fine.g * 0.45;
    let filaments = n_main.b * 0.60 + n_fine.b * 0.40;
    return vec3<f32>(clouds, wisps, filaments);
}

fn shade_disk(radial_dist: f32, world_phi: f32, doppler: f32) -> vec4<f32> {
    if (radial_dist < DISK_INNER * 0.89 || radial_dist > DISK_OUTER) {
        return vec4<f32>(0.0);
    }
    let u_time = u.time_energy.x;
    let u_disk_speed = u.time_energy.y;
    let u_energy = u.time_energy.z;
    let u_accent = u.accent_dark.xyz;

    let r_norm = clamp((radial_dist - DISK_INNER) / (DISK_OUTER - DISK_INNER), 0.0, 1.0);
    let inner_edge = smoothstep(DISK_INNER * 0.90, DISK_INNER + 0.42, radial_dist);
    let outer_fade = pow(1.0 - smoothstep(0.08, 1.0, r_norm), 1.95);

    let omega = 2.30 / pow(max(radial_dist, 1.35), 1.38);
    let cycle = u_time * (0.11 + u_disk_speed * 0.20);
    let p0 = fract(cycle);
    let p1 = fract(cycle + 0.5);
    let blend = abs(2.0 * p0 - 1.0);

    let e0 = sample_disk_epoch(radial_dist, world_phi, p0, omega);
    let e1 = sample_disk_epoch(radial_dist, world_phi, p1, omega);
    let turb = mix(e0, e1, blend);

    let dust_carve = smoothstep(0.24, 0.84, turb.x * 0.65 + turb.y * 0.35);
    let plasma_threads = mix(0.45, 1.65, turb.z * 0.72 + turb.y * 0.28);

    let isco_ridge = exp(-pow((radial_dist - (DISK_INNER + 0.24)) * 2.25, 2.0)) * (0.95 + u_energy * 0.55);
    let hot_arc = pow(max(0.0, cos(world_phi * 2.0 + u_time * (0.48 + u_disk_speed * 0.52) - radial_dist * 1.15)), 5.0)
        * exp(-pow((radial_dist - (DISK_INNER + 0.65)) * 1.65, 2.0)) * (0.38 + u_energy * 0.52);

    let temp = clamp(
        (1.0 - r_norm * 0.92) * (0.62 + 0.48 * turb.x + 0.22 * turb.z) + isco_ridge * 0.48 + hot_arc * 0.34 + u_energy * 0.12,
        0.0,
        1.0
    );
    var col = blackbody_linear(temp, u_accent);

    let beta = clamp(0.48 * sqrt(DISK_INNER / max(radial_dist, DISK_INNER)), 0.12, 0.54);
    let beam = pow(clamp(1.0 + doppler * beta * 1.38, 0.38, 2.15), 1.95);
    col = col * mix(vec3<f32>(1.0), vec3<f32>(0.84, 0.97, 1.28), smoothstep(0.0, 0.75, doppler) * 0.65);
    col = col * mix(vec3<f32>(1.0), vec3<f32>(1.22, 0.66, 0.42), smoothstep(0.0, 0.75, -doppler) * 0.62);

    let density = inner_edge * outer_fade * (0.18 + 0.96 * dust_carve * plasma_threads + isco_ridge * 0.55 + hot_arc * 0.48);
    let intensity = (0.64 + u_energy * 0.38) * beam;
    return vec4<f32>(col * intensity * density, clamp(density * 0.86, 0.0, 0.97));
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let d1 = textureSampleLevel(t_geo_disk1, s_nearest, uv, 0.0);
    let d2 = textureSampleLevel(t_geo_disk2, s_nearest, uv, 0.0);

    let u_cam_theta = u.cam_params.x;
    let u_cam_radius = u.cam_params.y;
    let u_tan_half_fov = u.cam_params.z;
    let u_aspect = u.cam_params.w;
    let u_time = u.time_energy.x;
    let u_energy = u.time_energy.z;
    let u_accent = u.accent_dark.xyz;
    let u_bh_strength = u.fx.x;

    let view_xy = vec2<f32>(ndc.x * u_aspect * u_tan_half_fov, ndc.y * u_tan_half_fov);
    let tan_a2 = dot(view_xy, view_xy);
    let b_native = u_cam_radius * sqrt(tan_a2 / (1.0 + tan_a2));
    let fw_native = max(fwidth(b_native), 0.004);
    let escape_frac = smoothstep(2.586 - fw_native * 1.2, 2.610 + fw_native * 1.2, b_native);

    var bh_col = vec3<f32>(0.0);
    var transmittance: f32 = 1.0;

    if (d1.x > 0.0) {
        let s1 = shade_disk(d1.x, d1.y - u_cam_theta, d1.z);
        let cov = clamp(d1.w, 0.15, 1.0);
        bh_col = bh_col + s1.rgb * transmittance * 1.38 * cov;
        transmittance = transmittance * (1.0 - s1.a * 0.80 * cov);
    }

    if (d2.x > 0.0 && transmittance > 0.03) {
        let s2 = shade_disk(d2.x, d2.y - u_cam_theta, d2.z);
        let back_mask = smoothstep(0.0, 0.88, escape_frac);
        bh_col = bh_col + s2.rgb * transmittance * 1.28 * back_mask;
        transmittance = transmittance * (1.0 - s2.a * 0.76 * back_mask);
    }

    if (d2.w > 0.001) {
        let vol_col = mix(vec3<f32>(1.25, 0.42, 0.08), u_accent * 0.85 + vec3<f32>(0.42, 0.18, 0.06), 0.22);
        bh_col = bh_col + vol_col * d2.w * (0.48 + u_energy * 0.34) * transmittance;
    }

    let p_screen = ndc * vec2<f32>(u_aspect, 1.0);
    let screen_r = length(p_screen);
    let horizon_screen_r = 2.598 / max(u_cam_radius * u_tan_half_fov, 0.25);
    if (escape_frac > 0.35 && screen_r > horizon_screen_r * 0.96) {
        let axis_collim = exp(-abs(p_screen.x) * (10.5 + screen_r * 6.0)) * smoothstep(horizon_screen_r * 1.02, horizon_screen_r * 1.65, abs(p_screen.y));
        let axis_fade = exp(-max(0.0, screen_r - horizon_screen_r) * 2.55);
        let jet_pulse = 0.85 + 0.15 * sin(abs(p_screen.y) * 12.0 - u_time * 2.4);
        let jet_col = mix(vec3<f32>(0.42, 0.55, 1.05), u_accent * 1.05 + vec3<f32>(0.18), 0.45);
        bh_col = bh_col + jet_col * axis_collim * axis_fade * jet_pulse * (0.024 + u_energy * 0.068) * transmittance * escape_frac;
    }

    return vec4<f32>(max(bh_col * u_bh_strength, vec3<f32>(0.0)), mix(1.0, transmittance, u_bh_strength));
}
"#;

const KAWASE_PREFILTER_WGSL: &str = r#"
struct KawaseUniforms {
    params: vec4<f32>, // xy=half_texel, z=weight, w=cam_radius
    cam: vec4<f32>,    // x=aspect, y=tan_half_fov
};
@group(0) @binding(0) var<uniform> u: KawaseUniforms;
@group(0) @binding(1) var t_src: texture_2d<f32>;
@group(0) @binding(2) var s_lin: sampler;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let d = u.params.xy;
    var c =
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x, -d.y), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x, -d.y), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x,  d.y), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x,  d.y), 0.0).rgb;
    c = min(c * 0.25, vec3<f32>(9.0));
    let luma = max(c.r, max(c.g, c.b));
    let threshold = 1.08;
    let knee = 0.42;
    var soft = clamp(luma - threshold + knee, 0.0, 2.0 * knee);
    soft = (soft * soft) / (4.0 * knee + 1e-4);
    let contrib = max(soft, luma - threshold) / max(luma, 1e-4);

    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let vxy = vec2<f32>(ndc.x * u.cam.x * u.cam.y, ndc.y * u.cam.y);
    let t2 = dot(vxy, vxy);
    let b = u.params.w * sqrt(t2 / (1.0 + t2));
    let shadow_keep = mix(0.06, 1.0, smoothstep(2.48, 2.74, b));
    return vec4<f32>(c * contrib * shadow_keep, 1.0);
}
"#;

const KAWASE_DOWN_WGSL: &str = r#"
struct KawaseUniforms {
    params: vec4<f32>,
    cam: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: KawaseUniforms;
@group(0) @binding(1) var t_src: texture_2d<f32>;
@group(0) @binding(2) var s_lin: sampler;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let d = u.params.xy;
    var sum = textureSampleLevel(t_src, s_lin, uv, 0.0).rgb * 0.5;
    sum = sum + textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x, -d.y), 0.0).rgb * 0.125;
    sum = sum + textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x, -d.y), 0.0).rgb * 0.125;
    sum = sum + textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x,  d.y), 0.0).rgb * 0.125;
    sum = sum + textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x,  d.y), 0.0).rgb * 0.125;
    return vec4<f32>(sum, 1.0);
}
"#;

const KAWASE_UP_WGSL: &str = r#"
struct KawaseUniforms {
    params: vec4<f32>,
    cam: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: KawaseUniforms;
@group(0) @binding(1) var t_src: texture_2d<f32>;
@group(0) @binding(2) var s_lin: sampler;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let d = u.params.xy;
    let sum =
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x * 2.0, 0.0), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x * 2.0, 0.0), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(0.0, -d.y * 2.0), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(0.0,  d.y * 2.0), 0.0).rgb +
        (textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x, -d.y), 0.0).rgb +
         textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x, -d.y), 0.0).rgb +
         textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x,  d.y), 0.0).rgb +
         textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x,  d.y), 0.0).rgb) * 2.0;
    return vec4<f32>((sum / 12.0) * u.params.z, 1.0);
}
"#;

const COMPOSITE_AGX_WGSL: &str = r#"
struct ShadeUniforms {
    cam_params: vec4<f32>,  // x=theta, y=radius, z=tan_half_fov, w=aspect
    time_energy: vec4<f32>, // x=time, y=disk_speed, z=energy, w=dpc_shimmer
    accent_dark: vec4<f32>, // xyz=accent, w=is_dark
    fx: vec4<f32>,          // x=bh_strength, y=shockwave, z=is_srgb_target
};

@group(0) @binding(0) var<uniform> u: ShadeUniforms;
@group(0) @binding(1) var t_plasma: texture_2d<f32>;
@group(0) @binding(2) var t_bloom: texture_2d<f32>;
@group(0) @binding(3) var t_bloom_wide: texture_2d<f32>;
@group(0) @binding(4) var t_geo_lens: texture_2d<f32>;
@group(0) @binding(5) var t_noise: texture_2d<f32>;
@group(0) @binding(6) var s_lin: sampler;
@group(0) @binding(7) var s_nearest: sampler;
@group(0) @binding(8) var s_repeat: sampler;

const PI: f32 = 3.14159265359;
const TAU: f32 = 6.28318530718;

fn hash31(p_in: vec3<f32>) -> f32 {
    var p = fract(p_in * 0.1031);
    p = p + dot(p, p.yzx + 33.33);
    return fract((p.x + p.y) * p.z);
}

fn sample_cosmic_backdrop(rd: vec3<f32>) -> vec3<f32> {
    let u_is_dark = u.accent_dark.w;
    let u_accent = u.accent_dark.xyz;
    let u_time = u.time_energy.x;

    let void_base = mix(vec3<f32>(0.014, 0.020, 0.048), vec3<f32>(0.0055, 0.0038, 0.0145), u_is_dark);
    let gal_band = exp(-pow(abs(rd.y * 0.76 + rd.x * 0.30), 1.65) * 3.1);
    let neb_uv = vec2<f32>(atan2(rd.z, rd.x) / TAU + 0.5, rd.y * 0.5 + 0.5);
    let neb_sample = textureSampleLevel(t_noise, s_repeat, neb_uv * vec2<f32>(2.0, 1.5), 0.0);
    let neb_col = mix(u_accent * 0.052 + vec3<f32>(0.025, 0.012, 0.055), vec3<f32>(0.095, 0.038, 0.155), neb_sample.r);
    var bg = void_base + neb_col * (0.28 + 0.72 * gal_band) * (0.45 + 0.75 * neb_sample.g) * mix(1.30, 0.96, u_is_dark);

    let sc_a = floor(rd * 176.0);
    let sf_a = fract(rd * 176.0) - 0.5;
    let h_a = hash31(sc_a);
    if (h_a > 0.971) {
        let d = length(sf_a);
        let bright = smoothstep(0.25, 0.012, d) * ((h_a - 0.971) / 0.029);
        let s_tint = mix(vec3<f32>(0.70, 0.86, 1.18), vec3<f32>(1.18, 0.92, 0.68), fract(h_a * 73.1));
        bg = bg + s_tint * bright * bright * (1.45 + 0.28 * sin(u_time * 1.4 + h_a * 90.0));
    }

    let sc_b = floor(rd * 86.0 + 19.3);
    let sf_b = fract(rd * 86.0 + 19.3) - 0.5;
    let h_b = hash31(sc_b);
    if (h_b > 0.985) {
        let d = length(sf_b);
        let bright = smoothstep(0.22, 0.01, d) * ((h_b - 0.985) / 0.015);
        let s_tint = mix(u_accent * 0.75 + vec3<f32>(0.55), vec3<f32>(1.12, 1.02, 0.92), 0.62);
        bg = bg + s_tint * bright * bright * 2.25;
    }
    return bg;
}

fn agx_contrast(x: vec3<f32>) -> vec3<f32> {
    let x2 = x * x;
    let x4 = x2 * x2;
    return 15.5 * x4 * x2
        - 40.14 * x4 * x
        + 31.96 * x4
        - 6.868 * x2 * x
        + 0.4298 * x2
        + 0.1191 * x
        - 0.00232;
}

fn apply_agx(col_in: vec3<f32>) -> vec3<f32> {
    // Column-major matrices matching GLSL AGX_INS_MAT / AGX_OUT_MAT
    let ins_mat = mat3x3<f32>(
        vec3<f32>(0.842479062253094, 0.042328242261012, 0.042375654905707),
        vec3<f32>(0.078433599999999, 0.878468636469772, 0.078433600000000),
        vec3<f32>(0.079223745147764, 0.079166127460543, 0.879142973793104)
    );
    let out_mat = mat3x3<f32>(
        vec3<f32>( 1.196879005120170, -0.052890850414163, -0.052971635517839),
        vec3<f32>(-0.098020881140132,  1.151903129904170, -0.098044125770115),
        vec3<f32>(-0.099029744079720, -0.098961176517540,  1.151903699797600)
    );
    var col = ins_mat * max(col_in, vec3<f32>(0.0));
    col = clamp(log2(max(col, vec3<f32>(1e-5))), vec3<f32>(-12.47393), vec3<f32>(4.02533));
    col = (col + 12.47393) / (4.02533 + 12.47393);
    col = agx_contrast(col);
    col = out_mat * col;
    return clamp(col, vec3<f32>(0.0), vec3<f32>(1.0));
}

@fragment
fn fs_main(@builtin(position) frag_coord: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let ndc = vec2<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0);
    let u_cam_theta = u.cam_params.x;
    let u_cam_radius = u.cam_params.y;
    let u_tan_half_fov = u.cam_params.z;
    let u_aspect = u.cam_params.w;
    let u_time = u.time_energy.x;
    let u_energy = u.time_energy.z;
    let u_dpc_shimmer = u.time_energy.w;
    let u_accent = u.accent_dark.xyz;
    let u_is_dark = u.accent_dark.w;
    let u_bh_strength = u.fx.x;
    let u_shockwave = u.fx.y;

    let plasma = textureSampleLevel(t_plasma, s_lin, uv, 0.0);
    var hdr = plasma.rgb;
    let transmittance = clamp(plasma.a, 0.0, 1.0);

    let vxy = vec2<f32>(ndc.x * u_aspect * u_tan_half_fov, ndc.y * u_tan_half_fov);
    let t2 = dot(vxy, vxy);
    let b_native = u_cam_radius * sqrt(t2 / (1.0 + t2));
    let fw_native = max(fwidth(b_native), 0.0022);
    let escape_frac = smoothstep(2.586 - fw_native * 1.2, 2.610 + fw_native * 1.2, b_native);

    let bg_weight = mix(1.0, escape_frac, u_bh_strength);
    if (bg_weight > 0.005 && transmittance > 0.02) {
        let lens = textureSampleLevel(t_geo_lens, s_nearest, uv, 0.0);
        let bg_phi = lens.z - u_cam_theta;
        let bg_y = clamp(lens.w, -1.0, 1.0);
        let bg_horiz = sqrt(max(0.0, 1.0 - bg_y * bg_y));
        let lensed_dir = vec3<f32>(bg_horiz * cos(bg_phi), bg_y, bg_horiz * sin(bg_phi));
        hdr = hdr + sample_cosmic_backdrop(lensed_dir) * transmittance * bg_weight;
    }

    let db = b_native - 2.602;
    let native_photon = exp(-abs(db) * select(12.0, 26.0, db < 0.0)) * 1.05 * u_bh_strength;
    if (native_photon > 0.002) {
        let screen_az = atan2(ndc.y, ndc.x * u_aspect);
        let dpc_wave = 1.0 + u_dpc_shimmer * (
            0.42 * sin(screen_az * 14.0 - u_time * 6.5) +
            0.28 * cos(screen_az * 23.0 + u_time * 10.0)
        );
        let photon_warm = vec3<f32>(2.35, 1.42, 0.58);
        let photon_ion = mix(vec3<f32>(1.55, 1.85, 2.45), u_accent * 2.25, 0.52);
        let photon_col = mix(photon_warm, photon_ion, clamp(u_dpc_shimmer * 0.55 + 0.10, 0.0, 0.78));
        let ring_boost = native_photon * max(0.38, dpc_wave) * (0.80 + u_energy * 0.36);
        hdr = hdr + photon_col * ring_boost * mix(0.18, 0.65 + 0.35 * transmittance, escape_frac);
    }

    let p_screen = ndc * vec2<f32>(u_aspect, 1.0);
    let screen_r = length(p_screen);
    let horizon_screen_r = 2.598 / max(u_cam_radius * u_tan_half_fov, 0.25);
    if (u_shockwave > 0.001 && u_shockwave < 0.999) {
        let wave_r = horizon_screen_r * 1.02 + u_shockwave * 1.38;
        let d_w = abs(screen_r - wave_r);
        let wave_profile = exp(-d_w * d_w * 280.0) * sin(u_shockwave * PI) * (1.0 - u_shockwave * 0.65);
        let caustic_col = mix(u_accent * 2.40, vec3<f32>(1.85, 2.05, 2.45), 0.42);
        hdr = hdr + caustic_col * wave_profile * 1.15;
    }

    if (u_bh_strength < 0.995) {
        let center_glow = exp(-dot(p_screen, p_screen) * 2.4);
        hdr = hdr + u_accent * center_glow * 0.12 * (1.0 - u_bh_strength);
    }

    let bloom = textureSampleLevel(t_bloom, s_lin, uv, 0.0).rgb;
    let anamorphic = (
        textureSampleLevel(t_bloom_wide, s_lin, uv + vec2<f32>(-0.075, 0.0), 0.0).rgb +
        textureSampleLevel(t_bloom_wide, s_lin, uv + vec2<f32>(-0.032, 0.0), 0.0).rgb * 1.4 +
        textureSampleLevel(t_bloom_wide, s_lin, uv + vec2<f32>( 0.032, 0.0), 0.0).rgb * 1.4 +
        textureSampleLevel(t_bloom_wide, s_lin, uv + vec2<f32>( 0.075, 0.0), 0.0).rgb
    ) * (0.028 / 4.8) * vec3<f32>(0.84, 0.94, 1.24);

    let shadow_mask = mix(1.0, mix(0.03, 1.0, smoothstep(2.44, 2.76, b_native)), u_bh_strength);
    var col = hdr + (bloom * 0.30 + anamorphic) * shadow_mask;

    let vig = 1.0 - smoothstep(0.58, 1.54, length(ndc * vec2<f32>(0.88, 0.96)));
    col = col * mix(0.74, 1.0, vig);

    var mapped = apply_agx(col * mix(1.14, 1.02, u_is_dark));
    mapped = pow(max(mapped, vec3<f32>(0.0)), vec3<f32>(1.16));
    let luma_m = dot(mapped, vec3<f32>(0.2126, 0.7152, 0.0722));
    mapped = clamp(mix(vec3<f32>(luma_m), mapped, 1.22), vec3<f32>(0.0), vec3<f32>(1.0));

    let ign = fract(52.9829189 * fract(dot(frag_coord.xy, vec2<f32>(0.06711056, 0.00583715))));
    mapped = clamp(mapped + (ign - 0.5) / 255.0, vec3<f32>(0.0), vec3<f32>(1.0));

    if (u.fx.z > 0.5) {
        mapped = pow(mapped, vec3<f32>(2.2));
    }

    // Analytical anti-aliased rounded-rect mask matching the 18px Obsidian glass stage frame
    let corner_r = u.fx.w;
    var corner_alpha: f32 = 1.0;
    if (corner_r > 0.0005) {
        let half_ext = vec2<f32>(u_aspect * 0.5, 0.5);
        let p_box = abs((uv - 0.5) * vec2<f32>(u_aspect, 1.0)) - (half_ext - vec2<f32>(corner_r));
        let dist = length(max(p_box, vec2<f32>(0.0))) + min(max(p_box.x, p_box.y), 0.0) - corner_r;
        let aa = max(fwidth(dist), 0.0018);
        corner_alpha = 1.0 - smoothstep(-aa, aa, dist);
    }
    return vec4<f32>(mapped, corner_alpha);
}
"#;

const BULK_LINE_WGSL: &str = r#"
struct OverlayUniforms {
    view_proj: mat4x4<f32>,
    params: vec4<f32>, // x=time, y=bulk_opacity, z=energy, w=center_clear
    screen: vec4<f32>, // x=is_dark, y=aspect, z=inv_w, w=inv_h
};
@group(0) @binding(0) var<uniform> u: OverlayUniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) depth: f32,
    @location(2) color: vec3<f32>,
    @location(3) phase: f32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) color: vec3<f32>,
    @location(1) depth: f32,
    @location(2) phase: f32,
    @location(3) saved_clip: vec4<f32>,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    let cp = u.view_proj * vec4<f32>(in.pos, 1.0);
    var out: VsOut;
    out.clip_pos = cp;
    out.saved_clip = cp;
    out.color = in.color;
    out.depth = in.depth;
    out.phase = in.phase;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.phase < -0.5) {
        // Process orbital / infall trail segment: depth carries alpha directly
        let a = clamp(in.depth, 0.0, 0.92);
        if (a < 0.01) { discard; }
        return vec4<f32>(in.color * a, a);
    }

    let screen_p = (in.saved_clip.xy / max(in.saved_clip.w, 0.001)) * vec2<f32>(u.screen.y, 1.0);
    let core_mask = mix(1.0, smoothstep(0.68, 1.12, length(screen_p)), u.params.w);

    let speed = 0.42 + u.params.z * 0.85;
    let pulse = pow(0.5 + 0.5 * sin(in.phase * 12.56636 - u.params.x * speed + in.depth * 5.0), 4.0);
    let col = in.color * (0.72 + pulse * (0.58 + u.params.z * 0.38));
    var alpha = (0.14 + in.depth * 0.28 + pulse * 0.20) * u.params.y * core_mask;
    alpha = alpha * mix(1.05, 0.92, u.screen.x);
    if (alpha < 0.008) { discard; }
    let a = clamp(alpha, 0.0, 0.85);
    return vec4<f32>(col * a, a);
}
"#;

const SPRITE_WGSL: &str = r#"
struct OverlayUniforms {
    view_proj: mat4x4<f32>,
    params: vec4<f32>, // x=time, y=bulk_opacity, z=energy, w=center_clear
    screen: vec4<f32>, // x=is_dark, y=aspect, z=inv_w, w=inv_h
};
@group(0) @binding(0) var<uniform> u: OverlayUniforms;

struct InstIn {
    @location(0) pos: vec3<f32>,
    @location(1) size_px: f32,
    @location(2) color: vec3<f32>,
    @location(3) alpha_mode: f32,
};

struct VsOut {
    @builtin(position) clip_pos: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec3<f32>,
    @location(2) alpha_mode: f32,
    @location(3) world_r: f32,
};

@vertex
fn vs_main(@builtin(vertex_index) vid: u32, inst: InstIn) -> VsOut {
    var quad = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0, -1.0),
        vec2<f32>( 1.0,  1.0),
        vec2<f32>(-1.0,  1.0)
    );
    let corner = quad[vid];
    let cp = u.view_proj * vec4<f32>(inst.pos, 1.0);
    let size_clamped = clamp(inst.size_px * (13.2 / max(cp.w, 1.5)), 2.2, 18.0);
    let off_ndc = corner * vec2<f32>(size_clamped * u.screen.z, size_clamped * u.screen.w);

    var out: VsOut;
    out.clip_pos = vec4<f32>(cp.xy + off_ndc * cp.w, cp.z, cp.w);
    out.uv = corner * 0.5;
    out.color = inst.color;
    out.alpha_mode = inst.alpha_mode;
    out.world_r = length(inst.pos);
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let d = length(in.uv);
    if (d > 0.5) { discard; }

    let is_bulk = in.alpha_mode < 0.0;
    let base_alpha = abs(in.alpha_mode);
    if (base_alpha < 0.01) { discard; }

    if (is_bulk) {
        let core = exp(-d * d * 26.0);
        let halo = exp(-d * d * 6.5) * 0.55;
        let core_mask = mix(1.0, smoothstep(2.1, 3.8, in.world_r), u.params.w);
        let col = mix(in.color, vec3<f32>(1.0, 0.98, 0.94), core * 0.72);
        let a = clamp((core + halo) * base_alpha * core_mask, 0.0, 0.95);
        if (a < 0.01) { discard; }
        return vec4<f32>(col * a, a);
    } else {
        let core = exp(-d * d * 54.0);
        let ring = exp(-pow((d - 0.22) * 16.0, 2.0)) * 0.22;
        let halo = exp(-d * d * 10.5) * 0.44;
        let col = mix(in.color, vec3<f32>(1.0, 0.99, 0.95), core * 0.76);
        let a = clamp((core + ring + halo) * base_alpha * 0.85, 0.0, 0.94);
        return vec4<f32>(col * a, a);
    }
}
"#;

const GLASS_BLUR_WGSL: &str = r#"
struct KawaseUniforms {
    params: vec4<f32>, // xy=half_texel * spread, z=1.0, w=0.0
    cam: vec4<f32>,
};
@group(0) @binding(0) var<uniform> u: KawaseUniforms;
@group(0) @binding(1) var t_src: texture_2d<f32>;
@group(0) @binding(2) var s_lin: sampler;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let d = u.params.xy;
    var sum = textureSampleLevel(t_src, s_lin, uv, 0.0).rgb * 0.24;
    sum = sum + (
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x, -d.y), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x, -d.y), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x,  d.y), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x,  d.y), 0.0).rgb
    ) * 0.13;
    sum = sum + (
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(-d.x * 2.0, 0.0), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>( d.x * 2.0, 0.0), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(0.0, -d.y * 2.0), 0.0).rgb +
        textureSampleLevel(t_src, s_lin, uv + vec2<f32>(0.0,  d.y * 2.0), 0.0).rgb
    ) * 0.06;
    return vec4<f32>(sum, 1.0);
}
"#;

/// Apple iOS 26 Liquid Glass Optical Refraction Shader:
/// Outer-only drop shadow -> Spherical meniscus Snell refraction -> subtle lip-only chromatic
/// dispersion -> 4-pass Kawase frosted diffusion -> sRGB-correct vibrancy & adaptive luminance
/// veil -> pure achromatic Fresnel crystal rim + inner meniscus lip sheen.
const IOS_GLASS_WGSL: &str = r#"
struct IosGlassUniforms {
    stage: vec4<f32>,          // x=css_w, y=css_h, z=lens_count, w=is_dark
    flags: vec4<f32>,          // x=stage_corner_px, y=is_srgb_target
    lens_rect: array<vec4<f32>, 16>,
    lens_meta: array<vec4<f32>, 16>,
};
@group(0) @binding(0) var<uniform> u: IosGlassUniforms;
@group(0) @binding(1) var t_scene: texture_2d<f32>;
@group(0) @binding(2) var t_blur: texture_2d<f32>;
@group(0) @binding(3) var s_lin: sampler;

fn sd_round_box(p: vec2<f32>, b: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - b + vec2<f32>(r);
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

fn sd_round_box_normal(p: vec2<f32>, b: vec2<f32>, r: f32) -> vec2<f32> {
    let e = 0.75;
    let dx = sd_round_box(p + vec2<f32>(e, 0.0), b, r) - sd_round_box(p - vec2<f32>(e, 0.0), b, r);
    let dy = sd_round_box(p + vec2<f32>(0.0, e), b, r) - sd_round_box(p - vec2<f32>(0.0, e), b, r);
    let g = vec2<f32>(dx, dy);
    let len = length(g);
    if (len < 1e-4) {
        return vec2<f32>(0.0, -1.0);
    }
    return g / len;
}

fn to_perceptual(c: vec3<f32>, is_srgb: f32) -> vec3<f32> {
    if (is_srgb > 0.5) {
        return pow(max(c, vec3<f32>(1e-5)), vec3<f32>(1.0 / 2.2));
    }
    return clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn from_perceptual(c: vec3<f32>, is_srgb: f32) -> vec3<f32> {
    let clamped = clamp(c, vec3<f32>(0.0), vec3<f32>(1.0));
    if (is_srgb > 0.5) {
        return pow(max(clamped, vec3<f32>(1e-5)), vec3<f32>(2.2));
    }
    return clamped;
}

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let stage_sz = max(u.stage.xy, vec2<f32>(1.0));
    let p_px = uv * stage_sz;
    let is_dark = u.stage.w;
    let is_srgb = u.flags.y;
    let count = i32(clamp(u.stage.z, 0.0, 16.0));

    var col = to_perceptual(textureSampleLevel(t_scene, s_lin, uv, 0.0).rgb, is_srgb);

    // Outer-only ambient drop shadows so zero shadow darkens the crystal glass interior.
    var sh_max: f32 = 0.0;
    for (var i: i32 = 0; i < 16; i = i + 1) {
        if (i >= count) {
            break;
        }
        let lr = u.lens_rect[i];
        let lm = u.lens_meta[i];
        let half_sz = lr.zw;
        let rad = min(lm.x, min(half_sz.x, half_sz.y));
        let rel = p_px - lr.xy;
        let d_body = sd_round_box(rel, half_sz, rad);
        if (d_body > 0.0) {
            let d_sh = sd_round_box(rel - vec2<f32>(0.0, 6.0), half_sz, rad);
            let outside_fade = smoothstep(0.0, 1.5, d_body);
            let sh = exp(-max(d_sh, 0.0) * 0.13) * mix(0.14, 0.34, is_dark) * outside_fade;
            sh_max = max(sh_max, sh);
        }
    }
    col = col * (1.0 - sh_max);

    for (var i: i32 = 0; i < 16; i = i + 1) {
        if (i >= count) {
            break;
        }
        let lr = u.lens_rect[i];
        let lm = u.lens_meta[i];
        let half_sz = lr.zw;
        let rad = min(lm.x, min(half_sz.x, half_sz.y));
        let rel = p_px - lr.xy;
        let d = sd_round_box(rel, half_sz, rad);

        if (d < 1.5) {
            let n = sd_round_box_normal(rel, half_sz, rad);
            let bezel = max(lm.y, 10.0);
            let t = clamp(-d / bezel, 0.0, 1.0);
            let h = 1.0 - t;

            // Smooth spherical convex meniscus bending + subtle interior optical magnification
            let dome = h * h * (3.0 - 2.0 * h);
            let bend = (dome * 7.5 + h * h * h * 11.5) * (bezel / 22.0);
            let interior_mag = (-rel * 0.022 * (1.0 - h * 0.7)) / stage_sz;
            let refract_uv = (-n * bend) / stage_sz + interior_mag;

            // Delicate physical dispersion only along the steep outer crystal lip
            let h_safe = max(h, 1e-4);
            let disp = 0.095 * pow(h_safe, 2.8);
            let uv_r = clamp(uv + refract_uv * (1.0 + disp), vec2<f32>(0.002), vec2<f32>(0.998));
            let uv_g = clamp(uv + refract_uv, vec2<f32>(0.002), vec2<f32>(0.998));
            let uv_b = clamp(uv + refract_uv * (1.0 - disp), vec2<f32>(0.002), vec2<f32>(0.998));

            let sharp_prism = to_perceptual(vec3<f32>(
                textureSampleLevel(t_scene, s_lin, uv_r, 0.0).r,
                textureSampleLevel(t_scene, s_lin, uv_g, 0.0).g,
                textureSampleLevel(t_scene, s_lin, uv_b, 0.0).b
            ), is_srgb);
            let frosted = to_perceptual(vec3<f32>(
                textureSampleLevel(t_blur, s_lin, uv_r, 0.0).r,
                textureSampleLevel(t_blur, s_lin, uv_g, 0.0).g,
                textureSampleLevel(t_blur, s_lin, uv_b, 0.0).b
            ), is_srgb);

            // Silky frosted core -> gentle optically magnified edge without aliased rim shimmer
            var glass = mix(frosted, sharp_prism, pow(h_safe, 2.2) * 0.48);

            // Apple-style saturation / vibrancy lift in perceptual sRGB
            let luma = dot(glass, vec3<f32>(0.2126, 0.7152, 0.0722));
            glass = clamp(mix(vec3<f32>(luma), glass, 1.55), vec3<f32>(0.0), vec3<f32>(1.0));

            // Adaptive luminance veil: stays luminous over dark space, protects text over bright plasma
            let rel_y = clamp((rel.y / max(half_sz.y, 1.0)) * 0.5 + 0.5, 0.0, 1.0);
            let dark_veil = vec3<f32>(0.055, 0.068, 0.095);
            let light_veil = vec3<f32>(0.96, 0.975, 1.0);
            let tint = mix(light_veil, dark_veil, is_dark);
            let dark_amt = mix(0.22, 0.54, smoothstep(0.18, 0.85, luma));
            let light_amt = mix(0.46, 0.64, smoothstep(0.05, 0.65, 1.0 - luma));
            let tint_amt = mix(light_amt, dark_amt, is_dark);
            glass = mix(glass, tint, tint_amt);

            // Subtle overhead milky scatter sheen inside the top half of the glass
            let top_sheen = (1.0 - rel_y) * mix(0.12, 0.048, is_dark);
            glass = glass + vec3<f32>(0.95, 0.97, 1.0) * top_sheen;

            // Pure achromatic crystal Fresnel rim wrapping every curved corner (no neon tint)
            let rim = exp(-abs(d + 0.65) * 2.15);
            let key_lobe = pow(max(dot(n, normalize(vec2<f32>(-0.62, -0.78))), 1e-4), 2.0);
            let fill_lobe = pow(max(dot(n, normalize(vec2<f32>(0.62, 0.78))), 1e-4), 2.6);
            let crystal = vec3<f32>(0.95, 0.97, 1.0);
            let rim_str = mix(
                0.24 + 0.66 * key_lobe + 0.24 * fill_lobe,
                0.13 + 0.56 * key_lobe + 0.24 * fill_lobe,
                is_dark
            );
            glass = glass + crystal * rim * rim_str;

            // Soft inner bright meniscus lip (Apple Liquid Glass curved bezel reflection)
            let lip_t = (d + 2.6) / 3.0;
            let lip = exp(-(lip_t * lip_t));
            let lip_str = mix(0.10 + 0.16 * key_lobe, 0.045 + 0.095 * key_lobe, is_dark);
            glass = glass + crystal * lip * lip_str;
            glass = glass + crystal * smoothstep(0.0, 1.0, -n.y) * pow(h_safe, 2.6) * mix(0.10, 0.06, is_dark);

            let cov = 1.0 - smoothstep(-0.85, 0.85, d);
            col = mix(col, clamp(glass, vec3<f32>(0.0), vec3<f32>(1.0)), cov);
        }
    }

    // Smooth anti-aliased outer rounded corners of the Gargantua stage
    let stage_r = u.flags.x;
    let d_stage = sd_round_box(p_px - stage_sz * 0.5, stage_sz * 0.5, stage_r);
    let stage_alpha = 1.0 - smoothstep(-0.85, 0.85, d_stage);
    return vec4<f32>(from_perceptual(col, is_srgb), stage_alpha);
}
"#;

/* ============================================================================
   CPU-Side Simulation State (Orbiting Processes, Infall Spirals, Camera, 5D Bulk)
   ============================================================================ */

const MAX_ORBIT_PROCS: usize = 28;
const MAX_INFALL_BODIES: usize = 16;
const MAX_PROC_BODIES: usize = MAX_ORBIT_PROCS + MAX_INFALL_BODIES;
const TRAIL_SEGS_PER_BODY: usize = 6;
const TOTAL_BULK_SEGS: usize = 80 + 32 + 48;
const MAX_LINE_VERTS: usize = (TOTAL_BULK_SEGS + MAX_PROC_BODIES * TRAIL_SEGS_PER_BODY) * 2;
const MAX_SPRITES: usize = 32 + MAX_PROC_BODIES;

struct ProcOrbitBody {
    pid: u32,
    name: String,
    cpu_pct: f32,
    working_set_mb: f64,
    weight: f32,
    is_foreground: bool,
    restrained: bool,
    eco_qos: bool,
    angle: f32,
    r: f32,
    target_r: f32,
    incl: f32,
    phase: f32,
    world: Vec3,
}

struct InfallBody {
    kind: InfallKind,
    angle: f32,
    r: f32,
    start_r: f32,
    incl: f32,
    phase: f32,
    progress: f32,
    duration: f32,
}

fn orbit_to_world(angle: f32, r: f32, incl: f32, phase: f32) -> Vec3 {
    Vec3::new(
        angle.cos() * r,
        (angle + phase).sin() * r * incl.sin(),
        angle.sin() * r * incl.cos(),
    )
}

fn proc_score(p: &ProcessEntry) -> f32 {
    p.cpu_pct * 9.0
        + (p.working_set_mb.min(4096.0) as f32) * 0.012
        + if p.is_foreground { 45.0 } else { 0.0 }
        + if p.restrained_by_probalance || p.cpu_cap_pct.is_some() {
            28.0
        } else {
            0.0
        }
}

fn norm_disk_io(read_mb: f64, write_mb: f64) -> f32 {
    (((1.0 + (read_mb + write_mb).max(0.0)).log10() / 3.2) as f32).clamp(0.0, 1.0)
}

fn norm_net_io(rx_kb: f64, tx_kb: f64, ping_ms: f32) -> f32 {
    let bw = (((1.0 + (rx_kb + tx_kb).max(0.0)).log10() / 4.2) as f32).clamp(0.0, 1.0);
    let ping = (ping_ms / 140.0).clamp(0.0, 0.5);
    bw.max(ping * 0.75).clamp(0.0, 1.0)
}

pub struct SingularityState {
    pub mode: SingularityMode,
    pub camera_preset: SingularityCameraPreset,
    pub auto_orbit: bool,
    pub paused: bool,
    pub highlighted_pid: Option<u32>,
    pub hovered_proc: Option<HoveredProcess>,
    pub last_absorbed: Option<AbsorbedEvent>,
    pub session_reclaimed_mb: u64,
    pub session_absorbed: u32,
    pub horizon_core: HorizonCoreGeom,

    cam_cur: (f32, f32, f32), // (theta, phi, radius)
    cam_tgt: (f32, f32, f32),
    is_dragging: bool,
    last_interact_time: f64,
    elapsed: f32,
    last_frame_time: f64,

    // Smoothed hardware telemetry
    s_cpu: f32,
    s_clock: f32,
    s_dpc: f32,
    s_ram: f32,
    s_disk: f32,
    s_net: f32,
    s_gpu_epp: f32,
    s_bh_strength: f32,
    s_bulk_opacity: f32,
    s_center_clear: f32,
    shockwave_progress: f32,
    last_ledger_id: u64,
    last_snap_ts: u64,

    // Topology constants
    penteract_edges: Vec<(usize, usize)>,
    inner_edges: Vec<(usize, usize)>,
    bulk_strings: Vec<BulkStringDef>,

    // Orbiting bodies
    orbit_map: HashMap<u32, ProcOrbitBody>,
    infall_list: Vec<InfallBody>,

    // iOS 26 Liquid Glass live stage lenses (captured from floating HUD rects)
    pub ios_glass_enabled: bool,
    glass_lenses_rect: [[f32; 4]; MAX_GLASS_LENSES],
    glass_lenses_meta: [[f32; 4]; MAX_GLASS_LENSES],
    glass_lens_count: u32,

    // Shared snapshot for the wgpu paint callback
    gpu_frame: Arc<Mutex<SingularityGpuFrame>>,
}

struct SingularityGpuFrame {
    rect_px: [u32; 2],
    pixels_per_point: f32,
    cam_theta: f32,
    cam_phi: f32,
    cam_radius: f32,
    settled: bool,
    interacting: bool,
    mode_transitioning: bool,
    accent_linear: [f32; 3],
    accent_srgb: [f32; 3],
    is_dark: bool,
    elapsed: f32,
    disk_speed: f32,
    disk_energy: f32,
    dpc_shimmer: f32,
    bh_strength: f32,
    shockwave: f32,
    bulk_opacity: f32,
    bulk_energy: f32,
    center_clear: f32,
    view_proj: [[f32; 4]; 4],
    line_verts: Vec<LineVertex>,
    sprites: Vec<SpriteInstance>,
    ios_glass_enabled: bool,
    glass_lens_count: u32,
    glass_lenses_rect: [[f32; 4]; MAX_GLASS_LENSES],
    glass_lenses_meta: [[f32; 4]; MAX_GLASS_LENSES],
}

impl Default for SingularityState {
    fn default() -> Self {
        let init = SingularityCameraPreset::Horizon.target();
        Self {
            mode: SingularityMode::Fusion,
            camera_preset: SingularityCameraPreset::Horizon,
            auto_orbit: true,
            paused: false,
            highlighted_pid: None,
            hovered_proc: None,
            last_absorbed: None,
            session_reclaimed_mb: 0,
            session_absorbed: 0,
            horizon_core: HorizonCoreGeom {
                radius_px: 100.0,
                offset_y: -8.0,
                visible: true,
            },
            cam_cur: init,
            cam_tgt: init,
            is_dragging: false,
            last_interact_time: 0.0,
            elapsed: 0.0,
            last_frame_time: 0.0,
            s_cpu: 0.18,
            s_clock: 0.45,
            s_dpc: 0.04,
            s_ram: 0.42,
            s_disk: 0.08,
            s_net: 0.08,
            s_gpu_epp: 0.25,
            s_bh_strength: 1.0,
            s_bulk_opacity: 0.28,
            s_center_clear: 1.0,
            shockwave_progress: 0.0,
            last_ledger_id: 0,
            last_snap_ts: 0,
            penteract_edges: build_penteract_edges(),
            inner_edges: build_inner_tess_edges(),
            bulk_strings: build_bulk_strings(),
            orbit_map: HashMap::new(),
            infall_list: Vec::new(),
            ios_glass_enabled: false,
            glass_lenses_rect: [[0.0; 4]; MAX_GLASS_LENSES],
            glass_lenses_meta: [[0.0; 4]; MAX_GLASS_LENSES],
            glass_lens_count: 0,
            gpu_frame: Arc::new(Mutex::new(SingularityGpuFrame {
                rect_px: [640, 360],
                pixels_per_point: 1.0,
                cam_theta: init.0,
                cam_phi: init.1,
                cam_radius: init.2,
                settled: false,
                interacting: true,
                mode_transitioning: false,
                accent_linear: [0.07, 0.54, 1.0],
                accent_srgb: [0.30, 0.76, 1.0],
                is_dark: true,
                elapsed: 0.0,
                disk_speed: 0.35,
                disk_energy: 0.25,
                dpc_shimmer: 0.04,
                bh_strength: 1.0,
                shockwave: 0.0,
                bulk_opacity: 0.28,
                bulk_energy: 0.2,
                center_clear: 1.0,
                view_proj: Mat4::IDENTITY.to_cols_array_2d(),
                line_verts: Vec::with_capacity(MAX_LINE_VERTS),
                sprites: Vec::with_capacity(MAX_SPRITES),
                ios_glass_enabled: false,
                glass_lens_count: 0,
                glass_lenses_rect: [[0.0; 4]; MAX_GLASS_LENSES],
                glass_lenses_meta: [[0.0; 4]; MAX_GLASS_LENSES],
            })),
        }
    }
}

impl SingularityState {
    pub fn apply_preset(&mut self, preset: SingularityCameraPreset) {
        self.camera_preset = preset;
        self.cam_tgt = preset.target();
    }

    pub fn reset_camera(&mut self) {
        self.cam_tgt = self.camera_preset.target();
    }

    pub fn trigger_shockwave(&mut self) {
        self.shockwave_progress = 0.001;
    }

    /// Register floating HUD pod/pill screen rects for real-time GPU iOS 26 Liquid Glass refraction.
    pub fn set_glass_lenses(&mut self, stage_rect: Rect, lenses: &[(Rect, u8)]) {
        self.glass_lens_count = 0;
        let origin = stage_rect.min;
        for &(r, rounding) in lenses.iter().take(MAX_GLASS_LENSES) {
            if r.width() < 8.0 || r.height() < 8.0 {
                continue;
            }
            let cx = r.center().x - origin.x;
            let cy = r.center().y - origin.y;
            let hw = r.width() * 0.5;
            let hh = r.height() * 0.5;
            let idx = self.glass_lens_count as usize;
            self.glass_lenses_rect[idx] = [cx, cy, hw, hh];
            let bezel = (r.height() * 0.44).clamp(11.0, 24.0);
            self.glass_lenses_meta[idx] = [rounding as f32, bezel, 1.0, 0.0];
            self.glass_lens_count += 1;
        }
    }

    fn notify_absorbed(&mut self, name: &str, kind: InfallKind, reclaimed_mb: f64, now_sec: f64) {
        self.session_absorbed += 1;
        if reclaimed_mb > 0.0 {
            self.session_reclaimed_mb += reclaimed_mb.round() as u64;
        }
        let detail = match kind {
            InfallKind::Trimmed => {
                if reclaimed_mb >= 10.0 {
                    format!("-{} trimmed", fmt_mb(reclaimed_mb, 0))
                } else {
                    "RAM trimmed".into()
                }
            }
            InfallKind::Restrained => "CPU restrained".into(),
            InfallKind::Exited => "Exited · reclaimed".into(),
        };
        self.last_absorbed = Some(AbsorbedEvent {
            name: name.to_string(),
            detail,
            kind,
            expires_at: now_sec + 4.6,
        });
    }

    fn spawn_infall_from_body(
        &mut self,
        name: String,
        angle: f32,
        r: f32,
        incl: f32,
        phase: f32,
        kind: InfallKind,
        reclaimed_mb: f64,
        now_sec: f64,
    ) {
        if self.infall_list.len() >= MAX_INFALL_BODIES {
            self.infall_list.remove(0);
        }
        self.infall_list.push(InfallBody {
            kind,
            angle,
            r,
            start_r: r,
            incl,
            phase,
            progress: 0.0,
            duration: if kind == InfallKind::Exited { 1.65 } else { 1.40 },
        });
        self.notify_absorbed(&name, kind, reclaimed_mb, now_sec);
    }

    fn sync_processes(&mut self, snap: &TelemetrySnapshot, now_sec: f64) {
        if snap.processes.is_empty() || snap.timestamp_ms == self.last_snap_ts {
            return;
        }
        self.last_snap_ts = snap.timestamp_ms;

        let all_live: HashSet<u32> = snap.processes.iter().map(|p| p.pid).collect();
        let exited: Vec<ProcOrbitBody> = self
            .orbit_map
            .iter()
            .filter(|(pid, _)| !all_live.contains(pid))
            .map(|(_, b)| ProcOrbitBody {
                pid: b.pid,
                name: b.name.clone(),
                cpu_pct: b.cpu_pct,
                working_set_mb: b.working_set_mb,
                weight: b.weight,
                is_foreground: b.is_foreground,
                restrained: b.restrained,
                eco_qos: b.eco_qos,
                angle: b.angle,
                r: b.r,
                target_r: b.target_r,
                incl: b.incl,
                phase: b.phase,
                world: b.world,
            })
            .collect();
        for b in exited {
            self.orbit_map.remove(&b.pid);
            self.spawn_infall_from_body(
                b.name,
                b.angle,
                b.r,
                b.incl,
                b.phase,
                InfallKind::Exited,
                0.0,
                now_sec,
            );
        }

        let mut ranked: Vec<&ProcessEntry> = snap
            .processes
            .iter()
            .filter(|p| p.pid > 4 && p.name != "System Idle Process")
            .collect();
        ranked.sort_by(|a, b| {
            proc_score(b)
                .partial_cmp(&proc_score(a))
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        ranked.truncate(MAX_ORBIT_PROCS);

        let mut keep = HashSet::with_capacity(ranked.len());
        let mut pending_infalls = Vec::new();
        for p in ranked {
            keep.insert(p.pid);
            let weight = clamp_f32(
                p.cpu_pct * 0.045 + (p.working_set_mb as f32 / 2400.0).min(1.0) * 0.55,
                0.05,
                1.0,
            );
            let restrained = p.restrained_by_probalance || p.cpu_cap_pct.is_some();
            let target_r = if restrained {
                2.45 + (1.0 - weight) * 0.55
            } else if p.is_foreground {
                3.35
            } else if p.eco_qos {
                4.75 + ((p.pid.wrapping_mul(17)) % 100) as f32 * 0.012
            } else {
                3.1 + (1.0 - weight) * 2.25
            };

            if let Some(ex) = self.orbit_map.get_mut(&p.pid) {
                let shed_mb = ex.working_set_mb - p.working_set_mb;
                if !ex.restrained && restrained {
                    pending_infalls.push((
                        ex.name.clone(),
                        ex.angle,
                        ex.r,
                        ex.incl,
                        ex.phase,
                        InfallKind::Restrained,
                        0.0,
                    ));
                } else if shed_mb >= 80.0 && p.pid != std::process::id() {
                    pending_infalls.push((
                        ex.name.clone(),
                        ex.angle,
                        ex.r,
                        ex.incl,
                        ex.phase,
                        InfallKind::Trimmed,
                        shed_mb,
                    ));
                }
                ex.name = p.name.clone();
                ex.cpu_pct = p.cpu_pct;
                ex.working_set_mb = p.working_set_mb;
                ex.weight = weight;
                ex.is_foreground = p.is_foreground;
                ex.restrained = restrained;
                ex.eco_qos = p.eco_qos;
                ex.target_r = target_r;
            } else {
                let seed = p.pid.wrapping_mul(2_654_435_761) as f32 / 4_294_967_295.0;
                let angle = seed * TAU;
                let incl = (((p.pid.wrapping_mul(37)) % 100) as f32 / 100.0 - 0.5) * 0.44;
                let phase = (((p.pid.wrapping_mul(73)) % 100) as f32 / 100.0) * TAU;
                self.orbit_map.insert(
                    p.pid,
                    ProcOrbitBody {
                        pid: p.pid,
                        name: p.name.clone(),
                        cpu_pct: p.cpu_pct,
                        working_set_mb: p.working_set_mb,
                        weight,
                        is_foreground: p.is_foreground,
                        restrained,
                        eco_qos: p.eco_qos,
                        angle,
                        r: target_r + 0.6,
                        target_r,
                        incl,
                        phase,
                        world: orbit_to_world(angle, target_r + 0.6, incl, phase),
                    },
                );
            }
        }
        for (name, angle, r, incl, phase, kind, shed) in pending_infalls {
            self.spawn_infall_from_body(name, angle, r, incl, phase, kind, shed, now_sec);
        }
        self.orbit_map.retain(|pid, _| keep.contains(pid));
    }

    pub fn on_ledger_entry(&mut self, entry: &LedgerEntry, now_sec: f64) {
        if entry.id == self.last_ledger_id || entry.id == 0 {
            return;
        }
        self.last_ledger_id = entry.id;
        self.trigger_shockwave();

        if !entry.success {
            return;
        }
        let act_low = entry.action.to_lowercase();
        let is_trim = entry.subsystem == "SmartTrim"
            || act_low.contains("trim")
            || act_low.contains("reclaim")
            || act_low.contains("relieve")
            || act_low.contains("standby");
        let is_restraint = entry.subsystem == "ProBalance"
            || entry.subsystem == "JobCap"
            || act_low.contains("restrain")
            || act_low.contains("cap")
            || act_low.contains("ecoqos")
            || act_low.contains("priority");
        if !is_trim && !is_restraint {
            return;
        }
        let kind = if is_trim {
            InfallKind::Trimmed
        } else {
            InfallKind::Restrained
        };

        if let Some(pid) = entry.target_pid {
            if let Some(b) = self.orbit_map.get(&pid) {
                let (n, a, r, i, p) = (b.name.clone(), b.angle, b.r, b.incl, b.phase);
                self.spawn_infall_from_body(n, a, r, i, p, kind, 0.0, now_sec);
                return;
            }
        }
        let t_low = entry.target_name.to_lowercase();
        if let Some(b) = self
            .orbit_map
            .values()
            .find(|b| b.name.to_lowercase() == t_low)
        {
            let (n, a, r, i, p) = (b.name.clone(), b.angle, b.r, b.incl, b.phase);
            self.spawn_infall_from_body(n, a, r, i, p, kind, 0.0, now_sec);
            return;
        }
        if is_trim {
            let mut bg: Vec<(String, f32, f32, f32, f32, f64)> = self
                .orbit_map
                .values()
                .filter(|b| !b.is_foreground)
                .map(|b| (b.name.clone(), b.angle, b.r, b.incl, b.phase, b.working_set_mb))
                .collect();
            bg.sort_by(|a, b| b.5.partial_cmp(&a.5).unwrap_or(std::cmp::Ordering::Equal));
            for (n, a, r, i, p, _) in bg.into_iter().take(4) {
                self.spawn_infall_from_body(n, a, r, i, p, InfallKind::Trimmed, 0.0, now_sec);
            }
        }
    }

    /// Render the interactive Singularity × 5D Bulk canvas into `rect`.
    /// Returns `Some(pid)` if the user clicked an orbiting process star.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        snap: Option<&TelemetrySnapshot>,
        accent_hex: &str,
        is_dark: bool,
    ) -> Option<u32> {
        let now_sec = ui.input(|i| i.time);
        if let Some(ref abs) = self.last_absorbed {
            if now_sec >= abs.expires_at {
                self.last_absorbed = None;
            }
        }

        let dt = if self.last_frame_time > 0.0 {
            ((now_sec - self.last_frame_time) as f32).clamp(0.001, 0.08)
        } else {
            0.016
        };
        self.last_frame_time = now_sec;

        if !self.paused {
            self.elapsed += dt;
        }

        if let Some(s) = snap {
            self.sync_processes(s, now_sec);
        }

        // Interaction on stage rect
        let resp = ui.interact(rect, ui.scope_id().with("singularity_stage"), Sense::click_and_drag());
        if resp.dragged() {
            let delta = resp.drag_delta();
            self.is_dragging = true;
            self.last_interact_time = now_sec;
            self.cam_tgt.0 -= delta.x * 0.0072;
            self.cam_tgt.1 = (self.cam_tgt.1 - delta.y * 0.0062).clamp(0.22, PI - 0.22);
        } else if self.is_dragging {
            self.is_dragging = false;
            self.last_interact_time = now_sec;
        }

        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.last_interact_time = now_sec;
                self.cam_tgt.2 = (self.cam_tgt.2 - scroll * 0.015).clamp(6.2, 20.5);
            }
        }

        // Smooth telemetry physics
        let cpu_n = snap.map(|s| (s.total_cpu_pct / 100.0).clamp(0.0, 1.0)).unwrap_or(0.14);
        let clock_n = snap
            .and_then(|s| {
                if s.cores.is_empty() {
                    return None;
                }
                let avg: f32 = s.cores.iter().map(|c| c.current_mhz as f32).sum::<f32>()
                    / s.cores.len() as f32;
                let max: f32 = s.cores.iter().map(|c| c.max_mhz as f32).sum::<f32>()
                    / s.cores.len() as f32;
                if max > 0.0 {
                    Some((avg / max).clamp(0.15, 1.0))
                } else {
                    None
                }
            })
            .unwrap_or(0.5);
        let dpc_n = snap.map(|s| (s.total_dpc_pct / 6.0).clamp(0.0, 1.25)).unwrap_or(0.04);
        let ram_n = snap.map(|s| (s.memory.load_pct as f32 / 100.0).clamp(0.0, 1.0)).unwrap_or(0.42);
        let disk_n = snap
            .map(|s| norm_disk_io(s.storage.read_mb_s, s.storage.write_mb_s))
            .unwrap_or(0.08);
        let net_n = snap
            .map(|s| norm_net_io(s.network.rx_kb_s, s.network.tx_kb_s, s.network.ping_ms.unwrap_or(12.0)))
            .unwrap_or(0.08);
        let gpu_epp_n = snap
            .map(|s| {
                if let Some(u) = s.gpu.util_pct {
                    (u / 100.0).clamp(0.0, 1.0)
                } else if let Some(epp) = s.power.epp_ac {
                    (1.0 - epp as f32 / 100.0).clamp(0.1, 1.0)
                } else {
                    0.28
                }
            })
            .unwrap_or(0.28);

        let damp = 1.0 - (-dt * 4.5).exp();
        self.s_cpu += (cpu_n - self.s_cpu) * damp;
        self.s_clock += (clock_n - self.s_clock) * damp;
        self.s_dpc += (dpc_n - self.s_dpc) * damp;
        self.s_ram += (ram_n - self.s_ram) * damp;
        self.s_disk += (disk_n - self.s_disk) * damp;
        self.s_net += (net_n - self.s_net) * damp;
        self.s_gpu_epp += (gpu_epp_n - self.s_gpu_epp) * damp;

        let (tgt_bh, tgt_bulk, tgt_clear) = match self.mode {
            SingularityMode::Fusion => (1.0, 0.28, 1.0),
            SingularityMode::Gargantua => (1.0, 0.0, 1.0),
            SingularityMode::Bulk => (0.18, 1.05, 0.0),
        };
        let mode_damp = 1.0 - (-dt * 5.2).exp();
        self.s_bh_strength += (tgt_bh - self.s_bh_strength) * mode_damp;
        self.s_bulk_opacity += (tgt_bulk - self.s_bulk_opacity) * mode_damp;
        self.s_center_clear += (tgt_clear - self.s_center_clear) * mode_damp;

        if self.shockwave_progress > 0.0 && !self.paused {
            self.shockwave_progress += dt / 1.4;
            if self.shockwave_progress >= 1.0 {
                self.shockwave_progress = 0.0;
            }
        }
        let shock_eased = if self.shockwave_progress > 0.0 {
            1.0 - (1.0 - self.shockwave_progress).powf(2.2)
        } else {
            0.0
        };

        let cam_damp = 1.0 - (-dt * 5.0).exp();
        if self.auto_orbit && !self.is_dragging && !self.paused {
            self.cam_tgt.0 += dt * (0.032 + self.s_cpu * 0.025);
        }
        self.cam_cur.0 += (self.cam_tgt.0 - self.cam_cur.0) * cam_damp;
        self.cam_cur.1 += (self.cam_tgt.1 - self.cam_cur.1) * cam_damp;
        self.cam_cur.2 += (self.cam_tgt.2 - self.cam_cur.2) * cam_damp;
        if !self.is_dragging && (self.cam_tgt.1 - self.cam_cur.1).abs() < 4e-4 {
            self.cam_cur.1 = self.cam_tgt.1;
        }
        if !self.is_dragging && (self.cam_tgt.2 - self.cam_cur.2).abs() < 2e-3 {
            self.cam_cur.2 = self.cam_tgt.2;
        }

        let fov_rad = 44.0f32.to_radians();
        let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
        let (sin_phi, cos_phi) = self.cam_cur.1.sin_cos();
        let (sin_th, cos_th) = self.cam_cur.0.sin_cos();
        let cam_pos = Vec3::new(
            self.cam_cur.2 * sin_phi * sin_th,
            self.cam_cur.2 * cos_phi,
            self.cam_cur.2 * sin_phi * cos_th,
        );
        let view = Mat4::look_at_rh(cam_pos, Vec3::ZERO, Vec3::Y);
        let proj = Mat4::perspective_rh(fov_rad, aspect, 0.1, 120.0);
        let view_proj = proj * view;

        // Event Horizon Reclamation Core geometry in logical px
        let tan_half_fov = (fov_rad * 0.5).tan();
        let inner_r = clamp_f32(
            (1.72 / (self.cam_cur.2 * tan_half_fov).max(0.2)) * (rect.height() * 0.5),
            48.0,
            220.0,
        );
        let eq_tilt = (sin_phi - 0.62).max(0.0);
        self.horizon_core = HorizonCoreGeom {
            radius_px: inner_r.round(),
            offset_y: (-inner_r * 0.24 * eq_tilt).round(),
            visible: self.mode != SingularityMode::Bulk && inner_r >= 58.0,
        };

        // Build 5D Bulk + Process satellites vertex buffers
        let accent_rgb = parse_hex_rgb(accent_hex);
        let accent_lin = rgb_to_linear(accent_rgb);
        let col_accent = Vec3::from_array(accent_lin);
        let col_gold = Vec3::from_array(rgb_to_linear([0xF5, 0xC2, 0x6B]));
        let col_ice = Vec3::from_array(rgb_to_linear([0xA5, 0xD8, 0xFF]));
        let col_warn = Vec3::from_array(rgb_to_linear([0xFF, 0x9F, 0x43]));
        let col_danger = Vec3::from_array(rgb_to_linear([0xFF, 0x5C, 0x77]));
        let col_eco = Vec3::from_array(rgb_to_linear([0x34, 0xD3, 0x99]));
        let col_violet = Vec3::from_array(rgb_to_linear([0xC0, 0x84, 0xFC]));
        let col_white_gold = Vec3::from_array(rgb_to_linear([0xFF, 0xF3, 0xD6]));

        let mut line_verts = Vec::with_capacity(MAX_LINE_VERTS);
        let mut sprites = Vec::with_capacity(MAX_SPRITES);

        // 1) 5D Bulk Lattice + 4D Inner Tesseract + 48 Interstellar Light-Strings
        if self.s_bulk_opacity > 0.006 {
            let ax_x = 0.92 + self.s_cpu * 0.44;
            let ax_y = 0.92 + self.s_ram * 0.42;
            let ax_z = 0.92 + self.s_disk * 0.44;
            let ax_w = 0.92 + self.s_net * 0.44;
            let ax_v = 0.92 + self.s_gpu_epp * 0.44;

            let (s_xw, c_xw) = (self.elapsed * (0.065 + self.s_cpu * 0.085)).sin_cos();
            let (s_yw, c_yw) = (self.elapsed * (0.052 + self.s_ram * 0.068)).sin_cos();
            let (s_zw, c_zw) = (self.elapsed * (0.044 + self.s_disk * 0.072)).sin_cos();
            let (s_vw, c_vw) = (self.elapsed * (0.058 + self.s_gpu_epp * 0.078)).sin_cos();
            let (s_xv, c_xv) = (self.elapsed * (0.032 + self.s_net * 0.055)).sin_cos();

            let outer_scale = if self.mode == SingularityMode::Bulk { 2.55 } else { 3.25 };
            let mut proj5 = [(Vec3::ZERO, 0.5f32); 32];
            for i in 0..32usize {
                let mut x = if i & 1 != 0 { ax_x } else { -ax_x };
                let mut y = if i & 2 != 0 { ax_y } else { -ax_y };
                let mut z = if i & 4 != 0 { ax_z } else { -ax_z };
                let mut w = if i & 8 != 0 { ax_w } else { -ax_w };
                let mut v = if i & 16 != 0 { ax_v } else { -ax_v };

                let (nw, nv) = (w * c_vw - v * s_vw, w * s_vw + v * c_vw);
                w = nw; v = nv;
                let (nx, nw) = (x * c_xw - w * s_xw, x * s_xw + w * c_xw);
                x = nx; w = nw;
                let (ny, nw) = (y * c_yw - w * s_yw, y * s_yw + w * c_yw);
                y = ny; w = nw;
                let (nz, nw) = (z * c_zw - w * s_zw, z * s_zw + w * c_zw);
                z = nz; w = nw;
                let (nx, nv) = (x * c_xv - v * s_xv, x * s_xv + v * c_xv);
                x = nx; v = nv;

                let k5 = 3.65 / (3.65 - v).max(1.05);
                let (x4, y4, z4, w4) = (x * k5, y * k5, z * k5, w * k5);
                let k4 = 3.55 / (3.55 - w4).max(1.05);
                let p = Vec3::new(x4 * k4 * outer_scale, y4 * k4 * outer_scale, z4 * k4 * outer_scale);
                let depth_norm = ((w + v) * 0.24 + 0.5).clamp(0.08, 1.0);
                proj5[i] = (p, depth_norm);

                if self.mode == SingularityMode::Bulk {
                    let c = col_gold.lerp(col_accent, depth_norm);
                    sprites.push(SpriteInstance {
                        pos: p.to_array(),
                        size_px: 3.2 + depth_norm * 3.8 + self.s_cpu * 1.6,
                        color: c.to_array(),
                        alpha_mode: -self.s_bulk_opacity.max(0.01),
                    });
                }
            }

            let inner_scale = if self.mode == SingularityMode::Bulk { 1.55 } else { 2.15 };
            let mut proj4 = [(Vec3::ZERO, 0.5f32); 16];
            for i in 0..16usize {
                let mut x = (if i & 1 != 0 { ax_x } else { -ax_x }) * 0.85;
                let mut y = (if i & 2 != 0 { ax_y } else { -ax_y }) * 0.85;
                let mut z = (if i & 4 != 0 { ax_z } else { -ax_z }) * 0.85;
                let mut w = (if i & 8 != 0 { ax_w } else { -ax_w }) * 0.85;

                let (nx, nw) = (x * c_xw + w * s_xw, -x * s_xw + w * c_xw);
                x = nx; w = nw;
                let (ny, nw) = (y * c_yw - w * s_yw, y * s_yw + w * c_yw);
                y = ny; w = nw;
                let (nz, nw) = (z * c_zw + w * s_zw, -z * s_zw + w * c_zw);
                z = nz; w = nw;

                let k4 = 3.2 / (3.2 - w).max(0.95);
                proj4[i] = (
                    Vec3::new(x * k4 * inner_scale, y * k4 * inner_scale, z * k4 * inner_scale),
                    (w * 0.4 + 0.55).clamp(0.12, 1.0),
                );
            }

            for &(ia, ib) in &self.penteract_edges {
                let (pa, da) = proj5[ia];
                let (pb, db) = proj5[ib];
                line_verts.push(LineVertex {
                    pos: pa.to_array(),
                    depth: da * 0.85,
                    color: col_gold.lerp(col_accent, da).to_array(),
                    phase: 0.0,
                });
                line_verts.push(LineVertex {
                    pos: pb.to_array(),
                    depth: db * 0.85,
                    color: col_gold.lerp(col_accent, db).to_array(),
                    phase: 1.0,
                });
            }
            for &(ia, ib) in &self.inner_edges {
                let (pa, da) = proj4[ia];
                let (pb, db) = proj4[ib];
                line_verts.push(LineVertex {
                    pos: pa.to_array(),
                    depth: da * 0.62,
                    color: col_accent.lerp(col_ice, da * 0.55).to_array(),
                    phase: 0.0,
                });
                line_verts.push(LineVertex {
                    pos: pb.to_array(),
                    depth: db * 0.62,
                    color: col_accent.lerp(col_ice, db * 0.55).to_array(),
                    phase: 1.0,
                });
            }
            let (s_d, c_d) = (self.elapsed * (0.015 + self.s_net * 0.02)).sin_cos();
            for st in &self.bulk_strings {
                let sway = (self.elapsed * 0.22 + st.phase * TAU).sin() * (0.14 + self.s_disk * 0.20);
                let ax = st.a[0] * c_d - st.a[2] * s_d;
                let az = st.a[0] * s_d + st.a[2] * c_d;
                let bx = st.b[0] * c_d - st.b[2] * s_d;
                let bz = st.b[0] * s_d + st.b[2] * c_d;
                let c = col_gold
                    .lerp(col_accent, 0.22 + 0.18 * (st.phase * TAU).sin())
                    .to_array();
                let glow = st.depth_tag * if self.mode == SingularityMode::Bulk { 0.78 } else { 0.42 };
                line_verts.push(LineVertex {
                    pos: [ax, st.a[1] + sway, az],
                    depth: glow,
                    color: c,
                    phase: 0.0,
                });
                line_verts.push(LineVertex {
                    pos: [bx, st.b[1] + sway, bz],
                    depth: glow,
                    color: c,
                    phase: 1.0,
                });
            }
        }

        // 2) Live Orbiting Processes & Infall Spirals
        let highlight_pid = self
            .highlighted_pid
            .or_else(|| self.hovered_proc.as_ref().map(|h| h.pid));
        let sim_dt = if self.paused { 0.0 } else { dt };

        for b in self.orbit_map.values_mut() {
            let omega = (0.28 + b.weight * 0.22) / b.r.max(1.4).sqrt();
            b.angle += sim_dt * omega;
            b.r += (b.target_r - b.r) * (1.0 - (-sim_dt * 2.8).exp());
            b.world = orbit_to_world(b.angle, b.r, b.incl, b.phase);

            let is_hl = highlight_pid == Some(b.pid);
            let mut c = if b.restrained {
                col_warn.lerp(col_danger, (b.cpu_pct / 45.0).clamp(0.0, 0.7))
            } else if b.is_foreground {
                col_white_gold.lerp(col_accent, 0.25)
            } else if b.eco_qos {
                col_eco
            } else {
                col_ice.lerp(col_accent, (b.weight * 0.85).clamp(0.15, 0.9))
            };
            if is_hl {
                c = c.lerp(col_white_gold, 0.55);
            }

            let size = (if b.is_foreground {
                8.2
            } else {
                3.6 + b.weight * 5.6 + if b.restrained { 1.8 } else { 0.0 }
            }) * if is_hl { 1.45 } else { 1.0 };
            let alpha = if is_hl { 0.98 } else { 0.58 + b.weight * 0.28 };

            sprites.push(SpriteInstance {
                pos: b.world.to_array(),
                size_px: size,
                color: c.to_array(),
                alpha_mode: alpha,
            });

            let arc_span = 0.20 + b.weight * 0.30;
            let base_a = if is_hl { 0.56 } else { 0.14 + b.weight * 0.22 };
            for s in 0..TRAIL_SEGS_PER_BODY {
                let t0 = s as f32 / TRAIL_SEGS_PER_BODY as f32;
                let t1 = (s + 1) as f32 / TRAIL_SEGS_PER_BODY as f32;
                let p0 = orbit_to_world(b.angle - t0 * arc_span, b.r, b.incl, b.phase);
                let p1 = orbit_to_world(b.angle - t1 * arc_span, b.r, b.incl, b.phase);
                line_verts.push(LineVertex {
                    pos: p0.to_array(),
                    depth: base_a * (1.0 - t0),
                    color: c.to_array(),
                    phase: -1.0,
                });
                line_verts.push(LineVertex {
                    pos: p1.to_array(),
                    depth: base_a * (1.0 - t1),
                    color: c.to_array(),
                    phase: -1.0,
                });
            }
        }

        // Infall spirals
        let mut idx = self.infall_list.len();
        while idx > 0 {
            idx -= 1;
            let f = &mut self.infall_list[idx];
            f.progress += sim_dt / f.duration;
            if f.progress >= 1.0 {
                self.infall_list.remove(idx);
                continue;
            }
            let ease = f.progress * f.progress;
            f.r = f.start_r + (0.92 - f.start_r) * ease;
            let spiral_omega = (0.7 + ease * 4.2) / f.r.max(0.9).sqrt();
            f.angle += sim_dt * spiral_omega;
            let cur_incl = f.incl * (1.0 - ease * 0.7);
            let pos = orbit_to_world(f.angle, f.r, cur_incl, f.phase);

            let horizon_fade = if f.progress > 0.78 {
                1.0 - (f.progress - 0.78) / 0.22
            } else {
                1.0
            };
            let photon_flare = (-((f.r - 1.55) * 2.2).powi(2)).exp() * 0.6;
            let c = match f.kind {
                InfallKind::Trimmed => {
                    col_violet.lerp(col_white_gold, (ease * 0.85 + photon_flare).clamp(0.0, 1.0))
                }
                InfallKind::Restrained => col_warn.lerp(col_danger, (ease * 0.7).clamp(0.0, 0.8)),
                InfallKind::Exited => {
                    col_gold.lerp(col_white_gold, (ease * 0.75 + photon_flare).clamp(0.0, 1.0))
                }
            };
            sprites.push(SpriteInstance {
                pos: pos.to_array(),
                size_px: (7.5 + photon_flare * 9.0) * (1.0 - ease * 0.32),
                color: c.to_array(),
                alpha_mode: ((0.92 + photon_flare) * horizon_fade).clamp(0.0, 1.0),
            });

            let streak_span = 0.45 + ease * 0.75;
            for s in 0..TRAIL_SEGS_PER_BODY {
                let t0 = s as f32 / TRAIL_SEGS_PER_BODY as f32;
                let t1 = (s + 1) as f32 / TRAIL_SEGS_PER_BODY as f32;
                let r0 = f.r + t0 * (f.start_r - f.r) * 0.35;
                let r1 = f.r + t1 * (f.start_r - f.r) * 0.35;
                let p0 = orbit_to_world(f.angle - t0 * streak_span, r0, cur_incl, f.phase);
                let p1 = orbit_to_world(f.angle - t1 * streak_span, r1, cur_incl, f.phase);
                line_verts.push(LineVertex {
                    pos: p0.to_array(),
                    depth: 0.82 * horizon_fade * (1.0 - t0),
                    color: c.to_array(),
                    phase: -1.0,
                });
                line_verts.push(LineVertex {
                    pos: p1.to_array(),
                    depth: 0.82 * horizon_fade * (1.0 - t1),
                    color: c.to_array(),
                    phase: -1.0,
                });
            }
        }

        // Hover / click pick against orbiting processes
        let mut clicked_pid = None;
        if let Some(ptr) = resp.hover_pos() {
            if !self.is_dragging {
                let hit = self.pick_process(ptr, rect, view_proj);
                if resp.clicked() {
                    if let Some(ref h) = hit {
                        clicked_pid = Some(h.pid);
                    }
                }
                self.hovered_proc = hit;
            } else {
                self.hovered_proc = None;
            }
        } else {
            self.hovered_proc = None;
        }

        // Upload frame parameters to the shared GPU frame struct
        let ppp = ui.ctx().pixels_per_point();
        let px_w = (rect.width() * ppp).round().max(1.0) as u32;
        let px_h = (rect.height() * ppp).round().max(1.0) as u32;
        let settled =
            !self.is_dragging && self.cam_cur.1 == self.cam_tgt.1 && self.cam_cur.2 == self.cam_tgt.2;
        let interacting = self.is_dragging || (now_sec - self.last_interact_time) < 0.45;
        let disk_energy = (self.s_cpu * 0.72 + self.s_clock * 0.28).clamp(0.0, 1.0);
        let bulk_energy = ((self.s_cpu + self.s_ram + self.s_disk + self.s_net + self.s_gpu_epp)
            * 0.2)
            .clamp(0.0, 1.0);

        {
            let mut g = self.gpu_frame.lock().expect("singularity frame lock");
            g.rect_px = [px_w, px_h];
            g.pixels_per_point = ppp;
            g.cam_theta = self.cam_cur.0;
            g.cam_phi = self.cam_cur.1;
            g.cam_radius = self.cam_cur.2;
            g.settled = settled;
            g.interacting = interacting;
            g.mode_transitioning = (self.s_bh_strength - tgt_bh).abs() > 0.01;
            g.accent_linear = accent_lin;
            g.accent_srgb = [
                accent_rgb[0] as f32 / 255.0,
                accent_rgb[1] as f32 / 255.0,
                accent_rgb[2] as f32 / 255.0,
            ];
            g.is_dark = is_dark;
            g.elapsed = self.elapsed;
            g.disk_speed = 0.20 + self.s_cpu * 0.44 + self.s_clock * 0.14;
            g.disk_energy = disk_energy;
            g.dpc_shimmer = self.s_dpc;
            g.bh_strength = self.s_bh_strength;
            g.shockwave = shock_eased;
            g.bulk_opacity = self.s_bulk_opacity;
            g.bulk_energy = bulk_energy;
            g.center_clear = self.s_center_clear;
            g.view_proj = view_proj.to_cols_array_2d();
            g.line_verts = line_verts;
            g.sprites = sprites;
            g.ios_glass_enabled = self.ios_glass_enabled;
            g.glass_lens_count = self.glass_lens_count;
            g.glass_lenses_rect = self.glass_lenses_rect;
            g.glass_lenses_meta = self.glass_lenses_meta;
        }

        // Schedule native wgpu paint callback clipped to `rect`
        ui.painter().add(Callback::new_paint_callback(
            rect,
            SingularityPaintCallback {
                frame: Arc::clone(&self.gpu_frame),
            },
        ));

        // Frame-rate pacing: 60 FPS interacting, 30 FPS AC idle, 24 FPS battery idle; 0% GPU when paused
        if !self.paused {
            let on_battery = snap.map(|s| !s.power.on_ac_power).unwrap_or(false);
            let delay_ms = if interacting {
                16
            } else if on_battery {
                41
            } else {
                33
            };
            ui.ctx()
                .request_repaint_after(std::time::Duration::from_millis(delay_ms));
        }

        clicked_pid
    }

    fn pick_process(&self, ptr: Pos2, rect: Rect, view_proj: Mat4) -> Option<HoveredProcess> {
        let local = ptr - rect.min;
        let mut best: Option<HoveredProcess> = None;
        let mut best_d2 = 20.0 * 20.0;
        for b in self.orbit_map.values() {
            let clip = view_proj * Vec4::new(b.world.x, b.world.y, b.world.z, 1.0);
            if clip.w <= 0.001 {
                continue;
            }
            let ndc = clip.truncate() / clip.w;
            if ndc.z < 0.0 || ndc.z > 1.0 {
                continue;
            }
            let sx = (ndc.x * 0.5 + 0.5) * rect.width();
            let sy = (0.5 - ndc.y * 0.5) * rect.height();
            let d2 = (sx - local.x).powi(2) + (sy - local.y).powi(2);
            if d2 < best_d2 {
                best_d2 = d2;
                let status = if b.is_foreground {
                    "Foreground"
                } else if b.restrained {
                    "Restrained"
                } else if b.eco_qos {
                    "EcoQoS"
                } else {
                    "Active"
                };
                best = Some(HoveredProcess {
                    pid: b.pid,
                    name: b.name.clone(),
                    cpu_pct: b.cpu_pct,
                    working_set_mb: b.working_set_mb,
                    status,
                    local_pos: Pos2::new(sx, sy),
                });
            }
        }
        best
    }
}

/* ============================================================================
   wgpu Resource Manager & Multi-Pass Paint Callback
   ============================================================================ */

struct SingularityPaintCallback {
    frame: Arc<Mutex<SingularityGpuFrame>>,
}

struct RenderTarget {
    _tex: wgpu::Texture,
    view: wgpu::TextureView,
    w: u32,
    h: u32,
}

impl RenderTarget {
    fn new(device: &wgpu::Device, label: &str, w: u32, h: u32, format: wgpu::TextureFormat) -> Self {
        let tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width: w.max(1),
                height: h.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
        Self { _tex: tex, view, w: w.max(1), h: h.max(1) }
    }
}

pub struct SingularityGpuResources {
    target_format: wgpu::TextureFormat,
    is_srgb_target: bool,
    active_ios_glass: bool,

    // Samplers & static noise texture
    s_linear: wgpu::Sampler,
    s_nearest: wgpu::Sampler,
    s_repeat: wgpu::Sampler,
    _noise_tex: wgpu::Texture,
    noise_view: wgpu::TextureView,

    // Uniform buffers
    bake_ubo: wgpu::Buffer,
    shade_ubo: wgpu::Buffer,
    kawase_prefilter_ubo: wgpu::Buffer,
    kawase_down_ubos: [wgpu::Buffer; 2],
    kawase_up_ubos: [wgpu::Buffer; 2],
    overlay_ubo: wgpu::Buffer,
    glass_ubo: wgpu::Buffer,
    glass_blur_ubos: [wgpu::Buffer; 4],

    // Dynamic vertex / instance buffers
    line_vbo: wgpu::Buffer,
    sprite_vbo: wgpu::Buffer,
    line_vert_count: u32,
    sprite_count: u32,

    // Pipelines & layouts
    bake_pipeline: wgpu::RenderPipeline,
    bake_bg: wgpu::BindGroup,

    shade_pipeline: wgpu::RenderPipeline,
    shade_bgl: wgpu::BindGroupLayout,
    shade_bg: wgpu::BindGroup,

    kawase_bgl: wgpu::BindGroupLayout,
    kawase_prefilter_pipeline: wgpu::RenderPipeline,
    kawase_down_pipeline: wgpu::RenderPipeline,
    kawase_up_pipeline: wgpu::RenderPipeline,
    kawase_prefilter_bg: wgpu::BindGroup,
    kawase_down_bgs: [wgpu::BindGroup; 2],
    kawase_up_bgs: [wgpu::BindGroup; 2],

    composite_pipeline: wgpu::RenderPipeline,
    composite_bgl: wgpu::BindGroupLayout,
    composite_bg: wgpu::BindGroup,

    bulk_line_pipeline: wgpu::RenderPipeline,
    sprite_pipeline: wgpu::RenderPipeline,
    overlay_bg: wgpu::BindGroup,

    // iOS 26 Liquid Glass Optical Refraction pipelines & lazy targets
    glass_blur_pipeline: wgpu::RenderPipeline,
    ios_glass_bgl: wgpu::BindGroupLayout,
    ios_glass_pipeline: wgpu::RenderPipeline,
    glass_scene: RenderTarget,
    glass_blur_a: RenderTarget,
    glass_blur_b: RenderTarget,
    glass_blur_bgs: [wgpu::BindGroup; 4],
    ios_glass_bg: wgpu::BindGroup,

    // Offscreen render targets
    geo_disk1: RenderTarget,
    geo_disk2: RenderTarget,
    geo_lens: RenderTarget,
    plasma: RenderTarget,
    bloom: [RenderTarget; 3],

    // Cache tracking
    baked_phi: f32,
    baked_radius: f32,
    baked_w: u32,
    baked_h: u32,
    baked_ssaa: bool,
    last_plasma_time: f32,
    plasma_dirty: bool,
}

impl SingularityGpuResources {
    pub fn init(render_state: &egui_wgpu::RenderState) {
        let device = &render_state.device;
        let queue = &render_state.queue;
        let target_format = render_state.target_format;
        let res = Self::new(device, queue, target_format);
        render_state
            .renderer
            .write()
            .callback_resources
            .insert(res);
    }

    fn new(device: &wgpu::Device, queue: &wgpu::Queue, target_format: wgpu::TextureFormat) -> Self {
        let s_linear = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("singularity_linear"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let s_nearest = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("singularity_nearest"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Nearest,
            min_filter: wgpu::FilterMode::Nearest,
            ..Default::default()
        });
        let s_repeat = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("singularity_repeat"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });

        let noise_size = 256u32;
        let noise_bytes = generate_seamless_turbulence_rgba8(noise_size);
        let noise_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("singularity_noise"),
            size: wgpu::Extent3d {
                width: noise_size,
                height: noise_size,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &noise_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &noise_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(noise_size * 4),
                rows_per_image: Some(noise_size),
            },
            wgpu::Extent3d {
                width: noise_size,
                height: noise_size,
                depth_or_array_layers: 1,
            },
        );
        let noise_view = noise_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let mk_ubo = |label: &str, size: u64| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size,
                usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            })
        };
        let bake_ubo = mk_ubo("bake_ubo", std::mem::size_of::<BakeUniforms>() as u64);
        let shade_ubo = mk_ubo("shade_ubo", std::mem::size_of::<ShadeUniforms>() as u64);
        let kawase_prefilter_ubo = mk_ubo("kawase_pre_ubo", std::mem::size_of::<KawaseUniforms>() as u64);
        let kawase_down_ubos = [
            mk_ubo("kawase_down0_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
            mk_ubo("kawase_down1_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
        ];
        let kawase_up_ubos = [
            mk_ubo("kawase_up0_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
            mk_ubo("kawase_up1_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
        ];
        let overlay_ubo = mk_ubo("overlay_ubo", std::mem::size_of::<OverlayUniforms>() as u64);
        let glass_ubo = mk_ubo("ios_glass_ubo", std::mem::size_of::<IosGlassUniforms>() as u64);
        let glass_blur_ubos = [
            mk_ubo("glass_blur0_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
            mk_ubo("glass_blur1_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
            mk_ubo("glass_blur2_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
            mk_ubo("glass_blur3_ubo", std::mem::size_of::<KawaseUniforms>() as u64),
        ];

        let line_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("singularity_line_vbo"),
            size: (MAX_LINE_VERTS * std::mem::size_of::<LineVertex>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sprite_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("singularity_sprite_vbo"),
            size: (MAX_SPRITES * std::mem::size_of::<SpriteInstance>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let hdr_fmt = wgpu::TextureFormat::Rgba16Float;

        // Shaders
        let fs_vert = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("fs_vert"),
            source: wgpu::ShaderSource::Wgsl(FULLSCREEN_VERT_WGSL.into()),
        });
        let bake_frag = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("geodesic_bake"),
            source: wgpu::ShaderSource::Wgsl(GEODESIC_BAKE_WGSL.into()),
        });
        let shade_frag = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("gargantua_shade"),
            source: wgpu::ShaderSource::Wgsl(GARGANTUA_SHADE_WGSL.into()),
        });
        let kawase_pre_frag = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kawase_pre"),
            source: wgpu::ShaderSource::Wgsl(KAWASE_PREFILTER_WGSL.into()),
        });
        let kawase_down_frag = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kawase_down"),
            source: wgpu::ShaderSource::Wgsl(KAWASE_DOWN_WGSL.into()),
        });
        let kawase_up_frag = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("kawase_up"),
            source: wgpu::ShaderSource::Wgsl(KAWASE_UP_WGSL.into()),
        });
        let comp_frag = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("composite_agx"),
            source: wgpu::ShaderSource::Wgsl(COMPOSITE_AGX_WGSL.into()),
        });
        let line_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bulk_lines"),
            source: wgpu::ShaderSource::Wgsl(BULK_LINE_WGSL.into()),
        });
        let sprite_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("sprites"),
            source: wgpu::ShaderSource::Wgsl(SPRITE_WGSL.into()),
        });
        let glass_blur_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("glass_blur"),
            source: wgpu::ShaderSource::Wgsl(GLASS_BLUR_WGSL.into()),
        });
        let ios_glass_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("ios_glass"),
            source: wgpu::ShaderSource::Wgsl(IOS_GLASS_WGSL.into()),
        });

        // 1) Bake pipeline (MRT 3x Rgba16Float)
        let bake_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bake_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let bake_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bake_bg"),
            layout: &bake_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: bake_ubo.as_entire_binding(),
            }],
        });
        let bake_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bake_pl"),
            bind_group_layouts: &[Some(&bake_bgl)],
            immediate_size: 0,
        });
        let bake_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bake_pipeline"),
            layout: Some(&bake_pl),
            vertex: wgpu::VertexState {
                module: &fs_vert,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &bake_frag,
                entry_point: Some("fs_main"),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: hdr_fmt,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: hdr_fmt,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: hdr_fmt,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 2) Shade pipeline
        let tex_entry = |binding: u32, filterable: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let samp_entry = |binding: u32, filtering: bool| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(if filtering {
                wgpu::SamplerBindingType::Filtering
            } else {
                wgpu::SamplerBindingType::NonFiltering
            }),
            count: None,
        };
        let ubo_entry = |binding: u32, vis: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: vis,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };

        let shade_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("shade_bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex_entry(1, false),
                tex_entry(2, false),
                tex_entry(3, true),
                samp_entry(4, false),
                samp_entry(5, true),
            ],
        });
        let shade_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shade_pl"),
            bind_group_layouts: &[Some(&shade_bgl)],
            immediate_size: 0,
        });
        let shade_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shade_pipeline"),
            layout: Some(&shade_pl),
            vertex: wgpu::VertexState {
                module: &fs_vert,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shade_frag,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: hdr_fmt,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 3) Kawase Bloom pipelines
        let kawase_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("kawase_bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex_entry(1, true),
                samp_entry(2, true),
            ],
        });
        let kawase_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("kawase_pl"),
            bind_group_layouts: &[Some(&kawase_bgl)],
            immediate_size: 0,
        });
        let mk_kawase = |label: &str, frag: &wgpu::ShaderModule, additive: bool| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(&kawase_pl),
                vertex: wgpu::VertexState {
                    module: &fs_vert,
                    entry_point: Some("vs_main"),
                    buffers: &[],
                    compilation_options: Default::default(),
                },
                fragment: Some(wgpu::FragmentState {
                    module: frag,
                    entry_point: Some("fs_main"),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: hdr_fmt,
                        blend: if additive {
                            Some(wgpu::BlendState {
                                color: wgpu::BlendComponent {
                                    src_factor: wgpu::BlendFactor::One,
                                    dst_factor: wgpu::BlendFactor::One,
                                    operation: wgpu::BlendOperation::Add,
                                },
                                alpha: wgpu::BlendComponent::OVER,
                            })
                        } else {
                            None
                        },
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                    compilation_options: Default::default(),
                }),
                primitive: wgpu::PrimitiveState::default(),
                depth_stencil: None,
                multisample: wgpu::MultisampleState::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let kawase_prefilter_pipeline = mk_kawase("kawase_pre", &kawase_pre_frag, false);
        let kawase_down_pipeline = mk_kawase("kawase_down", &kawase_down_frag, false);
        let kawase_up_pipeline = mk_kawase("kawase_up", &kawase_up_frag, true);

        // 4) Composite AgX pipeline
        let composite_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("composite_bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex_entry(1, true),
                tex_entry(2, true),
                tex_entry(3, true),
                tex_entry(4, false),
                tex_entry(5, true),
                samp_entry(6, true),
                samp_entry(7, false),
                samp_entry(8, true),
            ],
        });
        let composite_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("composite_pl"),
            bind_group_layouts: &[Some(&composite_bgl)],
            immediate_size: 0,
        });
        let composite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("composite_pipeline"),
            layout: Some(&composite_pl),
            vertex: wgpu::VertexState {
                module: &fs_vert,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &comp_frag,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 5) 3D Additive Overlay pipelines (Lines + Sprites)
        let overlay_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("overlay_bgl"),
            entries: &[ubo_entry(
                0,
                wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            )],
        });
        let overlay_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("overlay_bg"),
            layout: &overlay_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: overlay_ubo.as_entire_binding(),
            }],
        });
        let overlay_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("overlay_pl"),
            bind_group_layouts: &[Some(&overlay_bgl)],
            immediate_size: 0,
        });
        let additive_blend = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let bulk_line_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("bulk_line_pipeline"),
            layout: Some(&overlay_pl),
            vertex: wgpu::VertexState {
                module: &line_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<LineVertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32,
                            offset: 12,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 16,
                            shader_location: 2,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32,
                            offset: 28,
                            shader_location: 3,
                        },
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &line_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(additive_blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sprite_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("sprite_pipeline"),
            layout: Some(&overlay_pl),
            vertex: wgpu::VertexState {
                module: &sprite_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<SpriteInstance>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32,
                            offset: 12,
                            shader_location: 1,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 16,
                            shader_location: 2,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32,
                            offset: 28,
                            shader_location: 3,
                        },
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &sprite_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(additive_blend),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // 6) iOS 26 Liquid Glass Blur + Optical Refraction pipelines
        let glass_blur_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("glass_blur_pipeline"),
            layout: Some(&kawase_pl),
            vertex: wgpu::VertexState {
                module: &fs_vert,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &glass_blur_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let ios_glass_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("ios_glass_bgl"),
            entries: &[
                ubo_entry(0, wgpu::ShaderStages::FRAGMENT),
                tex_entry(1, true),
                tex_entry(2, true),
                samp_entry(3, true),
            ],
        });
        let ios_glass_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("ios_glass_pl"),
            bind_group_layouts: &[Some(&ios_glass_bgl)],
            immediate_size: 0,
        });
        let ios_glass_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("ios_glass_pipeline"),
            layout: Some(&ios_glass_pl),
            vertex: wgpu::VertexState {
                module: &fs_vert,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &ios_glass_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: target_format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        // Start with tiny 16x16 placeholder offscreen targets (auto-sized lazily on first paint)
        let geo_disk1 = RenderTarget::new(device, "geo_disk1", 16, 16, hdr_fmt);
        let geo_disk2 = RenderTarget::new(device, "geo_disk2", 16, 16, hdr_fmt);
        let geo_lens = RenderTarget::new(device, "geo_lens", 16, 16, hdr_fmt);
        let plasma = RenderTarget::new(device, "plasma", 16, 16, hdr_fmt);
        let bloom = [
            RenderTarget::new(device, "bloom0", 8, 8, hdr_fmt),
            RenderTarget::new(device, "bloom1", 4, 4, hdr_fmt),
            RenderTarget::new(device, "bloom2", 4, 4, hdr_fmt),
        ];
        let glass_scene = RenderTarget::new(device, "glass_scene", 16, 16, target_format);
        let glass_blur_a = RenderTarget::new(device, "glass_blur_a", 8, 8, target_format);
        let glass_blur_b = RenderTarget::new(device, "glass_blur_b", 8, 8, target_format);

        let (glass_blur_bgs, ios_glass_bg) = Self::build_glass_bind_groups(
            device,
            &kawase_bgl,
            &ios_glass_bgl,
            &glass_blur_ubos,
            &glass_ubo,
            &glass_scene,
            &glass_blur_a,
            &glass_blur_b,
            &s_linear,
        );

        let (shade_bg, kawase_prefilter_bg, kawase_down_bgs, kawase_up_bgs, composite_bg) =
            Self::build_target_bind_groups(
                device,
                &shade_bgl,
                &kawase_bgl,
                &composite_bgl,
                &shade_ubo,
                &kawase_prefilter_ubo,
                &kawase_down_ubos,
                &kawase_up_ubos,
                &geo_disk1,
                &geo_disk2,
                &geo_lens,
                &plasma,
                &bloom,
                &noise_view,
                &s_linear,
                &s_nearest,
                &s_repeat,
            );

        Self {
            target_format,
            is_srgb_target: target_format.is_srgb(),
            active_ios_glass: false,
            s_linear,
            s_nearest,
            s_repeat,
            _noise_tex: noise_tex,
            noise_view,
            bake_ubo,
            shade_ubo,
            kawase_prefilter_ubo,
            kawase_down_ubos,
            kawase_up_ubos,
            overlay_ubo,
            glass_ubo,
            glass_blur_ubos,
            line_vbo,
            sprite_vbo,
            line_vert_count: 0,
            sprite_count: 0,
            bake_pipeline,
            bake_bg,
            shade_pipeline,
            shade_bgl,
            shade_bg,
            kawase_bgl,
            kawase_prefilter_pipeline,
            kawase_down_pipeline,
            kawase_up_pipeline,
            kawase_prefilter_bg,
            kawase_down_bgs,
            kawase_up_bgs,
            composite_pipeline,
            composite_bgl,
            composite_bg,
            bulk_line_pipeline,
            sprite_pipeline,
            overlay_bg,
            glass_blur_pipeline,
            ios_glass_bgl,
            ios_glass_pipeline,
            glass_scene,
            glass_blur_a,
            glass_blur_b,
            glass_blur_bgs,
            ios_glass_bg,
            geo_disk1,
            geo_disk2,
            geo_lens,
            plasma,
            bloom,
            baked_phi: f32::NAN,
            baked_radius: f32::NAN,
            baked_w: 0,
            baked_h: 0,
            baked_ssaa: false,
            last_plasma_time: -1.0,
            plasma_dirty: true,
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn build_target_bind_groups(
        device: &wgpu::Device,
        shade_bgl: &wgpu::BindGroupLayout,
        kawase_bgl: &wgpu::BindGroupLayout,
        composite_bgl: &wgpu::BindGroupLayout,
        shade_ubo: &wgpu::Buffer,
        kawase_prefilter_ubo: &wgpu::Buffer,
        kawase_down_ubos: &[wgpu::Buffer; 2],
        kawase_up_ubos: &[wgpu::Buffer; 2],
        geo_disk1: &RenderTarget,
        geo_disk2: &RenderTarget,
        geo_lens: &RenderTarget,
        plasma: &RenderTarget,
        bloom: &[RenderTarget; 3],
        noise_view: &wgpu::TextureView,
        s_linear: &wgpu::Sampler,
        s_nearest: &wgpu::Sampler,
        s_repeat: &wgpu::Sampler,
    ) -> (
        wgpu::BindGroup,
        wgpu::BindGroup,
        [wgpu::BindGroup; 2],
        [wgpu::BindGroup; 2],
        wgpu::BindGroup,
    ) {
        let shade_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shade_bg"),
            layout: shade_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: shade_ubo.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&geo_disk1.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&geo_disk2.view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(noise_view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::Sampler(s_nearest) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::Sampler(s_repeat) },
            ],
        });
        let mk_kbg = |label: &str, ubo: &wgpu::Buffer, view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: kawase_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(s_linear) },
                ],
            })
        };
        let pre_bg = mk_kbg("k_pre", kawase_prefilter_ubo, &plasma.view);
        let down_bgs = [
            mk_kbg("k_down0", &kawase_down_ubos[0], &bloom[0].view),
            mk_kbg("k_down1", &kawase_down_ubos[1], &bloom[1].view),
        ];
        let up_bgs = [
            mk_kbg("k_up0", &kawase_up_ubos[0], &bloom[2].view),
            mk_kbg("k_up1", &kawase_up_ubos[1], &bloom[1].view),
        ];
        let comp_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("composite_bg"),
            layout: composite_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: shade_ubo.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&plasma.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&bloom[0].view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::TextureView(&bloom[2].view) },
                wgpu::BindGroupEntry { binding: 4, resource: wgpu::BindingResource::TextureView(&geo_lens.view) },
                wgpu::BindGroupEntry { binding: 5, resource: wgpu::BindingResource::TextureView(noise_view) },
                wgpu::BindGroupEntry { binding: 6, resource: wgpu::BindingResource::Sampler(s_linear) },
                wgpu::BindGroupEntry { binding: 7, resource: wgpu::BindingResource::Sampler(s_nearest) },
                wgpu::BindGroupEntry { binding: 8, resource: wgpu::BindingResource::Sampler(s_repeat) },
            ],
        });
        (shade_bg, pre_bg, down_bgs, up_bgs, comp_bg)
    }

    #[allow(clippy::too_many_arguments)]
    fn build_glass_bind_groups(
        device: &wgpu::Device,
        kawase_bgl: &wgpu::BindGroupLayout,
        ios_glass_bgl: &wgpu::BindGroupLayout,
        glass_blur_ubos: &[wgpu::Buffer; 4],
        glass_ubo: &wgpu::Buffer,
        glass_scene: &RenderTarget,
        glass_blur_a: &RenderTarget,
        glass_blur_b: &RenderTarget,
        s_linear: &wgpu::Sampler,
    ) -> ([wgpu::BindGroup; 4], wgpu::BindGroup) {
        let mk = |label: &str, ubo: &wgpu::Buffer, view: &wgpu::TextureView| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some(label),
                layout: kawase_bgl,
                entries: &[
                    wgpu::BindGroupEntry { binding: 0, resource: ubo.as_entire_binding() },
                    wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(view) },
                    wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::Sampler(s_linear) },
                ],
            })
        };
        let blur_bgs = [
            mk("gblur0", &glass_blur_ubos[0], &glass_scene.view),
            mk("gblur1", &glass_blur_ubos[1], &glass_blur_a.view),
            mk("gblur2", &glass_blur_ubos[2], &glass_blur_b.view),
            mk("gblur3", &glass_blur_ubos[3], &glass_blur_a.view),
        ];
        let glass_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("ios_glass_bg"),
            layout: ios_glass_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: glass_ubo.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::TextureView(&glass_scene.view) },
                wgpu::BindGroupEntry { binding: 2, resource: wgpu::BindingResource::TextureView(&glass_blur_b.view) },
                wgpu::BindGroupEntry { binding: 3, resource: wgpu::BindingResource::Sampler(s_linear) },
            ],
        });
        (blur_bgs, glass_bg)
    }

    fn ensure_glass_size(&mut self, device: &wgpu::Device, scene_w: u32, scene_h: u32) {
        if self.glass_scene.w == scene_w && self.glass_scene.h == scene_h {
            return;
        }
        let fmt = self.target_format;
        self.glass_scene = RenderTarget::new(device, "glass_scene", scene_w, scene_h, fmt);
        let bw = (scene_w / 4).max(8);
        let bh = (scene_h / 4).max(8);
        self.glass_blur_a = RenderTarget::new(device, "glass_blur_a", bw, bh, fmt);
        self.glass_blur_b = RenderTarget::new(device, "glass_blur_b", bw, bh, fmt);
        let (bgs, gbg) = Self::build_glass_bind_groups(
            device,
            &self.kawase_bgl,
            &self.ios_glass_bgl,
            &self.glass_blur_ubos,
            &self.glass_ubo,
            &self.glass_scene,
            &self.glass_blur_a,
            &self.glass_blur_b,
            &self.s_linear,
        );
        self.glass_blur_bgs = bgs;
        self.ios_glass_bg = gbg;
    }

    pub fn release_offscreen(&mut self, device: &wgpu::Device) {
        self.ensure_size(device, 16, 16);
        self.ensure_glass_size(device, 16, 16);
    }

    fn ensure_size(&mut self, device: &wgpu::Device, plasma_w: u32, plasma_h: u32) {
        if self.plasma.w == plasma_w && self.plasma.h == plasma_h {
            return;
        }
        let hdr_fmt = wgpu::TextureFormat::Rgba16Float;
        self.geo_disk1 = RenderTarget::new(device, "geo_disk1", plasma_w, plasma_h, hdr_fmt);
        self.geo_disk2 = RenderTarget::new(device, "geo_disk2", plasma_w, plasma_h, hdr_fmt);
        self.geo_lens = RenderTarget::new(device, "geo_lens", plasma_w, plasma_h, hdr_fmt);
        self.plasma = RenderTarget::new(device, "plasma", plasma_w, plasma_h, hdr_fmt);
        let b0w = (plasma_w / 2).max(16);
        let b0h = (plasma_h / 2).max(16);
        let b1w = (b0w / 2).max(8);
        let b1h = (b0h / 2).max(8);
        let b2w = (b1w / 2).max(8);
        let b2h = (b1h / 2).max(8);
        self.bloom = [
            RenderTarget::new(device, "bloom0", b0w, b0h, hdr_fmt),
            RenderTarget::new(device, "bloom1", b1w, b1h, hdr_fmt),
            RenderTarget::new(device, "bloom2", b2w, b2h, hdr_fmt),
        ];
        let (shade_bg, pre_bg, down_bgs, up_bgs, comp_bg) = Self::build_target_bind_groups(
            device,
            &self.shade_bgl,
            &self.kawase_bgl,
            &self.composite_bgl,
            &self.shade_ubo,
            &self.kawase_prefilter_ubo,
            &self.kawase_down_ubos,
            &self.kawase_up_ubos,
            &self.geo_disk1,
            &self.geo_disk2,
            &self.geo_lens,
            &self.plasma,
            &self.bloom,
            &self.noise_view,
            &self.s_linear,
            &self.s_nearest,
            &self.s_repeat,
        );
        self.shade_bg = shade_bg;
        self.kawase_prefilter_bg = pre_bg;
        self.kawase_down_bgs = down_bgs;
        self.kawase_up_bgs = up_bgs;
        self.composite_bg = comp_bg;
        self.baked_w = 0;
        self.plasma_dirty = true;
    }
}

impl CallbackTrait for SingularityPaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        let Some(res) = callback_resources.get_mut::<SingularityGpuResources>() else {
            return Vec::new();
        };
        let f = self.frame.lock().expect("singularity frame lock");
        let w = f.rect_px[0].max(1);
        let h = f.rect_px[1].max(1);
        let css_w = (w as f32 / f.pixels_per_point.max(0.5)).max(1.0);
        let css_h = (h as f32 / f.pixels_per_point.max(0.5)).max(1.0);
        let plasma_w = ((css_w * 0.68).round() as u32).clamp(320, 960);
        let plasma_h = ((css_h * 0.68).round() as u32).clamp(180, 580);
        res.ensure_size(device, plasma_w, plasma_h);

        let aspect = w as f32 / h as f32;
        let tan_half_fov = (44.0f32.to_radians() * 0.5).tan();

        // 1) Re-bake axisymmetric Geodesic Cache ONLY on phi / radius / size / settled change
        let geo_dirty = (f.cam_phi - res.baked_phi).abs() > 1e-4
            || (f.cam_radius - res.baked_radius).abs() > 5e-4
            || plasma_w != res.baked_w
            || plasma_h != res.baked_h;

        if geo_dirty || (f.settled && !res.baked_ssaa) {
            let use_ssaa = f.settled;
            let (sin_phi, cos_phi) = f.cam_phi.sin_cos();
            let cam_pos0 = Vec3::new(0.0, f.cam_radius * cos_phi, f.cam_radius * sin_phi);
            let cam_fwd0 = (-cam_pos0).normalize();
            let cam_right0 = Vec3::X;
            let cam_up0 = cam_right0.cross(cam_fwd0).normalize();

            let bake_u = BakeUniforms {
                cam_pos0: [cam_pos0.x, cam_pos0.y, cam_pos0.z, 0.0],
                cam_right0: [cam_right0.x, cam_right0.y, cam_right0.z, 0.0],
                cam_up0: [cam_up0.x, cam_up0.y, cam_up0.z, 0.0],
                cam_forward0: [cam_fwd0.x, cam_fwd0.y, cam_fwd0.z, 0.0],
                params: [tan_half_fov, aspect, 1.0 / plasma_w as f32, 1.0 / plasma_h as f32],
                extra: [if use_ssaa { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            };
            queue.write_buffer(&res.bake_ubo, 0, bytemuck::bytes_of(&bake_u));

            let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("geodesic_bake_pass"),
                color_attachments: &[
                    Some(wgpu::RenderPassColorAttachment {
                        view: &res.geo_disk1.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &res.geo_disk2.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                    Some(wgpu::RenderPassColorAttachment {
                        view: &res.geo_lens.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    }),
                ],
                depth_stencil_attachment: None,
                ..Default::default()
            });
            rp.set_pipeline(&res.bake_pipeline);
            rp.set_bind_group(0, &res.bake_bg, &[]);
            rp.draw(0..3, 0..1);

            res.baked_phi = f.cam_phi;
            res.baked_radius = f.cam_radius;
            res.baked_w = plasma_w;
            res.baked_h = plasma_h;
            res.baked_ssaa = use_ssaa;
            res.plasma_dirty = true;
        }

        // Write shared shade/composite uniforms
        let shade_u = ShadeUniforms {
            cam_params: [f.cam_theta, f.cam_radius, tan_half_fov, aspect],
            time_energy: [f.elapsed, f.disk_speed, f.disk_energy, f.dpc_shimmer],
            accent_dark: [
                f.accent_linear[0],
                f.accent_linear[1],
                f.accent_linear[2],
                if f.is_dark { 1.0 } else { 0.0 },
            ],
            fx: [
                f.bh_strength,
                f.shockwave,
                if res.is_srgb_target { 1.0 } else { 0.0 },
                (((crate::ui::theme::R_STAGE as f32) - 1.0).max(0.0) / css_h).clamp(0.0, 0.12),
            ],
        };
        queue.write_buffer(&res.shade_ubo, 0, bytemuck::bytes_of(&shade_u));

        // 2) Decoupled 15 Hz plasma + 3-level Dual-Kawase bloom pyramid
        let should_plasma = res.plasma_dirty
            || f.interacting
            || f.mode_transitioning
            || (f.elapsed - res.last_plasma_time).abs() >= 0.066;

        if should_plasma {
            {
                let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("gargantua_plasma_pass"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &res.plasma.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&res.shade_pipeline);
                rp.set_bind_group(0, &res.shade_bg, &[]);
                rp.draw(0..3, 0..1);
            }

            // Kawase Prefilter -> bloom[0]
            let pre_u = KawaseUniforms {
                params: [0.5 / res.plasma.w as f32, 0.5 / res.plasma.h as f32, 1.0, f.cam_radius],
                cam: [aspect, tan_half_fov, 0.0, 0.0],
            };
            queue.write_buffer(&res.kawase_prefilter_ubo, 0, bytemuck::bytes_of(&pre_u));
            {
                let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kawase_prefilter"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &res.bloom[0].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&res.kawase_prefilter_pipeline);
                rp.set_bind_group(0, &res.kawase_prefilter_bg, &[]);
                rp.draw(0..3, 0..1);
            }

            // Downsample bloom[0]->[1]->[2]
            for i in 0..2 {
                let d_u = KawaseUniforms {
                    params: [0.5 / res.bloom[i].w as f32, 0.5 / res.bloom[i].h as f32, 1.0, 0.0],
                    cam: [0.0; 4],
                };
                queue.write_buffer(&res.kawase_down_ubos[i], 0, bytemuck::bytes_of(&d_u));
                let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kawase_down"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &res.bloom[i + 1].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&res.kawase_down_pipeline);
                rp.set_bind_group(0, &res.kawase_down_bgs[i], &[]);
                rp.draw(0..3, 0..1);
            }

            // Additive Upsample bloom[2]->[1]->[0]
            for (step, (src_idx, dst_idx)) in [(2usize, 1usize), (1usize, 0usize)].into_iter().enumerate() {
                let u_u = KawaseUniforms {
                    params: [
                        0.5 / res.bloom[src_idx].w as f32,
                        0.5 / res.bloom[src_idx].h as f32,
                        0.58,
                        0.0,
                    ],
                    cam: [0.0; 4],
                };
                queue.write_buffer(&res.kawase_up_ubos[step], 0, bytemuck::bytes_of(&u_u));
                let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("kawase_up"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &res.bloom[dst_idx].view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Load,
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&res.kawase_up_pipeline);
                rp.set_bind_group(0, &res.kawase_up_bgs[step], &[]);
                rp.draw(0..3, 0..1);
            }

            res.last_plasma_time = f.elapsed;
            res.plasma_dirty = false;
        }

        // 3) Upload 3D overlay buffers (5D Bulk lines + Process stars)
        let ov_u = OverlayUniforms {
            view_proj: f.view_proj,
            params: [f.elapsed, f.bulk_opacity, f.bulk_energy, f.center_clear],
            screen: [
                if f.is_dark { 1.0 } else { 0.0 },
                aspect,
                1.0 / css_w,
                1.0 / css_h,
            ],
        };
        queue.write_buffer(&res.overlay_ubo, 0, bytemuck::bytes_of(&ov_u));

        let line_n = f.line_verts.len().min(MAX_LINE_VERTS);
        if line_n > 0 {
            queue.write_buffer(
                &res.line_vbo,
                0,
                bytemuck::cast_slice(&f.line_verts[..line_n]),
            );
        }
        res.line_vert_count = line_n as u32;

        let spr_n = f.sprites.len().min(MAX_SPRITES);
        if spr_n > 0 {
            queue.write_buffer(
                &res.sprite_vbo,
                0,
                bytemuck::cast_slice(&f.sprites[..spr_n]),
            );
        }
        res.sprite_count = spr_n as u32;

        // 4) Real-Time GPU iOS 26 Liquid Glass Optical Refraction Pass (only when IosGlass material active!)
        let use_ios_glass = f.ios_glass_enabled && f.glass_lens_count > 0;
        res.active_ios_glass = use_ios_glass;
        if use_ios_glass {
            let sw = w.clamp(64, 1280);
            let sh = h.clamp(64, 760);
            res.ensure_glass_size(device, sw, sh);

            // Render complete Gargantua + 5D Bulk + Orbiting Stars into glass_scene (same target_format!)
            {
                let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ios_glass_scene_capture"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &res.glass_scene.view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&res.composite_pipeline);
                rp.set_bind_group(0, &res.composite_bg, &[]);
                rp.draw(0..3, 0..1);

                if res.line_vert_count > 0 {
                    rp.set_pipeline(&res.bulk_line_pipeline);
                    rp.set_bind_group(0, &res.overlay_bg, &[]);
                    rp.set_vertex_buffer(0, res.line_vbo.slice(..));
                    rp.draw(0..res.line_vert_count, 0..1);
                }
                if res.sprite_count > 0 {
                    rp.set_pipeline(&res.sprite_pipeline);
                    rp.set_bind_group(0, &res.overlay_bg, &[]);
                    rp.set_vertex_buffer(0, res.sprite_vbo.slice(..));
                    rp.draw(0..6, 0..res.sprite_count);
                }
            }

            // 4-Pass Progressive Kawase Blur (scene -> a -> b -> a -> b) for silky optical frost
            let bw = res.glass_blur_a.w as f32;
            let bh = res.glass_blur_a.h as f32;
            let steps = [0.75f32, 1.25, 2.25, 3.25];
            for (pass, spread) in steps.iter().enumerate() {
                let bu = KawaseUniforms {
                    params: [spread / bw, spread / bh, 1.0, 0.0],
                    cam: [0.0; 4],
                };
                queue.write_buffer(&res.glass_blur_ubos[pass], 0, bytemuck::bytes_of(&bu));
                let target_view = if pass % 2 == 0 {
                    &res.glass_blur_a.view
                } else {
                    &res.glass_blur_b.view
                };
                let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("ios_glass_blur"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: target_view,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                            store: wgpu::StoreOp::Store,
                        },
                        depth_slice: None,
                    })],
                    depth_stencil_attachment: None,
                    ..Default::default()
                });
                rp.set_pipeline(&res.glass_blur_pipeline);
                rp.set_bind_group(0, &res.glass_blur_bgs[pass], &[]);
                rp.draw(0..3, 0..1);
            }

            let stage_r = (crate::ui::theme::R_STAGE as f32 - 1.0).max(0.0);
            let glass_u = IosGlassUniforms {
                stage: [
                    css_w,
                    css_h,
                    f.glass_lens_count as f32,
                    if f.is_dark { 1.0 } else { 0.0 },
                ],
                flags: [stage_r, if res.is_srgb_target { 1.0 } else { 0.0 }, 0.0, 0.0],
                lens_rect: f.glass_lenses_rect,
                lens_meta: f.glass_lenses_meta,
            };
            queue.write_buffer(&res.glass_ubo, 0, bytemuck::bytes_of(&glass_u));
        } else if res.glass_scene.w > 16 {
            // Release offscreen refraction targets immediately when switched off IosGlass
            res.ensure_glass_size(device, 16, 16);
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(res) = callback_resources.get::<SingularityGpuResources>() else {
            return;
        };
        if res.active_ios_glass {
            // Single blit pass: Gargantua + 5D Bulk + Stars + Real-Time GPU Snell-Refracted iOS Glass Lenses!
            render_pass.set_pipeline(&res.ios_glass_pipeline);
            render_pass.set_bind_group(0, &res.ios_glass_bg, &[]);
            render_pass.draw(0..3, 0..1);
            return;
        }
        // Pass 7: Native High-DPI AgX Composite (Horizon + Photon Ring + Stars + Bloom + Shockwave)
        render_pass.set_pipeline(&res.composite_pipeline);
        render_pass.set_bind_group(0, &res.composite_bg, &[]);
        render_pass.draw(0..3, 0..1);

        // Pass 8A: 5D Bulk Lattice + Process Orbital/Infall Trails
        if res.line_vert_count > 0 {
            render_pass.set_pipeline(&res.bulk_line_pipeline);
            render_pass.set_bind_group(0, &res.overlay_bg, &[]);
            render_pass.set_vertex_buffer(0, res.line_vbo.slice(..));
            render_pass.draw(0..res.line_vert_count, 0..1);
        }

        // Pass 8B: 5D Vertex Sprites + Orbiting Process Stars
        if res.sprite_count > 0 {
            render_pass.set_pipeline(&res.sprite_pipeline);
            render_pass.set_bind_group(0, &res.overlay_bg, &[]);
            render_pass.set_vertex_buffer(0, res.sprite_vbo.slice(..));
            render_pass.draw(0..6, 0..res.sprite_count);
        }
    }
}
