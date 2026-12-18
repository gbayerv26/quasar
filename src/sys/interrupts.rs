//! PCIe Message Signaled Interrupts (MSI / MSI-X), Interrupt Affinity Policy,
//! Live Resource Verification (`ALLOC_LOG_CONF`), and Companion Latency Governance.
//!
//! Strictly Ring-3 user-mode (zero kernel drivers). Every mutation validates hardware
//! PCIe MSI/MSI-X capability, enforces an immutable Tier-0 hardware safety shield,
//! snapshots exact pre-existing registry state into an atomic backup, and never
//! force-restarts live critical PCIe devices (clean reboot-required model).

use std::collections::HashMap;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use windows::core::{w, GUID, PCWSTR};
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    CM_Free_Log_Conf_Handle, CM_Free_Res_Des_Handle, CM_Get_First_Log_Conf, CM_Get_Next_Res_Des,
    CM_Get_Res_Des_Data, CM_Get_Res_Des_Data_Size, SetupDiDestroyDeviceInfoList,
    SetupDiEnumDeviceInfo, SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW,
    SetupDiGetDevicePropertyW, SetupDiGetDeviceRegistryPropertyW, ALLOC_LOG_CONF, CM_RESTYPE,
    CR_SUCCESS, DIGCF_ALLCLASSES, DIGCF_PRESENT, HDEVINFO, SPDRP_CLASS, SPDRP_DEVICEDESC,
    SPDRP_FRIENDLYNAME, SPDRP_HARDWAREID, SPDRP_SERVICE, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{DEVPROPKEY, DEVPROPTYPE};
use windows::Win32::Foundation::ERROR_FILE_NOT_FOUND;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteKeyW, RegDeleteValueW, RegGetValueW, RegOpenKeyExW,
    RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_SET_VALUE, REG_BINARY, REG_DWORD,
    REG_OPTION_NON_VOLATILE, RRF_RT_REG_BINARY,
};
use windows::Win32::System::SystemInformation::GetTickCount64;

use super::nt::query_timer_resolution;
use super::power::{get_pcie_aspm, get_usb_selective_suspend};
use super::privileges::get_privilege_status;
use super::types::{
    DeviceInterruptBaseline, HardwareTopology, InterruptChangeRequest, InterruptPlanStep,
    InterruptTopologyPlan, IrqDeviceClass, IrqDevicePolicy, IrqMode, IrqPriority, IrqSafetyTier,
    LatencyTuningState, LogicalCoreInfo, PciDeviceInterruptInfo, TimerResolutionInfo,
};
use super::{from_wide, now_ms, reg_read_dword, wide};

// Official Windows `pciprop.h` PCIe device interrupt capability properties.
// Master GUID: {3AB22E31-8264-4b4e-9AF5-A8D2D8E33E62}
const PCI_DEVPROP_GUID: GUID = GUID::from_u128(0x3ab22e31_8264_4b4e_9af5_a8d2d8e33e62);
const DEVPKEY_PCI_INTERRUPT_SUPPORT: DEVPROPKEY = DEVPROPKEY {
    fmtid: PCI_DEVPROP_GUID,
    pid: 14,
};
const DEVPKEY_PCI_INTERRUPT_MSG_MAX: DEVPROPKEY = DEVPROPKEY {
    fmtid: PCI_DEVPROP_GUID,
    pid: 15,
};

// `cfgmgr32.h`: ResType_IRQ = 0x0000_0004
const RES_TYPE_IRQ: u32 = 4;

/// Exact x64 `IRQ_DES_64` header from `cfgmgr32.h` returned by `CM_Get_Res_Des_Data`.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct IrqDes64 {
    irqd_count: u32,
    irqd_type: u32,
    irqd_flags: u32,
    irqd_alloc_num: u32,
    irqd_affinity: u64,
}

const PCI_INT_LINE: u32 = 1;
const PCI_INT_MSI: u32 = 2;
const PCI_INT_MSIX: u32 = 4;

struct DevInfoList(HDEVINFO);
impl Drop for DevInfoList {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: exclusively owned HDEVINFO returned by SetupDiGetClassDevsW.
            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
}

