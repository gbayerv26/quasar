#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::sync::Arc;

use eframe::egui_wgpu::{SurfaceConfig, WgpuConfiguration, WgpuSetup, WgpuSetupCreateNew};
use eframe::wgpu;
use egui::{IconData, ViewportBuilder};
use quasar_lib::app::QuasarApp;
use quasar_lib::governor::config::load_config;

fn load_window_icon() -> Option<Arc<IconData>> {
    let bytes = include_bytes!("../assets/icons/128x128.png");
    let img = image::load_from_memory(bytes).ok()?.into_rgba8();
    let (width, height) = img.dimensions();
    Some(Arc::new(IconData {
        rgba: img.into_raw(),
        width,
        height,
    }))
}

fn build_lean_wgpu_config() -> WgpuConfiguration {
    // Restrict to a single GPU backend on Windows (DX12 by default, overrideable via WGPU_BACKEND)
    // so Windows never loads Vulkan (amdvlk64.dll ~99 MB), OpenGL (atio6axx.dll ~62 MB), and DXC
    // (dxcompiler.dll ~21 MB) simultaneously alongside DX12.
    let mut setup = WgpuSetupCreateNew::without_display_handle();
    setup.instance_descriptor.backends =
        wgpu::Backends::from_env().unwrap_or(wgpu::Backends::DX12);
    setup.instance_descriptor.flags = if cfg!(debug_assertions) {
        wgpu::InstanceFlags::from_build_config().with_env()
    } else {
        wgpu::InstanceFlags::empty()
    };
    setup.instance_descriptor.backend_options.dx12.shader_compiler = wgpu::Dx12Compiler::Fxc;
    setup.power_preference = wgpu::PowerPreference::from_env()
        .unwrap_or(wgpu::PowerPreference::LowPower);
    setup.device_descriptor = Arc::new(|adapter| {
        let base_limits = if adapter.get_info().backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::default()
        };
        wgpu::DeviceDescriptor {
            label: Some("quasar wgpu device"),
            required_limits: wgpu::Limits {
                max_texture_dimension_2d: 4096,
                ..base_limits
            },
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }
    });

    WgpuConfiguration {
        surface: SurfaceConfig::LOW_LATENCY,
        wgpu_setup: WgpuSetup::CreateNew(setup),
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    let cli_minimized = std::env::args()
        .any(|a| a.eq_ignore_ascii_case("--minimized") || a.eq_ignore_ascii_case("--tray"));
    let wait_for_handoff = std::env::args()
        .any(|a| a.starts_with("--updated-from=") || a.eq_ignore_ascii_case("--replace"));

    // Enforce a single Quasar instance per Windows session; wake the running window if
    // launched interactively while already open (or wait briefly during updater/UAC handoff).
    let Some(single_instance) =
        quasar_lib::sys::single_instance::acquire_single_instance(wait_for_handoff, !cli_minimized)
    else {
        return Ok(());
    };

    let cfg = load_config();
    let start_hidden = cfg.start_minimized || cli_minimized;

    let mut viewport = ViewportBuilder::default()
        .with_title("Quasar — Adaptive Windows 11 Hardware Governor")
        .with_inner_size([1380.0, 860.0])
        .with_min_inner_size([960.0, 620.0])
        .with_decorations(false)
        .with_transparent(false)
        .with_resizable(true)
        .with_visible(!start_hidden);

    if let Some(icon) = load_window_icon() {
        viewport = viewport.with_icon(icon);
    }

    let options = eframe::NativeOptions {
        viewport,
        wgpu_options: build_lean_wgpu_config(),
        ..Default::default()
    };

    let mut guard = Some(single_instance);
    eframe::run_native(
        "Quasar",
        options,
        Box::new(move |cc| Ok(Box::new(QuasarApp::new(cc, start_hidden, guard.take())))),
    )
}
