//! Windows 11 Graphics, Per-App GPU Routing, and Ring-3 Live GPU Telemetry Engine.
//!
//! * Read-only system flags: HAGS (`HwSchMode`), VBS/HVCI (`EnableVirtualizationBasedSecurity` +
//!   HVCI scenario), and Windows Game Mode (`AutoGameModeEnabled`).
//! * Per-app GPU routing via Windows' official `HKCU\Software\Microsoft\DirectX\UserGpuPreferences`
//!   registry store (`0` = System Default / remove, `1` = Power Saving iGPU, `2` = High Performance dGPU).
//! * Ring-3 live GPU telemetry via DXGI (`IDXGIFactory4` / `IDXGIAdapter3` for name, vendor, and
//!   real-time VRAM usage), dynamic AMD ADL2 (`atiadlxx.dll`), and dynamic NVIDIA NVML (`nvml.dll`).

use super::types::{GpuAppPref, GpuLiveTelemetry, SystemGraphicsState};
use super::{
    from_wide, reg_bytes_to_string, reg_delete_value, reg_read_dword, reg_read_string,
    reg_set_string, wide, RegKey,
};
use std::ffi::{c_void, CStr};
use std::time::{Duration, Instant};
use windows::core::{s, w, Interface, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, IDXGIAdapter3, IDXGIFactory4, DXGI_ADAPTER_FLAG_SOFTWARE,
    DXGI_MEMORY_SEGMENT_GROUP_LOCAL, DXGI_QUERY_VIDEO_MEMORY_INFO,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_SZ};

const GRAPHICS_DRIVERS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers";
const DEVICE_GUARD_KEY: &str = r"SYSTEM\CurrentControlSet\Control\DeviceGuard";
const HVCI_KEY: &str =
    r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity";
const GAME_BAR_KEY: &str = r"Software\Microsoft\GameBar";
const USER_GPU_PREFS_KEY: &str = r"Software\Microsoft\DirectX\UserGpuPreferences";
const GLOBAL_SETTINGS_VALUE: &str = "DirectXUserGlobalSettings";

/// Parse `GpuPreference=<0|1|2>` from a semicolon-delimited DirectX user preference string,
/// e.g. `"GpuPreference=2;"` or `"SwapEffectUpgradeEnable=1;GpuPreference=1;"`.
fn parse_gpu_preference(raw: &str) -> Option<u8> {
    raw.split(';').find_map(|tok| {
        let (k, v) = tok.split_once('=')?;
        if k.trim().eq_ignore_ascii_case("GpuPreference") {
            let n = v.trim().parse::<u8>().ok()?;
            (n <= 2).then_some(n)
        } else {
            None
        }
    })
}

fn validate_exe_path(exe_path: &str) -> Result<&str, String> {
    let trimmed = exe_path.trim();
    if trimmed.is_empty() || trimmed.len() > 512 {
        return Err("Executable path must be between 1 and 512 characters".into());
    }
    if trimmed.chars().any(char::is_control) {
        return Err("Executable path contains invalid control characters".into());
    }
    if trimmed.eq_ignore_ascii_case(GLOBAL_SETTINGS_VALUE) {
        return Err("Cannot overwrite DirectXUserGlobalSettings".into());
    }
    Ok(trimmed)
}

/// Read HAGS, VBS/HVCI, Game Mode, and all per-app GPU preferences from the Windows Registry.
pub fn query_graphics_state() -> SystemGraphicsState {
    // HwSchMode: 2 = Enabled, 1 = Disabled.
    let hags_enabled = reg_read_dword(HKEY_LOCAL_MACHINE, GRAPHICS_DRIVERS_KEY, "HwSchMode")
        .and_then(|v| match v {
            2 => Some(true),
            1 => Some(false),
            _ => None,
        });

    let vbs = reg_read_dword(
        HKEY_LOCAL_MACHINE,
        DEVICE_GUARD_KEY,
        "EnableVirtualizationBasedSecurity",
    )
    .map(|v| v != 0);
    let hvci = reg_read_dword(HKEY_LOCAL_MACHINE, HVCI_KEY, "Enabled").map(|v| v != 0);
    let vbs_hvci_enabled = match (vbs, hvci) {
        (Some(true), _) | (_, Some(true)) => Some(true),
        (Some(false), _) => Some(false),
        (None, Some(false)) => Some(false),
        (None, None) => None,
    };

    let game_mode_enabled =
        reg_read_dword(HKEY_CURRENT_USER, GAME_BAR_KEY, "AutoGameModeEnabled").map(|v| v != 0);

    let mut app_preferences = Vec::new();
    if let Some(key) = RegKey::open(HKEY_CURRENT_USER, USER_GPU_PREFS_KEY) {
        for (name, ty, data) in key.values() {
            if ty != REG_SZ.0 || name.is_empty() || name.eq_ignore_ascii_case(GLOBAL_SETTINGS_VALUE)
            {
                continue;
            }
            let raw = reg_bytes_to_string(&data);
            if let Some(pref) = parse_gpu_preference(&raw) {
                app_preferences.push(GpuAppPref {
                    exe_path: name,
                    preference: pref,
                });
            }
        }
    }
    app_preferences.sort_by_key(|a| a.exe_path.to_ascii_lowercase());

    SystemGraphicsState {
        hags_enabled,
        vbs_hvci_enabled,
        game_mode_enabled,
        app_preferences,
    }
}

