//! Quasar — Architectural 3D Silicon Micro-Die Visualizer (100% pure Rust + wgpu/WGSL).
//!
//! Renders a depth-buffered offscreen 3D hardware-lithography package of the user's real CPU:
//!   1. Fiberglass PCB substrate with procedural copper/accent differential traces & Pin-1 fiducial
//!   2. Brushed titanium IHS bezel, silicon interposer cavity, CCD pedestals & metallic I/O Die
//!   3. Instanced gold-capped ceramic micro-SMD perimeter decoupling capacitors
//!   4. Live Gaussian Thermal & Load Heatmap wafer shader (up to 64 cores)
//!   5. Instanced micro-etched silicon core tiles with live elevation, L1/ALU etching & bevel glow
//!   6. Animated L3 cache ring & cross-CCD fabric pulse traces
//!   7. Pulsing white chamfered selected-core highlight reticle.

use std::collections::{BTreeMap, HashMap};
use std::f32::consts::FRAC_PI_2;
use std::sync::{Arc, Mutex};

use bytemuck::{Pod, Zeroable};
use eframe::egui_wgpu::{self, Callback, CallbackResources, CallbackTrait, ScreenDescriptor};
use eframe::wgpu;
use egui::{Pos2, Rect, Sense, Ui};
use glam::{Mat4, Vec3, Vec4};

use crate::sys::types::{CoreTelemetry, HardwareTopology, LogicalCoreInfo, TelemetrySnapshot};
use crate::ui::format::{clamp_f32, fmt_mhz, fmt_pct};
use crate::ui::theme::{parse_hex_rgb, rgb_to_f32, Tone};

const MAX_HEAT_CORES: usize = 64;
const MAX_CORES: usize = 256;
const MAX_CAPS: usize = 256;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DieCameraPreset {
    Hero,
    Top,
    Horizon,
}

impl DieCameraPreset {
    fn target(self) -> (f32, f32, f32, f32) {
        match self {
            Self::Top => (0.0, 0.14, 10.8, 0.05),
            Self::Horizon => (0.44, 1.24, 9.6, 0.18),
            Self::Hero => (0.56, 0.88, 10.4, 0.12),
        }
    }
}

#[derive(Debug, Clone)]
pub struct DieHoverHud {
    pub local_pos: Pos2,
    pub title: String,
    pub subtitle: String,
    pub load_str: String,
    pub load_tone: Tone,
    pub clock_str: String,
    pub dpc_str: String,
    pub dpc_tone: Tone,
}

#[derive(Debug, Clone)]
struct CoreSlot {
    info: LogicalCoreInfo,
    x: f32,
    z: f32,
    w: f32,
    d: f32,
    u: f32,
    v: f32,
    domain_id: u32,
}

#[derive(Debug, Clone)]
struct DomainZone {
    domain_id: u32,
    min_x: f32,
    max_x: f32,
    min_z: f32,
    max_z: f32,
    center_x: f32,
    center_z: f32,
}

#[derive(Debug, Clone)]
struct DieLayout {
    slots: Vec<CoreSlot>,
    domains: Vec<DomainZone>,
    io_die: (f32, f32, f32, f32), // x, z, w, d
    interposer_w: f32,
    interposer_d: f32,
    pkg_w: f32,
    pkg_d: f32,
    caps: Vec<(f32, f32, f32)>, // x, z, rot_y
}

fn build_die_layout(topology: Option<&HardwareTopology>) -> DieLayout {
    let cores: Vec<LogicalCoreInfo> = match topology {
        Some(t) if !t.cores.is_empty() => t.cores.clone(),
        _ => (0..16u32)
            .map(|i| LogicalCoreInfo {
                id: i,
                cpu_set_id: 256 + i,
                physical_core_index: i / 2,
                smt_sibling: i % 2 == 1,
                efficiency_class: 1,
                core_kind: "Core".into(),
                cache_domain_id: 0,
                numa_node: 0,
                parked: false,
            })
            .collect(),
    };

    let mut by_domain: BTreeMap<u32, Vec<LogicalCoreInfo>> = BTreeMap::new();
    for c in cores {
        by_domain.entry(c.cache_domain_id).or_default().push(c);
    }
    let num_domains = by_domain.len().max(1);
    let dom_cols = if num_domains <= 1 {
        1
    } else if num_domains <= 2 {
        2
    } else {
        (num_domains as f32).sqrt().ceil() as usize
    };
    let dom_rows = (num_domains + dom_cols - 1) / dom_cols;
    let domain_gap = 0.72f32;
    let pitch_x = 0.86f32;
    let pitch_z = 0.86f32;

    let mut blocks = Vec::new();
    for (dom_id, mut list) in by_domain {
        list.sort_by(|a, b| {
            let ae = u8::from(a.core_kind == "E-Core");
            let be = u8::from(b.core_kind == "E-Core");
            ae.cmp(&be)
                .then(a.physical_core_index.cmp(&b.physical_core_index))
                .then(a.id.cmp(&b.id))
        });
        let cols = (((list.len() as f32) * 1.4).sqrt().ceil() as usize).clamp(2, 8);
        let rows = (list.len() + cols - 1) / cols;
        blocks.push((
            dom_id,
            list,
            cols,
            rows,
            cols as f32 * pitch_x,
            rows as f32 * pitch_z,
        ));
    }

    let max_dom_w = blocks.iter().map(|b| b.4).fold(2.6f32, f32::max);
    let max_dom_d = blocks.iter().map(|b| b.5).fold(1.9f32, f32::max);
    let total_compute_w = dom_cols as f32 * max_dom_w + (dom_cols - 1) as f32 * domain_gap;
    let total_compute_d = dom_rows as f32 * max_dom_d + (dom_rows - 1) as f32 * domain_gap;
    let fit_scale = (6.2 / total_compute_w.max(total_compute_d).max(3.6)).min(1.0);

    let compute_w = total_compute_w * fit_scale;
    let compute_d = total_compute_d * fit_scale;

    let io_die_d = clamp_f32(compute_d * 0.28, 0.72, 1.05);
    let io_die_gap = 0.44f32;
    let shift_compute_z = -(io_die_d + io_die_gap) * 0.48;
    let io_die_z = compute_d * 0.5 + shift_compute_z + io_die_gap + io_die_d * 0.5;
    let io_die_w = (compute_w * 0.86).max(2.6);

    let interposer_w = (compute_w + 1.15).max(4.4);
    let interposer_d = (compute_d + io_die_d + io_die_gap + 1.15).max(3.8);
    let pkg_w = interposer_w + 1.95;
    let pkg_d = interposer_d + 1.95;

    let mut slots = Vec::new();
    let mut domains = Vec::new();

    for (d_idx, (dom_id, list, cols, rows, _, _)) in blocks.into_iter().enumerate() {
        let dc = d_idx % dom_cols;
        let dr = d_idx / dom_cols;
        let block_cx = (-total_compute_w * 0.5 + max_dom_w * 0.5 + dc as f32 * (max_dom_w + domain_gap)) * fit_scale;
        let block_cz = (-total_compute_d * 0.5 + max_dom_d * 0.5 + dr as f32 * (max_dom_d + domain_gap)) * fit_scale + shift_compute_z;

        let (mut min_x, mut max_x, mut min_z, mut max_z) = (f32::INFINITY, f32::NEG_INFINITY, f32::INFINITY, f32::NEG_INFINITY);
        for (idx, c) in list.into_iter().enumerate() {
            let col = idx % cols;
            let row = idx / cols;
            let lx = (col as f32 - (cols as f32 - 1.0) * 0.5) * pitch_x * fit_scale;
            let lz = (row as f32 - (rows as f32 - 1.0) * 0.5) * pitch_z * fit_scale;
            let x = block_cx + lx;
            let z = block_cz + lz;
            let is_e = c.core_kind == "E-Core";
            let w = (if is_e { 0.62 } else if c.smt_sibling { 0.66 } else { 0.72 }) * fit_scale;
            let d = (if is_e { 0.62 } else { 0.72 }) * fit_scale;

            min_x = min_x.min(x - w * 0.5);
            max_x = max_x.max(x + w * 0.5);
            min_z = min_z.min(z - d * 0.5);
            max_z = max_z.max(z + d * 0.5);

            let u = clamp_f32(x / interposer_w + 0.5, 0.04, 0.96);
            let v = clamp_f32(0.5 - z / interposer_d, 0.04, 0.96);
            slots.push(CoreSlot {
                info: c,
                x,
                z,
                w,
                d,
                u,
                v,
                domain_id: dom_id,
            });
        }
        let pad = 0.22 * fit_scale;
        domains.push(DomainZone {
            domain_id: dom_id,
            min_x: min_x - pad,
            max_x: max_x + pad,
            min_z: min_z - pad,
            max_z: max_z + pad,
            center_x: (min_x + max_x) * 0.5,
            center_z: (min_z + max_z) * 0.5,
        });
    }

    let mut caps = Vec::new();
    let margin_x = interposer_w * 0.5 + 0.52;
    let margin_z = interposer_d * 0.5 + 0.52;
    let tb_count = ((interposer_w * 2.5) as usize).max(10);
    let lr_count = ((interposer_d * 2.5) as usize).max(8);
    for i in 0..tb_count {
        let t = if tb_count > 1 { i as f32 / (tb_count - 1) as f32 } else { 0.5 };
        let x = (t - 0.5) * (interposer_w + 0.25);
        if i > 0 {
            caps.push((x, margin_z, 0.0));
        }
        caps.push((x, -margin_z, 0.0));
    }
    for i in 0..lr_count {
        let t = if lr_count > 1 { i as f32 / (lr_count - 1) as f32 } else { 0.5 };
        let z = (t - 0.5) * (interposer_d + 0.1);
        caps.push((-margin_x, z, FRAC_PI_2));
        caps.push((margin_x, z, FRAC_PI_2));
    }
    caps.truncate(MAX_CAPS);

    DieLayout {
        slots,
        domains,
        io_die: (0.0, io_die_z, io_die_w, io_die_d),
        interposer_w,
        interposer_d,
        pkg_w,
        pkg_d,
        caps,
    }
}

