use crate::governor::config::{
    validate_config, VALID_ACCENTS, VALID_PERSONAS, VALID_SURFACE_MATERIALS,
};
use crate::governor::ledger::{DecisionLedger, UndoAction};
use crate::sys::types::{
    ArbiterConfig, CalibrationAnswers, CalibrationApplyResult, CalibrationBlueprint,
    CalibrationStepPreview, DnsBenchmarkResult, HardwareTopology, LedgerEntry, PrivilegeStatus,
    StorageHealthReport,
};

pub struct RecordedStep {
    pub subsystem: &'static str,
    pub action: String,
    pub target_name: String,
    pub reason: String,
    pub api_call: &'static str,
    pub success: bool,
    pub detail: String,
    pub undo: Option<UndoAction>,
}

pub trait CalibrationOps {
    fn set_epp_ac(&self, value: u32) -> Result<String, String>;
    fn ensure_trim(&self) -> Result<String, String>;
    fn set_disable_last_access(&self, disabled: bool) -> Result<(String, u32), String>;
    fn set_bbr2(&self) -> Result<(String, crate::sys::network::NetworkUndo), String>;
    fn benchmark_dns(&self) -> Vec<DnsBenchmarkResult>;
    fn set_dns_doh(&self, provider_id: &str) -> Result<String, String>;
}

pub struct SystemCalibrationOps;

impl CalibrationOps for SystemCalibrationOps {
    fn set_epp_ac(&self, value: u32) -> Result<String, String> {
        crate::sys::power::set_epp_value(value, true)
    }

    fn ensure_trim(&self) -> Result<String, String> {
        crate::sys::storage::ensure_trim_enabled()
    }

    fn set_disable_last_access(&self, disabled: bool) -> Result<(String, u32), String> {
        crate::sys::storage::set_disable_last_access(disabled)
    }

    fn set_bbr2(&self) -> Result<(String, crate::sys::network::NetworkUndo), String> {
        crate::sys::network::set_congestion_provider("bbr2")
    }

    fn benchmark_dns(&self) -> Vec<DnsBenchmarkResult> {
        crate::sys::network::benchmark_dns_providers()
    }

    fn set_dns_doh(&self, provider_id: &str) -> Result<String, String> {
        crate::sys::network::set_dns_provider_doh(provider_id)
    }
}

fn normalize_persona(persona: &str) -> &'static str {
    VALID_PERSONAS
        .iter()
        .copied()
        .find(|&p| p == persona)
        .unwrap_or("balanced")
}

fn normalize_material(material: &str) -> &'static str {
    VALID_SURFACE_MATERIALS
        .iter()
        .copied()
        .find(|&m| m == material)
        .unwrap_or("liquidGlass")
}

fn normalize_accent(accent: &str) -> &'static str {
    VALID_ACCENTS
        .iter()
        .copied()
        .find(|&a| a == accent)
        .unwrap_or("windows")
}

