# Archived IPC, Rust engine and frontend contract

Historical development notes. For the public release and build instructions, see the [README](../README.md).

> **Single Source of Truth** on branch `release/v3.0.0`.
> All 5 swarm agents MUST adhere strictly to these types (`#[serde(rename_all = "camelCase")]`), Rust `crate::sys` signatures, Tauri commands, and Tauri events.

---

## 1. Disjoint File Ownership

| Worker | Model | Exclusive Owned Files |
| :--- | :--- | :--- |
| **`storage-net-sys`** | `claude-opus-5-5-high` | `src-tauri/src/sys/types.rs`, `src-tauri/src/sys/mod.rs`, `src-tauri/src/sys/storage.rs`, `src-tauri/src/sys/network.rs`, `src-tauri/src/sys/gpu.rs`, `src-tauri/src/sys/startup.rs`, `src-tauri/src/sys/theme.rs`, `src-tauri/src/sys/telemetry.rs` |
| **`governor-ipc`** | `gemini-4-hydrogen-high` | `src-tauri/src/governor/**`, `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/main.rs` |
| **`ui-core-shell`** | `claude-sonnet-5-5-high` | `src/types/arbiter.ts`, `src/lib/**`, `src/stores/arbiter.ts`, `src/index.css`, `src/main.tsx`, `src/App.tsx`, `src/components/ui.tsx`, `src/components/TitleBar.tsx`, `src/components/Shell.tsx`, `src/components/UPlotDeck.tsx`, `src/views/IgnitionWizard.tsx`, `src/views/CommandDeckView.tsx` |
| **`gpu-4d-lab`** | `gemini-4-neon-high` | `src/components/Spacetime4DCanvas.tsx`, `src/views/HardwareLabView.tsx` |
| **`pro-views-qa`** | `gemini-4-neon-high` | `src/components/ProcessInspector.tsx`, `src/views/ProcessesView.tsx`, `src/views/MemoryView.tsx`, `src/views/StorageView.tsx`, `src/views/NetworkView.tsx`, `src/views/EnergyView.tsx`, `src/views/StartupView.tsx`, `src/views/RulesLedgerView.tsx`, `src/views/SettingsView.tsx`, `CHANGELOG.md`, `README.md` |

---

## 2. New v3.0.0 Shared Types (`#[serde(rename_all = "camelCase")]`)

All v2.0.0 types (`LogicalCoreInfo`, `HardwareTopology`, `CoreTelemetry`, `MemoryTelemetry`, `PowerTelemetry`, `ProcessEntry`, `ProcessNetActivity`, `TcpStackState`, `NetworkTelemetry`, `PrivilegeStatus`, `WindowsThemeInfo`, `PowerPlanInfo`, `ProcessActionRequest`, `ProcessRule`, `LedgerEntry`) are **preserved intact** with the following additions:

### 2.1 `ArbiterConfig` v3 Additions (all `#[serde(default = "...")]` for seamless v1/v2 upgrade!)
```rust
pub onboarding_completed: bool,         // default: false (triggers Ignition Wizard on first launch)
pub pro_mode: bool,                     // default: false (false = Standard Command Deck, true = Pro Mode)
pub surface_material: String,           // "liquidGlass" | "mica" | "solid" (default: "liquidGlass")
pub persona: String,                    // "balanced" | "developer" | "creative" | "productivity" | "quiet" (default: "balanced")
pub acoustics_bias: u8,                 // 0 (Whisper Quiet) ..= 100 (Max Responsiveness), default: 50
pub call_aware_probalance: bool,        // default: true (protects Zoom/Teams/Discord/OBS calls)
```

### 2.2 `TelemetrySnapshot` v3 Additions
```rust
pub storage: StorageLiveTelemetry,      // Live aggregate disk MB/s, primary drive temp & health
pub arbiter_cpu_pct: f32,               // Quasar's OWN CPU % (self-efficiency monitor)
pub arbiter_ram_mb: f64,                // Quasar's OWN Working Set MB
pub vitality_score: u8,                 // 0..=100 holistic PC pulse score
pub dpc_alert: bool,                    // true when total_dpc_pct >= 5.0
```

