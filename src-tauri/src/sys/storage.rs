//! SSD / NVMe / HDD storage intelligence (Windows 11, ring-3, zero snake oil).
//!
//! * Physical drive discovery via `\\.\PhysicalDriveN` + `IOCTL_STORAGE_QUERY_PROPERTY`
//!   (device descriptor, seek penalty = exact SSD vs HDD, temperature, NVMe health log page),
//!   write-cache readback, and a volume-handle fallback when un-elevated.
//! * SSDs are NEVER defragmented: `optimize_volume` issues ReTrim (`/L`) for SSDs and classic
//!   optimization (`/O`) only for drives that report a seek penalty (HDD).
//! * `query_storage_live` is tick-safe: cached metadata + `IOCTL_DISK_PERFORMANCE` byte deltas,
//!   never spawning a process.

use super::types::{DriveInfo, StorageHealthReport, StorageLiveTelemetry, VolumeInfo};
use super::{is_elevated, reg_read_dword, run_system, wide, OwnedHandle, MB};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::{
    CreateFileW, GetDiskFreeSpaceExW, GetDriveTypeW, GetLogicalDrives, FILE_FLAGS_AND_ATTRIBUTES, FILE_SHARE_READ,
    FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows::Win32::System::Registry::HKEY_LOCAL_MACHINE;
use windows::Win32::System::IO::DeviceIoControl;

const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x002D_1400;
const IOCTL_STORAGE_GET_DEVICE_NUMBER: u32 = 0x002D_1080;
const IOCTL_DISK_GET_CACHE_INFORMATION: u32 = 0x0007_40D4;
const IOCTL_DISK_PERFORMANCE: u32 = 0x0007_0020;

const PROP_DEVICE: i32 = 0; // StorageDeviceProperty
const PROP_WRITE_CACHE: i32 = 4; // StorageDeviceWriteCacheProperty
const PROP_SEEK_PENALTY: i32 = 7; // StorageDeviceSeekPenaltyProperty
const PROP_PROTOCOL_SPECIFIC: i32 = 50; // StorageDeviceProtocolSpecificProperty
const PROP_TEMPERATURE: i32 = 52; // StorageDeviceTemperatureProperty

const GENERIC_READ: u32 = 0x8000_0000;
const DRIVE_FIXED: u32 = 3;
const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
const FS_KEY: &str = r"SYSTEM\CurrentControlSet\Control\FileSystem";
/// Files touched within this window are never counted or deleted (in-flight installers, live caches).
const MIN_FILE_AGE: Duration = Duration::from_secs(3600);

// ------------------------------------------------------------------ low-level helpers

fn open_device(path: &str, access: u32) -> Option<OwnedHandle> {
    let w = wide(path);
    // SAFETY: valid NUL-terminated path; the returned handle is immediately owned (RAII).
    unsafe {
        CreateFileW(
            PCWSTR(w.as_ptr()),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE,
            None,
            OPEN_EXISTING,
            FILE_FLAGS_AND_ATTRIBUTES(0),
            HANDLE::default(),
        )
    }
    .ok()
    .map(OwnedHandle)
}

/// Prefer `GENERIC_READ` (needed for cache info / NVMe log pages); fall back to query-only access,
/// which works un-elevated for every `FILE_ANY_ACCESS` IOCTL.
fn open_device_best(path: &str) -> Option<OwnedHandle> {
    open_device(path, GENERIC_READ).or_else(|| open_device(path, 0))
}

fn ioctl(h: &OwnedHandle, code: u32, input: &[u8], out: &mut [u8]) -> Option<usize> {
    let mut ret = 0u32;
    // SAFETY: input/output slices are valid for their stated lengths; synchronous handle.
    unsafe {
        DeviceIoControl(
            h.raw(),
            code,
            (!input.is_empty()).then(|| input.as_ptr().cast()),
            input.len() as u32,
            Some(out.as_mut_ptr().cast()),
            out.len() as u32,
            Some(&mut ret),
            None,
        )
    }
    .ok()
    .map(|_| ret as usize)
}

fn query_property(h: &OwnedHandle, prop: i32, out_len: usize) -> Option<Vec<u8>> {
    // STORAGE_PROPERTY_QUERY { PropertyId, QueryType = PropertyStandardQuery, AdditionalParameters[1] }
    let mut q = [0u8; 12];
    q[..4].copy_from_slice(&prop.to_le_bytes());
    let mut out = vec![0u8; out_len];
    let n = ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut out)?;
    out.truncate(n);
    Some(out)
}

