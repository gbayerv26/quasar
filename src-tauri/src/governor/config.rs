use std::fs;
use std::path::{Path, PathBuf};

use crate::sys::types::{ArbiterConfig, ProcessRule};

const VALID_INTENT_MODES: &[&str] = &["adaptive", "focus", "throughput", "quiet"];
const VALID_THEMES: &[&str] = &["system", "dark", "light"];
pub(crate) const VALID_SURFACE_MATERIALS: &[&str] = &["liquidGlass", "mica", "solid"];
pub(crate) const VALID_PERSONAS: &[&str] =
    &["balanced", "developer", "creative", "productivity", "quiet"];
pub(crate) const VALID_ACCENTS: &[&str] = &[
    "windows",
    "cyberCyan",
    "cobalt",
    "emerald",
    "plasmaViolet",
    "solarAmber",
];
const VALID_PRIORITIES: &[&str] = &["Idle", "BelowNormal", "Normal", "AboveNormal", "High"];
const VALID_ECO_MODES: &[&str] = &["on", "off", "backgroundOnly"];
const VALID_IO_PRIORITIES: &[&str] = &["VeryLow", "Low", "Normal", "High"];
const VALID_CPU_PRESETS: &[&str] = &["pCores", "eCores", "ccd0", "ccd1", "noSmt", "custom"];

pub fn default_config() -> ArbiterConfig {
    ArbiterConfig::default()
}

pub fn validate_rule(mut rule: ProcessRule) -> ProcessRule {
    rule.id = rule.id.trim().to_string();
    rule.process_pattern = rule.process_pattern.trim().to_string();
    rule.priority = rule
        .priority
        .filter(|p| VALID_PRIORITIES.contains(&p.as_str()));
    rule.eco_qos = rule
        .eco_qos
        .filter(|m| VALID_ECO_MODES.contains(&m.as_str()));
    rule.io_priority = rule
        .io_priority
        .filter(|io| VALID_IO_PRIORITIES.contains(&io.as_str()));
    rule.memory_priority = rule.memory_priority.map(|m| m.clamp(1, 5));
    rule.cpu_set_preset = rule
        .cpu_set_preset
        .filter(|p| VALID_CPU_PRESETS.contains(&p.as_str()));
    rule.cpu_cap_pct = rule
        .cpu_cap_pct
        .and_then(|c| if c == 0 { None } else { Some(c.clamp(1, 100)) });
    rule
}

pub fn validate_config(mut cfg: ArbiterConfig) -> ArbiterConfig {
    if !VALID_INTENT_MODES.contains(&cfg.intent_mode.as_str()) {
        cfg.intent_mode = "adaptive".to_string();
    }
    if !VALID_ACCENTS.contains(&cfg.accent_preset.as_str()) {
        cfg.accent_preset = "windows".into();
    }
    if !VALID_SURFACE_MATERIALS.contains(&cfg.surface_material.as_str()) {
        cfg.surface_material = "liquidGlass".into();
    }
    if !VALID_PERSONAS.contains(&cfg.persona.as_str()) {
        cfg.persona = "balanced".into();
    }
    cfg.acoustics_bias = cfg.acoustics_bias.min(100);
    if !cfg.probalance_io_threshold_kb_s.is_finite() {
        cfg.probalance_io_threshold_kb_s = crate::sys::types::default_io_threshold();
    }
    cfg.probalance_io_threshold_kb_s = cfg.probalance_io_threshold_kb_s.clamp(2_000.0, 500_000.0);
    cfg.sample_interval_ms = cfg.sample_interval_ms.clamp(500, 5000);
    if !VALID_THEMES.contains(&cfg.theme_preference.as_str()) {
        cfg.theme_preference = "system".to_string();
    }

    if !cfg.probalance_cpu_threshold_pct.is_finite() {
        cfg.probalance_cpu_threshold_pct = 25.0;
    }
    cfg.probalance_cpu_threshold_pct = cfg.probalance_cpu_threshold_pct.clamp(5.0, 95.0);

    if !cfg.probalance_system_load_pct.is_finite() {
        cfg.probalance_system_load_pct = 55.0;
    }
    cfg.probalance_system_load_pct = cfg.probalance_system_load_pct.clamp(15.0, 95.0);

    cfg.smart_trim_pressure_pct = cfg.smart_trim_pressure_pct.clamp(50, 98);

    if !cfg.smart_trim_min_working_set_mb.is_finite() {
        cfg.smart_trim_min_working_set_mb = 256.0;
    }
    cfg.smart_trim_min_working_set_mb = cfg.smart_trim_min_working_set_mb.clamp(32.0, 16384.0);

    if !cfg.smart_trim_max_faults_per_sec.is_finite() {
        cfg.smart_trim_max_faults_per_sec = 5.0;
    }
    cfg.smart_trim_max_faults_per_sec = cfg.smart_trim_max_faults_per_sec.clamp(0.0, 100.0);

    cfg.idle_saver_seconds = cfg.idle_saver_seconds.clamp(30, 7200);

    cfg.rules = cfg
        .rules
        .into_iter()
        .map(validate_rule)
        .filter(|r| !r.id.is_empty() && !r.process_pattern.is_empty())
        .collect();

    cfg
}