pub fn preview_calibration(
    answers: &CalibrationAnswers,
    topology: &HardwareTopology,
    storage: &StorageHealthReport,
) -> CalibrationBlueprint {
    let persona = normalize_persona(&answers.persona);
    let bias = answers.acoustics_bias.min(100);

    let recommended_intent_mode = match persona {
        "quiet" => "quiet",
        "developer" => {
            if bias <= 25 {
                "quiet"
            } else if bias >= 75 {
                "throughput"
            } else {
                "focus"
            }
        }
        "creative" => {
            if bias <= 25 {
                "quiet"
            } else if bias >= 70 {
                "throughput"
            } else {
                "adaptive"
            }
        }
        "productivity" => {
            if bias <= 25 {
                "quiet"
            } else {
                "focus"
            }
        }
        _ => {
            if bias <= 20 {
                "quiet"
            } else if bias >= 80 {
                "throughput"
            } else {
                "adaptive"
            }
        }
    }
    .to_string();

    let base_epp: i32 = match persona {
        "quiet" => 80,
        "creative" => 15,
        "developer" => 25,
        "productivity" => 35,
        _ => 40,
    };
    let bias_shift: i32 = (50 - bias as i32) / 2;
    let target_epp_ac = (base_epp + bias_shift).clamp(0, 95) as u32;

    let cpu_desc = if topology.is_hybrid {
        format!(
            "Enables ProBalance 3.5 with hybrid P/E-core awareness on {} ({} logical processors) and Zoom/Teams/Discord/OBS call protection under '{}' intent.",
            topology.cpu_name, topology.logical_processors, recommended_intent_mode
        )
    } else {
        format!(
            "Enables ProBalance 3.5 across {} ({}C/{}T) with active call protection under '{}' intent.",
            topology.cpu_name, topology.physical_cores, topology.logical_processors, recommended_intent_mode
        )
    };

    let mem_pressure = if topology.total_memory_mb <= 16_384 {
        75
    } else {
        80
    };
    let min_ws = if topology.total_memory_mb <= 16_384 {
        192
    } else {
        256
    };
    let mem_desc = format!(
        "Configures SmartTrim 2.5 for {} MB RAM (trigger at {}% load, minimum {} MB cold working set, anti-thrash page-fault guard).",
        topology.total_memory_mb, mem_pressure, min_ws
    );

    let mut steps = vec![
        CalibrationStepPreview {
            id: "cpu-governor".into(),
            title: "Configure ProBalance 3.5 & Call Awareness".into(),
            description: cpu_desc,
            category: "CPU".into(),
            requires_elevation: false,
        },
        CalibrationStepPreview {
            id: "memory-smarttrim".into(),
            title: "Tune SmartTrim 2.5 Anti-Thrash Policy".into(),
            description: mem_desc,
            category: "Memory".into(),
            requires_elevation: false,
        },
        CalibrationStepPreview {
            id: "power-epp".into(),
            title: format!("Set Hardware EPP to {}% (AC)", target_epp_ac),
            description: format!(
                "Applies Energy Performance Preference ({}% AC) from acoustics bias {}/100 and switches active intent to '{}'.",
                target_epp_ac, bias, recommended_intent_mode
            ),
            category: "Power".into(),
            requires_elevation: false,
        },
    ];

    if answers.verify_ssd_care {
        let ssd_count = storage.drives.iter().filter(|d| d.is_ssd).count();
        let hdd_count = storage.drives.len().saturating_sub(ssd_count);
        steps.push(CalibrationStepPreview {
            id: "storage-trim".into(),
            title: "Verify NTFS TRIM & DisableLastAccess Hygiene".into(),
            description: format!(
                "Verifies NTFS DisableDeleteNotify=0 (TRIM active) across {ssd_count} SSD(s) / {hdd_count} HDD(s) and sets DisableLastAccess to cut metadata writes (ReTrim only, never defrags SSDs)."
            ),
            category: "Storage".into(),
            requires_elevation: true,
        });
    }

    if answers.enable_bbr2 {
        steps.push(CalibrationStepPreview {
            id: "network-bbr2".into(),
            title: "Enable BBR2 Congestion Control + Loopback Fix".into(),
            description: "Applies BBR2 TCP congestion provider on internet/internetcustom templates and disables Loopback Large MTU on IPv4/IPv6 to prevent Windows 11 localhost stalls.".into(),
            category: "Network".into(),
            requires_elevation: true,
        });
    }

    if answers.auto_dns_doh {
        steps.push(CalibrationStepPreview {
            id: "network-dns-doh".into(),
            title: "Benchmark & Apply Fastest Encrypted DoH DNS".into(),
            description: "Races Cloudflare, Quad9, Google, and AdGuard DNS servers and configures encrypted DNS-over-HTTPS on the fastest reachable provider.".into(),
            category: "Network".into(),
            requires_elevation: true,
        });
    }

    let mat = normalize_material(&answers.surface_material);
    let mat_label = match mat {
        "iosGlass" => "iOS Liquid Glass",
        "mica" => "Mica Subtle",
        "solid" => "Solid Fluent",
        _ => "Liquid Glass",
    };
    steps.push(CalibrationStepPreview {
        id: "ui-appearance".into(),
        title: format!("Apply {mat_label} Surface & Accent"),
        description: format!(
            "Activates {mat_label} DWM backdrop, '{}' accent preset, and marks calibration complete.",
            normalize_accent(&answers.accent_preset)
        ),
        category: "UI".into(),
        requires_elevation: false,
    });

    CalibrationBlueprint {
        recommended_intent_mode,
        target_epp_ac,
        steps,
    }
}