fn u32_at(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}
fn i16_at(b: &[u8], o: usize) -> Option<i16> {
    b.get(o..o + 2).map(|s| i16::from_le_bytes([s[0], s[1]]))
}
fn u64_at(b: &[u8], o: usize) -> Option<u64> {
    b.get(o..o + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap_or([0; 8])))
}
fn cstr_at(b: &[u8], off: u32) -> String {
    let off = off as usize;
    if off == 0 || off >= b.len() {
        return String::new();
    }
    let end = b[off..].iter().position(|&c| c == 0).map_or(b.len(), |p| off + p);
    String::from_utf8_lossy(&b[off..end]).trim().to_string()
}

fn bus_name(bus: u32) -> &'static str {
    match bus {
        17 => "NVMe",
        3 | 11 => "SATA", // ATA / SATA
        7 => "USB",
        8 | 16 => "RAID", // RAID / Storage Spaces
        _ => "Unknown",
    }
}

fn media_name(is_ssd: Option<bool>, bus: &str) -> &'static str {
    match is_ssd {
        Some(true) if bus == "NVMe" => "NVMe SSD",
        Some(true) => "SATA SSD",
        Some(false) => "HDD",
        None => "Unknown",
    }
}

fn seek_penalty(h: &OwnedHandle) -> Option<bool> {
    // DEVICE_SEEK_PENALTY_DESCRIPTOR { Version, Size, BOOLEAN IncursSeekPenalty }
    query_property(h, PROP_SEEK_PENALTY, 12).and_then(|b| b.get(8).map(|&v| v != 0))
}

fn temperature(h: &OwnedHandle) -> (Option<i32>, Option<i32>) {
    // STORAGE_TEMPERATURE_DATA_DESCRIPTOR: Critical@8, Warning@10, InfoCount@12, Info[0].Temperature@26
    let Some(b) = query_property(h, PROP_TEMPERATURE, 256) else {
        return (None, None);
    };
    let count = b.get(12..14).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]));
    let temp = (count > 0)
        .then(|| i16_at(&b, 26))
        .flatten()
        .map(i32::from)
        .filter(|t| (1..=150).contains(t));
    let warn = i16_at(&b, 10).map(i32::from).filter(|t| (1..=150).contains(t));
    (temp, warn)
}