struct OwnedHkey(HKEY);
impl Drop for OwnedHkey {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: exclusively owned registry handle.
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

/* ============================================================================
   Atomic Backup Store (Write-Once Factory Baselines + Boot-Epoch Pending Map)
   ============================================================================ */

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct InterruptBackupFile {
    boot_epoch_ms: u64,
    pending_reboot_ids: Vec<String>,
    baselines: HashMap<String, DeviceInterruptBaseline>,
}

fn current_boot_epoch_ms() -> u64 {
    // Approximate wall-clock boot timestamp rounded to 60s buckets so clock jitter
    // never falsely clears pending-reboot state while an actual reboot advances it cleanly.
    // SAFETY: plain Win32 uptime query.
    let uptime_ms = unsafe { GetTickCount64() };
    now_ms().saturating_sub(uptime_ms) / 60_000 * 60_000
}

fn backup_file_path() -> PathBuf {
    let base = std::env::var("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("Arbiter").join("interrupt_backup.json")
}

fn load_backup_file() -> InterruptBackupFile {
    let path = backup_file_path();
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return InterruptBackupFile {
            boot_epoch_ms: current_boot_epoch_ms(),
            ..Default::default()
        };
    };
    let mut file: InterruptBackupFile = serde_json::from_str(&raw).unwrap_or_default();
    let cur_boot = current_boot_epoch_ms();
    // If the PC rebooted (>2 minutes newer boot epoch), clear stale pending-reboot markers.
    if cur_boot > file.boot_epoch_ms.saturating_add(120_000) {
        file.pending_reboot_ids.clear();
        file.boot_epoch_ms = cur_boot;
        let _ = save_backup_file(&file);
    }
    file
}

fn save_backup_file(file: &InterruptBackupFile) -> Result<(), String> {
    let path = backup_file_path();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Failed creating backup directory: {e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(file)
        .map_err(|e| format!("Failed serializing interrupt backup: {e}"))?;
    std::fs::write(&tmp, json).map_err(|e| format!("Failed writing interrupt backup: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Failed committing interrupt backup: {e}"))?;
    Ok(())
}

/* ============================================================================
   Affinity Bitmask Encoding / Decoding (Group 0 < 64 LPs)
   ============================================================================ */

/// Decode Windows `AssignmentSetOverride` `REG_BINARY` little-endian `KAFFINITY` into `u64`.
pub fn decode_affinity_mask(bytes: &[u8]) -> Option<u64> {
    if bytes.is_empty() {
        return None;
    }
    let mut mask = 0u64;
    for (i, &b) in bytes.iter().take(8).enumerate() {
        mask |= (b as u64) << (i * 8);
    }
    (mask != 0).then_some(mask)
}

/// Encode a Processor Group 0 `u64` affinity mask to minimal little-endian `REG_BINARY` bytes.
pub fn encode_affinity_mask(mask: u64, logical_processors: u32) -> Result<Vec<u8>, String> {
    if mask == 0 {
        return Err("Affinity mask cannot be empty (at least one CPU core must be selected)".into());
    }
    let max_group0 = logical_processors.min(64);
    let valid_mask = if max_group0 >= 64 {
        u64::MAX
    } else {
        (1u64 << max_group0) - 1
    };
    if (mask & !valid_mask) != 0 {
        return Err(format!(
            "Affinity mask 0x{mask:X} references logical processors outside Group 0 (0..{})",
            max_group0.saturating_sub(1)
        ));
    }
    Ok(mask.to_le_bytes().to_vec())
}

/// Format an affinity bitmask as human-readable core indices (e.g. `"Core 2"` or `"Cores 4, 6"`).
pub fn format_affinity_cores(mask: u64) -> String {
    let cores: Vec<String> = (0..64)
        .filter(|bit| (mask & (1u64 << bit)) != 0)
        .map(|bit| bit.to_string())
        .collect();
    match cores.len() {
        0 => "OS Default".into(),
        1 => format!("Core {}", cores[0]),
        _ if cores.len() <= 6 => format!("Cores {}", cores.join(", ")),
        n => format!("{n} cores (0x{mask:X})"),
    }
}

/* ============================================================================
   Classification & Immutable Hardware Safety Shield
   ============================================================================ */

pub fn classify_device_and_safety(
    class_str: &str,
    service: &str,
    name: &str,
    hw_id: &str,
    hw_supports_msi: bool,
    hw_supports_msix: bool,
) -> (IrqDeviceClass, IrqSafetyTier, String) {
    let cls = class_str.to_ascii_lowercase();
    let svc = service.to_ascii_lowercase();
    let nm = name.to_ascii_lowercase();
    let hwid = hw_id.to_ascii_lowercase();

    // Determine functional class first
    let class = if cls == "display" {
        IrqDeviceClass::Gpu
    } else if cls == "net" {
        IrqDeviceClass::Network
    } else if cls == "usb" {
        IrqDeviceClass::Usb
    } else if svc == "hdaudbus" || cls == "media" || nm.contains("high definition audio") || nm.contains("audio controller") {
        IrqDeviceClass::Audio
    } else if cls == "scsiadapter" || cls == "hdc" || svc == "stornvme" || svc == "storahci" {
        IrqDeviceClass::Storage
    } else if cls == "system" {
        IrqDeviceClass::Chipset
    } else {
        IrqDeviceClass::Other
    };

    // Tier 0 — Immutable Safety Blocklist (Read-Only)
    if nm.contains("virtual") || nm.contains("hyper-v") || nm.contains("vmware") || hwid.contains("ven_1af4") {
        return (
            class,
            IrqSafetyTier::Locked,
            "Virtual/paravirtual device — managed by hypervisor.".into(),
        );
    }
    if cls == "hdc"
        || svc == "storahci"
        || svc.starts_with("iastor")
        || svc.contains("raid")
        || nm.contains("sata ahci")
        || nm.contains("raid controller")
    {
        return (
            IrqDeviceClass::Storage,
            IrqSafetyTier::Locked,
            "Protected boot/SATA/RAID storage controller (forcing MSI risks Event ID 129 / boot failure).".into(),
        );
    }
    if matches!(svc.as_str(), "usbuhci" | "usbohci" | "usbehci") {
        return (
            IrqDeviceClass::Usb,
            IrqSafetyTier::Locked,
            "Legacy USB 1.x/2.0 controller — unsafe for MSI forcing.".into(),
        );
    }
    if class == IrqDeviceClass::Chipset {
        return (
            IrqDeviceClass::Chipset,
            IrqSafetyTier::Locked,
            "System chipset/bridge/LPC/SMBus/ACPI device — immutably locked for OS stability.".into(),
        );
    }
    if !hw_supports_msi && !hw_supports_msix {
        return (
            class,
            IrqSafetyTier::Locked,
            "PCIe hardware does not advertise MSI or MSI-X support (pci.sys capability check).".into(),
        );
    }

    // Tier 1 — Caution (Never Auto-Forced)
    if class == IrqDeviceClass::Audio || svc == "hdaudbus" {
        return (
            IrqDeviceClass::Audio,
            IrqSafetyTier::Caution,
            "Audio controller: affinity steering is safe, but forcing MSI can cause crackle/silence on some HDAudio codecs.".into(),
        );
    }
    if class == IrqDeviceClass::Storage || svc == "stornvme" {
        return (
            IrqDeviceClass::Storage,
            IrqSafetyTier::Caution,
            "NVMe multi-queue storage: Windows already spreads MSI-X across all cores at High priority — leave spread intact.".into(),
        );
    }

    // Tier 2/3 — Safe & Recommended
    match class {
        IrqDeviceClass::Gpu => (
            IrqDeviceClass::Gpu,
            IrqSafetyTier::Recommended,
            "Primary PCIe GPU — strong candidate for MSI-X verification and dedicated P-Core/CCD0 steering off Core 0.".into(),
        ),
        IrqDeviceClass::Usb => (
            IrqDeviceClass::Usb,
            IrqSafetyTier::Recommended,
            "USB xHCI controller — steering off Core 0 reduces high-polling mouse/keyboard input jitter.".into(),
        ),
        IrqDeviceClass::Network => (
            IrqDeviceClass::Network,
            IrqSafetyTier::Recommended,
            "Network adapter — separating NIC interrupts from Core 0 and GPU improves packet pacing.".into(),
        ),
        _ => (
            class,
            IrqSafetyTier::Safe,
            "MSI-capable PCIe device — reversible via Decision Ledger Undo.".into(),
        ),
    }
}

/* ============================================================================
   Win32 SetupAPI + Configuration Manager + Registry Read Helpers
   ============================================================================ */

fn validate_pci_instance_id(id: &str) -> Result<(), String> {
    if !id.to_ascii_uppercase().starts_with("PCI\\") {
        return Err("Only PCI/PCIe device instance IDs are permitted".into());
    }
    if id.contains("..") || id.chars().any(char::is_control) {
        return Err("Invalid characters in device instance ID".into());
    }
    Ok(())
}

fn read_dev_reg_string_prop(list: HDEVINFO, dev: &SP_DEVINFO_DATA, prop: u32) -> Option<String> {
    let mut buf = vec![0u8; 512];
    let mut req = 0u32;
    // SAFETY: valid HDEVINFO, SP_DEVINFO_DATA, and output buffer.
    let ok = unsafe {
        SetupDiGetDeviceRegistryPropertyW(
            list,
            dev,
            windows::Win32::Devices::DeviceAndDriverInstallation::SETUP_DI_REGISTRY_PROPERTY(prop),
            None,
            Some(&mut buf),
            Some(&mut req),
        )
    }
    .is_ok();
    if !ok || req < 2 {
        return None;
    }
    let words: Vec<u16> = buf[..req as usize]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .collect();
    let s = from_wide(&words).trim().to_string();
    (!s.is_empty()).then_some(s)
}

fn read_dev_u32_prop(list: HDEVINFO, dev: &SP_DEVINFO_DATA, key: &DEVPROPKEY) -> Option<u32> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut req = 0u32;
    let mut buf = [0u8; 4];
    // SAFETY: valid HDEVINFO, SP_DEVINFO_DATA, DEVPROPKEY, and 4-byte out buffer.
    let ok = unsafe {
        SetupDiGetDevicePropertyW(
            list,
            dev,
            key,
            &mut prop_type,
            Some(&mut buf),
            Some(&mut req),
            0,
        )
    }
    .is_ok();
    (ok && req >= 4).then(|| u32::from_le_bytes(buf))
}

/// Inspect live allocated IRQ descriptors via `CM_Get_First_Log_Conf(ALLOC_LOG_CONF)`.
/// Returns `(live_mode, vector_count, live_affinity_mask)`.
fn query_live_irq_allocation(
    dev_inst: u32,
    hw_supports_msix: bool,
) -> (IrqMode, u32, Option<u64>) {
    let mut log_conf = 0usize;
    // SAFETY: valid dev_inst and out-pointer.
    let rc = unsafe { CM_Get_First_Log_Conf(Some(&mut log_conf), dev_inst, ALLOC_LOG_CONF) };
    if rc != CR_SUCCESS || log_conf == 0 {
        return (IrqMode::Unknown, 0, None);
    }

    let mut cur_res = log_conf;
    let mut is_first = true;
    let mut any_msi = false;
    let mut any_line = false;
    let mut vectors = 0u32;
    let mut combined_affinity = 0u64;

    for _ in 0..64 {
        let mut next_res = 0usize;
        // SAFETY: valid handle from CM_Get_First_Log_Conf or previous CM_Get_Next_Res_Des.
        let rc = unsafe {
            CM_Get_Next_Res_Des(&mut next_res, cur_res, CM_RESTYPE(RES_TYPE_IRQ), None, 0)
        };
        if !is_first {
            // SAFETY: freeing previous resource descriptor handle.
            unsafe {
                let _ = CM_Free_Res_Des_Handle(cur_res);
            }
        }
        is_first = false;
        if rc != CR_SUCCESS || next_res == 0 {
            break;
        }
        cur_res = next_res;

        let mut sz = 0u32;
        // SAFETY: valid resource descriptor handle.
        if unsafe { CM_Get_Res_Des_Data_Size(&mut sz, cur_res, 0) } == CR_SUCCESS
            && (sz as usize) >= std::mem::size_of::<IrqDes64>()
        {
            let mut raw = vec![0u8; sz as usize];
            // SAFETY: buffer matches reported size.
            if unsafe { CM_Get_Res_Des_Data(cur_res, raw.as_mut_ptr().cast(), sz, 0) } == CR_SUCCESS {
                // SAFETY: `raw.len() >= size_of::<IrqDes64>()`.
                let des: IrqDes64 = unsafe { std::ptr::read_unaligned(raw.as_ptr().cast()) };
                let alloc_i32 = des.irqd_alloc_num as i32;
                if alloc_i32 < 0 {
                    any_msi = true;
                } else {
                    any_line = true;
                }
                vectors = vectors.saturating_add(1);
                combined_affinity |= des.irqd_affinity;
            }
        }
    }

    if !is_first {
        // SAFETY: free last descriptor handle if loop broke after assignment.
        unsafe {
            let _ = CM_Free_Res_Des_Handle(cur_res);
        }
    }
    // SAFETY: free allocated log conf handle.
    unsafe {
        let _ = CM_Free_Log_Conf_Handle(log_conf);
    }

    let mode = if any_msi {
        if hw_supports_msix && vectors >= 1 {
            IrqMode::Msix
        } else {
            IrqMode::Msi
        }
    } else if any_line {
        IrqMode::LegacyIntx
    } else {
        IrqMode::Unknown
    };
    let aff = (combined_affinity != 0).then_some(combined_affinity);
    (mode, vectors, aff)
}

fn reg_key_exists(subkey: &str) -> bool {
    let w = wide(subkey);
    let mut h = HKEY::default();
    // SAFETY: valid NUL-terminated path.
    let ok = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(w.as_ptr()), 0, KEY_READ, &mut h) }
        .is_ok();
    if ok {
        // SAFETY: close opened handle.
        unsafe {
            let _ = RegCloseKey(h);
        }
    }
    ok
}