pub fn config_path() -> PathBuf {
    let base = std::env::var_os("APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("Arbiter").join("config.json")
}

pub fn load_config() -> ArbiterConfig {
    load_config_from(&config_path())
}

pub fn load_config_from(path: &Path) -> ArbiterConfig {
    match fs::read_to_string(path) {
        Ok(raw) => match serde_json::from_str::<ArbiterConfig>(&raw) {
            Ok(parsed) => validate_config(parsed),
            Err(_) => default_config(),
        },
        Err(_) => default_config(),
    }
}

pub fn save_config(cfg: &ArbiterConfig) -> Result<(), String> {
    save_config_to(&config_path(), cfg)
}

pub fn save_config_to(path: &Path, cfg: &ArbiterConfig) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create config directory: {e}"))?;
    }
    let json = serde_json::to_string_pretty(cfg)
        .map_err(|e| format!("Failed to serialize config: {e}"))?;

    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, json.as_bytes())
        .map_err(|e| format!("Failed to write temp config: {e}"))?;
    fs::rename(&tmp_path, path)
        .map_err(|e| format!("Failed to finalize config file: {e}"))?;
    Ok(())
}

pub fn export_config_json(cfg: &ArbiterConfig) -> Result<String, String> {
    serde_json::to_string_pretty(cfg).map_err(|e| format!("Failed to export config: {e}"))
}