fn write_cache(h: &OwnedHandle) -> Option<bool> {
    // DISK_CACHE_INFORMATION.WriteCacheEnabled @2 (needs read access), else
    // STORAGE_WRITE_CACHE_PROPERTY.WriteCacheEnabled @12 (0 unknown, 1 disabled, 2 enabled).
    let mut out = [0u8; 24];
    if ioctl(h, IOCTL_DISK_GET_CACHE_INFORMATION, &[], &mut out).is_some_and(|n| n >= 3) {
        return Some(out[2] != 0);
    }
    match query_property(h, PROP_WRITE_CACHE, 32).and_then(|b| u32_at(&b, 12)) {
        Some(2) => Some(true),
        Some(1) => Some(false),
        _ => None,
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct NvmeHealth {
    temp_c: Option<i32>,
    spare_pct: u8,
    wear_pct: u8,
    media_errors: u64,
}

/// NVMe SMART / Health Information log page (LID 0x02) via `StorageDeviceProtocolSpecificProperty`.
fn nvme_health(h: &OwnedHandle) -> Option<NvmeHealth> {
    const HDR: usize = 8; // PropertyId + QueryType (AdditionalParameters starts here)
    const PSD: usize = 40; // sizeof(STORAGE_PROTOCOL_SPECIFIC_DATA)
    const LOG: usize = 512;
    let mut q = vec![0u8; HDR + PSD + LOG];
    q[0..4].copy_from_slice(&PROP_PROTOCOL_SPECIFIC.to_le_bytes());
    let put = |q: &mut Vec<u8>, o: usize, v: u32| q[HDR + o..HDR + o + 4].copy_from_slice(&v.to_le_bytes());
    put(&mut q, 0, 3); // ProtocolTypeNvme
    put(&mut q, 4, 2); // NVMeDataTypeLogPage
    put(&mut q, 8, 2); // NVME_LOG_PAGE_HEALTH_INFO
    put(&mut q, 16, PSD as u32); // ProtocolDataOffset (relative to the PSD struct)
    put(&mut q, 20, LOG as u32); // ProtocolDataLength
    let mut out = vec![0u8; HDR + PSD + LOG];
    let n = ioctl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q, &mut out)?;
    // STORAGE_PROTOCOL_DATA_DESCRIPTOR { Version, Size, ProtocolSpecificData (PSD) }
    let off = u32_at(&out, HDR + 16)? as usize;
    let len = u32_at(&out, HDR + 20)? as usize;
    let start = HDR + off;
    if len < 176 || start + 176 > n.min(out.len()) {
        return None;
    }
    let log = &out[start..];
    let kelvin = u16::from_le_bytes([log[1], log[2]]) as i32;
    let errors_hi = u64_at(log, 168).unwrap_or(0);
    Some(NvmeHealth {
        temp_c: (kelvin > 273).then(|| kelvin - 273).filter(|t| (1..=150).contains(t)),
        spare_pct: log[3].min(100),
        wear_pct: log[5].min(100),
        media_errors: if errors_hi > 0 { u64::MAX } else { u64_at(log, 160).unwrap_or(0) },
    })
}

fn probe_drive(index: u32, h: &OwnedHandle) -> Option<DriveInfo> {
    let desc = query_property(h, PROP_DEVICE, 1024)?;
    if desc.len() < 36 {
        return None;
    }
    let vendor = cstr_at(&desc, u32_at(&desc, 12).unwrap_or(0));
    let product = cstr_at(&desc, u32_at(&desc, 16).unwrap_or(0));
    let model = match (vendor.is_empty(), product.is_empty()) {
        (_, true) if !vendor.is_empty() => vendor,
        (true, _) => product,
        _ if product.to_ascii_lowercase().starts_with(&vendor.to_ascii_lowercase()) => product,
        _ => format!("{vendor} {product}"),
    };
    let bus = bus_name(u32_at(&desc, 28).unwrap_or(0));
    // NVMe is always flash; otherwise trust the seek-penalty descriptor exactly.
    let is_ssd = match seek_penalty(h) {
        Some(penalty) => Some(!penalty),
        None if bus == "NVMe" => Some(true),
        None => None,
    };
    let (mut temp_c, temp_warning_c) = temperature(h);
    let health = (bus == "NVMe").then(|| nvme_health(h)).flatten();
    if temp_c.is_none() {
        temp_c = health.and_then(|x| x.temp_c);
    }
    Some(DriveInfo {
        index,
        model: if model.is_empty() { format!("PhysicalDrive{index}") } else { model },
        bus_type: bus.into(),
        media_type: media_name(is_ssd, bus).into(),
        is_ssd: is_ssd == Some(true),
        temp_c,
        temp_warning_c,
        wear_pct: health.map(|x| x.wear_pct),
        spare_pct: health.map(|x| x.spare_pct),
        media_errors: health.map(|x| x.media_errors),
        write_cache_enabled: write_cache(h),
    })
}

fn device_number(h: &OwnedHandle) -> Option<u32> {
    // STORAGE_DEVICE_NUMBER { DeviceType, DeviceNumber, PartitionNumber }
    let mut out = [0u8; 12];
    ioctl(h, IOCTL_STORAGE_GET_DEVICE_NUMBER, &[], &mut out)
        .filter(|&n| n >= 8)
        .and_then(|_| u32_at(&out, 4))
}

fn volume_path(letter: char) -> String {
    format!(r"\\.\{letter}:")
}

/// Fixed (non-removable, non-network) drive letters from `GetLogicalDrives`.
fn fixed_letters() -> Vec<char> {
    // SAFETY: plain Win32 query.
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8)
        .filter(|i| mask & (1 << i) != 0)
        .map(|i| (b'A' + i) as char)
        .filter(|&c| {
            let root = wide(&format!("{c}:\\"));
            // SAFETY: valid NUL-terminated root path.
            unsafe { GetDriveTypeW(PCWSTR(root.as_ptr())) == DRIVE_FIXED }
        })
        .collect()
}

/// All physical drives; falls back to probing through volume handles when `PhysicalDriveN`
/// cannot be opened, so the UI always shows real drives.
fn discover_drives() -> Vec<DriveInfo> {
    let mut drives: Vec<DriveInfo> = (0..16u32)
        .filter_map(|i| open_device_best(&format!(r"\\.\PhysicalDrive{i}")).and_then(|h| probe_drive(i, &h)))
        .collect();
    if drives.is_empty() {
        for (n, letter) in fixed_letters().into_iter().enumerate() {
            let Some(h) = open_device_best(&volume_path(letter)) else { continue };
            let idx = device_number(&h).unwrap_or(1000 + n as u32);
            if !drives.iter().any(|d| d.index == idx) {
                drives.extend(probe_drive(idx, &h));
            }
        }
    }
    drives
}