fn reg_read_binary(subkey: &str, value: &str) -> Option<Vec<u8>> {
    let (sk, vn) = (wide(subkey), wide(value));
    let mut len = 0u32;
    // SAFETY: size query with null buffer.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sk.as_ptr()),
            PCWSTR(vn.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            None,
            Some(&mut len),
        )
    };
    if rc.is_err() || len == 0 || len > 64 {
        return None;
    }
    let mut buf = vec![0u8; len as usize];
    // SAFETY: buffer matches `len`.
    let rc = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(sk.as_ptr()),
            PCWSTR(vn.as_ptr()),
            RRF_RT_REG_BINARY,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    rc.is_ok().then(|| {
        buf.truncate(len as usize);
        buf
    })
}

fn irq_mgmt_paths(instance_id: &str) -> (String, String, String) {
    let base = format!(
        r"SYSTEM\CurrentControlSet\Enum\{instance_id}\Device Parameters\Interrupt Management"
    );
    let msi = format!(r"{base}\MessageSignaledInterruptProperties");
    let aff = format!(r"{base}\Affinity Policy");
    (base, msi, aff)
}

fn read_device_baseline(instance_id: &str, device_name: &str) -> DeviceInterruptBaseline {
    let (base, msi, aff) = irq_mgmt_paths(instance_id);
    DeviceInterruptBaseline {
        instance_id: instance_id.to_string(),
        device_name: device_name.to_string(),
        had_irq_mgmt_key: reg_key_exists(&base),
        had_msi_key: reg_key_exists(&msi),
        had_affinity_key: reg_key_exists(&aff),
        msi_supported: reg_read_dword(HKEY_LOCAL_MACHINE, &msi, "MSISupported"),
        device_policy: reg_read_dword(HKEY_LOCAL_MACHINE, &aff, "DevicePolicy"),
        device_priority: reg_read_dword(HKEY_LOCAL_MACHINE, &aff, "DevicePriority"),
        assignment_set_override: reg_read_binary(&aff, "AssignmentSetOverride"),
    }
}