/* ============================================================================
   GPU Uniforms & Vertex Layouts
   ============================================================================ */

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct DieUniforms {
    view_proj: [[f32; 4]; 4],
    cam_pos: [f32; 4],
    accent_dark: [f32; 4], // xyz=accent, w=is_dark
    time_load: [f32; 4],   // x=time, y=load, z=core_count, w=is_srgb_target
    core_heat: [[f32; 4]; MAX_HEAT_CORES],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct StaticVert {
    pos: [f32; 3],
    part_type: f32, // 0=titanium bezel, 1=interposer, 2=I/O die, 3=PCB
    normal: [f32; 3],
    uv_x: f32,
    uv_y: f32,
    _pad: [f32; 3],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BoxVert {
    pos: [f32; 3],
    uv_x: f32,
    normal: [f32; 3],
    uv_y: f32,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CoreInst {
    pos_h: [f32; 4], // x, y_base, z, h
    scale_xz: [f32; 4], // w, d, rot_y (for caps), kind_flag (0=core, 1=smd_cap)
    core_data: [f32; 4], // load, dpc, kind, state
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct BusVert {
    pos: [f32; 3],
    phase: f32,
    kind: f32, // 0=L3 bus, 1=fabric, 2=selected white bracket
    _pad: [f32; 3],
}

/// Build unit box vertices (36 non-indexed vertices, bottom at y=0, top at y=1, x/z in [-0.5, 0.5]).
fn unit_box_vertices() -> Vec<BoxVert> {
    let faces: [([f32; 3], [[f32; 3]; 4], [[f32; 2]; 4]); 6] = [
        // Top (+Y)
        ([0.0, 1.0, 0.0], [[-0.5, 1.0, -0.5], [-0.5, 1.0, 0.5], [0.5, 1.0, 0.5], [0.5, 1.0, -0.5]], [[0.0, 1.0], [0.0, 0.0], [1.0, 0.0], [1.0, 1.0]]),
        // Bottom (-Y)
        ([0.0, -1.0, 0.0], [[-0.5, 0.0, 0.5], [-0.5, 0.0, -0.5], [0.5, 0.0, -0.5], [0.5, 0.0, 0.5]], [[0.0, 0.0], [0.0, 1.0], [1.0, 1.0], [1.0, 0.0]]),
        // Front (+Z)
        ([0.0, 0.0, 1.0], [[-0.5, 0.0, 0.5], [0.5, 0.0, 0.5], [0.5, 1.0, 0.5], [-0.5, 1.0, 0.5]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
        // Back (-Z)
        ([0.0, 0.0, -1.0], [[0.5, 0.0, -0.5], [-0.5, 0.0, -0.5], [-0.5, 1.0, -0.5], [0.5, 1.0, -0.5]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
        // Right (+X)
        ([1.0, 0.0, 0.0], [[0.5, 0.0, 0.5], [0.5, 0.0, -0.5], [0.5, 1.0, -0.5], [0.5, 1.0, 0.5]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
        // Left (-X)
        ([-1.0, 0.0, 0.0], [[-0.5, 0.0, -0.5], [-0.5, 0.0, 0.5], [-0.5, 1.0, 0.5], [-0.5, 1.0, -0.5]], [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]),
    ];
    let mut out = Vec::with_capacity(36);
    for (n, p, uv) in faces {
        for &i in &[0, 1, 2, 0, 2, 3] {
            out.push(BoxVert {
                pos: p[i],
                uv_x: uv[i][0],
                normal: n,
                uv_y: uv[i][1],
            });
        }
    }
    out
}

fn push_static_box(
    out: &mut Vec<StaticVert>,
    cx: f32,
    cy: f32,
    cz: f32,
    w: f32,
    h: f32,
    d: f32,
    part_type: f32,
) {
    for v in unit_box_vertices() {
        out.push(StaticVert {
            pos: [cx + v.pos[0] * w, cy + (v.pos[1] - 0.5) * h, cz + v.pos[2] * d],
            part_type,
            normal: v.normal,
            uv_x: v.uv_x,
            uv_y: v.uv_y,
            _pad: [0.0; 3],
        });
    }
}

fn push_heatmap_plane(out: &mut Vec<StaticVert>, w: f32, d: f32, y: f32) {
    let hw = w * 0.5;
    let hd = d * 0.5;
    let pts = [
        ([-hw, y,  hd], [0.0, 0.0]),
        ([ hw, y,  hd], [1.0, 0.0]),
        ([ hw, y, -hd], [1.0, 1.0]),
        ([-hw, y, -hd], [0.0, 1.0]),
    ];
    for &i in &[0, 1, 2, 0, 2, 3] {
        out.push(StaticVert {
            pos: pts[i].0,
            part_type: 4.0,
            normal: [0.0, 1.0, 0.0],
            uv_x: pts[i].1[0],
            uv_y: pts[i].1[1],
            _pad: [0.0; 3],
        });
    }
}

/* ============================================================================
   WGSL Shaders for 3D Silicon Micro-Die
   ============================================================================ */

const DIE_STATIC_WGSL: &str = r#"
struct DieUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    accent_dark: vec4<f32>,
    time_load: vec4<f32>,
    core_heat: array<vec4<f32>, 64>,
};
@group(0) @binding(0) var<uniform> u: DieUniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) part_type: f32,
    @location(2) normal: vec3<f32>,
    @location(3) uv_x: f32,
    @location(4) uv_y: f32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world_pos: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) part_type: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = u.view_proj * vec4<f32>(in.pos, 1.0);
    out.world_pos = in.pos;
    out.normal = in.normal;
    out.uv = vec2<f32>(in.uv_x, in.uv_y);
    out.part_type = in.part_type;
    return out;
}

fn thermal_ramp(h: f32, accent: vec3<f32>, is_dark: f32) -> vec3<f32> {
    let idle_obs = mix(vec3<f32>(0.08, 0.13, 0.22), vec3<f32>(0.04, 0.075, 0.145), is_dark);
    let accent_mid = mix(idle_obs, accent * 1.15, 0.88);
    let amber_hot = vec3<f32>(0.98, 0.62, 0.08);
    let crimson_peak = vec3<f32>(0.95, 0.18, 0.22);
    var c = mix(idle_obs, accent_mid, smoothstep(0.0, 0.42, h));
    c = mix(c, amber_hot, smoothstep(0.36, 0.76, h));
    c = mix(c, crimson_peak, smoothstep(0.72, 1.0, h));
    return c;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let u_accent = u.accent_dark.xyz;
    let u_is_dark = u.accent_dark.w;
    let u_time = u.time_load.x;
    let u_load = u.time_load.y;

    // Part type 4 = Gaussian thermal heatmap wafer overlay
    if (in.part_type > 3.5) {
        var heat: f32 = 0.04;
        var dpc_heat: f32 = 0.0;
        let count = i32(u.time_load.z);
        for (var i: i32 = 0; i < 64; i = i + 1) {
            if (i >= count) { break; }
            let c = u.core_heat[i];
            let d = in.uv - c.xy;
            let g = exp(-dot(d, d) * 52.0);
            heat = heat + g * (0.14 + c.z * 0.92);
            dpc_heat = dpc_heat + g * c.w;
        }
        heat = clamp(heat * 0.88 + dpc_heat * 0.35, 0.0, 1.0);
        let litho = abs(fract(in.uv * 48.0) - 0.5);
        let micro_grid = 1.0 - smoothstep(0.43, 0.48, max(litho.x, litho.y));
        let scan_wave = 0.92 + 0.08 * sin(u_time * 1.8 + (in.uv.x + in.uv.y) * 14.0);
        var col = thermal_ramp(heat, u_accent, u_is_dark) * scan_wave;
        col = col + u_accent * micro_grid * (0.08 + heat * 0.16);
        let edge = min(in.uv, 1.0 - in.uv);
        let border_fade = smoothstep(0.0, 0.06, min(edge.x, edge.y));
        let alpha = clamp((0.36 + heat * 0.54 + micro_grid * 0.08) * border_fade, 0.0, 0.92);
        return vec4<f32>(col, alpha);
    }

    let N = normalize(in.normal);
    let V = normalize(u.cam_pos.xyz - in.world_pos);

    // Part type 3 = Fiberglass PCB substrate
    if (in.part_type > 2.5) {
        let top_face = smoothstep(0.5, 0.9, N.y);
        let weave_uv = in.uv * 95.0;
        let weave = 0.5 + 0.5 * sin(weave_uv.x) * sin(weave_uv.y);
        var pcb_base = mix(vec3<f32>(0.105, 0.132, 0.178), vec3<f32>(0.048, 0.062, 0.092), u_is_dark);
        pcb_base = pcb_base * (0.93 + 0.07 * weave);

        let centered = in.uv - 0.5;
        let abs_c = abs(centered);
        let radial_zone = smoothstep(0.24, 0.34, max(abs_c.x, abs_c.y)) * smoothstep(0.49, 0.45, max(abs_c.x, abs_c.y));
        let trace_grid = abs(fract(centered * 36.0) - 0.5);
        let trace_x = 1.0 - smoothstep(0.06, 0.12, trace_grid.y);
        let trace_y = 1.0 - smoothstep(0.06, 0.12, trace_grid.x);
        let diag_traces = 1.0 - smoothstep(0.07, 0.13, abs(fract((centered.x + centered.y) * 26.0) - 0.5));
        let traces = max(max(trace_x, trace_y) * 0.7, diag_traces * 0.45) * radial_zone * top_face;

        let edge = min(in.uv, 1.0 - in.uv);
        let d_edge = min(edge.x, edge.y);
        let outer_silk = smoothstep(0.022, 0.015, d_edge) * smoothstep(0.009, 0.014, d_edge) * top_face;

        let pin_uv = in.uv - vec2<f32>(0.024, 0.024);
        let pin_tri = step(0.0, pin_uv.x) * step(0.0, pin_uv.y) * step(pin_uv.x + pin_uv.y, 0.046) * top_face;

        let L = normalize(vec3<f32>(0.55, 0.85, 0.45));
        let H = normalize(L + V);
        let ndl = max(dot(N, L), 0.0);
        let spec = pow(max(dot(N, H), 0.0), 36.0) * 0.16;
        let fresnel = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 2.8);

        let pulse = 0.72 + 0.28 * sin(u_time * (1.8 + u_load * 2.5) - length(centered) * 18.0);
        let copper_col = mix(vec3<f32>(0.52, 0.42, 0.26), u_accent * 0.85, 0.52);
        let gold_col = vec3<f32>(0.92, 0.76, 0.36);

        var col = pcb_base * (0.72 + 0.38 * ndl);
        col = col + copper_col * traces * (0.28 + 0.22 * pulse);
        col = col + gold_col * (outer_silk * 0.32 + pin_tri * 0.92);
        col = col + mix(vec3<f32>(0.65, 0.78, 0.95), u_accent, 0.5) * (spec + fresnel * 0.18);
        return vec4<f32>(col, 1.0);
    }

    // Part types 0 = titanium bezel, 1 = interposer, 2 = I/O Die
    let L1 = normalize(vec3<f32>(0.6, 0.9, 0.5));
    let L2 = normalize(vec3<f32>(-0.7, 0.5, -0.6));
    let H1 = normalize(L1 + V);
    let diff = max(dot(N, L1), 0.0) * 0.78 + max(dot(N, L2), 0.0) * 0.28;
    let brushed = 0.94 + 0.06 * sin(in.world_pos.x * 85.0 + in.world_pos.z * 12.0);
    let spec = pow(max(dot(N, H1), 0.0), 48.0);
    let fresnel = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 2.5);

    var base_col = mix(vec3<f32>(0.32, 0.36, 0.43), vec3<f32>(0.20, 0.23, 0.29), u_is_dark) * brushed;
    var metalness: f32 = 0.55;
    if (in.part_type > 0.5 && in.part_type < 1.5) {
        base_col = mix(vec3<f32>(0.08, 0.10, 0.14), vec3<f32>(0.032, 0.042, 0.065), u_is_dark);
        metalness = 0.20;
    } else if (in.part_type >= 1.5) {
        base_col = mix(vec3<f32>(0.24, 0.28, 0.36), vec3<f32>(0.14, 0.17, 0.23), u_is_dark) * brushed;
        metalness = 0.65;
    }
    var col = base_col * (0.46 + 0.62 * diff);
    col = col + vec3<f32>(0.88, 0.94, 1.0) * spec * metalness * 0.72;
    col = col + mix(vec3<f32>(0.7, 0.8, 0.95), u_accent, 0.45) * fresnel * (0.16 + 0.18 * metalness);
    return vec4<f32>(col, 1.0);
}
"#;

const DIE_INST_WGSL: &str = r#"
struct DieUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    accent_dark: vec4<f32>,
    time_load: vec4<f32>,
    core_heat: array<vec4<f32>, 64>,
};
@group(0) @binding(0) var<uniform> u: DieUniforms;

struct BoxIn {
    @location(0) pos: vec3<f32>,
    @location(1) uv_x: f32,
    @location(2) normal: vec3<f32>,
    @location(3) uv_y: f32,
};

struct InstIn {
    @location(4) pos_h: vec4<f32>,
    @location(5) scale_xz: vec4<f32>,
    @location(6) core_data: vec4<f32>,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) local_pos: vec3<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) normal: vec3<f32>,
    @location(3) view_dir: vec3<f32>,
    @location(4) core_data: vec4<f32>,
    @location(5) is_cap: f32,
};

@vertex
fn vs_main(v: BoxIn, inst: InstIn) -> VsOut {
    let rot = inst.scale_xz.z;
    let sr = sin(rot);
    let cr = cos(rot);
    let sx = v.pos.x * inst.scale_xz.x;
    let sy = v.pos.y * inst.pos_h.w;
    let sz = v.pos.z * inst.scale_xz.y;
    let rx = sx * cr - sz * sr;
    let rz = sx * sr + sz * cr;
    let wp = vec3<f32>(inst.pos_h.x + rx, inst.pos_h.y + sy, inst.pos_h.z + rz);
    let nx = v.normal.x * cr - v.normal.z * sr;
    let nz = v.normal.x * sr + v.normal.z * cr;

    var out: VsOut;
    out.clip = u.view_proj * vec4<f32>(wp, 1.0);
    out.local_pos = v.pos;
    out.uv = vec2<f32>(v.uv_x, v.uv_y);
    out.normal = normalize(vec3<f32>(nx, v.normal.y, nz));
    out.view_dir = normalize(u.cam_pos.xyz - wp);
    out.core_data = inst.core_data;
    out.is_cap = inst.scale_xz.w;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    let N = normalize(in.normal);
    let V = normalize(in.view_dir);

    // Gold-capped ceramic SMD decoupling capacitor
    if (in.is_cap > 0.5) {
        let L = normalize(vec3<f32>(0.55, 0.9, 0.45));
        let H = normalize(L + V);
        let is_gold = smoothstep(0.25, 0.30, abs(in.local_pos.x));
        let base = mix(vec3<f32>(0.29, 0.22, 0.16), vec3<f32>(0.92, 0.74, 0.32), is_gold);
        let diff = 0.45 + 0.62 * max(dot(N, L), 0.0);
        let spec = pow(max(dot(N, H), 0.0), mix(18.0, 56.0, is_gold)) * mix(0.15, 0.85, is_gold);
        return vec4<f32>(base * diff + vec3<f32>(1.0, 0.94, 0.76) * spec, 1.0);
    }

    // Micro-etched Silicon Core Tile
    let load = in.core_data.x;
    let dpc = in.core_data.y;
    let kind = in.core_data.z;
    let state = in.core_data.w;
    let u_accent = u.accent_dark.xyz;
    let u_is_dark = u.accent_dark.w;
    let u_time = u.time_load.x;

    let L = normalize(vec3<f32>(0.55, 0.92, 0.45));
    let H = normalize(L + V);
    let top_mask = smoothstep(0.6, 0.95, N.y);
    let diff = 0.45 + 0.58 * max(dot(N, L), 0.0);
    let spec = pow(max(dot(N, H), 0.0), 42.0);
    let fresnel = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 2.2);

    var kind_accent = u_accent;
    if (kind > 2.5) {
        kind_accent = vec3<f32>(0.35, 0.42, 0.52);
    } else if (kind > 1.5) {
        kind_accent = mix(u_accent, vec3<f32>(0.60, 0.72, 0.88), 0.35);
    } else if (kind > 0.5) {
        kind_accent = vec3<f32>(0.20, 0.83, 0.60);
    }

    var active_col = mix(kind_accent, vec3<f32>(1.0, 0.66, 0.12), smoothstep(0.45, 0.80, load));
    active_col = mix(active_col, vec3<f32>(0.95, 0.22, 0.28), smoothstep(0.76, 1.0, load));
    if (dpc > 0.55) { active_col = mix(active_col, vec3<f32>(0.95, 0.22, 0.28), 0.65); }

    let silicon_dark = mix(vec3<f32>(0.11, 0.145, 0.205), vec3<f32>(0.055, 0.075, 0.115), u_is_dark);
    let edge = min(in.uv, 1.0 - in.uv);
    let d_edge = min(edge.x, edge.y);
    let bevel_glow = (1.0 - smoothstep(0.035, 0.095, d_edge)) * top_mask;

    let l1_split = (1.0 - smoothstep(0.012, 0.025, abs(in.uv.y - 0.34))) * step(0.1, in.uv.x) * step(in.uv.x, 0.9);
    let alu_grid = (1.0 - smoothstep(0.012, 0.024, abs(fract(in.uv.x * 4.0) - 0.5))) * step(0.38, in.uv.y) * step(in.uv.y, 0.88);
    let etching = max(l1_split, alu_grid * 0.7) * top_mask;

    let inner_pad = smoothstep(0.11, 0.22, d_edge) * top_mask;
    let load_fill = (0.14 + load * 0.78) * select(1.0, 0.32, kind > 2.5);

    var col = mix(silicon_dark, active_col * 0.72, inner_pad * load_fill) * diff;
    var border_boost = 0.42 + load * 0.75;
    var border_col = active_col;
    if (state > 1.5) {
        border_col = vec3<f32>(1.0, 0.99, 0.97);
        border_boost = 1.45 + 0.2 * sin(u_time * 5.0);
    } else if (state > 0.5) {
        border_col = mix(active_col, vec3<f32>(1.0), 0.55);
        border_boost = 1.15;
    }

    col = col + border_col * bevel_glow * border_boost;
    col = col + active_col * etching * (0.24 + load * 0.45);
    col = col + vec3<f32>(0.92, 0.96, 1.0) * spec * 0.38;
    col = col + border_col * fresnel * (0.22 + (1.0 - top_mask) * (0.35 + load * 0.45));
    return vec4<f32>(col, 1.0);
}
"#;