/// Set (or remove, when `preference == 0`) a per-app Windows 11 DirectX GPU routing preference.
/// Returns `(status_message, previous_preference)` for clean ledger undo.
pub fn set_app_gpu_preference(
    exe_path: &str,
    preference: u8,
) -> Result<(String, Option<u8>), String> {
    if preference > 2 {
        return Err(format!(
            "Invalid GPU preference {preference} (expected 0 = System Default, 1 = Power Saving, 2 = High Performance)"
        ));
    }
    let path = validate_exe_path(exe_path)?;
    let prev = reg_read_string(HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, path)
        .as_deref()
        .and_then(parse_gpu_preference);

    let label = match preference {
        0 => {
            reg_delete_value(HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, path)?;
            "System Default (entry removed)"
        }
        1 => {
            reg_set_string(HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, path, "GpuPreference=1;")?;
            "Power Saving (iGPU)"
        }
        2 => {
            reg_set_string(HKEY_CURRENT_USER, USER_GPU_PREFS_KEY, path, "GpuPreference=2;")?;
            "High Performance (dGPU)"
        }
        _ => unreachable!(),
    };

    Ok((format!("GPU preference for {path} set to {label}"), prev))
}

// ================================================================ Ring-3 Live GPU Telemetry

fn vendor_from_pci_id(vendor_id: u32) -> &'static str {
    match vendor_id {
        0x1002 => "AMD",
        0x10DE => "NVIDIA",
        0x8086 => "Intel",
        _ => "Unknown",
    }
}

/// RAII dynamic library handle (`FreeLibrary` on drop).
struct DllHandle(HMODULE);

impl DllHandle {
    fn load(name: PCWSTR) -> Option<Self> {
        // SAFETY: `name` is a valid NUL-terminated UTF-16 string.
        unsafe { LoadLibraryW(name) }.ok().map(Self)
    }

    /// Resolve an exported symbol into a typed function pointer.
    ///
    /// # Safety
    /// Caller must ensure `T` matches the exact C ABI signature of `symbol`.
    unsafe fn sym<T: Copy>(&self, symbol: PCSTR) -> Option<T> {
        let proc = GetProcAddress(self.0, symbol)?;
        Some(std::mem::transmute_copy(&proc))
    }
}

impl Drop for DllHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: exclusively owned module handle from LoadLibraryW.
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

#[derive(Default)]
struct VendorGpuMetrics {
    name: Option<String>,
    vendor: Option<&'static str>,
    util_pct: Option<f32>,
    temp_c: Option<i32>,
    vram_used_mb: Option<u64>,
    vram_total_mb: Option<u64>,
    power_w: Option<f32>,
    clock_mhz: Option<u32>,
}

// ---------------------------------------------------------------- DXGI

struct DxgiAdapter {
    name: String,
    vendor: String,
    vendor_id: u32,
    vram_total_mb: Option<u64>,
    adapter3: Option<IDXGIAdapter3>,
}

impl DxgiAdapter {
    fn discover() -> Option<Self> {
        // SAFETY: CreateDXGIFactory1 is thread-safe and returns an owned COM pointer.
        let factory: IDXGIFactory4 = unsafe { CreateDXGIFactory1() }.ok()?;
        let mut best: Option<(bool, usize, Self)> = None;

        for idx in 0..16u32 {
            // SAFETY: EnumAdapters1 returns DXGI_ERROR_NOT_FOUND past the last adapter.
            let Ok(adapter) = (unsafe { factory.EnumAdapters1(idx) }) else {
                break;
            };
            let Ok(desc) = (unsafe { adapter.GetDesc1() }) else {
                continue;
            };
            let is_software = (desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32) != 0
                || (desc.VendorId == 0x1414 && desc.DeviceId == 0x008C);
            let is_hardware = !is_software;
            let dedicated = desc.DedicatedVideoMemory;
            let vram_total_mb = (dedicated > 0).then_some((dedicated as u64) / (1024 * 1024));
            let name = from_wide(&desc.Description).trim().to_string();
            let vendor = vendor_from_pci_id(desc.VendorId).to_string();
            let adapter3 = adapter.cast::<IDXGIAdapter3>().ok();

            let candidate = Self {
                name,
                vendor,
                vendor_id: desc.VendorId,
                vram_total_mb,
                adapter3,
            };

            let replace = match &best {
                None => true,
                Some((best_hw, best_vram, _)) => (is_hardware, dedicated) > (*best_hw, *best_vram),
            };
            if replace {
                best = Some((is_hardware, dedicated, candidate));
            }
        }

        best.map(|(_, _, a)| a)
    }