fn system_drive_letter() -> char {
    std::env::var("SystemDrive")
        .ok()
        .and_then(|s| s.chars().next())
        .filter(char::is_ascii_alphabetic)
        .map_or('C', |c| c.to_ascii_uppercase())
}

/// Physical drive index hosting a volume.
fn volume_drive_index(letter: char) -> Option<u32> {
    open_device(&volume_path(letter), 0).and_then(|h| device_number(&h))
}

/// SSD? for a volume: via its physical drive, else seek-penalty straight through the volume handle.
fn volume_is_ssd(letter: char, drives: &[DriveInfo]) -> Option<bool> {
    if let Some(d) = volume_drive_index(letter).and_then(|i| drives.iter().find(|d| d.index == i)) {
        if d.media_type != "Unknown" {
            return Some(d.is_ssd);
        }
    }
    let h = open_device(&volume_path(letter), 0)?;
    seek_penalty(&h).map(|p| !p)
}

/// Accepts `"C"`, `"c:"`, `"C:\"`; returns the upper-case ASCII letter. Everything else is rejected.
fn parse_drive_letter(s: &str) -> Result<char, String> {
    let t = s.trim();
    let t = t.strip_suffix('\\').unwrap_or(t);
    let t = t.strip_suffix(':').unwrap_or(t);
    let mut it = t.chars();
    match (it.next(), it.next()) {
        (Some(c), None) if c.is_ascii_alphabetic() => Ok(c.to_ascii_uppercase()),
        _ => Err(format!("Invalid drive letter {s:?} (expected a single letter A-Z)")),
    }
}

// ------------------------------------------------------------------ fsutil parsing

fn parse_trim(out: &str) -> Option<bool> {
    out.lines()
        .find(|l| l.trim_start().to_ascii_lowercase().starts_with("ntfs disabledeletenotify"))
        .and_then(|l| l.split('=').nth(1))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v == 0)
}

fn parse_last_access(out: &str) -> Option<u32> {
    out.lines()
        .find(|l| l.to_ascii_lowercase().contains("disablelastaccess"))
        .and_then(|l| l.split('=').nth(1))
        .and_then(|v| v.split_whitespace().next())
        .and_then(|v| v.parse::<u32>().ok())
        .map(|v| v & 0x3)
}

/// `fsutil bypassIo state X:\` → (supported, blocking driver).
fn parse_bypass_io(out: &str) -> (Option<bool>, Option<String>) {
    let lower = out.to_ascii_lowercase();
    if !lower.contains("bypassio on") {
        return (None, None);
    }
    let supported = !lower.contains("not currently supported") && lower.contains("currently supported");
    if supported {
        return (Some(true), None);
    }
    let blocker = out
        .lines()
        .filter_map(|l| l.split_once(':'))
        .find(|(k, _)| matches!(k.trim().to_ascii_lowercase().as_str(), "driver" | "driver name" | "blocked by"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty());
    (Some(false), blocker)
}

/// `fsutil 8dot3name query X:` → `Some(true)` when 8.3 name creation is disabled on the volume.
fn parse_8dot3(out: &str) -> Option<bool> {
    let l = out.lines().find(|l| l.to_ascii_lowercase().contains("volume state is"))?;
    let v = l.split(':').nth(1)?.split_whitespace().next()?.parse::<u32>().ok()?;
    Some(v == 1)
}

fn read_trim_registry() -> bool {
    reg_read_dword(HKEY_LOCAL_MACHINE, FS_KEY, "DisableDeleteNotification").unwrap_or(0) == 0
}

fn query_trim() -> bool {
    run_system("fsutil.exe", &["behavior", "query", "DisableDeleteNotify"])
        .ok()
        .and_then(|o| parse_trim(&o))
        .unwrap_or_else(read_trim_registry)
}

fn query_last_access() -> Option<u32> {
    reg_read_dword(HKEY_LOCAL_MACHINE, FS_KEY, "NtfsDisableLastAccessUpdate")
        .map(|v| v & 0x3)
        .or_else(|| {
            run_system("fsutil.exe", &["behavior", "query", "disablelastaccess"])
                .ok()
                .and_then(|o| parse_last_access(&o))
        })
}

// ------------------------------------------------------------------ safe cache paths

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var).map(PathBuf::from).filter(|p| p.is_absolute())
}

fn user_temp_dir() -> Option<PathBuf> {
    env_dir("TEMP").or_else(|| env_dir("TMP"))
}
fn shader_cache_dir() -> Option<PathBuf> {
    env_dir("LOCALAPPDATA").map(|p| p.join("D3DSCache"))
}
fn windows_temp_dir() -> Option<PathBuf> {
    env_dir("SystemRoot").map(|p| p.join("Temp"))
}