const DIE_BUS_WGSL: &str = r#"
struct DieUniforms {
    view_proj: mat4x4<f32>,
    cam_pos: vec4<f32>,
    accent_dark: vec4<f32>,
    time_load: vec4<f32>,
    core_heat: array<vec4<f32>, 64>,
};
@group(0) @binding(0) var<uniform> u: DieUniforms;

struct VsIn {
    @location(0) pos: vec3<f32>,
    @location(1) phase: f32,
    @location(2) kind: f32,
};

struct VsOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) phase: f32,
    @location(1) kind: f32,
};

@vertex
fn vs_main(in: VsIn) -> VsOut {
    var out: VsOut;
    out.clip = u.view_proj * vec4<f32>(in.pos, 1.0);
    out.phase = in.phase;
    out.kind = in.kind;
    return out;
}

@fragment
fn fs_main(in: VsOut) -> @location(0) vec4<f32> {
    if (in.kind > 1.5) {
        return vec4<f32>(1.0, 1.0, 1.0, 0.95);
    }
    let speed = 1.6 + u.time_load.y * 4.2;
    let pulse = pow(0.5 + 0.5 * sin(in.phase * 12.566 - u.time_load.x * speed), 6.0);
    let base_col = mix(u.accent_dark.xyz, vec3<f32>(0.96, 0.78, 0.34), step(0.5, in.kind) * 0.45);
    let col = base_col * (0.48 + pulse * (0.95 + u.time_load.y * 0.65));
    let alpha = clamp((0.28 + pulse * (0.56 + u.time_load.y * 0.22)) * mix(0.88, 1.0, u.accent_dark.w), 0.2, 0.95);
    return vec4<f32>(col * alpha, alpha);
}
"#;