pub fn build_calibrated_config(
    base: &ArbiterConfig,
    answers: &CalibrationAnswers,
    blueprint: &CalibrationBlueprint,
    topology: &HardwareTopology,
) -> ArbiterConfig {
    let persona = normalize_persona(&answers.persona);
    let bias = answers.acoustics_bias.min(100);

    let mut cfg = base.clone();
    cfg.onboarding_completed = true;
    cfg.persona = persona.to_string();
    cfg.acoustics_bias = bias;
    cfg.surface_material = normalize_material(&answers.surface_material).to_string();
    cfg.accent_preset = normalize_accent(&answers.accent_preset).to_string();
    cfg.intent_mode = blueprint.recommended_intent_mode.clone();

    cfg.probalance_enabled = true;
    cfg.call_aware_probalance = true;
    cfg.foreground_boost_enabled = matches!(persona, "developer" | "creative") || bias >= 70;
    cfg.background_browser_eco_enabled = true;
    cfg.instance_balancer_enabled = true;
    cfg.probalance_cpu_threshold_pct = if persona == "quiet" { 20.0 } else { 25.0 };
    cfg.probalance_system_load_pct = if persona == "quiet" { 50.0 } else { 55.0 };

    cfg.smart_trim_enabled = true;
    cfg.smart_trim_pressure_pct = if topology.total_memory_mb <= 16_384 {
        75
    } else {
        80
    };
    cfg.smart_trim_min_working_set_mb = if topology.total_memory_mb <= 16_384 {
        192.0
    } else {
        256.0
    };
    cfg.energy_governor_enabled = true;

    validate_config(cfg)
}