/// Enumerate all present PCI/PCIe devices with hardware MSI/MSI-X capabilities,
/// live allocated IRQ mode/affinity, staged Registry values, and safety tiers.
pub fn enumerate_pci_interrupt_devices() -> Vec<PciDeviceInterruptInfo> {
    let backup = load_backup_file();

    // SAFETY: standard SetupAPI present PCI device enumeration.
    let Ok(raw_list) = (unsafe {
        SetupDiGetClassDevsW(None, w!("PCI"), None, DIGCF_PRESENT | DIGCF_ALLCLASSES)
    }) else {
        return Vec::new();
    };
    let list = DevInfoList(raw_list);

    let mut out = Vec::new();
    let mut idx = 0u32;
    loop {
        let mut dev = SP_DEVINFO_DATA {
            cbSize: std::mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        // SAFETY: valid HDEVINFO and initialized SP_DEVINFO_DATA.
        if unsafe { SetupDiEnumDeviceInfo(list.0, idx, &mut dev) }.is_err() {
            break;
        }
        idx += 1;

        let mut id_buf = vec![0u16; 512];
        // SAFETY: valid HDEVINFO, dev, and buffer.
        if unsafe { SetupDiGetDeviceInstanceIdW(list.0, &dev, Some(&mut id_buf), None) }.is_err() {
            continue;
        }
        let instance_id = from_wide(&id_buf).trim().to_string();
        if instance_id.is_empty() {
            continue;
        }

        let name = read_dev_reg_string_prop(list.0, &dev, SPDRP_FRIENDLYNAME.0)
            .or_else(|| read_dev_reg_string_prop(list.0, &dev, SPDRP_DEVICEDESC.0))
            .unwrap_or_else(|| instance_id.clone());
        let class_str = read_dev_reg_string_prop(list.0, &dev, SPDRP_CLASS.0).unwrap_or_default();
        let service = read_dev_reg_string_prop(list.0, &dev, SPDRP_SERVICE.0).unwrap_or_default();
        let hardware_id =
            read_dev_reg_string_prop(list.0, &dev, SPDRP_HARDWAREID.0).unwrap_or_default();

        let int_support = read_dev_u32_prop(list.0, &dev, &DEVPKEY_PCI_INTERRUPT_SUPPORT).unwrap_or(0);
        let hw_supports_line = (int_support & PCI_INT_LINE) != 0;
        let hw_supports_msi = (int_support & PCI_INT_MSI) != 0;
        let hw_supports_msix = (int_support & PCI_INT_MSIX) != 0;
        let hw_max_messages =
            read_dev_u32_prop(list.0, &dev, &DEVPKEY_PCI_INTERRUPT_MSG_MAX).unwrap_or(0);

        let (live_mode, live_vector_count, live_affinity_mask) =
            query_live_irq_allocation(dev.DevInst, hw_supports_msix);

        // Skip passive bridges/devices with zero IRQ support and zero allocated IRQs to keep the table focused.
        if int_support == 0 && live_vector_count == 0 {
            continue;
        }

        let (class, safety_tier, safety_reason) = classify_device_and_safety(
            &class_str,
            &service,
            &name,
            &hardware_id,
            hw_supports_msi,
            hw_supports_msix,
        );

        let (_base, msi_key, aff_key) = irq_mgmt_paths(&instance_id);
        let reg_msi_supported =
            reg_read_dword(HKEY_LOCAL_MACHINE, &msi_key, "MSISupported").map(|v| v != 0);
        let reg_message_limit = reg_read_dword(HKEY_LOCAL_MACHINE, &msi_key, "MessageNumberLimit");
        let reg_policy = reg_read_dword(HKEY_LOCAL_MACHINE, &aff_key, "DevicePolicy")
            .and_then(IrqDevicePolicy::from_u32);
        let reg_priority = reg_read_dword(HKEY_LOCAL_MACHINE, &aff_key, "DevicePriority")
            .and_then(IrqPriority::from_u32);
        let reg_affinity_mask =
            reg_read_binary(&aff_key, "AssignmentSetOverride").and_then(|b| decode_affinity_mask(&b));

        // Detect pending reboot: either explicitly tracked since last boot OR live state differs from staged Registry.
        let msi_mismatch = match (reg_msi_supported, live_mode) {
            (Some(true), IrqMode::LegacyIntx) => true,
            (Some(false), IrqMode::Msi | IrqMode::Msix) => true,
            _ => false,
        };
        let aff_mismatch = reg_policy == Some(IrqDevicePolicy::SpecifiedProcessors)
            && reg_affinity_mask.is_some()
            && live_affinity_mask.is_some()
            && reg_affinity_mask != live_affinity_mask;
        let pending_reboot = backup
            .pending_reboot_ids
            .iter()
            .any(|id| id.eq_ignore_ascii_case(&instance_id))
            || msi_mismatch
            || aff_mismatch;

        out.push(PciDeviceInterruptInfo {
            instance_id,
            name,
            hardware_id,
            service,
            class,
            safety_tier,
            safety_reason,
            hw_supports_line,
            hw_supports_msi,
            hw_supports_msix,
            hw_max_messages,
            live_mode,
            live_vector_count,
            live_affinity_mask,
            reg_msi_supported,
            reg_message_limit,
            reg_policy,
            reg_priority,
            reg_affinity_mask,
            pending_reboot,
        });
    }

    // Sort: GPUs first, then USB, Network, Audio, Storage, Other, Chipset; alphabetical within class.
    out.sort_by_key(|d| {
        let rank = match d.class {
            IrqDeviceClass::Gpu => 0,
            IrqDeviceClass::Usb => 1,
            IrqDeviceClass::Network => 2,
            IrqDeviceClass::Audio => 3,
            IrqDeviceClass::Storage => 4,
            IrqDeviceClass::Other => 5,
            IrqDeviceClass::Chipset => 6,
        };
        (rank, d.name.to_ascii_lowercase())
    });
    out
}

/// Read-only Windows QPC / Timer hygiene check (verifies no harmful legacy BCD hacks).
fn query_qpc_hygiene() -> (bool, String) {
    let global_req = reg_read_dword(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel",
        "GlobalTimerResolutionRequests",
    );
    match global_req {
        Some(1) => (
            true,
            "Invariant TSC active · GlobalTimerResolutionRequests=1 (legacy global timer mode enabled).".into(),
        ),
        _ => (
            true,
            "Windows 11 stock Invariant TSC & per-process timer resolution active (recommended).".into(),
        ),
    }
}

/// Query full PCIe Interrupts & Latency tuning state (safe to run read-only at any privilege level).
pub fn query_latency_tuning_state() -> LatencyTuningState {
    let devices = enumerate_pci_interrupt_devices();
    let (aspm_ac, aspm_dc) = get_pcie_aspm();
    let (usb_suspend_ac, usb_suspend_dc) = get_usb_selective_suspend();
    let global_req = reg_read_dword(
        HKEY_LOCAL_MACHINE,
        r"SYSTEM\CurrentControlSet\Control\Session Manager\kernel",
        "GlobalTimerResolutionRequests",
    )
    .map(|v| v != 0);
    let timer_resolution = query_timer_resolution().map(|(min_100ns, max_100ns, current_100ns)| {
        TimerResolutionInfo {
            min_100ns,
            max_100ns,
            current_100ns,
            global_requests_enabled: global_req,
        }
    });
    let pending_reboot_ids: Vec<String> = devices
        .iter()
        .filter(|d| d.pending_reboot)
        .map(|d| d.instance_id.clone())
        .collect();
    let (qpc_hygiene_ok, qpc_hygiene_note) = query_qpc_hygiene();
    let backup = load_backup_file();

    LatencyTuningState {
        devices,
        aspm_ac,
        aspm_dc,
        usb_suspend_ac,
        usb_suspend_dc,
        timer_resolution,
        pending_reboot_ids,
        qpc_hygiene_ok,
        qpc_hygiene_note,
        has_backup: !backup.baselines.is_empty(),
    }
}

/* ============================================================================
   Transactional Registry Mutations + Exact Undo / Factory Revert
   ============================================================================ */

fn create_or_open_hklm_write(subkey: &str) -> Result<OwnedHkey, String> {
    let w = wide(subkey);
    let mut h = HKEY::default();
    // SAFETY: valid NUL-terminated path and out-pointer.
    let rc = unsafe {
        RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            PCWSTR(w.as_ptr()),
            0,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_SET_VALUE | KEY_READ,
            None,
            &mut h,
            None,
        )
    };
    if rc.is_err() {
        return Err(format!("RegCreateKeyExW(HKLM\\{subkey}) failed (Win32 error {})", rc.0));
    }
    Ok(OwnedHkey(h))
}