const DIE_BLIT_WGSL: &str = r#"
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

@group(0) @binding(0) var t_scene: texture_2d<f32>;
@group(0) @binding(1) var s_lin: sampler;

@fragment
fn fs_main(@location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let c = textureSampleLevel(t_scene, s_lin, uv, 0.0);
    // Subtle ACES Filmic rolloff matching Three.js ACESFilmicToneMapping
    let a = c.rgb * 1.12;
    let mapped = clamp((a * (2.51 * a + 0.03)) / (a * (2.43 * a + 0.59) + 0.14), vec3<f32>(0.0), vec3<f32>(1.0));
    // Soft anti-aliased rounded viewport clip (matching 16px Obsidian glass card)
    let p_box = abs(uv - 0.5) - vec2<f32>(0.472, 0.464);
    let dist = length(max(p_box, vec2<f32>(0.0))) + min(max(p_box.x, p_box.y), 0.0) - 0.024;
    let aa = max(fwidth(dist), 0.0025);
    let mask = 1.0 - smoothstep(-aa, aa, dist);
    return vec4<f32>(mapped, c.a * mask);
}
"#;

/* ============================================================================
   CPU State & Analytical Ray-AABB Core Picking
   ============================================================================ */

pub struct SiliconDieState {
    pub camera_preset: DieCameraPreset,
    pub auto_orbit: bool,
    pub paused: bool,
    pub hover_hud: Option<DieHoverHud>,

