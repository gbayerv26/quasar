//! Windows 11 PowerProf, Power Overlays, hardware EPP (`PERFEPP`), and cross-thread Keep-Awake.

use super::types::{PowerPlanInfo, PowerTelemetry};
use super::{from_wide, wide};
use std::ffi::c_void;
use std::sync::{Mutex, OnceLock};
use windows::core::{s, w, GUID, PWSTR};
use windows::Win32::Foundation::{CloseHandle, LocalFree, ERROR_NO_MORE_ITEMS, HANDLE, HLOCAL, HMODULE};
use windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress, LoadLibraryW};
use windows::Win32::System::Power::{
    GetSystemPowerStatus, PowerClearRequest, PowerCreateRequest, PowerEnumerate, PowerGetActiveScheme,
    PowerReadACValueIndex, PowerReadDCValueIndex, PowerReadFriendlyName, PowerSetActiveScheme, PowerSetRequest,
    PowerWriteACValueIndex, PowerWriteDCValueIndex, PowerRequestDisplayRequired, PowerRequestSystemRequired,
    SetThreadExecutionState, ACCESS_SCHEME, ES_CONTINUOUS, ES_DISPLAY_REQUIRED, ES_SYSTEM_REQUIRED,
    SYSTEM_POWER_STATUS,
};
use windows::Win32::System::Threading::{
    POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0,
};

// Processor power settings subgroup & hardware EPP (PERFEPP).
const GUID_SUB_PROCESSOR: GUID = GUID::from_u128(0x54533251_82be_4824_96c1_47b60b740d00);
const GUID_PERFEPP: GUID = GUID::from_u128(0x36687f9e_e3a5_4dbf_b1dc_15eb381c6863);

// Windows 11 Power Overlay scheme GUIDs.
const OVERLAY_EFFICIENCY: GUID = GUID::from_u128(0x961cc777_2547_4f9d_8174_7d86181b8a7a);
const OVERLAY_BALANCED_DEFAULT: GUID = GUID::from_u128(0x00000000_0000_0000_0000_000000000000);
const OVERLAY_BALANCED_SCHEME: GUID = GUID::from_u128(0x381b4222_f694_41f0_9685_ff5bb260df2e);
const OVERLAY_PERFORMANCE: GUID = GUID::from_u128(0xded574b5_45a0_4f42_8737_46345c09c238);

type FnGetOverlay = unsafe extern "system" fn(*mut GUID) -> u32;
type FnSetOverlay = unsafe extern "system" fn(*const GUID) -> u32;

struct OverlayFns {
    get_effective: Option<FnGetOverlay>,
    set_active: Option<FnSetOverlay>,
}

fn overlay_fns() -> &'static OverlayFns {
    static FNS: OnceLock<OverlayFns> = OnceLock::new();
    FNS.get_or_init(|| {
        // SAFETY: powrprof.dll is already loaded into our process; runtime symbol lookup.
        unsafe {
            let hmod: HMODULE = GetModuleHandleW(w!("powrprof.dll"))
                .or_else(|_| LoadLibraryW(w!("powrprof.dll")))
                .unwrap_or_default();
            if hmod.is_invalid() {
                return OverlayFns { get_effective: None, set_active: None };
            }
            let get_effective = GetProcAddress(hmod, s!("PowerGetEffectiveOverlayScheme"))
                .map(|f| std::mem::transmute::<_, FnGetOverlay>(f));
            let set_active = GetProcAddress(hmod, s!("PowerSetActiveOverlayScheme"))
                .map(|f| std::mem::transmute::<_, FnSetOverlay>(f));
            OverlayFns { get_effective, set_active }
        }
    })
}