    fn query_vram_used_mb(&self) -> Option<u64> {
        let adapter3 = self.adapter3.as_ref()?;
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: QueryVideoMemoryInfo on node 0 local VRAM segment is a read-only DXGI query.
        unsafe { adapter3.QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &mut info) }
            .ok()?;
        Some(info.CurrentUsage / (1024 * 1024))
    }
}

// ---------------------------------------------------------------- AMD ADL2 (`atiadlxx.dll`)

const ADL_MAX_PATH: usize = 256;
const ADL_PMLOG_MAX_SENSORS: usize = 256;
const ADL_PMLOG_CLK_GFXCLK: usize = 1;
const ADL_PMLOG_TEMPERATURE_EDGE: usize = 8;
const ADL_PMLOG_INFO_ACTIVITY_GFX: usize = 19;
const ADL_PMLOG_ASIC_POWER: usize = 23;
const ADL_PMLOG_TEMPERATURE_HOTSPOT: usize = 27;
const ADL_PMLOG_TEMPERATURE_GFX: usize = 28;
const ADL_PMLOG_GFX_POWER: usize = 30;
const ADL_PMLOG_BOARD_POWER: usize = 59;
const ADL_ODN_TEMP_EDGE: i32 = 1;

#[repr(C)]
#[derive(Clone)]
struct AdlAdapterInfo {
    size: i32,
    adapter_index: i32,
    udid: [u8; ADL_MAX_PATH],
    bus_number: i32,
    device_number: i32,
    function_number: i32,
    vendor_id: i32,
    adapter_name: [u8; ADL_MAX_PATH],
    display_name: [u8; ADL_MAX_PATH],
    present: i32,
    exist: i32,
    driver_path: [u8; ADL_MAX_PATH],
    driver_path_ext: [u8; ADL_MAX_PATH],
    pnp_string: [u8; ADL_MAX_PATH],
    os_display_index: i32,
}

impl Default for AdlAdapterInfo {
    fn default() -> Self {
        Self {
            size: std::mem::size_of::<Self>() as i32,
            adapter_index: 0,
            udid: [0; ADL_MAX_PATH],
            bus_number: 0,
            device_number: 0,
            function_number: 0,
            vendor_id: 0,
            adapter_name: [0; ADL_MAX_PATH],
            display_name: [0; ADL_MAX_PATH],
            present: 0,
            exist: 0,
            driver_path: [0; ADL_MAX_PATH],
            driver_path_ext: [0; ADL_MAX_PATH],
            pnp_string: [0; ADL_MAX_PATH],
            os_display_index: 0,
        }
    }
}

#[repr(C)]
#[derive(Copy, Clone, Default)]
struct AdlSingleSensorData {
    supported: i32,
    value: i32,
}

#[repr(C)]
struct AdlPmLogDataOutput {
    size: i32,
    sensors: [AdlSingleSensorData; ADL_PMLOG_MAX_SENSORS],
}

impl Default for AdlPmLogDataOutput {
    fn default() -> Self {
        Self {
            size: std::mem::size_of::<Self>() as i32,
            sensors: [AdlSingleSensorData::default(); ADL_PMLOG_MAX_SENSORS],
        }
    }
}

#[repr(C)]
#[derive(Default)]
struct AdlOdnPerformanceStatus {
    core_clock: i32,
    memory_clock: i32,
    dcef_clock: i32,
    gfx_clock: i32,
    uvd_clock: i32,
    vce_clock: i32,
    gpu_activity_percent: i32,
    current_core_perf_level: i32,
    current_mem_perf_level: i32,
    current_dcef_perf_level: i32,
    current_gfx_perf_level: i32,
    uvd_perf_level: i32,
    vce_perf_level: i32,
    current_bus_speed: i32,
    current_bus_lanes: i32,
    max_bus_lanes: i32,
    vddc: i32,
    vddci: i32,
}

type AdlMallocCallback = unsafe extern "system" fn(i32) -> *mut c_void;
type Adl2MainControlCreateFn =
    unsafe extern "C" fn(AdlMallocCallback, i32, *mut *mut c_void) -> i32;