    cam_cur: (f32, f32, f32, f32),
    cam_tgt: (f32, f32, f32, f32),
    is_dragging: bool,
    elapsed: f32,
    last_frame_time: f64,

    layout: DieLayout,
    layout_core_count: usize,
    usage_smooth: Vec<f32>,
    hovered_idx: Option<usize>,

    gpu_frame: Arc<Mutex<DieGpuFrame>>,
}

struct DieGpuFrame {
    rect_px: [u32; 2],
    uniforms: DieUniforms,
    static_verts: Vec<StaticVert>,
    heatmap_verts: Vec<StaticVert>,
    instances: Vec<CoreInst>,
    bus_verts: Vec<BusVert>,
}

impl Default for SiliconDieState {
    fn default() -> Self {
        let init = DieCameraPreset::Hero.target();
        let layout = build_die_layout(None);
        let usage_smooth = vec![8.0; layout.slots.len()];
        Self {
            camera_preset: DieCameraPreset::Hero,
            auto_orbit: true,
            paused: false,
            hover_hud: None,
            cam_cur: init,
            cam_tgt: init,
            is_dragging: false,
            elapsed: 0.0,
            last_frame_time: 0.0,
            layout_core_count: 0,
            layout,
            usage_smooth,
            hovered_idx: None,
            gpu_frame: Arc::new(Mutex::new(DieGpuFrame {
                rect_px: [640, 420],
                uniforms: DieUniforms::zeroed(),
                static_verts: Vec::new(),
                heatmap_verts: Vec::new(),
                instances: Vec::new(),
                bus_verts: Vec::new(),
            })),
        }
    }
}

impl SiliconDieState {
    pub fn apply_preset(&mut self, preset: DieCameraPreset) {
        self.camera_preset = preset;
        self.cam_tgt = preset.target();
    }

    pub fn reset_camera(&mut self) {
        self.camera_preset = DieCameraPreset::Hero;
        self.cam_tgt = DieCameraPreset::Hero.target();
    }