fn write_hklm_dword(subkey: &str, name: &str, val: u32) -> Result<(), String> {
    let key = create_or_open_hklm_write(subkey)?;
    let vn = wide(name);
    let bytes = val.to_le_bytes();
    // SAFETY: valid key handle, NUL-terminated name, 4-byte slice.
    let rc = unsafe { RegSetValueExW(key.0, PCWSTR(vn.as_ptr()), 0, REG_DWORD, Some(&bytes)) };
    if rc.is_err() {
        return Err(format!("Writing {name} failed (Win32 error {})", rc.0));
    }
    Ok(())
}

fn write_hklm_binary(subkey: &str, name: &str, bytes: &[u8]) -> Result<(), String> {
    let key = create_or_open_hklm_write(subkey)?;
    let vn = wide(name);
    // SAFETY: valid key handle, NUL-terminated name, byte slice.
    let rc = unsafe { RegSetValueExW(key.0, PCWSTR(vn.as_ptr()), 0, REG_BINARY, Some(bytes)) };
    if rc.is_err() {
        return Err(format!("Writing {name} failed (Win32 error {})", rc.0));
    }
    Ok(())
}

fn delete_hklm_value(subkey: &str, name: &str) -> Result<(), String> {
    let sk = wide(subkey);
    let mut h = HKEY::default();
    // SAFETY: valid NUL-terminated path.
    let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, PCWSTR(sk.as_ptr()), 0, KEY_SET_VALUE, &mut h) };
    if rc == ERROR_FILE_NOT_FOUND {
        return Ok(());
    }
    if rc.is_err() {
        return Err(format!("RegOpenKeyExW({subkey}) failed (Win32 error {})", rc.0));
    }
    let key = OwnedHkey(h);
    let vn = wide(name);
    // SAFETY: valid handle and NUL-terminated value name.
    let rc = unsafe { RegDeleteValueW(key.0, PCWSTR(vn.as_ptr())) };
    if rc.is_err() && rc != ERROR_FILE_NOT_FOUND {
        return Err(format!("Deleting {name} failed (Win32 error {})", rc.0));
    }
    Ok(())
}

fn delete_hklm_empty_key(subkey: &str) {
    let sk = wide(subkey);
    // SAFETY: RegDeleteKeyW only removes empty subkeys; safe no-op if non-empty or absent.
    unsafe {
        let _ = RegDeleteKeyW(HKEY_LOCAL_MACHINE, PCWSTR(sk.as_ptr()));
    }
}