/// Refuses anything that is not plainly a `...\Temp` or `...\D3DSCache` directory at least two
/// levels below a drive root (guards against `TEMP=C:\` or a hijacked env var).
fn is_safe_cache_root(p: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(p) else { return false };
    if !meta.is_dir() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
        return false;
    }
    let leaf = p.file_name().and_then(|s| s.to_str()).unwrap_or("").to_ascii_lowercase();
    let depth = p.components().filter(|c| matches!(c, std::path::Component::Normal(_))).count();
    p.is_absolute() && depth >= 2 && matches!(leaf.as_str(), "temp" | "tmp" | "d3dscache")
}

fn is_old_enough(meta: &std::fs::Metadata, now: SystemTime) -> bool {
    meta.modified()
        .ok()
        .and_then(|m| now.duration_since(m).ok())
        .is_some_and(|age| age >= MIN_FILE_AGE)
}

/// Walk a cache root without following reparse points. Calls `on_file` for every eligible file and
/// returns visited directories (deepest last). Bounded by entry count and wall-clock budget.
fn walk(root: &Path, budget: Duration, mut on_file: impl FnMut(&Path, &std::fs::Metadata)) -> Vec<PathBuf> {
    let started = Instant::now();
    let now = SystemTime::now();
    let mut stack = vec![root.to_path_buf()];
    let mut dirs = Vec::new();
    let mut seen = 0usize;
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            seen += 1;
            if seen > 400_000 || started.elapsed() > budget {
                return dirs;
            }
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
            if meta.file_type().is_symlink() || meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0 {
                continue; // never follow junctions / symlinks / cloud placeholders
            }
            if meta.is_dir() {
                dirs.push(path.clone());
                stack.push(path);
            } else if is_old_enough(&meta, now) {
                on_file(&path, &meta);
            }
        }
    }
    dirs
}

/// Dry-run: MB that `clean_safe_caches` could reclaim under `root`.
fn reclaimable_mb(root: Option<PathBuf>) -> f64 {
    let Some(root) = root.filter(|p| is_safe_cache_root(p)) else { return 0.0 };
    let mut bytes = 0u64;
    walk(&root, Duration::from_millis(1500), |_, m| bytes += m.len());
    bytes as f64 / MB
}

// ------------------------------------------------------------------ public API

/// Full on-demand storage report (may spawn `fsutil`; never call from the 1 s tick).
pub fn query_storage_health() -> StorageHealthReport {
    let drives = discover_drives();
    let elevated = is_elevated();
    let volumes = fixed_letters()
        .into_iter()
        .map(|letter| {
            let root = wide(&format!("{letter}:\\"));
            let (mut total, mut free) = (0u64, 0u64);
            // SAFETY: valid root path and out-pointers.
            let _ = unsafe { GetDiskFreeSpaceExW(PCWSTR(root.as_ptr()), None, Some(&mut total), Some(&mut free)) };
            let (bypass_io_supported, bypass_io_blocker) = if elevated {
                run_system("fsutil.exe", &["bypassIo", "state", &format!("{letter}:\\")])
                    .map_or((None, None), |o| parse_bypass_io(&o))
            } else {
                (None, None)
            };
            let eight_dot_three_disabled = elevated
                .then(|| run_system("fsutil.exe", &["8dot3name", "query", &format!("{letter}:")]).ok())
                .flatten()
                .and_then(|o| parse_8dot3(&o));
            VolumeInfo {
                drive_letter: format!("{letter}:"),
                total_gb: total as f64 / (MB * 1024.0),
                free_gb: free as f64 / (MB * 1024.0),
                used_pct: free
                    .saturating_mul(100)
                    .checked_div(total)
                    .map_or(0, |free_pct| 100u32.saturating_sub(free_pct as u32)),
                is_ssd: volume_is_ssd(letter, &drives) == Some(true),
                bypass_io_supported,
                bypass_io_blocker,
                eight_dot_three_disabled,
            }
        })
        .collect();
    StorageHealthReport {
        drives,
        volumes,
        trim_enabled: query_trim(),
        disable_last_access: query_last_access(),
        reclaimable_temp_mb: reclaimable_mb(user_temp_dir()),
        reclaimable_shader_mb: reclaimable_mb(shader_cache_dir()),
        reclaimable_win_temp_mb: reclaimable_mb(windows_temp_dir()),
    }
}

// ---- live (tick-safe) telemetry