### 2.3 Storage & SSD/NVMe Types
```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageLiveTelemetry {
    pub read_mb_s: f64,
    pub write_mb_s: f64,
    pub primary_drive_name: String,
    pub primary_media_type: String,     // "NVMe SSD" | "SATA SSD" | "HDD" | "Unknown"
    pub primary_temp_c: Option<i32>,
    pub primary_wear_pct: Option<u8>,   // 0..=100 (% endurance used)
    pub trim_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub index: u32,                     // PhysicalDrive index
    pub model: String,
    pub bus_type: String,               // "NVMe" | "SATA" | "USB" | "RAID" | "Unknown"
    pub media_type: String,             // "NVMe SSD" | "SATA SSD" | "HDD" | "Unknown"
    pub is_ssd: bool,                   // true => NEVER defrag, ReTrim ONLY!
    pub temp_c: Option<i32>,
    pub temp_warning_c: Option<i32>,
    pub wear_pct: Option<u8>,           // NVMe PercentageUsed (0..=100)
    pub spare_pct: Option<u8>,          // NVMe AvailableSpare (0..=100)
    pub media_errors: Option<u64>,
    pub write_cache_enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInfo {
    pub drive_letter: String,           // e.g. "C:"
    pub total_gb: f64,
    pub free_gb: f64,
    pub used_pct: u32,
    pub is_ssd: bool,
    pub bypass_io_supported: Option<bool>,
    pub bypass_io_blocker: Option<String>,
    pub eight_dot_three_disabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageHealthReport {
    pub drives: Vec<DriveInfo>,
    pub volumes: Vec<VolumeInfo>,
    pub trim_enabled: bool,
    pub disable_last_access: Option<u32>, // 0..=3 (1 or 3 = disabled)
    pub reclaimable_temp_mb: f64,
    pub reclaimable_shader_mb: f64,
    pub reclaimable_win_temp_mb: f64,
}
```

### 2.4 Network v3 Types (DNS Benchmark, DoH, QoS DSCP, NIC Advanced)
```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsBenchmarkResult {
    pub id: String,                     // "current" | "cloudflare" | "quad9" | "google" | "adguard"
    pub name: String,
    pub primary_ip: String,
    pub secondary_ip: String,
    pub doh_template: String,
    pub median_ms: Option<f32>,
    pub jitter_ms: Option<f32>,
    pub loss_pct: f32,
    pub recommended: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NicAdvancedState {
    pub adapter_name: String,
    pub rss_enabled: Option<bool>,
    pub eee_enabled: Option<bool>,
    pub interrupt_moderation: Option<String>,
    pub active_dns_servers: Vec<String>,
    pub doh_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QosPolicyInfo {
    pub name: String,
    pub app_name: String,
    pub dscp_value: u8,                 // 46 (EF) or 34 (AF41)
}
```

### 2.5 GPU & Startup Types
```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAppPref {
    pub exe_path: String,
    pub preference: u8,                 // 0 = System Default, 1 = Power Saving (iGPU), 2 = High Performance (dGPU)
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemGraphicsState {
    pub hags_enabled: Option<bool>,
    pub vbs_hvci_enabled: Option<bool>,
    pub game_mode_enabled: Option<bool>,
    pub app_preferences: Vec<GpuAppPref>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupItem {
    pub id: String,                     // Stable identifier "hkcu:Name" | "hklm:Name"
    pub name: String,
    pub command: String,
    pub location: String,               // "HKCU Run" | "HKLM Run"
    pub enabled: bool,
    pub impact: String,                 // "High" | "Medium" | "Low"
    pub is_protected: bool,             // true for OS/Security items (cannot disable)
}
```

### 2.6 First-Launch 4-Question Calibration Blueprint
```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationAnswers {
    pub persona: String,                // "developer" | "creative" | "productivity" | "quiet" | "balanced"
    pub acoustics_bias: u8,             // 0..=100
    pub auto_dns_doh: bool,
    pub enable_bbr2: bool,
    pub verify_ssd_care: bool,
    pub surface_material: String,       // "liquidGlass" | "mica" | "solid"
    pub accent_preset: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationStepPreview {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,               // "CPU" | "Memory" | "Storage" | "Network" | "Power" | "UI"
    pub requires_elevation: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationBlueprint {
    pub recommended_intent_mode: String,
    pub target_epp_ac: u32,
    pub steps: Vec<CalibrationStepPreview>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationApplyResult {
    pub applied_count: usize,
    pub skipped_elevation_count: usize,
    pub entries: Vec<LedgerEntry>,
    pub config: ArbiterConfig,
}
```

---

## 3. New `crate::sys` Rust Public API (`storage-net-sys` -> `governor-ipc`)

- **`sys::theme`**:
  - `pub fn read_windows_theme() -> WindowsThemeInfo`
  - `pub fn apply_window_backdrop(hwnd_raw: isize, is_dark: bool, material: &str)` (`"liquidGlass"` -> `DWMSBT_TRANSIENTWINDOW` Acrylic, `"mica"` -> `DWMSBT_MAINWINDOW` Mica, `"solid"` -> `DWMSBT_NONE`)
  - Keep `pub fn apply_window_mica(hwnd_raw: isize, is_dark: bool)` calling `apply_window_backdrop(hwnd_raw, is_dark, "mica")` for backward compatibility.