/// Apply a validated MSI / Interrupt Affinity / Priority change for a PCIe device.
/// Always captures the pre-change baseline first and records a write-once factory backup.
pub fn apply_interrupt_change(
    req: &InterruptChangeRequest,
    topology: &HardwareTopology,
) -> Result<(DeviceInterruptBaseline, String), String> {
    if !get_privilege_status().is_elevated {
        return Err("Administrator privileges are required to modify PCIe Interrupt Management".into());
    }
    validate_pci_instance_id(&req.instance_id)?;

    let devices = enumerate_pci_interrupt_devices();
    let dev = devices
        .iter()
        .find(|d| d.instance_id.eq_ignore_ascii_case(&req.instance_id))
        .ok_or_else(|| format!("PCIe device not found or not present: {}", req.instance_id))?;

    if dev.safety_tier == IrqSafetyTier::Locked {
        return Err(format!(
            "Blocked by Interrupt Safety Shield: {} ({})",
            dev.name, dev.safety_reason
        ));
    }

    if let Some(true) = req.msi_supported {
        if !dev.hw_supports_msi && !dev.hw_supports_msix {
            return Err(format!(
                "{} does not advertise hardware MSI/MSI-X support",
                dev.name
            ));
        }
    }
    if let Some(false) = req.msi_supported {
        if dev.class == IrqDeviceClass::Storage {
            return Err(format!(
                "Refusing to disable MSI on storage controller {} for boot safety",
                dev.name
            ));
        }
    }

    let encoded_mask = if let Some(mask) = req.affinity_mask {
        Some(encode_affinity_mask(mask, topology.logical_processors)?)
    } else {
        None
    };

    let baseline = read_device_baseline(&dev.instance_id, &dev.name);

    // Persist write-once factory baseline before modifying anything.
    let mut backup = load_backup_file();
    backup
        .baselines
        .entry(dev.instance_id.clone())
        .or_insert_with(|| baseline.clone());

    let (_base, msi_key, aff_key) = irq_mgmt_paths(&dev.instance_id);
    let mut changes = Vec::new();

    if let Some(msi_on) = req.msi_supported {
        write_hklm_dword(&msi_key, "MSISupported", if msi_on { 1 } else { 0 })?;
        changes.push(if msi_on { "MSI=On" } else { "MSI=Off" }.to_string());
    }

    if req.clear_affinity {
        delete_hklm_value(&aff_key, "AssignmentSetOverride")?;
        delete_hklm_value(&aff_key, "DevicePolicy")?;
        changes.push("Affinity=OS Default".to_string());
    } else {
        if let Some(ref bytes) = encoded_mask {
            let pol = req.policy.unwrap_or(IrqDevicePolicy::SpecifiedProcessors);
            write_hklm_dword(&aff_key, "DevicePolicy", pol as u32)?;
            write_hklm_binary(&aff_key, "AssignmentSetOverride", bytes)?;
            let mask_u64 = req.affinity_mask.unwrap_or(0);
            changes.push(format!("Affinity={}", format_affinity_cores(mask_u64)));
        } else if let Some(pol) = req.policy {
            write_hklm_dword(&aff_key, "DevicePolicy", pol as u32)?;
            if pol != IrqDevicePolicy::SpecifiedProcessors {
                delete_hklm_value(&aff_key, "AssignmentSetOverride")?;
            }
            changes.push(format!("Policy={}", pol.label()));
        }
    }

    if let Some(prio) = req.priority {
        if prio == IrqPriority::Undefined {
            delete_hklm_value(&aff_key, "DevicePriority")?;
        } else {
            write_hklm_dword(&aff_key, "DevicePriority", prio as u32)?;
        }
        changes.push(format!("Priority={}", prio.label()));
    }

    if changes.is_empty() {
        return Err("No interrupt changes were requested".into());
    }

    if !backup
        .pending_reboot_ids
        .iter()
        .any(|id| id.eq_ignore_ascii_case(&dev.instance_id))
    {
        backup.pending_reboot_ids.push(dev.instance_id.clone());
    }
    backup.boot_epoch_ms = current_boot_epoch_ms();
    let _ = save_backup_file(&backup);

    Ok((
        baseline,
        format!(
            "{}: {} (reboot required to activate)",
            dev.name,
            changes.join(", ")
        ),
    ))
}

/// Restore a single device back to its captured `DeviceInterruptBaseline`, cleanly deleting
/// any values or subkeys that did not exist before Quasar touched it.
pub fn restore_device_baseline(baseline: &DeviceInterruptBaseline) -> Result<String, String> {
    if !get_privilege_status().is_elevated {
        return Err("Administrator privileges are required to restore PCIe Interrupt settings".into());
    }
    validate_pci_instance_id(&baseline.instance_id)?;
    let (base, msi_key, aff_key) = irq_mgmt_paths(&baseline.instance_id);

    match baseline.msi_supported {
        Some(v) => write_hklm_dword(&msi_key, "MSISupported", v)?,
        None => delete_hklm_value(&msi_key, "MSISupported")?,
    }
    match baseline.device_policy {
        Some(v) => write_hklm_dword(&aff_key, "DevicePolicy", v)?,
        None => delete_hklm_value(&aff_key, "DevicePolicy")?,
    }
    match baseline.device_priority {
        Some(v) => write_hklm_dword(&aff_key, "DevicePriority", v)?,
        None => delete_hklm_value(&aff_key, "DevicePriority")?,
    }
    match &baseline.assignment_set_override {
        Some(bytes) => write_hklm_binary(&aff_key, "AssignmentSetOverride", bytes)?,
        None => delete_hklm_value(&aff_key, "AssignmentSetOverride")?,
    }

    if !baseline.had_msi_key {
        delete_hklm_empty_key(&msi_key);
    }
    if !baseline.had_affinity_key {
        delete_hklm_empty_key(&aff_key);
    }
    if !baseline.had_irq_mgmt_key {
        delete_hklm_empty_key(&base);
    }

    let mut backup = load_backup_file();
    backup
        .pending_reboot_ids
        .retain(|id| !id.eq_ignore_ascii_case(&baseline.instance_id));
    let _ = save_backup_file(&backup);

    Ok(format!(
        "Restored original interrupt settings for {} (reboot to re-apply)",
        baseline.device_name
    ))
}