#[derive(Default)]
struct LiveState {
    drives: Vec<DriveInfo>,
    primary: Option<u32>,
    meta_at: Option<Instant>,
    temp_at: Option<Instant>,
    trim: bool,
    trim_at: Option<Instant>,
    prev: Option<(Instant, u64, u64)>,
    rates: (f64, f64),
    counters_ok: bool,
}

static LIVE: Mutex<Option<LiveState>> = Mutex::new(None);

fn stale(t: Option<Instant>, every: Duration) -> bool {
    t.is_none_or(|t| t.elapsed() >= every)
}

/// Sum of `DISK_PERFORMANCE.BytesRead/BytesWritten` across physical drives (or fixed volumes).
fn disk_bytes(drives: &[DriveInfo]) -> Option<(u64, u64)> {
    let read = |h: &OwnedHandle| {
        let mut out = [0u8; 96];
        ioctl(h, IOCTL_DISK_PERFORMANCE, &[], &mut out)
            .filter(|&n| n >= 16)
            .map(|_| (u64_at(&out, 0).unwrap_or(0), u64_at(&out, 8).unwrap_or(0)))
    };
    let sum = |it: &mut dyn Iterator<Item = (u64, u64)>| {
        it.fold(None, |acc: Option<(u64, u64)>, (r, w)| {
            let (ar, aw) = acc.unwrap_or((0, 0));
            Some((ar.saturating_add(r), aw.saturating_add(w)))
        })
    };
    sum(&mut drives
        .iter()
        .filter(|d| d.index < 1000)
        .filter_map(|d| open_device(&format!(r"\\.\PhysicalDrive{}", d.index), 0))
        .filter_map(|h| read(&h)))
    .or_else(|| sum(&mut fixed_letters().into_iter().filter_map(|l| open_device(&volume_path(l), 0)).filter_map(|h| read(&h))))
}

/// `true` when the last live sample came from real disk counters (else telemetry should fall back
/// to aggregate process I/O).
pub(crate) fn live_counters_available() -> bool {
    LIVE.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.counters_ok)
}

/// Lightweight live storage telemetry: cached metadata (120 s), primary temperature (15 s),
/// TRIM from the registry (30 s), and disk byte deltas every call. Never spawns a process.
pub fn query_storage_live() -> StorageLiveTelemetry {
    let mut guard = LIVE.lock().unwrap_or_else(|e| e.into_inner());
    let s = guard.get_or_insert_with(LiveState::default);
    let now = Instant::now();

    if stale(s.meta_at, Duration::from_secs(120)) {
        s.drives = discover_drives();
        s.primary = volume_drive_index(system_drive_letter()).or_else(|| s.drives.first().map(|d| d.index));
        s.meta_at = Some(now);
        s.temp_at = Some(now);
    } else if stale(s.temp_at, Duration::from_secs(15)) {
        s.temp_at = Some(now);
        if let Some(d) = s.drives.iter_mut().find(|d| Some(d.index) == s.primary && d.index < 1000) {
            if let Some(h) = open_device(&format!(r"\\.\PhysicalDrive{}", d.index), 0) {
                let (t, _) = temperature(&h);
                if t.is_some() {
                    d.temp_c = t;
                }
            }
        }
    }
    if stale(s.trim_at, Duration::from_secs(30)) {
        s.trim = read_trim_registry();
        s.trim_at = Some(now);
    }

    match disk_bytes(&s.drives) {
        Some((r, w)) => {
            s.counters_ok = true;
            if let Some((t, pr, pw)) = s.prev {
                let dt = now.duration_since(t).as_secs_f64();
                if dt >= 0.05 {
                    s.rates = (r.saturating_sub(pr) as f64 / MB / dt, w.saturating_sub(pw) as f64 / MB / dt);
                    s.prev = Some((now, r, w));
                }
            } else {
                s.prev = Some((now, r, w));
            }
        }
        None => {
            s.counters_ok = false;
            s.rates = (0.0, 0.0);
        }
    }

    let primary = s.drives.iter().find(|d| Some(d.index) == s.primary);
    StorageLiveTelemetry {
        read_mb_s: s.rates.0,
        write_mb_s: s.rates.1,
        primary_drive_name: primary.map(|d| d.model.clone()).unwrap_or_default(),
        primary_media_type: primary.map_or_else(|| "Unknown".into(), |d| d.media_type.clone()),
        primary_temp_c: primary.and_then(|d| d.temp_c),
        primary_wear_pct: primary.and_then(|d| d.wear_pct),
        trim_enabled: s.trim,
    }
}