type Adl2MainControlDestroyFn = unsafe extern "C" fn(*mut c_void) -> i32;
type Adl2NumAdaptersGetFn = unsafe extern "C" fn(*mut c_void, *mut i32) -> i32;
type Adl2AdapterInfoGetFn =
    unsafe extern "C" fn(*mut c_void, *mut AdlAdapterInfo, i32) -> i32;
type Adl2PmLogDataGetFn =
    unsafe extern "C" fn(*mut c_void, i32, *mut AdlPmLogDataOutput) -> i32;
type Adl2OdnPerfStatusGetFn =
    unsafe extern "C" fn(*mut c_void, i32, *mut AdlOdnPerformanceStatus) -> i32;
type Adl2OdnTempGetFn = unsafe extern "C" fn(*mut c_void, i32, i32, *mut i32) -> i32;
type Adl2DedicatedVramUsageGetFn = unsafe extern "C" fn(*mut c_void, i32, *mut i32) -> i32;

extern "C" {
    fn malloc(size: usize) -> *mut c_void;
}

unsafe extern "system" fn adl_malloc_cb(size: i32) -> *mut c_void {
    if size <= 0 {
        return std::ptr::null_mut();
    }
    // SAFETY: delegates to standard CRT malloc as required by AMD ADL SDK.
    malloc(size as usize)
}

fn c_buf_to_string(buf: &[u8]) -> String {
    let end = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
    String::from_utf8_lossy(&buf[..end]).trim().to_string()
}

struct Adl2Backend {
    ctx: *mut c_void,
    adapter_index: i32,
    adapter_name: String,
    destroy: Adl2MainControlDestroyFn,
    query_pmlog: Option<Adl2PmLogDataGetFn>,
    odn_perf: Option<Adl2OdnPerfStatusGetFn>,
    odn_temp: Option<Adl2OdnTempGetFn>,
    dedicated_vram_usage: Option<Adl2DedicatedVramUsageGetFn>,
    _dll: DllHandle,
}

impl Adl2Backend {
    fn init(preferred_name: Option<&str>) -> Option<Self> {
        let dll = DllHandle::load(w!("atiadlxx.dll"))?;
        // SAFETY: symbols match official AMD ADL2 C ABI signatures.
        let (create, destroy, num_get, info_get, query_pmlog, odn_perf, odn_temp, dedicated_vram_usage) =
            unsafe {
                (
                    dll.sym::<Adl2MainControlCreateFn>(s!("ADL2_Main_Control_Create"))?,
                    dll.sym::<Adl2MainControlDestroyFn>(s!("ADL2_Main_Control_Destroy"))?,
                    dll.sym::<Adl2NumAdaptersGetFn>(s!("ADL2_Adapter_NumberOfAdapters_Get"))?,
                    dll.sym::<Adl2AdapterInfoGetFn>(s!("ADL2_Adapter_AdapterInfo_Get"))?,
                    dll.sym::<Adl2PmLogDataGetFn>(s!("ADL2_New_QueryPMLogData_Get")),
                    dll.sym::<Adl2OdnPerfStatusGetFn>(s!("ADL2_OverdriveN_PerformanceStatus_Get")),
                    dll.sym::<Adl2OdnTempGetFn>(s!("ADL2_OverdriveN_Temperature_Get")),
                    dll.sym::<Adl2DedicatedVramUsageGetFn>(s!(
                        "ADL2_Adapter_DedicatedVRAMUsage_Get"
                    ))
                    .or_else(|| {
                        dll.sym::<Adl2DedicatedVramUsageGetFn>(s!("ADL2_Adapter_VRAMUsage_Get"))
                    }),
                )
            };
        if query_pmlog.is_none() && odn_perf.is_none() && odn_temp.is_none() {
            return None;
        }

        let mut ctx: *mut c_void = std::ptr::null_mut();
        // SAFETY: valid callback and out-pointer.
        let rc = unsafe { create(adl_malloc_cb, 1, &mut ctx) };
        if rc != 0 || ctx.is_null() {
            return None;
        }

        let mut count = 0i32;
        // SAFETY: valid ADL2 context.
        if unsafe { num_get(ctx, &mut count) } != 0 || count <= 0 || count > 256 {
            unsafe {
                let _ = destroy(ctx);
            }
            return None;
        }

        let mut infos = vec![AdlAdapterInfo::default(); count as usize];
        let byte_size = (infos.len() * std::mem::size_of::<AdlAdapterInfo>()) as i32;
        // SAFETY: `infos` holds `count` AdlAdapterInfo entries matching `byte_size`.
        if unsafe { info_get(ctx, infos.as_mut_ptr(), byte_size) } != 0 {
            unsafe {
                let _ = destroy(ctx);
            }
            return None;
        }

        // Deduplicate physical GPUs by PCI bus/device/function; prefer DXGI name match & present adapters.
        let mut seen_bdf = Vec::<(i32, i32, i32)>::new();
        let mut candidates = Vec::<(bool, bool, i32, String)>::new();
        let pref_lower = preferred_name.map(|s| s.to_ascii_lowercase());
        for info in &infos {
            // AMD ADL reports either 0x1002 (4098) or decimal 1002 on some driver branches.
            if info.vendor_id != 0x1002 && info.vendor_id != 1002 {
                continue;
            }
            let bdf = (info.bus_number, info.device_number, info.function_number);
            if seen_bdf.contains(&bdf) {
                continue;
            }
            seen_bdf.push(bdf);
            let name = c_buf_to_string(&info.adapter_name);
            let name_match = pref_lower
                .as_deref()
                .is_some_and(|p| !p.is_empty() && name.to_ascii_lowercase().contains(p));
            let active = info.present != 0 && info.exist != 0;
            candidates.push((name_match, active, info.adapter_index, name));
        }
        candidates.sort_by_key(|a| std::cmp::Reverse((a.0, a.1)));

        let mut backend = Self {
            ctx,
            adapter_index: -1,
            adapter_name: String::new(),
            destroy,
            query_pmlog,
            odn_perf,
            odn_temp,
            dedicated_vram_usage,
            _dll: dll,
        };

        for (_, _, idx, name) in candidates {
            backend.adapter_index = idx;
            backend.adapter_name = name;
            let probe = backend.sample();
            if probe.util_pct.is_some()
                || probe.temp_c.is_some()
                || probe.clock_mhz.is_some()
                || probe.power_w.is_some()
            {
                return Some(backend);
            }
        }

        // Drop cleans up ADL2 context and DLL cleanly.
        None
    }

