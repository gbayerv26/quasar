//! Shared IPC data types. Mirrors `docs/IPC_CONTRACT.md` section 2 exactly.

use serde::{Deserialize, Serialize};

// ---------------------------------------------------------------- 2.1 Topology

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LogicalCoreInfo {
    pub id: u32,
    pub cpu_set_id: u32,
    pub physical_core_index: u32,
    pub smt_sibling: bool,
    pub efficiency_class: u8,
    pub core_kind: String,
    pub cache_domain_id: u32,
    pub numa_node: u32,
    pub parked: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HardwareTopology {
    pub cpu_name: String,
    pub vendor: String,
    pub physical_cores: u32,
    pub logical_processors: u32,
    pub is_hybrid: bool,
    pub cache_domains: u32,
    pub numa_nodes: u32,
    pub l2_cache_kb: u64,
    pub l3_cache_kb: u64,
    pub total_memory_mb: u64,
    pub os_version: String,
    pub cores: Vec<LogicalCoreInfo>,
}

// ---------------------------------------------------------------- 2.2 Telemetry

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CoreTelemetry {
    pub id: u32,
    pub usage_pct: f32,
    pub dpc_pct: f32,
    pub current_mhz: u32,
    pub max_mhz: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryTelemetry {
    pub total_mb: u64,
    pub used_mb: u64,
    pub available_mb: u64,
    pub load_pct: u32,
    pub commit_used_mb: u64,
    pub commit_limit_mb: u64,
    pub cached_standby_mb: u64,
    pub modified_mb: u64,
    pub free_zero_mb: u64,
    pub kernel_paged_mb: u64,
    pub kernel_nonpaged_mb: u64,
    pub standby_by_priority_mb: [u64; 8],
    pub standby_breakdown_available: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerTelemetry {
    pub on_ac_power: bool,
    pub battery_pct: Option<u8>,
    pub battery_saver: bool,
    pub active_scheme_guid: String,
    pub active_scheme_name: String,
    pub active_overlay: String,
    pub epp_ac: Option<u32>,
    pub epp_dc: Option<u32>,
    pub idle_seconds: u64,
    pub keep_awake_active: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessEntry {
    pub pid: u32,
    pub parent_pid: u32,
    pub name: String,
    pub cpu_pct: f32,
    pub working_set_mb: f64,
    pub private_mb: f64,
    pub page_faults_per_sec: f64,
    pub io_read_kb_s: f64,
    pub io_write_kb_s: f64,
    pub threads: u32,
    pub handles: u32,
    pub priority: String,
    pub eco_qos: bool,
    pub io_priority: String,
    pub memory_priority: u8,
    pub is_foreground: bool,
    pub is_protected: bool,
    pub restrained_by_probalance: bool,
    pub cpu_cap_pct: Option<u8>,
    pub matched_rule_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TelemetrySnapshot {
    pub network: NetworkTelemetry,
    pub timestamp_ms: u64,
    pub total_cpu_pct: f32,
    pub total_dpc_pct: f32,
    pub total_io_kb_s: f64,
    pub process_count: u32,
    pub thread_count: u32,
    pub handle_count: u32,
    pub foreground_pid: u32,
    pub foreground_name: String,
    pub detected_workload: String,
    pub active_intent_mode: String,
    pub cores: Vec<CoreTelemetry>,
    pub memory: MemoryTelemetry,
    pub power: PowerTelemetry,
    pub processes: Vec<ProcessEntry>,
    // ---- v3 additions (serde default so older payloads still deserialize)
    #[serde(default)]
    pub storage: StorageLiveTelemetry,
    #[serde(default)]
    pub arbiter_cpu_pct: f32,
    #[serde(default)]
    pub arbiter_ram_mb: f64,
    #[serde(default)]
    pub vitality_score: u8,
    #[serde(default)]
    pub dpc_alert: bool,
    // ---- additional fields
    #[serde(default)]
    pub gpu: GpuLiveTelemetry,
}

// ---------------------------------------------------------------- 2.3 Privilege / theme / plans

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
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
    pub accent_hex: String,
}

impl Default for WindowsThemeInfo {
    fn default() -> Self {
        Self { is_dark: true, accent_hex: "#0078D4".into() }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PowerPlanInfo {
    pub guid: String,
    pub name: String,
    pub is_active: bool,
}

// ---------------------------------------------------------------- 2.4 Actions & rules

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessActionRequest {
    pub pid: u32,
    pub priority: Option<String>,
    pub eco_qos: Option<String>,
    pub io_priority: Option<String>,
    pub memory_priority: Option<u8>,
    pub cpu_set_ids: Option<Vec<u32>>,
    pub cpu_cap_pct: Option<u8>,
    pub trim_working_set: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessRule {
    pub id: String,
    pub process_pattern: String,
    pub enabled: bool,
    pub priority: Option<String>,
    pub eco_qos: Option<String>,
    pub io_priority: Option<String>,
    pub memory_priority: Option<u8>,
    pub cpu_set_preset: Option<String>,
    pub custom_cpu_set_ids: Option<Vec<u32>>,
    pub cpu_cap_pct: Option<u8>,
    pub exclude_probalance: bool,
    pub exclude_smart_trim: bool,
    pub notes: String,
}

// ---------------------------------------------------------------- 2.5 Config & ledger

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ArbiterConfig {
    pub intent_mode: String,
    pub sample_interval_ms: u64,
    pub theme_preference: String,
    #[serde(default = "default_accent")]
    pub accent_preset: String,
    #[serde(default = "default_io_threshold")]
    pub probalance_io_threshold_kb_s: f64,
    #[serde(default)]
    pub foreground_boost_enabled: bool,
    #[serde(default = "enabled")]
    pub background_browser_eco_enabled: bool,
    #[serde(default = "enabled")]
    pub instance_balancer_enabled: bool,
    #[serde(default = "enabled")]
    pub network_probe_enabled: bool,
    pub probalance_enabled: bool,
    pub probalance_cpu_threshold_pct: f32,
    pub probalance_system_load_pct: f32,
    pub probalance_apply_eco_qos: bool,
    pub probalance_apply_io_low: bool,
    pub smart_trim_enabled: bool,
    pub smart_trim_pressure_pct: u32,
    pub smart_trim_min_working_set_mb: f64,
    pub smart_trim_max_faults_per_sec: f64,
    pub energy_governor_enabled: bool,
    pub idle_saver_seconds: u64,
    pub keep_awake: bool,
    pub start_minimized: bool,
    pub rules: Vec<ProcessRule>,
    // ---- v3 additions: every field defaulted so v1/v2 config.json migrates cleanly.
    #[serde(default)]
    pub onboarding_completed: bool,
    #[serde(default)]
    pub pro_mode: bool,
    #[serde(default = "default_surface_material")]
    pub surface_material: String,
    #[serde(default = "default_persona")]
    pub persona: String,
    #[serde(default = "default_acoustics_bias")]
    pub acoustics_bias: u8,
    #[serde(default = "enabled")]
    pub call_aware_probalance: bool,
}

pub(crate) fn default_surface_material() -> String {
    "liquidGlass".into()
}

pub(crate) fn default_persona() -> String {
    "balanced".into()
}

pub(crate) fn default_acoustics_bias() -> u8 {
    50
}

fn default_accent() -> String {
    "windows".into()
}

pub(crate) fn default_io_threshold() -> f64 {
    25_000.0
}

fn enabled() -> bool {
    true
}

impl Default for ArbiterConfig {
    fn default() -> Self {
        Self {
            intent_mode: "adaptive".into(),
            sample_interval_ms: 1000,
            theme_preference: "system".into(),
            accent_preset: default_accent(),
            probalance_io_threshold_kb_s: default_io_threshold(),
            foreground_boost_enabled: false,
            background_browser_eco_enabled: true,
            instance_balancer_enabled: true,
            network_probe_enabled: true,
            probalance_enabled: true,
            probalance_cpu_threshold_pct: 25.0,
            probalance_system_load_pct: 55.0,
            probalance_apply_eco_qos: true,
            probalance_apply_io_low: true,
            smart_trim_enabled: true,
            smart_trim_pressure_pct: 80,
            smart_trim_min_working_set_mb: 256.0,
            smart_trim_max_faults_per_sec: 5.0,
            energy_governor_enabled: true,
            idle_saver_seconds: 180,
            keep_awake: false,
            start_minimized: false,
            rules: Vec::new(),
            onboarding_completed: false,
            pro_mode: false,
            surface_material: default_surface_material(),
            persona: default_persona(),
            acoustics_bias: default_acoustics_bias(),
            call_aware_probalance: true,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LedgerEntry {
    pub id: u64,
    pub timestamp_ms: u64,
    pub subsystem: String,
    pub action: String,
    pub target_name: String,
    pub target_pid: Option<u32>,
    pub reason: String,
    pub api_call: String,
    pub success: bool,
    pub detail: String,
    pub undoable: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_camel_case() {
        let json = serde_json::to_string(&ArbiterConfig::default()).unwrap();
        assert!(json.contains("\"intentMode\":\"adaptive\""));
        assert!(json.contains("\"smartTrimMaxFaultsPerSec\""));
        let m = serde_json::to_string(&MemoryTelemetry::default()).unwrap();
        assert!(m.contains("\"standbyByPriorityMb\":[0,0,0,0,0,0,0,0]"));
    }

    #[test]
    fn v2_config_migrates_with_v3_defaults() {
        // A v2 config.json (no v3 keys) must load with v3 defaults filled in.
        let mut v = serde_json::to_value(ArbiterConfig::default()).unwrap();
        let obj = v.as_object_mut().unwrap();
        for k in ["onboardingCompleted", "proMode", "surfaceMaterial", "persona", "acousticsBias", "callAwareProbalance"] {
            assert!(obj.remove(k).is_some(), "missing v3 key {k}");
        }
        let cfg: ArbiterConfig = serde_json::from_value(v).unwrap();
        assert!(!cfg.onboarding_completed && !cfg.pro_mode && cfg.call_aware_probalance);
        assert_eq!((cfg.surface_material.as_str(), cfg.persona.as_str(), cfg.acoustics_bias), ("liquidGlass", "balanced", 50));
        let snap = serde_json::to_string(&TelemetrySnapshot::default()).unwrap();
        for k in ["\"storage\"", "\"arbiterCpuPct\"", "\"arbiterRamMb\"", "\"vitalityScore\"", "\"dpcAlert\"", "\"primaryMediaType\"", "\"gpu\"", "\"utilPct\"", "\"vramUsedMb\"", "\"vramTotalMb\""] {
            assert!(snap.contains(k), "{k}");
        }
    }

    #[test]
    fn v4_gpu_and_nic_types_serialize_camel_case() {
        let gpu = serde_json::to_string(&GpuLiveTelemetry {
            name: "AMD Radeon RX 6700 XT".into(),
            vendor: "AMD".into(),
            util_pct: Some(12.5),
            temp_c: Some(46),
            vram_used_mb: Some(1820),
            vram_total_mb: Some(12272),
            power_w: Some(28.0),
            clock_mhz: Some(800),
        })
        .unwrap();
        for k in [
            "\"name\":\"AMD Radeon RX 6700 XT\"",
            "\"vendor\":\"AMD\"",
            "\"utilPct\":12.5",
            "\"tempC\":46",
            "\"vramUsedMb\":1820",
            "\"vramTotalMb\":12272",
            "\"powerW\":28.0",
            "\"clockMhz\":800",
        ] {
            assert!(gpu.contains(k), "missing {k} in {gpu}");
        }

        let nic = serde_json::to_string(&NicAdvancedState {
            adapter_name: "Wi-Fi".into(),
            interface_index: Some(10),
            media_type: "Wi-Fi".into(),
            is_wifi: true,
            doh_ipv6_enabled: true,
            properties: vec![NicProperty {
                registry_keyword: "MIMOPowerSaveMode".into(),
                display_name: "MIMO Power Save Mode".into(),
                current_value: "3".into(),
                current_display_value: "No SMPS".into(),
                valid_values: vec!["Auto SMPS".into(), "No SMPS".into()],
                explanation: "Controls SMPS".into(),
            }],
            ..Default::default()
        })
        .unwrap();
        for k in [
            "\"interfaceIndex\":10",
            "\"mediaType\":\"Wi-Fi\"",
            "\"isWifi\":true",
            "\"dohIpv6Enabled\":true",
            "\"registryKeyword\":\"MIMOPowerSaveMode\"",
            "\"currentDisplayValue\":\"No SMPS\"",
            "\"validValues\":[\"Auto SMPS\",\"No SMPS\"]",
        ] {
            assert!(nic.contains(k), "missing {k} in {nic}");
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessNetActivity {
    pub pid: u32,
    pub name: String,
    pub established: u32,
    pub listening: u32,
    pub total_sockets: u32,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TcpStackState {
    pub congestion_provider: String,
    pub ecn: String,
    pub auto_tuning: String,
    pub rss: String,
    pub rsc: String,
    pub pacing: String,
    pub loopback_large_mtu_v4: String,
    pub network_throttling_index: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkTelemetry {
    pub active_adapter: String,
    pub link_speed_mbps: u64,
    pub rx_kb_s: f64,
    pub tx_kb_s: f64,
    pub rx_errors: u64,
    pub tx_errors: u64,
    pub total_tcp_sockets: u32,
    pub established_sockets: u32,
    pub ping_ms: Option<f32>,
    pub jitter_ms: Option<f32>,
    pub bufferbloat_grade: String,
    pub top_processes: Vec<ProcessNetActivity>,
}


// ================================================================ v3.0.0 additions
// Mirrors `docs/V3_IPC_CONTRACT.md` sections 2.3 - 2.6 exactly.

// ---------------------------------------------------------------- 2.3 Storage & SSD/NVMe

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StorageLiveTelemetry {
    pub read_mb_s: f64,
    pub write_mb_s: f64,
    pub primary_drive_name: String,
    pub primary_media_type: String,
    pub primary_temp_c: Option<i32>,
    pub primary_wear_pct: Option<u8>,
    pub trim_enabled: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveInfo {
    pub index: u32,
    pub model: String,
    pub bus_type: String,
    pub media_type: String,
    pub is_ssd: bool,
    pub temp_c: Option<i32>,
    pub temp_warning_c: Option<i32>,
    pub wear_pct: Option<u8>,
    pub spare_pct: Option<u8>,
    pub media_errors: Option<u64>,
    pub write_cache_enabled: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VolumeInfo {
    pub drive_letter: String,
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
    pub disable_last_access: Option<u32>,
    pub reclaimable_temp_mb: f64,
    pub reclaimable_shader_mb: f64,
    pub reclaimable_win_temp_mb: f64,
}

// ---------------------------------------------------------------- 2.4 Network v3

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DnsBenchmarkResult {
    pub id: String,
    pub name: String,
    pub primary_ip: String,
    pub secondary_ip: String,
    pub doh_template: String,
    pub median_ms: Option<f32>,
    pub jitter_ms: Option<f32>,
    pub loss_pct: f32,
    pub recommended: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NicProperty {
    pub registry_keyword: String,
    pub display_name: String,
    pub current_value: String,
    pub current_display_value: String,
    pub valid_values: Vec<String>,
    pub explanation: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NicAdvancedState {
    pub adapter_name: String,
    #[serde(default)]
    pub interface_index: Option<u32>,
    #[serde(default)]
    pub media_type: String,
    #[serde(default)]
    pub is_wifi: bool,
    pub rss_enabled: Option<bool>,
    pub eee_enabled: Option<bool>,
    pub interrupt_moderation: Option<String>,
    pub active_dns_servers: Vec<String>,
    pub doh_enabled: bool,
    #[serde(default)]
    pub doh_ipv6_enabled: bool,
    #[serde(default)]
    pub properties: Vec<NicProperty>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QosPolicyInfo {
    pub name: String,
    pub app_name: String,
    pub dscp_value: u8,
}

// ---------------------------------------------------------------- 2.5 GPU & Startup

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuLiveTelemetry {
    pub name: String,
    pub vendor: String,
    pub util_pct: Option<f32>,
    pub temp_c: Option<i32>,
    pub vram_used_mb: Option<u64>,
    pub vram_total_mb: Option<u64>,
    pub power_w: Option<f32>,
    pub clock_mhz: Option<u32>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuAppPref {
    pub exe_path: String,
    pub preference: u8,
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
    pub id: String,
    pub name: String,
    pub command: String,
    pub location: String,
    pub enabled: bool,
    pub impact: String,
    pub is_protected: bool,
}

// ---------------------------------------------------------------- 2.6 Calibration

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationAnswers {
    pub persona: String,
    pub acoustics_bias: u8,
    pub auto_dns_doh: bool,
    pub enable_bbr2: bool,
    pub verify_ssd_care: bool,
    pub surface_material: String,
    pub accent_preset: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CalibrationStepPreview {
    pub id: String,
    pub title: String,
    pub description: String,
    pub category: String,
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