// ---- actions

/// SSD => ReTrim (`/L`) ONLY. HDD => classic optimization (`/O`) ONLY. Never anything else.
fn optimize_flag(is_ssd: bool) -> &'static str {
    if is_ssd {
        "/L"
    } else {
        "/O"
    }
}

pub fn optimize_volume(drive_letter: &str) -> Result<String, String> {
    let letter = parse_drive_letter(drive_letter)?;
    if !fixed_letters().contains(&letter) {
        return Err(format!("{letter}: is not a fixed local volume"));
    }
    if !is_elevated() {
        return Err("Administrator privileges are required to optimize volumes".into());
    }
    let is_ssd = volume_is_ssd(letter, &discover_drives())
        .ok_or_else(|| format!("Cannot determine whether {letter}: is an SSD or HDD; refusing to optimize"))?;
    let flag = optimize_flag(is_ssd);
    run_system("defrag.exe", &[&format!("{letter}:"), flag])?;
    Ok(if is_ssd {
        format!("ReTrim completed on SSD {letter}: (defrag {letter}: /L; SSDs are never defragmented)")
    } else {
        format!("Optimization completed on HDD {letter}: (defrag {letter}: /O)")
    })
}

pub fn ensure_trim_enabled() -> Result<String, String> {
    if query_trim() {
        return Ok("TRIM is already enabled (NTFS DisableDeleteNotify = 0)".into());
    }
    if !is_elevated() {
        return Err("Administrator privileges are required to enable TRIM".into());
    }
    run_system("fsutil.exe", &["behavior", "set", "DisableDeleteNotify", "0"])?;
    Ok("TRIM enabled (NTFS DisableDeleteNotify = 0)".into())
}

/// Returns `(msg, previous DisableLastAccess value 0..=3)`.
pub fn set_disable_last_access(disabled: bool) -> Result<(String, u32), String> {
    let prev = query_last_access().unwrap_or(2);
    if !is_elevated() {
        return Err("Administrator privileges are required to change DisableLastAccess".into());
    }
    let v = if disabled { "1" } else { "0" };
    run_system("fsutil.exe", &["behavior", "set", "disablelastaccess", v])?;
    Ok((
        format!(
            "NTFS last-access updates {} (DisableLastAccess = {v}, was {prev})",
            if disabled { "disabled" } else { "enabled" }
        ),
        prev,
    ))
}

fn check_8dot3_target(letter: char) -> Result<(), String> {
    if letter == 'C' || letter == system_drive_letter() {
        return Err(format!(
            "Refusing to change 8.3 name creation on the system volume {letter}: (legacy installers depend on it)"
        ));
    }
    Ok(())
}

pub fn set_8dot3_volume(drive_letter: &str, disable: bool) -> Result<String, String> {
    let letter = parse_drive_letter(drive_letter)?;
    check_8dot3_target(letter)?;
    if !fixed_letters().contains(&letter) {
        return Err(format!("{letter}: is not a fixed local volume"));
    }
    if !is_elevated() {
        return Err("Administrator privileges are required to change 8.3 name creation".into());
    }
    run_system("fsutil.exe", &["8dot3name", "set", &format!("{letter}:"), if disable { "1" } else { "0" }])?;
    Ok(format!(
        "8.3 short-name creation {} on {letter}: (existing short names untouched)",
        if disable { "disabled" } else { "enabled" }
    ))
}