    fn sample(&self) -> VendorGpuMetrics {
        let mut m = VendorGpuMetrics {
            name: (!self.adapter_name.is_empty()).then(|| self.adapter_name.clone()),
            vendor: Some("AMD"),
            ..Default::default()
        };

        if let Some(pmlog_fn) = self.query_pmlog {
            let mut out = AdlPmLogDataOutput::default();
            // SAFETY: valid ADL2 context, adapter index, and sized output buffer.
            if unsafe { pmlog_fn(self.ctx, self.adapter_index, &mut out) } == 0 {
                let sensor = |idx: usize| -> Option<i32> {
                    let s = out.sensors.get(idx)?;
                    (s.supported != 0).then_some(s.value)
                };
                if let Some(u) = sensor(ADL_PMLOG_INFO_ACTIVITY_GFX) {
                    m.util_pct = Some((u as f32).clamp(0.0, 100.0));
                }
                if let Some(t) = sensor(ADL_PMLOG_TEMPERATURE_EDGE)
                    .filter(|&v| v > 0 && v < 150)
                    .or_else(|| sensor(ADL_PMLOG_TEMPERATURE_HOTSPOT).filter(|&v| v > 0 && v < 150))
                    .or_else(|| sensor(ADL_PMLOG_TEMPERATURE_GFX).filter(|&v| v > 0 && v < 150))
                {
                    m.temp_c = Some(t);
                }
                if let Some(clk) = sensor(ADL_PMLOG_CLK_GFXCLK).filter(|&v| v >= 0) {
                    m.clock_mhz = Some(clk as u32);
                }
                if let Some(w) = sensor(ADL_PMLOG_ASIC_POWER)
                    .filter(|&v| v > 0)
                    .or_else(|| sensor(ADL_PMLOG_BOARD_POWER).filter(|&v| v > 0))
                    .or_else(|| sensor(ADL_PMLOG_GFX_POWER).filter(|&v| v > 0))
                {
                    m.power_w = Some(w as f32);
                }
            }
        }

        // OverdriveN fallback for older Polaris/Vega GPUs or partial sensor sets.
        if m.util_pct.is_none() || m.clock_mhz.is_none() {
            if let Some(perf_fn) = self.odn_perf {
                let mut st = AdlOdnPerformanceStatus::default();
                // SAFETY: valid ADL2 context and output struct.
                if unsafe { perf_fn(self.ctx, self.adapter_index, &mut st) } == 0 {
                    if m.util_pct.is_none() && (0..=100).contains(&st.gpu_activity_percent) {
                        m.util_pct = Some(st.gpu_activity_percent as f32);
                    }
                    if m.clock_mhz.is_none() && st.core_clock > 0 {
                        m.clock_mhz = Some((st.core_clock / 100) as u32);
                    }
                }
            }
        }
        if m.temp_c.is_none() {
            if let Some(temp_fn) = self.odn_temp {
                let mut milli_c = 0i32;
                // SAFETY: valid ADL2 context and out-pointer.
                if unsafe { temp_fn(self.ctx, self.adapter_index, ADL_ODN_TEMP_EDGE, &mut milli_c) }
                    == 0
                {
                    let c = milli_c / 1000;
                    if c > 0 && c < 150 {
                        m.temp_c = Some(c);
                    }
                }
            }
        }
        if let Some(vram_fn) = self.dedicated_vram_usage {
            let mut vram_mb = 0i32;
            // SAFETY: valid ADL2 context, adapter index, and out-pointer (returns MB).
            if unsafe { vram_fn(self.ctx, self.adapter_index, &mut vram_mb) } == 0 && vram_mb >= 0 {
                m.vram_used_mb = Some(vram_mb as u64);
            }
        }

        m
    }
}