pub fn import_config_json(json: &str) -> Result<ArbiterConfig, String> {
    let parsed: ArbiterConfig =
        serde_json::from_str(json).map_err(|e| format!("Invalid config JSON: {e}"))?;
    Ok(validate_config(parsed))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn v1_config_keeps_preferences_and_defaults_new_fields() {
        let mut old = serde_json::to_value(default_config()).unwrap();
        for key in ["accentPreset", "probalanceIoThresholdKbS", "foregroundBoostEnabled",
                    "backgroundBrowserEcoEnabled", "instanceBalancerEnabled", "networkProbeEnabled"] {
            old.as_object_mut().unwrap().remove(key);
        }
        old["intentMode"] = "focus".into();
        let mut cfg = import_config_json(&old.to_string()).unwrap();
        assert_eq!(cfg.intent_mode, "focus");
        assert_eq!(cfg.accent_preset, "windows");
        assert_eq!(cfg.probalance_io_threshold_kb_s, 25_000.0);
        assert!(!cfg.foreground_boost_enabled);
        assert!(cfg.background_browser_eco_enabled && cfg.instance_balancer_enabled && cfg.network_probe_enabled);
        cfg.probalance_io_threshold_kb_s = 100.0;
        assert_eq!(validate_config(cfg).probalance_io_threshold_kb_s, 2_000.0);
    }

    #[test]
    fn clamps_out_of_range_values_and_invalid_enums() {
        let mut cfg = default_config();
        cfg.intent_mode = "turbo_bogus".into();
        cfg.theme_preference = "neon".into();
        cfg.sample_interval_ms = 50;
        cfg.probalance_cpu_threshold_pct = f32::NAN;
        cfg.probalance_system_load_pct = 200.0;
        cfg.smart_trim_pressure_pct = 10;
        cfg.smart_trim_min_working_set_mb = 1.0;
        cfg.smart_trim_max_faults_per_sec = -10.0;
        cfg.idle_saver_seconds = 5;
        cfg.rules.push(ProcessRule {
            id: "r1".into(),
            process_pattern: "node.exe".into(),
            enabled: true,
            priority: Some("Realtime".into()), // forbidden!
            eco_qos: Some("backgroundOnly".into()),
            io_priority: Some("Invalid".into()),
            memory_priority: Some(9),
            cpu_set_preset: Some("pCores".into()),
            custom_cpu_set_ids: None,
            cpu_cap_pct: Some(150),
            exclude_probalance: false,
            exclude_smart_trim: true,
            notes: "test".into(),
        });

        let v = validate_config(cfg);
        assert_eq!(v.intent_mode, "adaptive");
        assert_eq!(v.theme_preference, "system");
        assert_eq!(v.sample_interval_ms, 500);
        assert_eq!(v.probalance_cpu_threshold_pct, 25.0);
        assert_eq!(v.probalance_system_load_pct, 95.0);
        assert_eq!(v.smart_trim_pressure_pct, 50);
        assert_eq!(v.smart_trim_min_working_set_mb, 32.0);
        assert_eq!(v.smart_trim_max_faults_per_sec, 0.0);
        assert_eq!(v.idle_saver_seconds, 30);

        assert_eq!(v.rules.len(), 1);
        let r = &v.rules[0];
        assert_eq!(r.priority, None);
        assert_eq!(r.eco_qos.as_deref(), Some("backgroundOnly"));
        assert_eq!(r.io_priority, None);
        assert_eq!(r.memory_priority, Some(5));
        assert_eq!(r.cpu_cap_pct, Some(100));
    }

    #[test]
    fn atomic_save_load_and_json_roundtrip() {
        let dir = std::env::temp_dir().join(format!(
            "arbiter_cfg_test_{}",
            std::process::id()
        ));
        let path = dir.join("config.json");
        let mut cfg = default_config();
        cfg.intent_mode = "focus".into();
        cfg.sample_interval_ms = 1500;

        save_config_to(&path, &cfg).expect("save should succeed");
        let loaded = load_config_from(&path);
        assert_eq!(loaded.intent_mode, "focus");
        assert_eq!(loaded.sample_interval_ms, 1500);

        let exported = export_config_json(&loaded).expect("export");
        let imported = import_config_json(&exported).expect("import");
        assert_eq!(imported.intent_mode, "focus");
        assert_eq!(imported.sample_interval_ms, 1500);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn v2_config_migrates_seamlessly_with_v3_defaults_and_clamping() {
        let mut old = serde_json::to_value(default_config()).unwrap();
        for key in [
            "onboardingCompleted",
            "proMode",
            "surfaceMaterial",
            "persona",
            "acousticsBias",
            "callAwareProbalance",
        ] {
            old.as_object_mut().unwrap().remove(key);
        }
        old["intentMode"] = "throughput".into();
        let migrated = import_config_json(&old.to_string()).unwrap();
        assert_eq!(migrated.intent_mode, "throughput");
        assert!(!migrated.onboarding_completed);
        assert!(!migrated.pro_mode);
        assert_eq!(migrated.surface_material, "liquidGlass");
        assert_eq!(migrated.persona, "balanced");
        assert_eq!(migrated.acoustics_bias, 50);
        assert!(migrated.call_aware_probalance);

        let mut bad = migrated;
        bad.surface_material = "aeroglass_bogus".into();
        bad.persona = "wizard".into();
        bad.acoustics_bias = 240;
        let clamped = validate_config(bad);
        assert_eq!(clamped.surface_material, "liquidGlass");
        assert_eq!(clamped.persona, "balanced");
        assert_eq!(clamped.acoustics_bias, 100);
    }
}
