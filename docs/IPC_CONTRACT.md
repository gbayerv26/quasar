# Arbiter — Shared IPC & Data Contract

> **Single source of truth** between Rust (`src-tauri/src/`) and TypeScript (`src/types/arbiter.ts`).
> All agents MUST adhere strictly to these type names, field names (camelCase over JSON via `#[serde(rename_all = "camelCase")]`), Tauri command names, and Tauri event names.

---

## 1. Module & File Ownership Boundaries

| Agent | Model | Exclusive Owned Files / Directories |
| :--- | :--- | :--- |
| **Coordinator** | Gemini 4 Neon (XHigh) | Root manifests (`package.json`, `vite.config.ts`, `tsconfig.json`, `index.html`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src-tauri/capabilities/default.json`, `src-tauri/icons/*`), `docs/RESEARCH.md`, `docs/IPC_CONTRACT.md`, `docs/AGENT_DELEGATION_PROMPT.md` |
| **`kernel-engine`** | Claude Opus 5.5 (High) | `src-tauri/src/sys/**` (`mod.rs`, `types.rs`, `privileges.rs`, `safety.rs`, `topology.rs`, `telemetry.rs`, `process_ctl.rs`, `memory.rs`, `power.rs`, `jobs.rs`, `theme.rs`) |
| **`governor-core`** | Gemini 4 Neon (High) | `src-tauri/src/governor/**` (`mod.rs`, `config.rs`, `rules.rs`, `ledger.rs`, `probalance.rs`, `smart_trim.rs`, `energy.rs`, `autopilot.rs`), `src-tauri/src/commands.rs`, `src-tauri/src/lib.rs`, `src-tauri/src/main.rs`, `src-tauri/build.rs` |
| **`fluent-ui`** | Claude Sonnet 5.5 (High) | `src/**` (`main.tsx`, `App.tsx`, `index.css`, `types/arbiter.ts`, `lib/tauri.ts`, `hooks/**`, `components/**`, `views/**`) |
| **`docs-qa`** | Gemini 4 Carbon (High) | `README.md`, `LICENSE`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, `CHANGELOG.md`, `docs/ARCHITECTURE.md`, `docs/USER_GUIDE.md`, `docs/BENCHMARKING.md`, `.github/**` + final QA audit & test verification |

---

## 2. Core Shared Types (`#[serde(rename_all = "camelCase")]`)

### 2.1 System Topology (`HardwareTopology`)
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogicalCoreInfo {
    pub id: u32,                    // Logical processor index (0..N-1)
    pub cpu_set_id: u32,            // Windows CPU Set ID (for SetProcessDefaultCpuSets)
    pub physical_core_index: u32,   // Shared by SMT siblings
    pub smt_sibling: bool,          // true if secondary thread on physical core
    pub efficiency_class: u8,       // 0 = E-core (or uniform), >0 = P-core on hybrid CPUs
    pub core_kind: String,          // "P-Core" | "E-Core" | "Core"
    pub cache_domain_id: u32,       // L3 cache / CCD index (0, 1, ...)
    pub numa_node: u32,
    pub parked: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareTopology {
    pub cpu_name: String,
    pub vendor: String,             // "AMD" | "Intel" | "ARM" | "Unknown"
    pub physical_cores: u32,
    pub logical_processors: u32,
    pub is_hybrid: bool,            // true if multiple distinct efficiency_class values exist
    pub cache_domains: u32,         // Number of L3 / CCD clusters
    pub numa_nodes: u32,
    pub l2_cache_kb: u64,
    pub l3_cache_kb: u64,
    pub total_memory_mb: u64,
    pub os_version: String,
    pub cores: Vec<LogicalCoreInfo>,
}
```

### 2.2 Live Telemetry Snapshot (`TelemetrySnapshot`)
Emitted on event `"arbiter://telemetry"` every `sampleIntervalMs` (default `1000`) and queryable via `get_telemetry_snapshot`.
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreTelemetry {
    pub id: u32,
    pub usage_pct: f32,             // 0.0..=100.0
    pub dpc_pct: f32,               // Kernel DPC/Interrupt overhead %
    pub current_mhz: u32,
    pub max_mhz: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryTelemetry {
    pub total_mb: u64,
    pub used_mb: u64,
    pub available_mb: u64,
    pub load_pct: u32,              // 0..=100
    pub commit_used_mb: u64,
    pub commit_limit_mb: u64,
    pub cached_standby_mb: u64,
    pub modified_mb: u64,
    pub free_zero_mb: u64,
    pub kernel_paged_mb: u64,
    pub kernel_nonpaged_mb: u64,
    pub standby_by_priority_mb: [u64; 8], // 8-bucket Windows Standby List breakdown (0 if un-elevated)
    pub standby_breakdown_available: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerTelemetry {
    pub on_ac_power: bool,
    pub battery_pct: Option<u8>,
    pub battery_saver: bool,
    pub active_scheme_guid: String,
    pub active_scheme_name: String,
    pub active_overlay: String,     // "efficiency" | "balanced" | "performance" | "unknown"
    pub epp_ac: Option<u32>,        // 0..=100
    pub epp_dc: Option<u32>,        // 0..=100
    pub idle_seconds: u64,
    pub keep_awake_active: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub cpu_pct: f32,               // 0.0..=100.0 (normalized to total CPU)
    pub working_set_mb: f64,
    pub private_mb: f64,
    pub page_faults_per_sec: f64,
    pub io_read_kb_s: f64,
    pub io_write_kb_s: f64,
    pub threads: u32,
    pub handles: u32,
    pub priority: String,           // "Idle" | "BelowNormal" | "Normal" | "AboveNormal" | "High" | "Realtime" | "Unknown"
    pub eco_qos: bool,
    pub io_priority: String,        // "VeryLow" | "Low" | "Normal" | "High" | "Unknown"
    pub memory_priority: u8,        // 1..=5 (0 = unknown)
    pub is_foreground: bool,
    pub is_protected: bool,         // true for OS critical & anti-cheat processes
    pub restrained_by_probalance: bool,
    pub cpu_cap_pct: Option<u8>,    // Active Job Object CPU rate cap, if any
    pub matched_rule_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub timestamp_ms: u64,
    pub total_cpu_pct: f32,
    pub total_dpc_pct: f32,
    pub total_io_kb_s: f64,
    pub process_count: u32,
    pub thread_count: u32,
    pub handle_count: u32,
    pub foreground_pid: u32,
    pub foreground_name: String,
    pub detected_workload: String,  // "Interactive" | "HeavyCompute" | "Idle" | "BatterySaving"
    pub active_intent_mode: String, // "adaptive" | "focus" | "throughput" | "quiet"
    pub cores: Vec<CoreTelemetry>,
    pub memory: MemoryTelemetry,
    pub power: PowerTelemetry,
    pub processes: Vec<ProcessEntry>,
}
```

### 2.3 Privilege, Theme & Power Plans
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PrivilegeStatus {
    pub is_elevated: bool,
    pub se_debug: bool,
    pub se_increase_base_priority: bool,
    pub se_inc_working_set: bool,
    pub se_profile_single_process: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WindowsThemeInfo {
    pub is_dark: bool,
    pub accent_hex: String,         // e.g. "#0078D4"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlanInfo {
    pub guid: String,
    pub name: String,
    pub is_active: bool,
}
```

### 2.4 Process Control Actions & Persistent Rules
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessActionRequest {
    pub pid: u32,
    pub priority: Option<String>,           // "Idle" | "BelowNormal" | "Normal" | "AboveNormal" | "High"
    pub eco_qos: Option<String>,            // "on" | "off" | "auto"
    pub io_priority: Option<String>,        // "VeryLow" | "Low" | "Normal" | "High"
    pub memory_priority: Option<u8>,        // 1..=5
    pub cpu_set_ids: Option<Vec<u32>>,      // Some(vec![]) resets CPU sets to OS default
    pub cpu_cap_pct: Option<u8>,            // Some(0) clears cap; Some(1..=100) enforces Job rate cap
    pub trim_working_set: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRule {
    pub id: String,
    pub process_pattern: String,            // Case-insensitive exe name or wildcard, e.g. "chrome.exe" or "node*.exe"
    pub enabled: bool,
    pub priority: Option<String>,
    pub eco_qos: Option<String>,            // "on" | "off" | "backgroundOnly"
    pub io_priority: Option<String>,
    pub memory_priority: Option<u8>,
    pub cpu_set_preset: Option<String>,     // "pCores" | "eCores" | "ccd0" | "ccd1" | "noSmt" | "custom"
    pub custom_cpu_set_ids: Option<Vec<u32>>,
    pub cpu_cap_pct: Option<u8>,
    pub exclude_probalance: bool,
    pub exclude_smart_trim: bool,
    pub notes: String,
}
```

### 2.5 Configuration & Explainable Decision Ledger
```rust
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArbiterConfig {
    pub intent_mode: String,                // "adaptive" | "focus" | "throughput" | "quiet"
    pub sample_interval_ms: u64,            // 500..=5000 (default 1000)
    pub theme_preference: String,           // "system" | "dark" | "light"
    pub probalance_enabled: bool,
    pub probalance_cpu_threshold_pct: f32,  // Default 25.0 (per background process when total > 55%)
    pub probalance_system_load_pct: f32,    // Default 55.0
    pub probalance_apply_eco_qos: bool,     // Default true
    pub probalance_apply_io_low: bool,      // Default true
    pub smart_trim_enabled: bool,
    pub smart_trim_pressure_pct: u32,       // Default 80
    pub smart_trim_min_working_set_mb: f64, // Default 256.0
    pub smart_trim_max_faults_per_sec: f64, // Default 5.0 (anti-thrash guard!)
    pub energy_governor_enabled: bool,
    pub idle_saver_seconds: u64,            // Default 180
    pub keep_awake: bool,                   // Default false
    pub start_minimized: bool,
    pub rules: Vec<ProcessRule>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub subsystem: String,                  // "ProBalance" | "SmartTrim" | "Energy" | "Rule" | "Manual" | "JobCap"
    pub action: String,                     // Short label, e.g. "Restrained CPU + EcoQoS"
    pub target_name: String,                // Process name or "System Power"
    pub target_pid: Option<u32>,
    pub reason: String,                     // Human-readable WHY
    pub api_call: String,                   // Exact Win32/NT API invoked
    pub success: bool,
    pub detail: String,
    pub undoable: bool,
}
```

---

## 3. Tauri IPC Commands (`invoke(...)`)

All commands return `Result<T, String>`.

1. `get_topology() -> HardwareTopology`
2. `get_telemetry_snapshot() -> TelemetrySnapshot`
3. `get_privilege_status() -> PrivilegeStatus`
4. `get_windows_theme() -> WindowsThemeInfo`
5. `get_power_plans() -> Vec<PowerPlanInfo>`
6. `get_config() -> ArbiterConfig`
7. `update_config(config: ArbiterConfig) -> ArbiterConfig`
8. `set_intent_mode(mode: String) -> ArbiterConfig`
9. `apply_process_action(req: ProcessActionRequest) -> LedgerEntry`
10. `upsert_rule(rule: ProcessRule) -> Vec<ProcessRule>`
11. `delete_rule(rule_id: String) -> Vec<ProcessRule>`
12. `export_config_json() -> String`
13. `import_config_json(json: String) -> ArbiterConfig`
14. `set_power_overlay(overlay: String) -> LedgerEntry` (`"efficiency" | "balanced" | "performance"`)
15. `set_power_scheme(guid: String) -> LedgerEntry`
16. `set_epp_value(value: u32, on_ac: bool) -> LedgerEntry` (`0..=100`)
17. `set_keep_awake(enabled: bool) -> LedgerEntry`
18. `run_memory_reclaim(mode: String) -> LedgerEntry` (`"smartTrimCold" | "purgeLowPriorityStandby" | "purgeStandbyEmergency"`)
19. `get_ledger(limit: Option<usize>) -> Vec<LedgerEntry>`
20. `undo_ledger_entry(entry_id: u64) -> LedgerEntry`
21. `clear_ledger() -> ()`
22. `request_elevation() -> ()` (launches elevated instance via `ShellExecuteW("runas")` and exits current instance cleanly)
23. `set_autostart(enabled: bool) -> bool` (manages `HKCU\Software\Microsoft\Windows\CurrentVersion\Run\Arbiter`)
24. `get_autostart() -> bool`

## 4. Tauri Events (`listen(...)`)

- `"arbiter://telemetry"` -> `TelemetrySnapshot` (pushed every `sample_interval_ms`)
- `"arbiter://ledger"` -> `LedgerEntry` (pushed immediately whenever any governor or manual action executes)
- `"arbiter://theme"` -> `WindowsThemeInfo` (pushed when Windows Light/Dark or Accent Color changes)