impl Drop for Adl2Backend {
    fn drop(&mut self) {
        if !self.ctx.is_null() {
            // SAFETY: destroys our exclusively owned ADL2 context before `_dll` is freed.
            unsafe {
                let _ = (self.destroy)(self.ctx);
            }
            self.ctx = std::ptr::null_mut();
        }
    }
}

// ---------------------------------------------------------------- NVIDIA NVML (`nvml.dll`)

#[repr(C)]
#[derive(Default)]
struct NvmlUtilization {
    gpu: u32,
    memory: u32,
}

#[repr(C)]
#[derive(Default)]
struct NvmlMemory {
    total: u64,
    free: u64,
    used: u64,
}

type NvmlInitFn = unsafe extern "C" fn() -> i32;
type NvmlShutdownFn = unsafe extern "C" fn() -> i32;
type NvmlGetHandleByIndexFn = unsafe extern "C" fn(u32, *mut *mut c_void) -> i32;
type NvmlGetNameFn = unsafe extern "C" fn(*mut c_void, *mut u8, u32) -> i32;
type NvmlGetUtilFn = unsafe extern "C" fn(*mut c_void, *mut NvmlUtilization) -> i32;
type NvmlGetTempFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;
type NvmlGetMemInfoFn = unsafe extern "C" fn(*mut c_void, *mut NvmlMemory) -> i32;
type NvmlGetPowerFn = unsafe extern "C" fn(*mut c_void, *mut u32) -> i32;
type NvmlGetClockFn = unsafe extern "C" fn(*mut c_void, u32, *mut u32) -> i32;

struct NvmlBackend {
    device: *mut c_void,
    name: Option<String>,
    shutdown: NvmlShutdownFn,
    get_util: Option<NvmlGetUtilFn>,
    get_temp: Option<NvmlGetTempFn>,
    get_mem: Option<NvmlGetMemInfoFn>,
    get_power: Option<NvmlGetPowerFn>,
    get_clock: Option<NvmlGetClockFn>,
    _dll: DllHandle,
}

impl NvmlBackend {
    fn load_dll() -> Option<DllHandle> {
        if let Some(d) = DllHandle::load(w!("nvml.dll")) {
            return Some(d);
        }
        let pf = std::env::var("ProgramFiles").ok()?;
        let fallback = wide(&format!(r"{pf}\NVIDIA Corporation\NVSMI\nvml.dll"));
        DllHandle::load(PCWSTR(fallback.as_ptr()))
    }

    fn init() -> Option<Self> {
        let dll = Self::load_dll()?;
        // SAFETY: symbols match official NVIDIA NVML C ABI signatures.
        let (init_fn, shutdown, get_handle, get_name, get_util, get_temp, get_mem, get_power, get_clock) =
            unsafe {
                (
                    dll.sym::<NvmlInitFn>(s!("nvmlInit_v2"))?,
                    dll.sym::<NvmlShutdownFn>(s!("nvmlShutdown"))?,
                    dll.sym::<NvmlGetHandleByIndexFn>(s!("nvmlDeviceGetHandleByIndex_v2"))?,
                    dll.sym::<NvmlGetNameFn>(s!("nvmlDeviceGetName")),
                    dll.sym::<NvmlGetUtilFn>(s!("nvmlDeviceGetUtilizationRates")),
                    dll.sym::<NvmlGetTempFn>(s!("nvmlDeviceGetTemperature")),
                    dll.sym::<NvmlGetMemInfoFn>(s!("nvmlDeviceGetMemoryInfo")),
                    dll.sym::<NvmlGetPowerFn>(s!("nvmlDeviceGetPowerUsage")),
                    dll.sym::<NvmlGetClockFn>(s!("nvmlDeviceGetClockInfo")),
                )
            };

        if unsafe { init_fn() } != 0 {
            return None;
        }
        let mut device: *mut c_void = std::ptr::null_mut();
        if unsafe { get_handle(0, &mut device) } != 0 || device.is_null() {
            unsafe {
                let _ = shutdown();
            }
            return None;
        }

        let name = get_name.and_then(|f| {
            let mut buf = [0u8; 128];
            // SAFETY: valid device handle and 128-byte buffer.
            if unsafe { f(device, buf.as_mut_ptr(), buf.len() as u32) } == 0 {
                let s = unsafe { CStr::from_ptr(buf.as_ptr().cast()) }
                    .to_string_lossy()
                    .trim()
                    .to_string();
                (!s.is_empty()).then_some(s)
            } else {
                None
            }
        });

        Some(Self {
            device,
            name,
            shutdown,
            get_util,
            get_temp,
            get_mem,
            get_power,
            get_clock,
            _dll: dll,
        })
    }