    pub fn show(
        &mut self,
        ui: &mut Ui,
        rect: Rect,
        topology: Option<&HardwareTopology>,
        snap: Option<&TelemetrySnapshot>,
        selected_core_id: Option<u32>,
        accent_hex: &str,
        is_dark: bool,
    ) -> Option<u32> {
        // Rebuild layout when real topology arrives
        let topo_len = topology.map(|t| t.cores.len()).unwrap_or(0);
        if topo_len > 0 && topo_len != self.layout_core_count {
            self.layout = build_die_layout(topology);
            self.layout_core_count = topo_len;
            self.usage_smooth = vec![8.0; self.layout.slots.len()];
        }

        let now = ui.input(|i| i.time);
        let dt = if self.last_frame_time > 0.0 {
            ((now - self.last_frame_time) as f32).clamp(0.001, 0.08)
        } else {
            0.016
        };
        self.last_frame_time = now;
        if !self.paused {
            self.elapsed += dt;
        }

        let resp = ui.interact(rect, ui.scope_id().with("silicon_die_stage"), Sense::click_and_drag());
        if resp.dragged() {
            let d = resp.drag_delta();
            self.is_dragging = true;
            self.cam_tgt.0 -= d.x * 0.0075;
            self.cam_tgt.1 = (self.cam_tgt.1 - d.y * 0.0065).clamp(0.14, 1.38);
        } else {
            self.is_dragging = false;
        }
        if resp.hovered() {
            let scroll = ui.input(|i| i.smooth_scroll_delta.y);
            if scroll.abs() > 0.1 {
                self.cam_tgt.2 = (self.cam_tgt.2 - scroll * 0.012).clamp(4.4, 15.5);
            }
        }

        let cam_damp = 1.0 - (-dt * 7.2).exp();
        if self.auto_orbit && !self.is_dragging && !self.paused {
            self.cam_tgt.0 += dt * 0.14;
        }
        self.cam_cur.0 += (self.cam_tgt.0 - self.cam_cur.0) * cam_damp;
        self.cam_cur.1 += (self.cam_tgt.1 - self.cam_cur.1) * cam_damp;
        self.cam_cur.2 += (self.cam_tgt.2 - self.cam_cur.2) * cam_damp;
        self.cam_cur.3 += (self.cam_tgt.3 - self.cam_cur.3) * cam_damp;

        let aspect = (rect.width() / rect.height().max(1.0)).max(0.1);
        let (sin_phi, cos_phi) = self.cam_cur.1.sin_cos();
        let (sin_th, cos_th) = self.cam_cur.0.sin_cos();
        let cam_pos = Vec3::new(
            self.cam_cur.2 * sin_phi * sin_th,
            self.cam_cur.3 + self.cam_cur.2 * cos_phi,
            self.cam_cur.2 * sin_phi * cos_th,
        );
        let view = Mat4::look_at_rh(cam_pos, Vec3::new(0.0, self.cam_cur.3, 0.0), Vec3::Y);
        let proj = Mat4::perspective_rh(40.0f32.to_radians(), aspect, 0.1, 80.0);
        let view_proj = proj * view;
        let inv_vp = view_proj.inverse();

        // Lookup core telemetry
        let mut core_map: HashMap<u32, &CoreTelemetry> = HashMap::new();
        if let Some(s) = snap {
            for c in &s.cores {
                core_map.insert(c.id, c);
            }
        }

        // Smooth usage + compute tile heights
        let damp = 1.0 - (-dt * 8.0).exp();
        let mut tile_heights = Vec::with_capacity(self.layout.slots.len());
        for (i, slot) in self.layout.slots.iter().enumerate() {
            let ct = core_map.get(&slot.info.id).copied();
            let tgt = if slot.info.parked {
                2.0
            } else {
                ct.map(|c| c.usage_pct).unwrap_or(8.0)
            };
            self.usage_smooth[i] += (tgt - self.usage_smooth[i]) * damp;
            let load_norm = (self.usage_smooth[i] / 100.0).clamp(0.0, 1.0);
            let is_sel = selected_core_id == Some(slot.info.id);
            let is_hov = self.hovered_idx == Some(i);
            let h = (if slot.info.parked {
                0.055
            } else {
                0.065 + load_norm * 0.175
            }) + if is_sel {
                0.025
            } else if is_hov {
                0.015
            } else {
                0.0
            };
            tile_heights.push(h);
        }

        // Analytical Ray-AABB hit-test against core tiles
        let mut clicked_core = None;
        if let Some(ptr) = resp.hover_pos() {
            if !self.is_dragging {
                let local = ptr - rect.min;
                let ndc_x = (local.x / rect.width().max(1.0)) * 2.0 - 1.0;
                let ndc_y = 1.0 - (local.y / rect.height().max(1.0)) * 2.0;
                let near_w = inv_vp * Vec4::new(ndc_x, ndc_y, 0.0, 1.0);
                let far_w = inv_vp * Vec4::new(ndc_x, ndc_y, 1.0, 1.0);
                let ray_o = near_w.truncate() / near_w.w;
                let ray_d = ((far_w.truncate() / far_w.w) - ray_o).normalize();

                let mut best: Option<(usize, f32)> = None;
                for (i, slot) in self.layout.slots.iter().enumerate() {
                    let bmin = Vec3::new(slot.x - slot.w * 0.5, 0.026, slot.z - slot.d * 0.5);
                    let bmax = Vec3::new(
                        slot.x + slot.w * 0.5,
                        0.026 + tile_heights[i],
                        slot.z + slot.d * 0.5,
                    );
                    if let Some(t) = ray_aabb(ray_o, ray_d, bmin, bmax) {
                        if best.map(|(_, bt)| t < bt).unwrap_or(true) {
                            best = Some((i, t));
                        }
                    }
                }
                if let Some((idx, _)) = best {
                    self.hovered_idx = Some(idx);
                    let slot = &self.layout.slots[idx];
                    let ct = core_map.get(&slot.info.id).copied();
                    let usage = ct.map(|c| c.usage_pct).unwrap_or(0.0);
                    let dpc = ct.map(|c| c.dpc_pct).unwrap_or(0.0);
                    let mhz = ct.map(|c| c.current_mhz).unwrap_or(0);
                    self.hover_hud = Some(DieHoverHud {
                        local_pos: Pos2::new(local.x, local.y),
                        title: format!("Logical Core #{} · {}", slot.info.id, slot.info.core_kind),
                        subtitle: format!(
                            "Cache Domain {}{}{}",
                            slot.domain_id,
                            if slot.info.smt_sibling { " · SMT" } else { "" },
                            if slot.info.parked { " · Parked" } else { "" }
                        ),
                        load_str: fmt_pct(usage, 0),
                        load_tone: if usage >= 85.0 {
                            Tone::Danger
                        } else if usage >= 65.0 {
                            Tone::Warn
                        } else {
                            Tone::Accent
                        },
                        clock_str: if mhz > 0 { fmt_mhz(mhz) } else { "—".into() },
                        dpc_str: fmt_pct(dpc, 1),
                        dpc_tone: if dpc >= 4.0 {
                            Tone::Danger
                        } else if dpc >= 2.0 {
                            Tone::Warn
                        } else {
                            Tone::Ok
                        },
                    });
                    if resp.clicked() {
                        clicked_core = Some(slot.info.id);
                    }
                } else {
                    self.hovered_idx = None;
                    self.hover_hud = None;
                }
            } else {
                self.hovered_idx = None;
                self.hover_hud = None;
            }
        } else {
            self.hovered_idx = None;
            self.hover_hud = None;
        }

        // Build geometry lists
        let mut static_verts = Vec::with_capacity(600);
        // PCB substrate (part_type 3)
        push_static_box(
            &mut static_verts,
            0.0,
            -0.14,
            0.0,
            self.layout.pkg_w,
            0.22,
            self.layout.pkg_d,
            3.0,
        );
        // Recessed interposer floor (part_type 1)
        push_static_box(
            &mut static_verts,
            0.0,
            -0.015,
            0.0,
            self.layout.interposer_w,
            0.03,
            self.layout.interposer_d,
            1.0,
        );
        // 4 brushed titanium IHS bezel rails (part_type 0)
        let rail_w = 0.24;
        let rail_h = 0.13;
        let hiw = self.layout.interposer_w * 0.5;
        let hid = self.layout.interposer_d * 0.5;
        let ry = rail_h * 0.5 - 0.03;
        push_static_box(&mut static_verts, 0.0, ry, -hid - rail_w * 0.5, self.layout.interposer_w + rail_w * 2.0, rail_h, rail_w, 0.0);
        push_static_box(&mut static_verts, 0.0, ry,  hid + rail_w * 0.5, self.layout.interposer_w + rail_w * 2.0, rail_h, rail_w, 0.0);
        push_static_box(&mut static_verts, -hiw - rail_w * 0.5, ry, 0.0, rail_w, rail_h, self.layout.interposer_d, 0.0);
        push_static_box(&mut static_verts,  hiw + rail_w * 0.5, ry, 0.0, rail_w, rail_h, self.layout.interposer_d, 0.0);
        // I/O Die metallic block (part_type 2)
        let (iox, ioz, iow, iod) = self.layout.io_die;
        push_static_box(&mut static_verts, iox, 0.045, ioz, iow, 0.09, iod, 2.0);
        // CCD pedestals (part_type 1)
        for dom in &self.layout.domains {
            push_static_box(
                &mut static_verts,
                dom.center_x,
                0.008,
                dom.center_z,
                dom.max_x - dom.min_x + 0.08,
                0.022,
                dom.max_z - dom.min_z + 0.08,
                1.0,
            );
        }

        let mut heatmap_verts = Vec::with_capacity(6);
        push_heatmap_plane(
            &mut heatmap_verts,
            self.layout.interposer_w - 0.04,
            self.layout.interposer_d - 0.04,
            0.024,
        );

        // Instances: SMD caps + Core Tiles
        let mut instances = Vec::with_capacity(self.layout.caps.len() + self.layout.slots.len());
        for &(cx, cz, rot_y) in &self.layout.caps {
            instances.push(CoreInst {
                pos_h: [cx, -0.032, cz, 0.075],
                scale_xz: [0.22, 0.11, rot_y, 1.0],
                core_data: [0.0; 4],
            });
        }

        let mut core_heat = [[0.0f32; 4]; MAX_HEAT_CORES];
        let heat_stride = (self.layout.slots.len() / MAX_HEAT_CORES).max(1);
        let mut heat_count = 0usize;
        let mut sel_slot: Option<(&CoreSlot, f32)> = None;

        for (i, slot) in self.layout.slots.iter().enumerate() {
            let ct = core_map.get(&slot.info.id).copied();
            let load_norm = (self.usage_smooth[i] / 100.0).clamp(0.0, 1.0);
            let dpc_norm = (ct.map(|c| c.dpc_pct).unwrap_or(0.0) / 6.0).clamp(0.0, 1.0);
            let kind_code = if slot.info.parked {
                3.0
            } else if slot.info.core_kind == "E-Core" {
                1.0
            } else if slot.info.smt_sibling {
                2.0
            } else {
                0.0
            };
            let is_sel = selected_core_id == Some(slot.info.id);
            let is_hov = self.hovered_idx == Some(i);
            let state_code = if is_sel { 2.0 } else if is_hov { 1.0 } else { 0.0 };
            if is_sel {
                sel_slot = Some((slot, tile_heights[i]));
            }
            instances.push(CoreInst {
                pos_h: [slot.x, 0.026, slot.z, tile_heights[i]],
                scale_xz: [slot.w, slot.d, 0.0, 0.0],
                core_data: [load_norm, dpc_norm, kind_code, state_code],
            });
            if i % heat_stride == 0 && heat_count < MAX_HEAT_CORES {
                core_heat[heat_count] = [slot.u, slot.v, load_norm, dpc_norm];
                heat_count += 1;
            }
        }

        // L3 Cache Bus & Cross-CCD Fabric pulse lines + Selected core corner bracket reticle
        let mut bus_verts = Vec::with_capacity(256);
        let mut push_seg = |a: [f32; 3], b: [f32; 3], pa: f32, pb: f32, kind: f32| {
            bus_verts.push(BusVert { pos: a, phase: pa, kind, _pad: [0.0; 3] });
            bus_verts.push(BusVert { pos: b, phase: pb, kind, _pad: [0.0; 3] });
        };
        let y_bus = 0.032;
        for dom in &self.layout.domains {
            push_seg([dom.min_x, y_bus, dom.min_z], [dom.max_x, y_bus, dom.min_z], 0.0, 0.25, 0.0);
            push_seg([dom.max_x, y_bus, dom.min_z], [dom.max_x, y_bus, dom.max_z], 0.25, 0.50, 0.0);
            push_seg([dom.max_x, y_bus, dom.max_z], [dom.min_x, y_bus, dom.max_z], 0.50, 0.75, 0.0);
            push_seg([dom.min_x, y_bus, dom.max_z], [dom.min_x, y_bus, dom.min_z], 0.75, 1.00, 0.0);
            let z_end = ioz - iod * 0.5;
            push_seg([dom.center_x - 0.14, y_bus, dom.max_z], [dom.center_x - 0.14, y_bus, z_end], 0.0, 1.0, 1.0);
            push_seg([dom.center_x + 0.14, y_bus, dom.max_z], [dom.center_x + 0.14, y_bus, z_end], 0.2, 1.2, 1.0);
        }
        for w in self.layout.domains.windows(2) {
            push_seg([w[0].center_x, y_bus, w[0].center_z], [w[1].center_x, y_bus, w[1].center_z], 0.0, 1.0, 1.0);
        }
        for slot in &self.layout.slots {
            if let Some(dom) = self.layout.domains.iter().find(|d| d.domain_id == slot.domain_id) {
                push_seg([slot.x, y_bus, slot.z], [slot.x, y_bus, dom.center_z], 0.0, 0.5, 0.0);
            }
        }
        if let Some((s, sh)) = sel_slot {
            let pulse = 1.0 + 0.035 * (self.elapsed * 4.5).sin();
            let by = 0.032 + sh + 0.018;
            let bx = 0.58 * s.w * pulse;
            let bz = 0.58 * s.d * pulse;
            let cx = 0.22 * s.w * pulse;
            let cz = 0.22 * s.d * pulse;
            let x = s.x;
            let z = s.z;
            push_seg([x - bx, by, z - bz], [x - bx + cx, by, z - bz], 0.0, 0.0, 2.0);
            push_seg([x - bx, by, z - bz], [x - bx, by, z - bz + cz], 0.0, 0.0, 2.0);
            push_seg([x + bx, by, z - bz], [x + bx - cx, by, z - bz], 0.0, 0.0, 2.0);
            push_seg([x + bx, by, z - bz], [x + bx, by, z - bz + cz], 0.0, 0.0, 2.0);
            push_seg([x + bx, by, z + bz], [x + bx - cx, by, z + bz], 0.0, 0.0, 2.0);
            push_seg([x + bx, by, z + bz], [x + bx, by, z + bz - cz], 0.0, 0.0, 2.0);
            push_seg([x - bx, by, z + bz], [x - bx + cx, by, z + bz], 0.0, 0.0, 2.0);
            push_seg([x - bx, by, z + bz], [x - bx, by, z + bz - cz], 0.0, 0.0, 2.0);
        }

        let accent_f = rgb_to_f32(parse_hex_rgb(accent_hex));
        let total_load = snap.map(|s| (s.total_cpu_pct / 100.0).clamp(0.0, 1.0)).unwrap_or(0.14);
        let ppp = ui.ctx().pixels_per_point().min(1.5);
        let px_w = (rect.width() * ppp).round().max(1.0) as u32;
        let px_h = (rect.height() * ppp).round().max(1.0) as u32;

        {
            let mut g = self.gpu_frame.lock().expect("die frame lock");
            g.rect_px = [px_w, px_h];
            g.uniforms = DieUniforms {
                view_proj: view_proj.to_cols_array_2d(),
                cam_pos: [cam_pos.x, cam_pos.y, cam_pos.z, 1.0],
                accent_dark: [accent_f[0], accent_f[1], accent_f[2], if is_dark { 1.0 } else { 0.0 }],
                time_load: [self.elapsed, total_load, heat_count as f32, 0.0],
                core_heat,
            };
            g.static_verts = static_verts;
            g.heatmap_verts = heatmap_verts;
            g.instances = instances;
            g.bus_verts = bus_verts;
        }

        ui.painter().add(Callback::new_paint_callback(
            rect,
            SiliconDiePaintCallback {
                frame: Arc::clone(&self.gpu_frame),
            },
        ));

        if !self.paused {
            let on_battery = snap.map(|s| !s.power.on_ac_power).unwrap_or(false);
            let delay = if self.is_dragging { 16 } else if on_battery { 50 } else { 33 };
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(delay));
        }