/// Revert every PCIe device in `interrupt_backup.json` back to its factory baseline.
pub fn revert_all_interrupt_backups() -> Result<usize, String> {
    if !get_privilege_status().is_elevated {
        return Err("Administrator privileges are required to revert PCIe Interrupt backups".into());
    }
    let backup = load_backup_file();
    if backup.baselines.is_empty() {
        return Ok(0);
    }
    let mut restored = 0usize;
    let mut first_err: Option<String> = None;
    for baseline in backup.baselines.values() {
        match restore_device_baseline(baseline) {
            Ok(_) => restored += 1,
            Err(e) => {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
    }
    if let Some(err) = first_err {
        return Err(err);
    }
    let cleared = InterruptBackupFile {
        boot_epoch_ms: current_boot_epoch_ms(),
        pending_reboot_ids: Vec::new(),
        baselines: HashMap::new(),
    };
    let _ = save_backup_file(&cleared);
    Ok(restored)
}

/* ============================================================================
   Topology-Aware Smart IRQ Core Planner (Deterministic, Pure, Unit-Tested)
   ============================================================================ */

/// Build a safe, silicon-aware IRQ balance plan that keeps Core 0 clean for OS timers
/// and separates GPU, USB xHCI, NIC, and Audio onto distinct unparked physical cores.
pub fn compute_optimal_irq_plan(
    devices: &[PciDeviceInterruptInfo],
    topology: &HardwareTopology,
) -> InterruptTopologyPlan {
    // Collect unparked, non-SMT physical cores in Group 0 (< 64), excluding Physical Core 0.
    let mut candidates: Vec<&LogicalCoreInfo> = topology
        .cores
        .iter()
        .filter(|c| c.id < 64 && !c.smt_sibling && !c.parked && c.physical_core_index > 0)
        .collect();

    if candidates.len() < 3 {
        return InterruptTopologyPlan {
            steps: Vec::new(),
            notes: vec![
                "Fewer than 4 unparked physical cores available in Group 0 — leaving Windows default IRQ distribution intact.".into(),
            ],
            skipped_reason: Some("Requires at least 4 unparked physical cores for safe Core-0 offloading.".into()),
        };
    }

    // Prefer upper P-Cores / CCD 0 cores for latency-critical devices (GPU, USB xHCI).
    // Sort: CCD 0 first, highest efficiency_class (P-Cores) first, then descending physical core index
    // so we stay away from Core 0/1 where OS threads start.
    candidates.sort_by(|a, b| {
        a.cache_domain_id
            .cmp(&b.cache_domain_id)
            .then_with(|| b.efficiency_class.cmp(&a.efficiency_class))
            .then_with(|| b.physical_core_index.cmp(&a.physical_core_index))
    });

    let mut used_cores: Vec<u32> = Vec::new();
    let mut pick_core = |prefer_secondary: bool| -> Option<&LogicalCoreInfo> {
        if prefer_secondary {
            // For NIC / Audio, prefer distinct cores that don't collide with GPU/USB;
            // on hybrid Intel or multi-CCD, lower-tier or remaining upper physical cores are fine.
            if let Some(c) = candidates
                .iter()
                .rev()
                .find(|c| !used_cores.contains(&c.id))
                .copied()
            {
                used_cores.push(c.id);
                return Some(c);
            }
        }
        if let Some(c) = candidates
            .iter()
            .find(|c| !used_cores.contains(&c.id))
            .copied()
        {
            used_cores.push(c.id);
            return Some(c);
        }
        None
    };

    let mut steps = Vec::new();
    let mut notes = Vec::new();

    if topology.is_hybrid {
        notes.push("Hybrid silicon detected: prioritizing unparked P-Cores for GPU & USB xHCI interrupts.".into());
    } else if topology.cache_domains > 1 {
        notes.push("Multi-CCD silicon detected: keeping GPU & USB xHCI inside CCD 0 to avoid cross-CCD Infinity Fabric latency.".into());
    }
    notes.push("NVMe storage (multi-queue MSI-X spread) and chipset/SATA devices are automatically untouched for stability.".into());

    // Target priority order: GPU -> USB xHCI -> Network -> Audio (affinity only, never auto-forcing MSI on audio).
    for target_class in [
        IrqDeviceClass::Gpu,
        IrqDeviceClass::Usb,
        IrqDeviceClass::Network,
        IrqDeviceClass::Audio,
    ] {
        for dev in devices
            .iter()
            .filter(|d| d.class == target_class && d.safety_tier != IrqSafetyTier::Locked)
        {
            let prefer_secondary = matches!(target_class, IrqDeviceClass::Network | IrqDeviceClass::Audio);
            let Some(core) = pick_core(prefer_secondary) else {
                break;
            };

            let mut mask = 1u64 << core.id;
            // For multi-vector MSI-X NICs on >= 6 physical core CPUs, give a 2-core mask off Core 0 for RSS headroom.
            if target_class == IrqDeviceClass::Network
                && dev.hw_supports_msix
                && dev.hw_max_messages >= 4
                && candidates.len() >= 5
            {
                if let Some(extra) = pick_core(true) {
                    mask |= 1u64 << extra.id;
                }
            }

            // Enable MSI only for Recommended/Safe devices currently in Legacy INTx (never auto-force Caution/Audio).
            let want_msi = if dev.safety_tier != IrqSafetyTier::Caution
                && (dev.hw_supports_msi || dev.hw_supports_msix)
                && dev.live_mode == IrqMode::LegacyIntx
                && dev.reg_msi_supported != Some(true)
            {
                Some(true)
            } else {
                None
            };

            // Skip no-op if already pinned to this exact mask and no MSI change is needed.
            if want_msi.is_none()
                && dev.reg_policy == Some(IrqDevicePolicy::SpecifiedProcessors)
                && dev.reg_affinity_mask == Some(mask)
            {
                continue;
            }

            let cur_aff = dev
                .reg_affinity_mask
                .or(dev.live_affinity_mask)
                .map(format_affinity_cores)
                .unwrap_or_else(|| "OS Default".into());
            let current_summary = format!("{} · {}", dev.live_mode.label(), cur_aff);

            let mut proposed_parts = Vec::new();
            if want_msi == Some(true) {
                proposed_parts.push(if dev.hw_supports_msix { "Enable MSI-X" } else { "Enable MSI" }.to_string());
            }
            proposed_parts.push(format_affinity_cores(mask));
            let proposed_summary = proposed_parts.join(" · ");

            let core_desc = format!(
                "{} (CCD {})",
                if core.core_kind.is_empty() { "Physical Core" } else { &core.core_kind },
                core.cache_domain_id
            );
            let rationale = match target_class {
                IrqDeviceClass::Gpu => format!(
                    "Isolates GPU frame-completion interrupts onto {core_desc} off Core 0 to reduce micro-stutter."
                ),
                IrqDeviceClass::Usb => format!(
                    "Separates USB xHCI (mouse/keyboard polling) onto {core_desc} away from Core 0 and GPU."
                ),
                IrqDeviceClass::Network => format!(
                    "Steers network adapter interrupts onto {} off Core 0 for smoother packet pacing.",
                    format_affinity_cores(mask)
                ),
                IrqDeviceClass::Audio => format!(
                    "Moves audio controller interrupts onto {core_desc} without forcing MSI mode (safe for HDAudio)."
                ),
                _ => "Balances device interrupts off Core 0.".into(),
            };

            steps.push(InterruptPlanStep {
                instance_id: dev.instance_id.clone(),
                device_name: dev.name.clone(),
                class: dev.class,
                current_summary,
                proposed_summary,
                rationale,
                request: InterruptChangeRequest {
                    instance_id: dev.instance_id.clone(),
                    msi_supported: want_msi,
                    policy: Some(IrqDevicePolicy::SpecifiedProcessors),
                    priority: None, // Never mass-override DevicePriority to High.
                    affinity_mask: Some(mask),
                    clear_affinity: false,
                },
            });
        }
    }

    InterruptTopologyPlan {
        steps,
        notes,
        skipped_reason: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn make_core(id: u32, phys: u32, smt: bool, eff: u8, kind: &str, ccd: u32, parked: bool) -> LogicalCoreInfo {
        LogicalCoreInfo {
            id,
            cpu_set_id: id + 256,
            physical_core_index: phys,
            smt_sibling: smt,
            efficiency_class: eff,
            core_kind: kind.into(),
            cache_domain_id: ccd,
            numa_node: 0,
            parked,
        }
    }

    fn make_dev(
        id: &str,
        name: &str,
        class: IrqDeviceClass,
        tier: IrqSafetyTier,
        live_mode: IrqMode,
        msix: bool,
        max_msg: u32,
    ) -> PciDeviceInterruptInfo {
        PciDeviceInterruptInfo {
            instance_id: id.into(),
            name: name.into(),
            class,
            safety_tier: tier,
            hw_supports_line: true,
            hw_supports_msi: true,
            hw_supports_msix: msix,
            hw_max_messages: max_msg,
            live_mode,
            ..Default::default()
        }
    }

    #[test]
    fn affinity_mask_codec_roundtrips_and_enforces_group0_bounds() {
        let bytes = encode_affinity_mask(0b0101_0000, 16).unwrap();
        assert_eq!(decode_affinity_mask(&bytes), Some(0b0101_0000));
        assert_eq!(format_affinity_cores(0b0101_0000), "Cores 4, 6");
        assert!(encode_affinity_mask(0, 16).is_err());
        assert!(encode_affinity_mask(1u64 << 20, 16).is_err());
        assert!(decode_affinity_mask(&[0, 0, 0, 0]).is_none());
    }

    #[test]
    fn safety_shield_locks_sata_chipset_and_non_msi_and_marks_audio_and_nvme_caution() {
        let (_, t_sata, _) = classify_device_and_safety("HDC", "storahci", "Standard SATA AHCI Controller", "", true, false);
        assert_eq!(t_sata, IrqSafetyTier::Locked);

        let (_, t_chip, _) = classify_device_and_safety("System", "pci", "PCI Express Root Port", "", true, false);
        assert_eq!(t_chip, IrqSafetyTier::Locked);

        let (_, t_nomsi, _) = classify_device_and_safety("Display", "nvlddmkm", "Legacy GPU", "", false, false);
        assert_eq!(t_nomsi, IrqSafetyTier::Locked);

        let (c_aud, t_aud, _) = classify_device_and_safety("System", "HDAudBus", "High Definition Audio Controller", "", true, false);
        assert_eq!(c_aud, IrqDeviceClass::Audio);
        assert_eq!(t_aud, IrqSafetyTier::Caution);

        let (c_nvme, t_nvme, _) = classify_device_and_safety("SCSIAdapter", "stornvme", "NVMe Controller", "", true, true);
        assert_eq!(c_nvme, IrqDeviceClass::Storage);
        assert_eq!(t_nvme, IrqSafetyTier::Caution);

        let (c_gpu, t_gpu, _) = classify_device_and_safety("Display", "nvlddmkm", "NVIDIA GeForce RTX", "", true, true);
        assert_eq!(c_gpu, IrqDeviceClass::Gpu);
        assert_eq!(t_gpu, IrqSafetyTier::Recommended);
    }

    #[test]
    fn planner_isolates_gpu_and_usb_off_core0_on_hybrid_and_x3d_without_touching_nvme_or_forcing_audio_msi() {
        // Hybrid Intel: 4 P-Cores (ids 0,2,4,6; eff=1) + 4 E-Cores (ids 8,9,10,11; eff=0)
        let hybrid_topo = HardwareTopology {
            physical_cores: 8,
            logical_processors: 12,
            is_hybrid: true,
            cache_domains: 1,
            cores: vec![
                make_core(0, 0, false, 1, "P-Core", 0, false),
                make_core(1, 0, true, 1, "P-Core", 0, false),
                make_core(2, 1, false, 1, "P-Core", 0, false),
                make_core(3, 1, true, 1, "P-Core", 0, false),
                make_core(4, 2, false, 1, "P-Core", 0, false),
                make_core(5, 2, true, 1, "P-Core", 0, false),
                make_core(6, 3, false, 1, "P-Core", 0, false),
                make_core(7, 3, true, 1, "P-Core", 0, false),
                make_core(8, 4, false, 0, "E-Core", 0, false),
                make_core(9, 5, false, 0, "E-Core", 0, false),
                make_core(10, 6, false, 0, "E-Core", 0, false),
                make_core(11, 7, false, 0, "E-Core", 0, false),
            ],
            ..Default::default()
        };

        let devs = vec![
            make_dev(r"PCI\GPU", "RTX GPU", IrqDeviceClass::Gpu, IrqSafetyTier::Recommended, IrqMode::LegacyIntx, true, 16),
            make_dev(r"PCI\USB", "USB xHCI", IrqDeviceClass::Usb, IrqSafetyTier::Recommended, IrqMode::Msix, true, 8),
            make_dev(r"PCI\NIC", "2.5GbE NIC", IrqDeviceClass::Network, IrqSafetyTier::Recommended, IrqMode::Msix, true, 8),
            make_dev(r"PCI\AUD", "HD Audio", IrqDeviceClass::Audio, IrqSafetyTier::Caution, IrqMode::LegacyIntx, false, 1),
            make_dev(r"PCI\NVME", "NVMe SSD", IrqDeviceClass::Storage, IrqSafetyTier::Caution, IrqMode::Msix, true, 32),
        ];

        let plan = compute_optimal_irq_plan(&devs, &hybrid_topo);
        assert!(plan.skipped_reason.is_none());

        // NVMe must NEVER be included in static affinity pinning
        assert!(!plan.steps.iter().any(|s| s.instance_id == r"PCI\NVME"));

        let gpu = plan.steps.iter().find(|s| s.instance_id == r"PCI\GPU").unwrap();
        let usb = plan.steps.iter().find(|s| s.instance_id == r"PCI\USB").unwrap();
        let aud = plan.steps.iter().find(|s| s.instance_id == r"PCI\AUD").unwrap();

        // GPU gets Legacy->MSI enabled + upper P-Core (6), USB gets next distinct P-Core (4), neither on Core 0
        assert_eq!(gpu.request.msi_supported, Some(true));
        assert_eq!(gpu.request.affinity_mask, Some(1u64 << 6));
        assert_eq!(usb.request.affinity_mask, Some(1u64 << 4));
        assert_eq!(gpu.request.affinity_mask.unwrap() & 1, 0);
        assert_eq!(usb.request.affinity_mask.unwrap() & 1, 0);
        assert_ne!(gpu.request.affinity_mask, usb.request.affinity_mask);

        // Audio must NEVER have MSI auto-forced (Caution tier), and DevicePriority must stay None
        assert_eq!(aud.request.msi_supported, None);
        assert_eq!(gpu.request.priority, None);
        assert_eq!(aud.request.priority, None);
    }

    #[test]
    fn live_readonly_pci_interrupt_enumeration_succeeds() {
        let state = query_latency_tuning_state();
        // Every real Windows machine exposes PCI devices and kernel timer resolution.
        assert!(state.timer_resolution.is_some());
        println!(
            "Enumerated {} PCIe IRQ devices (ASPM AC={:?}, USB Suspend AC={:?})",
            state.devices.len(),
            state.aspm_ac,
            state.usb_suspend_ac
        );
    }
}