/// Deletes only files older than 1 hour inside `%TEMP%` (and `%LOCALAPPDATA%\D3DSCache` when
/// `include_shader`). Locked / in-use / read-only files are skipped. Reparse points are never
/// followed. Empty sub-directories are removed; the roots themselves are never removed.
pub fn clean_safe_caches(include_shader: bool) -> Result<String, String> {
    let mut roots = vec![user_temp_dir()];
    if include_shader {
        roots.push(shader_cache_dir());
    }
    let roots: Vec<PathBuf> = roots.into_iter().flatten().filter(|p| is_safe_cache_root(p)).collect();
    if roots.is_empty() {
        return Err("No safe cache directories found".into());
    }
    let (mut freed, mut deleted, mut skipped) = (0u64, 0u32, 0u32);
    for root in &roots {
        let mut dirs = walk(root, Duration::from_secs(20), |path, meta| match std::fs::remove_file(path) {
            Ok(()) => {
                freed += meta.len();
                deleted += 1;
            }
            Err(_) => skipped += 1,
        });
        // Deepest first; remove_dir only succeeds on empty directories.
        dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
        for d in dirs.iter().filter(|d| d.starts_with(root) && d.as_path() != root.as_path()) {
            let _ = std::fs::remove_dir(d);
        }
    }
    Ok(format!(
        "Freed {:.1} MB ({deleted} files) from {}; skipped {skipped} locked or in-use files",
        freed as f64 / MB,
        roots.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ssd_is_never_defragmented() {
        assert_eq!(optimize_flag(true), "/L");
        assert_eq!(optimize_flag(false), "/O");
        assert_ne!(optimize_flag(true), "/D");
        assert_ne!(optimize_flag(true), "/O");
    }

    #[test]
    fn drive_letter_allowlist() {
        assert_eq!(parse_drive_letter("c"), Ok('C'));
        assert_eq!(parse_drive_letter("D:"), Ok('D'));
        assert_eq!(parse_drive_letter("e:\\"), Ok('E'));
        for bad in ["", "CD", "1", "C: & whoami", "..", "C:/", "é", "C:\\Windows"] {
            assert!(parse_drive_letter(bad).is_err(), "{bad:?} must be rejected");
        }
        assert!(optimize_volume("C; rd /s").is_err());
    }

    #[test]
    fn eight_dot_three_refuses_system_drive() {
        assert!(check_8dot3_target('C').is_err());
        assert!(check_8dot3_target(system_drive_letter()).is_err());
        assert!(set_8dot3_volume("C:", true).is_err());
        assert!(set_8dot3_volume("c", false).is_err());
    }

    #[test]
    fn parses_fsutil_output() {
        let trim = "NTFS DisableDeleteNotify = 0  (Allows TRIM operations to be sent to the storage device)\r\nReFS DisableDeleteNotify = 1";
        assert_eq!(parse_trim(trim), Some(true));
        assert_eq!(parse_trim("NTFS DisableDeleteNotify = 1"), Some(false));
        assert_eq!(parse_last_access("DisableLastAccess = 2  (System Managed, Last Access Time Updates ENABLED)"), Some(2));
        let ok = "BypassIo on \"C:\\\" is currently supported\r\n    Storage Type:   NVMe\r\n    Driver Name:    stornvme.sys";
        assert_eq!(parse_bypass_io(ok), (Some(true), None));
        let blocked = "BypassIo on \"C:\\\" is not currently supported.\r\n    Status:  506 (A volume stack filter driver is not compatible with BypassIo)\r\n    Driver:  wof\r\n";
        assert_eq!(parse_bypass_io(blocked), (Some(false), Some("wof".into())));
        assert_eq!(parse_bypass_io("Error 5: Access is denied."), (None, None));
        assert_eq!(parse_8dot3("The volume state is: 1 (8dot3 name creation is disabled)."), Some(true));
        assert_eq!(parse_8dot3("The volume state is: 0 (8dot3 name creation is enabled)."), Some(false));
    }

    #[test]
    fn cache_root_guard() {
        assert!(!is_safe_cache_root(Path::new("C:\\")));
        assert!(!is_safe_cache_root(Path::new("C:\\Windows")));
        if let Some(t) = user_temp_dir() {
            assert!(is_safe_cache_root(&t), "{t:?}");
        }
    }

    #[test]
    fn live_storage_health_query() {
        let r = query_storage_health();
        assert!(!r.volumes.is_empty(), "expected at least one fixed volume");
        let sys = format!("{}:", system_drive_letter());
        let c = r.volumes.iter().find(|v| v.drive_letter == sys).expect("system volume present");
        assert!(c.total_gb > 1.0 && c.free_gb <= c.total_gb);
        assert!(!r.drives.is_empty(), "expected at least one physical drive");
        for d in &r.drives {
            assert!(!d.model.is_empty());
            assert!(["NVMe SSD", "SATA SSD", "HDD", "Unknown"].contains(&d.media_type.as_str()));
            assert_eq!(d.is_ssd, d.media_type.ends_with("SSD"));
            assert!(d.wear_pct.is_none_or(|w| w <= 100));
        }
        println!("{}", serde_json::to_string_pretty(&r).unwrap());
    }

    #[test]
    fn live_storage_tick_is_fast() {
        let _ = query_storage_live(); // primes metadata cache
        std::thread::sleep(Duration::from_millis(120));
        let t = Instant::now();
        let s = query_storage_live();
        let el = t.elapsed();
        assert!(el < Duration::from_millis(20), "tick took {el:?}");
        assert!(s.read_mb_s >= 0.0 && s.write_mb_s >= 0.0);
        println!("live: {s:?} in {el:?} (counters={})", live_counters_available());
    }
}