        clicked_core
    }
}

fn ray_aabb(ro: Vec3, rd: Vec3, bmin: Vec3, bmax: Vec3) -> Option<f32> {
    let mut tmin = 0.0f32;
    let mut tmax = 1e6f32;
    for i in 0..3 {
        let d = rd[i];
        if d.abs() < 1e-6 {
            if ro[i] < bmin[i] || ro[i] > bmax[i] {
                return None;
            }
        } else {
            let inv = 1.0 / d;
            let mut t1 = (bmin[i] - ro[i]) * inv;
            let mut t2 = (bmax[i] - ro[i]) * inv;
            if t1 > t2 {
                std::mem::swap(&mut t1, &mut t2);
            }
            tmin = tmin.max(t1);
            tmax = tmax.min(t2);
            if tmin > tmax {
                return None;
            }
        }
    }
    Some(tmin)
}

/* ============================================================================
   wgpu Depth-Buffered Offscreen Renderer + Blit Callback
   ============================================================================ */

struct SiliconDiePaintCallback {
    frame: Arc<Mutex<DieGpuFrame>>,
}

pub struct SiliconDieGpuResources {
    ubo: wgpu::Buffer,
    unit_box_vbo: wgpu::Buffer,
    static_vbo: wgpu::Buffer,
    heatmap_vbo: wgpu::Buffer,
    inst_vbo: wgpu::Buffer,
    bus_vbo: wgpu::Buffer,

    ubo_bg: wgpu::BindGroup,
    static_pipeline: wgpu::RenderPipeline,
    heatmap_pipeline: wgpu::RenderPipeline,
    inst_pipeline: wgpu::RenderPipeline,
    bus_pipeline: wgpu::RenderPipeline,

    blit_bgl: wgpu::BindGroupLayout,
    blit_pipeline: wgpu::RenderPipeline,
    blit_bg: wgpu::BindGroup,
    sampler: wgpu::Sampler,

    _color_tex: wgpu::Texture,
    color_view: wgpu::TextureView,
    _depth_tex: wgpu::Texture,
    depth_view: wgpu::TextureView,
    rt_w: u32,
    rt_h: u32,
}

struct SiliconDieTargetFormat(wgpu::TextureFormat);

impl SiliconDieGpuResources {
    /// Register only the surface format at startup; pipelines & render targets compile lazily
    /// on the first frame HardwareLab is actually opened (0 MB RAM/VRAM until needed).
    pub fn init(render_state: &egui_wgpu::RenderState) {
        render_state
            .renderer
            .write()
            .callback_resources
            .insert(SiliconDieTargetFormat(render_state.target_format));
    }

    pub fn release_offscreen(&mut self, device: &wgpu::Device) {
        self.ensure_size(device, 16, 16);
    }