pub fn execute_calibration_steps(
    answers: &CalibrationAnswers,
    topology: &HardwareTopology,
    storage: &StorageHealthReport,
    privileges: &PrivilegeStatus,
    prev_epp_ac: Option<u32>,
    base_config: &ArbiterConfig,
    ops: &impl CalibrationOps,
) -> (ArbiterConfig, usize, usize, Vec<RecordedStep>) {
    let blueprint = preview_calibration(answers, topology, storage);
    let new_config = build_calibrated_config(base_config, answers, &blueprint, topology);

    let mut applied_count = 0usize;
    let mut skipped_elevation_count = 0usize;
    let mut steps = Vec::new();

    // 1. Calibration profile & UI configuration
    applied_count += 1;
    steps.push(RecordedStep {
        subsystem: "Calibration",
        action: format!("Applied '{}' Calibration Blueprint", new_config.persona),
        target_name: "Arbiter Profile".into(),
        reason: format!(
            "4-question Ignition calibration (intent={}, surface={}, bias={})",
            new_config.intent_mode, new_config.surface_material, new_config.acoustics_bias
        ),
        api_call: "ArbiterConfig + DwmSetWindowAttribute",
        success: true,
        detail: format!(
            "Intent -> {}, Surface -> {}, Accent -> {}",
            new_config.intent_mode, new_config.surface_material, new_config.accent_preset
        ),
        undo: None,
    });

    // 2. Hardware EPP (AC)
    match ops.set_epp_ac(blueprint.target_epp_ac) {
        Ok(msg) => {
            applied_count += 1;
            steps.push(RecordedStep {
                subsystem: "Energy",
                action: format!("Calibration EPP (AC) -> {}%", blueprint.target_epp_ac),
                target_name: "System Power".into(),
                reason: format!("Acoustics bias {}/100", new_config.acoustics_bias),
                api_call: "PowerWriteACValueIndex(PERFEPP)",
                success: true,
                detail: msg,
                undo: prev_epp_ac.map(|previous_value| UndoAction::RestoreEpp {
                    previous_value,
                    on_ac: true,
                }),
            });
        }
        Err(err) => {
            steps.push(RecordedStep {
                subsystem: "Energy",
                action: format!("Calibration EPP (AC) -> {}%", blueprint.target_epp_ac),
                target_name: "System Power".into(),
                reason: format!("Acoustics bias {}/100", new_config.acoustics_bias),
                api_call: "PowerWriteACValueIndex(PERFEPP)",
                success: false,
                detail: err,
                undo: None,
            });
        }
    }

    // 3. Optional SSD TRIM + DisableLastAccess (requires elevation)
    if answers.verify_ssd_care {
        if !privileges.is_elevated {
            skipped_elevation_count += 1;
        } else {
            let trim_res = ops.ensure_trim();
            let last_access_res = ops.set_disable_last_access(true);
            let ok = trim_res.is_ok() || last_access_res.is_ok();
            let mut detail_parts = Vec::new();
            match &trim_res {
                Ok(m) => detail_parts.push(m.clone()),
                Err(e) => detail_parts.push(e.clone()),
            }
            let undo = match last_access_res {
                Ok((m, prev)) => {
                    detail_parts.push(m);
                    Some(UndoAction::RestoreDisableLastAccess {
                        previous_value: prev,
                    })
                }
                Err(e) => {
                    detail_parts.push(e);
                    None
                }
            };
            if ok {
                applied_count += 1;
            }
            steps.push(RecordedStep {
                subsystem: "Storage",
                action: "Verified NTFS TRIM & DisableLastAccess".into(),
                target_name: "NTFS Filesystem".into(),
                reason: "Calibration SSD care".into(),
                api_call: "fsutil behavior set DisableDeleteNotify / DisableLastAccess",
                success: ok,
                detail: detail_parts.join("; "),
                undo,
            });
        }
    }

    // 4. Optional BBR2 + Loopback Safety Fix (requires elevation)
    if answers.enable_bbr2 {
        if !privileges.is_elevated {
            skipped_elevation_count += 1;
        } else {
            match ops.set_bbr2() {
                Ok((msg, undo)) => {
                    applied_count += 1;
                    steps.push(RecordedStep {
                        subsystem: "Network",
                        action: "Enabled BBR2 + Loopback Fix".into(),
                        target_name: "Windows network stack".into(),
                        reason: "Calibration network optimization".into(),
                        api_call: "netsh int tcp set supplemental (bbr2)",
                        success: true,
                        detail: msg,
                        undo: Some(UndoAction::RestoreNetwork(undo)),
                    });
                }
                Err(err) => {
                    steps.push(RecordedStep {
                        subsystem: "Network",
                        action: "Enable BBR2 + Loopback Fix".into(),
                        target_name: "Windows network stack".into(),
                        reason: "Calibration network optimization".into(),
                        api_call: "netsh int tcp set supplemental (bbr2)",
                        success: false,
                        detail: err,
                        undo: None,
                    });
                }
            }
        }
    }

    // 5. Optional Benchmark & Fastest DoH DNS (requires elevation)
    if answers.auto_dns_doh {
        if !privileges.is_elevated {
            skipped_elevation_count += 1;
        } else {
            let results = ops.benchmark_dns();
            let best = results
                .iter()
                .filter(|r| r.id != "current" && r.median_ms.is_some() && r.loss_pct < 100.0)
                .min_by(|a, b| {
                    b.recommended.cmp(&a.recommended).then_with(|| {
                        a.median_ms
                            .unwrap_or(f32::MAX)
                            .total_cmp(&b.median_ms.unwrap_or(f32::MAX))
                    })
                });
            if let Some(winner) = best {
                match ops.set_dns_doh(&winner.id) {
                    Ok(msg) => {
                        applied_count += 1;
                        steps.push(RecordedStep {
                            subsystem: "Network",
                            action: format!("Applied Encrypted DoH ({})", winner.name),
                            target_name: winner.primary_ip.clone(),
                            reason: format!(
                                "Fastest benchmarked DNS ({:.1} ms median)",
                                winner.median_ms.unwrap_or(0.0)
                            ),
                            api_call: "netsh dns set encryption + interface DNS",
                            success: true,
                            detail: msg,
                            undo: Some(UndoAction::RestoreDnsDhcp),
                        });
                    }
                    Err(err) => {
                        steps.push(RecordedStep {
                            subsystem: "Network",
                            action: format!("Apply Encrypted DoH ({})", winner.name),
                            target_name: winner.primary_ip.clone(),
                            reason: "Calibration DoH DNS optimization".into(),
                            api_call: "netsh dns set encryption + interface DNS",
                            success: false,
                            detail: err,
                            undo: None,
                        });
                    }
                }
            } else {
                steps.push(RecordedStep {
                    subsystem: "Network",
                    action: "DNS Benchmark Found No Reachable DoH Server".into(),
                    target_name: "DNS Resolver".into(),
                    reason: "Calibration DoH DNS optimization".into(),
                    api_call: "DNS UDP/TCP Probe",
                    success: false,
                    detail: "All candidate DoH providers timed out; left DNS unchanged".into(),
                    undo: None,
                });
            }
        }
    }

    (new_config, applied_count, skipped_elevation_count, steps)
}