    fn sample(&self) -> VendorGpuMetrics {
        let mut m = VendorGpuMetrics {
            name: self.name.clone(),
            vendor: Some("NVIDIA"),
            ..Default::default()
        };
        if let Some(f) = self.get_util {
            let mut u = NvmlUtilization::default();
            if unsafe { f(self.device, &mut u) } == 0 {
                m.util_pct = Some((u.gpu as f32).clamp(0.0, 100.0));
            }
        }
        if let Some(f) = self.get_temp {
            let mut t = 0u32;
            // 0 = NVML_TEMPERATURE_GPU
            if unsafe { f(self.device, 0, &mut t) } == 0 && t > 0 && t < 150 {
                m.temp_c = Some(t as i32);
            }
        }
        if let Some(f) = self.get_mem {
            let mut mem = NvmlMemory::default();
            if unsafe { f(self.device, &mut mem) } == 0 && mem.total > 0 {
                m.vram_used_mb = Some(mem.used / (1024 * 1024));
                m.vram_total_mb = Some(mem.total / (1024 * 1024));
            }
        }
        if let Some(f) = self.get_power {
            let mut mw = 0u32;
            if unsafe { f(self.device, &mut mw) } == 0 && mw > 0 {
                m.power_w = Some(mw as f32 / 1000.0);
            }
        }
        if let Some(f) = self.get_clock {
            let mut mhz = 0u32;
            // 0 = NVML_CLOCK_GRAPHICS
            if unsafe { f(self.device, 0, &mut mhz) } == 0 {
                m.clock_mhz = Some(mhz);
            }
        }
        m
    }
}

impl Drop for NvmlBackend {
    fn drop(&mut self) {
        // SAFETY: paired with successful nvmlInit_v2 before `_dll` is freed.
        unsafe {
            let _ = (self.shutdown)();
        }
    }
}

// ---------------------------------------------------------------- Stateful GpuCollector

/// Lightweight, `Send`-safe Ring-3 GPU telemetry sampler combining DXGI + AMD ADL2 / NVIDIA NVML.
pub struct GpuCollector {
    dxgi: Option<DxgiAdapter>,
    adl: Option<Adl2Backend>,
    nvml: Option<NvmlBackend>,
    last_sample: Option<(Instant, GpuLiveTelemetry)>,
}

// SAFETY: DXGI adapters are free-threaded per Microsoft DXGI docs; ADL2/NVML handles are
// exclusively owned and only mutated through `&mut self` (behind the engine Mutex).
unsafe impl Send for GpuCollector {}

impl Default for GpuCollector {
    fn default() -> Self {
        Self::new()
    }
}

impl GpuCollector {
    pub fn new() -> Self {
        let dxgi = DxgiAdapter::discover();
        let vendor_id = dxgi.as_ref().map(|d| d.vendor_id).unwrap_or(0);
        let pref_name = dxgi.as_ref().map(|d| d.name.as_str());

        let adl = if vendor_id == 0x1002 || dxgi.is_none() {
            Adl2Backend::init(pref_name)
        } else {
            None
        };
        let nvml = if vendor_id == 0x10DE || (dxgi.is_none() && adl.is_none()) {
            NvmlBackend::init()
        } else {
            None
        };

        Self {
            dxgi,
            adl,
            nvml,
            last_sample: None,
        }
    }