    fn create_targets(device: &wgpu::Device, w: u32, h: u32) -> (wgpu::Texture, wgpu::TextureView, wgpu::Texture, wgpu::TextureView) {
        let color_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("die_color"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_tex.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_tex = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("die_depth"),
            size: wgpu::Extent3d { width: w.max(1), height: h.max(1), depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth32Float,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let depth_view = depth_tex.create_view(&wgpu::TextureViewDescriptor::default());
        (color_tex, color_view, depth_tex, depth_view)
    }

    fn new(device: &wgpu::Device, queue: &wgpu::Queue, target_format: wgpu::TextureFormat) -> Self {
        let ubo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("die_ubo"),
            size: std::mem::size_of::<DieUniforms>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let unit_verts = unit_box_vertices();
        let unit_box_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("die_unit_box"),
            size: (unit_verts.len() * std::mem::size_of::<BoxVert>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        queue.write_buffer(&unit_box_vbo, 0, bytemuck::cast_slice(&unit_verts));

        let static_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("die_static_vbo"),
            size: (4096 * std::mem::size_of::<StaticVert>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let heatmap_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("die_heatmap_vbo"),
            size: (12 * std::mem::size_of::<StaticVert>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let inst_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("die_inst_vbo"),
            size: ((MAX_CORES + MAX_CAPS) * std::mem::size_of::<CoreInst>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bus_vbo = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("die_bus_vbo"),
            size: (2048 * std::mem::size_of::<BusVert>()) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let ubo_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("die_ubo_bgl"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let ubo_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("die_ubo_bg"),
            layout: &ubo_bgl,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: ubo.as_entire_binding(),
            }],
        });
        let die_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("die_pl"),
            bind_group_layouts: &[Some(&ubo_bgl)],
            immediate_size: 0,
        });

        let static_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("die_static"),
            source: wgpu::ShaderSource::Wgsl(DIE_STATIC_WGSL.into()),
        });
        let inst_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("die_inst"),
            source: wgpu::ShaderSource::Wgsl(DIE_INST_WGSL.into()),
        });
        let bus_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("die_bus"),
            source: wgpu::ShaderSource::Wgsl(DIE_BUS_WGSL.into()),
        });
        let blit_mod = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("die_blit"),
            source: wgpu::ShaderSource::Wgsl(DIE_BLIT_WGSL.into()),
        });

        let off_fmt = wgpu::TextureFormat::Rgba8Unorm;
        let depth_rw = wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };
        let depth_ro = wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth32Float,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::LessEqual),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        };

        let static_layout = wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<StaticVert>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &[
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 12, shader_location: 1 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 16, shader_location: 2 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 28, shader_location: 3 },
                wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 32, shader_location: 4 },
            ],
        };

        let static_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("die_static_pl"),
            layout: Some(&die_pl),
            vertex: wgpu::VertexState {
                module: &static_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(static_layout.clone())],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &static_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: off_fmt,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_rw.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let heatmap_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("die_heatmap_pl"),
            layout: Some(&die_pl),
            vertex: wgpu::VertexState {
                module: &static_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(static_layout)],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &static_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: off_fmt,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_ro.clone()),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let inst_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("die_inst_pl"),
            layout: Some(&die_pl),
            vertex: wgpu::VertexState {
                module: &inst_mod,
                entry_point: Some("vs_main"),
                buffers: &[
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<BoxVert>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &[
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 12, shader_location: 1 },
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 16, shader_location: 2 },
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 28, shader_location: 3 },
                        ],
                    }),
                    Some(wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<CoreInst>() as u64,
                        step_mode: wgpu::VertexStepMode::Instance,
                        attributes: &[
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 0, shader_location: 4 },
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 16, shader_location: 5 },
                            wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x4, offset: 32, shader_location: 6 },
                        ],
                    }),
                ],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &inst_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: off_fmt,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_rw),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let bus_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("die_bus_pl"),
            layout: Some(&die_pl),
            vertex: wgpu::VertexState {
                module: &bus_mod,
                entry_point: Some("vs_main"),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<BusVert>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32x3, offset: 0, shader_location: 0 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 12, shader_location: 1 },
                        wgpu::VertexAttribute { format: wgpu::VertexFormat::Float32, offset: 16, shader_location: 2 },
                    ],
                })],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &bus_mod,
                entry_point: Some("fs_main"),
                targets: &[Some(wgpu::ColorTargetState {
                    format: off_fmt,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::One,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent::OVER,
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
                compilation_options: Default::default(),
            }),
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::LineList,
                ..Default::default()
            },
            depth_stencil: Some(depth_ro),
            multisample: wgpu::MultisampleState::default(),
            multiview_mask: None,
            cache: None,
        });

        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("die_sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let blit_bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("die_blit_bgl"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let blit_pl = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("die_blit_pl"),
            bind_group_layouts: &[Some(&blit_bgl)],
            immediate_size: 0,
        });
        let blit_pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("die_blit_pipeline"),
            layout: Some(&blit_pl),
            vertex: wgpu::VertexState {
                module: &blit_mod,
                entry_point: Some("vs_main"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &blit_mod,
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

        let (color_tex, color_view, depth_tex, depth_view) = Self::create_targets(device, 640, 420);
        let blit_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("die_blit_bg"),
            layout: &blit_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&color_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
            ],
        });

        Self {
            ubo,
            unit_box_vbo,
            static_vbo,
            heatmap_vbo,
            inst_vbo,
            bus_vbo,
            ubo_bg,
            static_pipeline,
            heatmap_pipeline,
            inst_pipeline,
            bus_pipeline,
            blit_bgl,
            blit_pipeline,
            blit_bg,
            sampler,
            _color_tex: color_tex,
            color_view,
            _depth_tex: depth_tex,
            depth_view,
            rt_w: 640,
            rt_h: 420,
        }
    }

    fn ensure_size(&mut self, device: &wgpu::Device, w: u32, h: u32) {
        if self.rt_w == w && self.rt_h == h {
            return;
        }
        let (ct, cv, dt, dv) = Self::create_targets(device, w, h);
        self._color_tex = ct;
        self.color_view = cv;
        self._depth_tex = dt;
        self.depth_view = dv;
        self.rt_w = w;
        self.rt_h = h;
        self.blit_bg = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("die_blit_bg"),
            layout: &self.blit_bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: wgpu::BindingResource::TextureView(&self.color_view) },
                wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&self.sampler) },
            ],
        });
    }
}

impl CallbackTrait for SiliconDiePaintCallback {
    fn prepare(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        _screen_descriptor: &ScreenDescriptor,
        egui_encoder: &mut wgpu::CommandEncoder,
        callback_resources: &mut CallbackResources,
    ) -> Vec<wgpu::CommandBuffer> {
        if !callback_resources.contains::<SiliconDieGpuResources>() {
            let Some(fmt) = callback_resources
                .get::<SiliconDieTargetFormat>()
                .map(|f| f.0)
            else {
                return Vec::new();
            };
            let res = SiliconDieGpuResources::new(device, queue, fmt);
            callback_resources.insert(res);
        }
        let Some(res) = callback_resources.get_mut::<SiliconDieGpuResources>() else {
            return Vec::new();
        };
        let f = self.frame.lock().expect("die frame lock");
        let w = f.rect_px[0].clamp(64, 1920);
        let h = f.rect_px[1].clamp(64, 1200);
        res.ensure_size(device, w, h);

        queue.write_buffer(&res.ubo, 0, bytemuck::bytes_of(&f.uniforms));
        let st_n = f.static_verts.len().min(4096);
        if st_n > 0 {
            queue.write_buffer(&res.static_vbo, 0, bytemuck::cast_slice(&f.static_verts[..st_n]));
        }
        let hm_n = f.heatmap_verts.len().min(12);
        if hm_n > 0 {
            queue.write_buffer(&res.heatmap_vbo, 0, bytemuck::cast_slice(&f.heatmap_verts[..hm_n]));
        }
        let inst_n = f.instances.len().min(MAX_CORES + MAX_CAPS);
        if inst_n > 0 {
            queue.write_buffer(&res.inst_vbo, 0, bytemuck::cast_slice(&f.instances[..inst_n]));
        }
        let bus_n = f.bus_verts.len().min(2048);
        if bus_n > 0 {
            queue.write_buffer(&res.bus_vbo, 0, bytemuck::cast_slice(&f.bus_verts[..bus_n]));
        }

        let mut rp = egui_encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("silicon_die_offscreen"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &res.color_view,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
                depth_slice: None,
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &res.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });

        if st_n > 0 {
            rp.set_pipeline(&res.static_pipeline);
            rp.set_bind_group(0, &res.ubo_bg, &[]);
            rp.set_vertex_buffer(0, res.static_vbo.slice(..));
            rp.draw(0..st_n as u32, 0..1);
        }
        if hm_n > 0 {
            rp.set_pipeline(&res.heatmap_pipeline);
            rp.set_bind_group(0, &res.ubo_bg, &[]);
            rp.set_vertex_buffer(0, res.heatmap_vbo.slice(..));
            rp.draw(0..hm_n as u32, 0..1);
        }
        if inst_n > 0 {
            rp.set_pipeline(&res.inst_pipeline);
            rp.set_bind_group(0, &res.ubo_bg, &[]);
            rp.set_vertex_buffer(0, res.unit_box_vbo.slice(..));
            rp.set_vertex_buffer(1, res.inst_vbo.slice(..));
            rp.draw(0..36, 0..inst_n as u32);
        }
        if bus_n > 0 {
            rp.set_pipeline(&res.bus_pipeline);
            rp.set_bind_group(0, &res.ubo_bg, &[]);
            rp.set_vertex_buffer(0, res.bus_vbo.slice(..));
            rp.draw(0..bus_n as u32, 0..1);
        }

        Vec::new()
    }

    fn paint(
        &self,
        _info: egui::PaintCallbackInfo,
        render_pass: &mut wgpu::RenderPass<'static>,
        callback_resources: &CallbackResources,
    ) {
        let Some(res) = callback_resources.get::<SiliconDieGpuResources>() else {
            return;
        };
        render_pass.set_pipeline(&res.blit_pipeline);
        render_pass.set_bind_group(0, &res.blit_bg, &[]);
        render_pass.draw(0..3, 0..1);
    }
}