pub fn commit_calibration_steps(
    ledger: &mut DecisionLedger,
    steps: Vec<RecordedStep>,
) -> Vec<LedgerEntry> {
    steps
        .into_iter()
        .map(|s| {
            ledger.push(
                s.subsystem,
                &s.action,
                &s.target_name,
                None,
                &s.reason,
                s.api_call,
                s.success,
                &s.detail,
                s.undo,
            )
        })
        .collect()
}

pub fn apply_calibration(
    answers: &CalibrationAnswers,
    topology: &HardwareTopology,
    storage: &StorageHealthReport,
    privileges: &PrivilegeStatus,
    prev_epp_ac: Option<u32>,
    config: &mut ArbiterConfig,
    ledger: &mut DecisionLedger,
) -> CalibrationApplyResult {
    let (new_config, applied_count, skipped_elevation_count, steps) = execute_calibration_steps(
        answers,
        topology,
        storage,
        privileges,
        prev_epp_ac,
        config,
        &SystemCalibrationOps,
    );
    *config = new_config.clone();
    let entries = commit_calibration_steps(ledger, steps);
    CalibrationApplyResult {
        applied_count,
        skipped_elevation_count,
        entries,
        config: new_config,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governor::config::default_config;
    use crate::sys::types::DriveInfo;

    struct MockOps {
        fail_bbr2: bool,
    }

    impl CalibrationOps for MockOps {
        fn set_epp_ac(&self, value: u32) -> Result<String, String> {
            Ok(format!("EPP AC -> {value}%"))
        }

        fn ensure_trim(&self) -> Result<String, String> {
            Ok("TRIM enabled".into())
        }

        fn set_disable_last_access(&self, disabled: bool) -> Result<(String, u32), String> {
            Ok((format!("DisableLastAccess={disabled}"), 2))
        }

        fn set_bbr2(&self) -> Result<(String, crate::sys::network::NetworkUndo), String> {
            if self.fail_bbr2 {
                Err("bbr2 unavailable".into())
            } else {
                Ok((
                    "BBR2 active".into(),
                    crate::sys::network::NetworkUndo::Throttle(None),
                ))
            }
        }

        fn benchmark_dns(&self) -> Vec<DnsBenchmarkResult> {
            vec![
                DnsBenchmarkResult {
                    id: "current".into(),
                    name: "Current".into(),
                    median_ms: Some(12.0),
                    loss_pct: 0.0,
                    recommended: false,
                    ..Default::default()
                },
                DnsBenchmarkResult {
                    id: "cloudflare".into(),
                    name: "Cloudflare".into(),
                    primary_ip: "1.1.1.1".into(),
                    median_ms: Some(8.4),
                    loss_pct: 0.0,
                    recommended: true,
                    ..Default::default()
                },
                DnsBenchmarkResult {
                    id: "google".into(),
                    name: "Google".into(),
                    primary_ip: "8.8.8.8".into(),
                    median_ms: Some(15.2),
                    loss_pct: 0.0,
                    recommended: false,
                    ..Default::default()
                },
            ]
        }

        fn set_dns_doh(&self, provider_id: &str) -> Result<String, String> {
            Ok(format!("DNS DoH -> {provider_id}"))
        }
    }

    fn sample_topology(hybrid: bool, ram_mb: u64) -> HardwareTopology {
        HardwareTopology {
            cpu_name: "Test CPU".into(),
            physical_cores: 8,
            logical_processors: 16,
            is_hybrid: hybrid,
            total_memory_mb: ram_mb,
            ..Default::default()
        }
    }

    fn sample_storage() -> StorageHealthReport {
        StorageHealthReport {
            drives: vec![DriveInfo {
                index: 0,
                model: "NVMe SSD".into(),
                is_ssd: true,
                ..Default::default()
            }],
            trim_enabled: true,
            ..Default::default()
        }
    }

    #[test]
    fn preview_calibration_maps_personas_and_elevation_flags() {
        let topo = sample_topology(true, 32768);
        let storage = sample_storage();

        let dev = preview_calibration(
            &CalibrationAnswers {
                persona: "developer".into(),
                acoustics_bias: 80,
                auto_dns_doh: true,
                enable_bbr2: true,
                verify_ssd_care: true,
                surface_material: "liquidGlass".into(),
                accent_preset: "cyberCyan".into(),
            },
            &topo,
            &storage,
        );
        assert_eq!(dev.recommended_intent_mode, "throughput");
        assert_eq!(dev.target_epp_ac, 10);
        assert_eq!(dev.steps.len(), 7);
        assert_eq!(
            dev.steps.iter().filter(|s| s.requires_elevation).count(),
            3
        );

        let quiet = preview_calibration(
            &CalibrationAnswers {
                persona: "quiet".into(),
                acoustics_bias: 10,
                auto_dns_doh: false,
                enable_bbr2: false,
                verify_ssd_care: false,
                surface_material: "mica".into(),
                accent_preset: "windows".into(),
            },
            &topo,
            &storage,
        );
        assert_eq!(quiet.recommended_intent_mode, "quiet");
        assert_eq!(quiet.target_epp_ac, 95);
        assert_eq!(quiet.steps.len(), 4);
        assert_eq!(
            quiet.steps.iter().filter(|s| s.requires_elevation).count(),
            0
        );
    }

    #[test]
    fn apply_calibration_skips_elevated_steps_when_unelevated_and_applies_when_elevated() {
        let topo = sample_topology(false, 16384);
        let storage = sample_storage();
        let answers = CalibrationAnswers {
            persona: "creative".into(),
            acoustics_bias: 75,
            auto_dns_doh: true,
            enable_bbr2: true,
            verify_ssd_care: true,
            surface_material: "solid".into(),
            accent_preset: "cobalt".into(),
        };

        // Un-elevated: 3 elevated steps skipped gracefully, 2 non-elevated applied
        let unelevated = PrivilegeStatus {
            is_elevated: false,
            ..Default::default()
        };
        let mut ledger1 = DecisionLedger::new();
        let (cfg1, applied1, skipped1, steps1) = execute_calibration_steps(
            &answers,
            &topo,
            &storage,
            &unelevated,
            Some(40),
            &default_config(),
            &MockOps { fail_bbr2: false },
        );
        let entries1 = commit_calibration_steps(&mut ledger1, steps1);
        assert_eq!(applied1, 2);
        assert_eq!(skipped1, 3);
        assert!(cfg1.onboarding_completed);
        assert_eq!(cfg1.persona, "creative");
        assert_eq!(cfg1.surface_material, "solid");
        assert_eq!(cfg1.smart_trim_pressure_pct, 75);
        assert_eq!(entries1.len(), 2);
        assert!(entries1.iter().any(|e| e.undoable));

        // Elevated: all 5 steps applied with undo records
        let elevated = PrivilegeStatus {
            is_elevated: true,
            ..Default::default()
        };
        let mut ledger2 = DecisionLedger::new();
        let (_cfg2, applied2, skipped2, steps2) = execute_calibration_steps(
            &answers,
            &topo,
            &storage,
            &elevated,
            Some(40),
            &default_config(),
            &MockOps { fail_bbr2: false },
        );
        let entries2 = commit_calibration_steps(&mut ledger2, steps2);
        assert_eq!(applied2, 5);
        assert_eq!(skipped2, 0);
        assert_eq!(entries2.len(), 5);
        assert!(entries2
            .iter()
            .any(|e| e.action.contains("Cloudflare") && e.undoable));
    }
}