    /// Sample live GPU utilization, temperature, VRAM, power, and clock (<1 ms).
    pub fn sample(&mut self) -> GpuLiveTelemetry {
        let now = Instant::now();
        if let Some((t, ref cached)) = self.last_sample {
            if now.duration_since(t) < Duration::from_millis(80) {
                return cached.clone();
            }
        }

        let mut out = if let Some(ref d) = self.dxgi {
            GpuLiveTelemetry {
                name: d.name.clone(),
                vendor: d.vendor.clone(),
                vram_used_mb: d.query_vram_used_mb(),
                vram_total_mb: d.vram_total_mb,
                ..Default::default()
            }
        } else {
            GpuLiveTelemetry {
                name: "Unknown GPU".into(),
                vendor: "Unknown".into(),
                ..Default::default()
            }
        };

        let vendor_metrics = self
            .adl
            .as_ref()
            .map(Adl2Backend::sample)
            .or_else(|| self.nvml.as_ref().map(NvmlBackend::sample));

        if let Some(vm) = vendor_metrics {
            if out.name.is_empty() || out.name == "Unknown GPU" {
                if let Some(n) = vm.name {
                    out.name = n;
                }
            }
            if out.vendor.is_empty() || out.vendor == "Unknown" {
                if let Some(v) = vm.vendor {
                    out.vendor = v.into();
                }
            }
            out.util_pct = vm.util_pct;
            out.temp_c = vm.temp_c;
            out.power_w = vm.power_w;
            out.clock_mhz = vm.clock_mhz;
            // Prefer system-wide vendor VRAM usage (ADL2 / NVML) over per-process DXGI CurrentUsage.
            if vm.vram_used_mb.is_some() {
                out.vram_used_mb = vm.vram_used_mb;
            }
            if out.vram_total_mb.is_none() {
                out.vram_total_mb = vm.vram_total_mb;
            }
        }

        self.last_sample = Some((now, out.clone()));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_gpu_preference_strings() {
        assert_eq!(parse_gpu_preference("GpuPreference=2;"), Some(2));
        assert_eq!(parse_gpu_preference("GpuPreference=1;"), Some(1));
        assert_eq!(parse_gpu_preference("GpuPreference=0;"), Some(0));
        assert_eq!(
            parse_gpu_preference("SwapEffectUpgradeEnable=1;GpuPreference=2;"),
            Some(2)
        );
        assert_eq!(parse_gpu_preference("AppStatus=0;"), None);
        assert_eq!(parse_gpu_preference("GpuPreference=9;"), None);
        assert_eq!(parse_gpu_preference(""), None);
    }

    #[test]
    fn rejects_invalid_gpu_inputs() {
        assert!(set_app_gpu_preference("", 2).is_err());
        assert!(set_app_gpu_preference("C:\\app.exe", 3).is_err());
        assert!(set_app_gpu_preference("DirectXUserGlobalSettings", 2).is_err());
        assert!(set_app_gpu_preference("bad\npath.exe", 1).is_err());
    }

    #[test]
    fn live_graphics_state_query() {
        let state = query_graphics_state();
        for p in &state.app_preferences {
            assert!(!p.exe_path.is_empty());
            assert!(!p.exe_path.eq_ignore_ascii_case(GLOBAL_SETTINGS_VALUE));
            assert!(p.preference <= 2);
        }
        println!(
            "Graphics: hags={:?}, vbs_hvci={:?}, game_mode={:?}, apps={}",
            state.hags_enabled,
            state.vbs_hvci_enabled,
            state.game_mode_enabled,
            state.app_preferences.len()
        );
    }

    #[test]
    fn adl_struct_layout_and_vendor_mapping() {
        assert_eq!(std::mem::size_of::<AdlAdapterInfo>(), 1572);
        assert_eq!(vendor_from_pci_id(0x1002), "AMD");
        assert_eq!(vendor_from_pci_id(0x10DE), "NVIDIA");
        assert_eq!(vendor_from_pci_id(0x8086), "Intel");
        assert_eq!(vendor_from_pci_id(0x9999), "Unknown");
        fn assert_send<T: Send>() {}
        assert_send::<GpuCollector>();
    }

    #[test]
    fn live_ring3_gpu_telemetry() {
        let mut collector = GpuCollector::new();
        let t0 = Instant::now();
        let gpu = collector.sample();
        let elapsed = t0.elapsed();
        assert!(!gpu.name.is_empty(), "DXGI should detect active GPU name");
        assert!(
            matches!(gpu.vendor.as_str(), "AMD" | "NVIDIA" | "Intel" | "Unknown"),
            "unexpected vendor: {}",
            gpu.vendor
        );
        if let Some(u) = gpu.util_pct {
            assert!((0.0..=100.0).contains(&u), "invalid GPU util: {u}");
        }
        if let (Some(used), Some(total)) = (gpu.vram_used_mb, gpu.vram_total_mb) {
            assert!(total > 0);
            assert!(used <= total + 4096, "unexpected VRAM used={used} total={total}");
        }
        println!(
            "Live Ring-3 GPU ({elapsed:?}): name='{}' vendor={} util={:?}% temp={:?}C vram={:?}/{:?}MB power={:?}W clock={:?}MHz",
            gpu.name,
            gpu.vendor,
            gpu.util_pct,
            gpu.temp_c,
            gpu.vram_used_mb,
            gpu.vram_total_mb,
            gpu.power_w,
            gpu.clock_mhz
        );
    }
}