- **`sys::storage`**:
  - `pub fn query_storage_health() -> StorageHealthReport`
  - `pub fn query_storage_live() -> StorageLiveTelemetry` (lightweight cached drive info + live disk delta)
  - `pub fn optimize_volume(drive_letter: &str) -> Result<String, String>` (SSD => ReTrim `/L` ONLY; HDD => Defrag `/O` ONLY!)
  - `pub fn ensure_trim_enabled() -> Result<String, String>`
  - `pub fn set_disable_last_access(disabled: bool) -> Result<(String, u32), String>` (returns `(msg, prev_val)`)
  - `pub fn set_8dot3_volume(drive_letter: &str, disable: bool) -> Result<String, String>` (refuses `C:` unless non-OS volume; safe!)
  - `pub fn clean_safe_caches(include_shader: bool) -> Result<String, String>` (cleans only safe temp/D3DSCache, skipping locked files cleanly)
- **`sys::network`** (additions to existing v2 exports):
  - `pub fn benchmark_dns_providers() -> Vec<DnsBenchmarkResult>`
  - `pub fn set_dns_provider_doh(provider_id: &str) -> Result<String, String>` (`"dhcp" | "cloudflare" | "quad9" | "google" | "adguard"`)
  - `pub fn query_nic_advanced() -> NicAdvancedState`
  - `pub fn set_nic_eee(enabled: bool) -> Result<String, String>`
  - `pub fn set_nic_interrupt_moderation(enabled: bool) -> Result<String, String>`
  - `pub fn list_qos_policies() -> Vec<QosPolicyInfo>`
  - `pub fn add_qos_policy(name: &str, app_name: &str, dscp_value: u8) -> Result<String, String>`
  - `pub fn remove_qos_policy(name: &str) -> Result<String, String>`
  - `pub fn reset_tcp_defaults() -> Result<String, String>`
- **`sys::gpu`**:
  - `pub fn query_graphics_state() -> SystemGraphicsState`
  - `pub fn set_app_gpu_preference(exe_path: &str, preference: u8) -> Result<(String, Option<u8>), String>`
- **`sys::startup`**:
  - `pub fn list_startup_items() -> Vec<StartupItem>`
  - `pub fn set_startup_item_enabled(id: &str, enabled: bool) -> Result<String, String>`

---

## 4. Tauri v3 IPC Commands (All 29 v2 Commands + 19 New v3 Commands = 48 Total)

Keep all 29 v2 commands verbatim, plus add:
30. `get_storage_health() -> StorageHealthReport`
31. `optimize_volume(drive_letter: String) -> LedgerEntry`
32. `ensure_trim_enabled() -> LedgerEntry`
33. `set_disable_last_access(disabled: bool) -> LedgerEntry`
34. `set_volume_8dot3(drive_letter: String, disable: bool) -> LedgerEntry`
35. `clean_safe_caches(include_shader: bool) -> LedgerEntry`
36. `benchmark_dns() -> Vec<DnsBenchmarkResult>`
37. `set_dns_doh(provider_id: String) -> LedgerEntry`
38. `get_nic_advanced() -> NicAdvancedState`
39. `set_nic_eee(enabled: bool) -> LedgerEntry`
40. `set_nic_interrupt_moderation(enabled: bool) -> LedgerEntry`
41. `get_qos_policies() -> Vec<QosPolicyInfo>`
42. `add_qos_policy(name: String, app_name: String, dscp_value: u8) -> LedgerEntry`
43. `remove_qos_policy(name: String) -> LedgerEntry`
44. `reset_tcp_defaults() -> LedgerEntry`
45. `get_graphics_state() -> SystemGraphicsState`
46. `set_app_gpu_preference(exe_path: String, preference: u8) -> LedgerEntry`
47. `get_startup_items() -> Vec<StartupItem>`
48. `set_startup_item_enabled(id: String, enabled: bool) -> LedgerEntry`
49. `preview_calibration(answers: CalibrationAnswers) -> CalibrationBlueprint`
50. `apply_calibration(answers: CalibrationAnswers) -> CalibrationApplyResult`
51. `restore_windows_defaults() -> Vec<LedgerEntry>`
52. `set_surface_material(material: String) -> ArbiterConfig` (updates config AND calls `apply_window_backdrop` immediately!)