fn format_guid(g: &GUID) -> String {
    format!(
        "{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

fn parse_guid(s: &str) -> Result<GUID, String> {
    let hex: String = s.trim().trim_matches(|c| c == '{' || c == '}').replace('-', "");
    if hex.len() != 32 {
        return Err(format!("Invalid GUID '{s}'"));
    }
    let val = u128::from_str_radix(&hex, 16).map_err(|_| format!("Invalid GUID '{s}'"))?;
    Ok(GUID::from_u128(val))
}

fn active_scheme_guid() -> Option<GUID> {
    let mut ptr: *mut GUID = std::ptr::null_mut();
    // SAFETY: PowerGetActiveScheme allocates a GUID via LocalAlloc; we free it immediately.
    let rc = unsafe { PowerGetActiveScheme(None, &mut ptr) };
    if rc.is_err() || ptr.is_null() {
        return None;
    }
    let guid = unsafe { *ptr };
    unsafe {
        let _ = LocalFree(HLOCAL(ptr.cast()));
    }
    Some(guid)
}

fn read_scheme_name(guid: &GUID) -> String {
    let mut size = 0u32;
    // SAFETY: size probe.
    let _ = unsafe { PowerReadFriendlyName(None, Some(guid), None, None, None, &mut size) };
    if !(2..=4096).contains(&size) {
        return format_guid(guid);
    }
    let mut bytes = vec![0u8; size as usize];
    // SAFETY: buffer is `size` bytes.
    let rc = unsafe { PowerReadFriendlyName(None, Some(guid), None, None, Some(bytes.as_mut_ptr()), &mut size) };
    if rc.is_err() {
        return format_guid(guid);
    }
    let u16s: Vec<u16> = bytes[..size as usize]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
        .collect();
    let name = from_wide(&u16s).trim().to_string();
    if name.is_empty() { format_guid(guid) } else { name }
}

fn read_active_overlay() -> String {
    let Some(get_fn) = overlay_fns().get_effective else {
        return "unknown".into();
    };
    let mut g = GUID::zeroed();
    // SAFETY: valid out-pointer.
    let rc = unsafe { get_fn(&mut g) };
    if rc != 0 {
        return "unknown".into();
    }
    if g == OVERLAY_EFFICIENCY {
        "efficiency".into()
    } else if g == OVERLAY_PERFORMANCE {
        "performance".into()
    } else if g == OVERLAY_BALANCED_DEFAULT || g == OVERLAY_BALANCED_SCHEME {
        "balanced".into()
    } else {
        "unknown".into()
    }
}

fn read_epp(scheme: &GUID) -> (Option<u32>, Option<u32>) {
    let mut ac = 0u32;
    let mut dc = 0u32;
    // SAFETY: valid GUID pointers and u32 out pointers.
    let ac_ok = unsafe {
        PowerReadACValueIndex(None, Some(scheme), Some(&GUID_SUB_PROCESSOR), Some(&GUID_PERFEPP), &mut ac)
    }
    .is_ok();
    let dc_ok = unsafe {
        PowerReadDCValueIndex(None, Some(scheme), Some(&GUID_SUB_PROCESSOR), Some(&GUID_PERFEPP), &mut dc)
    } == 0;
    (ac_ok.then_some(ac.min(100)), dc_ok.then_some(dc.min(100)))
}

pub fn query_power_telemetry(idle_seconds: u64, keep_awake_active: bool) -> PowerTelemetry {
    let mut sps = SYSTEM_POWER_STATUS::default();
    let (mut on_ac, mut battery_pct, mut battery_saver) = (true, None, false);
    // SAFETY: plain Win32 struct query.
    if unsafe { GetSystemPowerStatus(&mut sps) }.is_ok() {
        on_ac = sps.ACLineStatus != 0;
        let has_battery = sps.BatteryFlag != 128 && sps.BatteryFlag != 255;
        if has_battery && sps.BatteryLifePercent <= 100 {
            battery_pct = Some(sps.BatteryLifePercent);
        }
        battery_saver = sps.SystemStatusFlag != 0;
    }

    let scheme = active_scheme_guid();
    let (active_scheme_guid, active_scheme_name, epp_ac, epp_dc) = match scheme {
        Some(g) => {
            let (ac, dc) = read_epp(&g);
            (format_guid(&g), read_scheme_name(&g), ac, dc)
        }
        None => (String::new(), "Unknown".into(), None, None),
    };

    PowerTelemetry {
        on_ac_power: on_ac,
        battery_pct,
        battery_saver,
        active_scheme_guid,
        active_scheme_name,
        active_overlay: read_active_overlay(),
        epp_ac,
        epp_dc,
        idle_seconds,
        keep_awake_active,
    }
}

pub fn list_power_plans() -> Vec<PowerPlanInfo> {
    let active = active_scheme_guid();
    let mut plans = Vec::new();
    for idx in 0..64u32 {
        let mut g = GUID::zeroed();
        let mut sz = std::mem::size_of::<GUID>() as u32;
        // SAFETY: buffer is size_of::<GUID>() bytes.
        let rc = unsafe {
            PowerEnumerate(None, None, None, ACCESS_SCHEME, idx, Some((&mut g as *mut GUID).cast()), &mut sz)
        };
        if rc == ERROR_NO_MORE_ITEMS {
            break;
        }
        if rc.is_err() {
            break;
        }
        plans.push(PowerPlanInfo {
            guid: format_guid(&g),
            name: read_scheme_name(&g),
            is_active: active == Some(g),
        });
    }
    plans
}

pub fn set_power_scheme(guid: &str) -> Result<String, String> {
    let g = parse_guid(guid)?;
    // SAFETY: valid GUID pointer.
    let rc = unsafe { PowerSetActiveScheme(None, Some(&g)) };
    if rc.is_err() {
        return Err(format!("PowerSetActiveScheme({guid}) failed (Win32 error {})", rc.0));
    }
    Ok(format!("Active power plan -> {}", read_scheme_name(&g)))
}

pub fn set_power_overlay(overlay: &str) -> Result<String, String> {
    let Some(set_fn) = overlay_fns().set_active else {
        return Err("Windows Power Overlay API (PowerSetActiveOverlayScheme) is unavailable on this OS build".into());
    };
    let (primary, fallback) = match overlay {
        "efficiency" => (OVERLAY_EFFICIENCY, None),
        "balanced" => (OVERLAY_BALANCED_DEFAULT, Some(OVERLAY_BALANCED_SCHEME)),
        "performance" => (OVERLAY_PERFORMANCE, None),
        other => return Err(format!("Unknown power overlay '{other}' (expected efficiency|balanced|performance)")),
    };
    // SAFETY: valid GUID pointer.
    let mut rc = unsafe { set_fn(&primary) };
    if rc != 0 {
        if let Some(fb) = fallback {
            rc = unsafe { set_fn(&fb) };
        }
    }
    if rc != 0 {
        return Err(format!(
            "PowerSetActiveOverlayScheme({overlay}) failed (Win32 error {rc}; overlays require the Balanced power plan)"
        ));
    }
    Ok(format!("Windows 11 power overlay -> {overlay}"))
}

// PCI Express Link State Power Management (ASPM) & USB Selective Suspend GUIDs.
const GUID_SUB_PCIEXPRESS: GUID = GUID::from_u128(0x501a4d13_42af_4429_9fd1_a8218c268e20);
const GUID_PCIEXPRESS_ASPM: GUID = GUID::from_u128(0xee12f906_d277_404b_b6da_e5fa1a576df5);
const GUID_SUB_USB: GUID = GUID::from_u128(0x2a737441_1930_4402_8d77_b2bebba308a3);
const GUID_USB_SELECTIVE_SUSPEND: GUID = GUID::from_u128(0x48e6b7a6_50f5_4782_a5d4_53bb8f07e226);

fn read_power_index_pair(sub: &GUID, setting: &GUID) -> (Option<u32>, Option<u32>) {
    let Some(scheme) = active_scheme_guid() else {
        return (None, None);
    };
    let (mut ac, mut dc) = (0u32, 0u32);
    // SAFETY: valid GUID pointers and out-buffers.
    let ac_ok = unsafe { PowerReadACValueIndex(None, Some(&scheme), Some(sub), Some(setting), &mut ac) }
        .is_ok();
    let dc_ok = unsafe { PowerReadDCValueIndex(None, Some(&scheme), Some(sub), Some(setting), &mut dc) } == 0;
    (ac_ok.then_some(ac), dc_ok.then_some(dc))
}

fn write_power_index(sub: &GUID, setting: &GUID, val: u32, on_ac: bool, label: &str) -> Result<String, String> {
    let scheme = active_scheme_guid().ok_or_else(|| "Could not determine active power scheme".to_string())?;
    let rc = if on_ac {
        // SAFETY: valid GUID pointers.
        unsafe { PowerWriteACValueIndex(None, &scheme, Some(sub), Some(setting), val) }.0
    } else {
        unsafe { PowerWriteDCValueIndex(None, &scheme, Some(sub), Some(setting), val) }
    };
    if rc != 0 {
        return Err(format!("Writing {label} failed (Win32 error {rc})"));
    }
    // Re-apply active scheme so the kernel picks up the new index immediately.
    // SAFETY: valid GUID pointer.
    let _ = unsafe { PowerSetActiveScheme(None, Some(&scheme)) };
    Ok(format!("{label} ({}) -> {val}", if on_ac { "AC" } else { "DC" }))
}

/// Read PCIe Link State Power Management (ASPM) `(ac, dc)` where `0 = Off`, `1 = Moderate`, `2 = Maximum`.
pub fn get_pcie_aspm() -> (Option<u32>, Option<u32>) {
    let (ac, dc) = read_power_index_pair(&GUID_SUB_PCIEXPRESS, &GUID_PCIEXPRESS_ASPM);
    (ac.map(|v| v.min(2)), dc.map(|v| v.min(2)))
}

/// Set PCIe ASPM (`0 = Off`, `1 = Moderate`, `2 = Maximum`).
pub fn set_pcie_aspm(mode: u32, on_ac: bool) -> Result<String, String> {
    let m = mode.min(2);
    let mode_lbl = match m {
        0 => "Off (Lowest Latency)",
        1 => "Moderate Power Savings",
        _ => "Maximum Power Savings",
    };
    write_power_index(&GUID_SUB_PCIEXPRESS, &GUID_PCIEXPRESS_ASPM, m, on_ac, "PCIe ASPM")?;
    Ok(format!(
        "PCIe Link State Power Management ({}) -> {mode_lbl}",
        if on_ac { "AC" } else { "DC" }
    ))
}

/// Read USB Selective Suspend `(ac, dc)` where `true = Enabled`, `false = Disabled`.
pub fn get_usb_selective_suspend() -> (Option<bool>, Option<bool>) {
    let (ac, dc) = read_power_index_pair(&GUID_SUB_USB, &GUID_USB_SELECTIVE_SUSPEND);
    (ac.map(|v| v != 0), dc.map(|v| v != 0))
}

/// Set USB Selective Suspend (`false = Disabled / Lowest HID latency`, `true = Enabled`).
pub fn set_usb_selective_suspend(enabled: bool, on_ac: bool) -> Result<String, String> {
    write_power_index(
        &GUID_SUB_USB,
        &GUID_USB_SELECTIVE_SUSPEND,
        if enabled { 1 } else { 0 },
        on_ac,
        "USB Selective Suspend",
    )?;
    Ok(format!(
        "USB Selective Suspend ({}) -> {}",
        if on_ac { "AC" } else { "DC" },
        if enabled { "Enabled" } else { "Disabled" }
    ))
}

pub fn set_epp_value(value: u32, on_ac: bool) -> Result<String, String> {
    let val = value.min(100);
    let scheme = active_scheme_guid().ok_or_else(|| "Could not determine active power scheme".to_string())?;
    let rc = if on_ac {
        // SAFETY: valid GUID pointers.
        unsafe {
            PowerWriteACValueIndex(None, &scheme, Some(&GUID_SUB_PROCESSOR), Some(&GUID_PERFEPP), val)
        }
        .0
    } else {
        // SAFETY: valid GUID pointers.
        unsafe { PowerWriteDCValueIndex(None, &scheme, Some(&GUID_SUB_PROCESSOR), Some(&GUID_PERFEPP), val) }
    };
    if rc != 0 {
        return Err(format!(
            "PowerWrite{}ValueIndex(PERFEPP={val}) failed (Win32 error {rc})",
            if on_ac { "AC" } else { "DC" }
        ));
    }
    // Re-activate the scheme so the kernel processor power manager applies the new EPP immediately.
    // SAFETY: valid GUID pointer.
    let _ = unsafe { PowerSetActiveScheme(None, Some(&scheme)) };
    Ok(format!("Hardware EPP ({}) -> {val}%", if on_ac { "AC" } else { "DC" }))
}

// ------------------------------------------------------------------ cross-thread Keep-Awake

struct PowerRequestGuard(isize);

impl PowerRequestGuard {
    #[inline]
    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }
}

impl Drop for PowerRequestGuard {
    fn drop(&mut self) {
        if self.0 != 0 && self.0 != -1 {
            // SAFETY: valid kernel power request handle owned exclusively by this guard.
            unsafe {
                let _ = PowerClearRequest(self.raw(), PowerRequestDisplayRequired);
                let _ = PowerClearRequest(self.raw(), PowerRequestSystemRequired);
                let _ = CloseHandle(self.raw());
            }
        }
    }
}

static KEEP_AWAKE_REQ: OnceLock<Mutex<Option<PowerRequestGuard>>> = OnceLock::new();

/// Process-wide Keep-Awake via `PowerCreateRequest`/`PowerSetRequest` (safe across thread pools),
/// with `SetThreadExecutionState` fallback.
pub fn set_keep_awake(enabled: bool) -> Result<String, String> {
    let lock = KEEP_AWAKE_REQ.get_or_init(|| Mutex::new(None));
    let mut guard = lock.lock().map_err(|_| "Keep-Awake lock poisoned".to_string())?;
    if enabled {
        if guard.is_some() {
            return Ok("Keep-Awake already active".into());
        }
        let mut reason = wide("Arbiter Keep-Awake active");
        let ctx = REASON_CONTEXT {
            Version: 0, // POWER_REQUEST_CONTEXT_VERSION
            Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
            Reason: REASON_CONTEXT_0 { SimpleReasonString: PWSTR(reason.as_mut_ptr()) },
        };
        // SAFETY: `reason` stays alive for the duration of PowerCreateRequest.
        if let Ok(h) = unsafe { PowerCreateRequest(&ctx) } {
            let req = PowerRequestGuard(h.0 as isize);
            let sys_ok = unsafe { PowerSetRequest(req.raw(), PowerRequestSystemRequired) }.is_ok();
            let disp_ok = unsafe { PowerSetRequest(req.raw(), PowerRequestDisplayRequired) }.is_ok();
            if sys_ok || disp_ok {
                *guard = Some(req);
                return Ok("Keep-Awake enabled (system + display active)".into());
            }
        }
        // Fallback: thread execution state.
        let prev = unsafe { SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED | ES_DISPLAY_REQUIRED) };
        if prev.0 == 0 {
            return Err("Failed to enable Keep-Awake".into());
        }
        Ok("Keep-Awake enabled (SetThreadExecutionState)".into())
    } else {
        let had = guard.take().is_some();
        if !had {
            // Clear any thread-level fallback state just in case.
            unsafe {
                let _ = SetThreadExecutionState(ES_CONTINUOUS);
            }
        }
        Ok("Keep-Awake disabled (normal sleep restored)".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_power_query_and_plans() {
        let p = query_power_telemetry(0, false);
        assert!(!p.active_scheme_guid.is_empty());
        assert!(!p.active_scheme_name.is_empty());
        assert!(matches!(p.active_overlay.as_str(), "efficiency" | "balanced" | "performance" | "unknown"));
        let plans = list_power_plans();
        assert!(!plans.is_empty(), "expected at least 1 Windows power plan");
        assert!(plans.iter().any(|pl| pl.is_active));
        println!(
            "Power: plan='{}' ({}) overlay={} epp_ac={:?} epp_dc={:?} ac={} batt={:?}",
            p.active_scheme_name, p.active_scheme_guid, p.active_overlay, p.epp_ac, p.epp_dc, p.on_ac_power, p.battery_pct
        );
    }

    #[test]
    fn keep_awake_toggles_cleanly() {
        set_keep_awake(true).unwrap();
        set_keep_awake(false).unwrap();
    }

    #[test]
    fn guid_parse_format_roundtrip() {
        let s = "381b4222-f694-41f0-9685-ff5bb260df2e";
        assert_eq!(format_guid(&parse_guid(s).unwrap()), s);
        assert_eq!(format_guid(&parse_guid("{381B4222-F694-41F0-9685-FF5BB260DF2E}").unwrap()), s);
        assert!(parse_guid("not-a-guid").is_err());
    }
}
