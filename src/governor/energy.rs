use crate::governor::ledger::{DecisionLedger, UndoAction};
use crate::sys::power::{set_epp_value, set_keep_awake, set_power_overlay};
use crate::sys::types::{ArbiterConfig, LedgerEntry, TelemetrySnapshot};

const WORKLOAD_HYSTERESIS_TICKS: u32 = 3;
const GAMING_ENTER_TICKS: u32 = 1;
const GAMING_EXIT_TICKS: u32 = 5;

const HEAVY_COMPUTE_EXES: &[&str] = &[
    "rustc.exe",
    "cargo.exe",
    "cl.exe",
    "clang.exe",
    "clang++.exe",
    "gcc.exe",
    "g++.exe",
    "msbuild.exe",
    "ffmpeg.exe",
    "handbrakecli.exe",
    "blender.exe",
    "davinciresolve.exe",
    "premiere.exe",
    "7z.exe",
    "7zg.exe",
];

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedPowerTarget {
    overlay: String,
    epp: u32,
    on_ac: bool,
}

const MANUAL_ENERGY_HOLD_MS: u64 = 300_000;

pub struct EnergyGovernor {
    current_workload: String,
    pending_workload: Option<String>,
    pending_ticks: u32,
    last_applied: Option<AppliedPowerTarget>,
    last_keep_awake: Option<bool>,
    manual_hold_until_ms: u64,
}

impl Default for EnergyGovernor {
    fn default() -> Self {
        Self::new()
    }
}

impl EnergyGovernor {
    pub fn new() -> Self {
        Self {
            current_workload: "Interactive".to_string(),
            pending_workload: None,
            pending_ticks: 0,
            last_applied: None,
            last_keep_awake: None,
            manual_hold_until_ms: 0,
        }
    }

    pub fn current_workload(&self) -> &str {
        &self.current_workload
    }

    pub fn classify_workload(&mut self, snapshot: &TelemetrySnapshot, config: &ArbiterConfig) -> &str {
        let raw = classify_raw_workload(snapshot, config);
        let needed = if raw == "Gaming" {
            GAMING_ENTER_TICKS
        } else if self.current_workload == "Gaming" {
            GAMING_EXIT_TICKS
        } else {
            WORKLOAD_HYSTERESIS_TICKS
        };
        if raw == self.current_workload {
            self.pending_workload = None;
            self.pending_ticks = 0;
        } else {
            if self.pending_workload.as_deref() == Some(raw) {
                self.pending_ticks += 1;
            } else {
                self.pending_workload = Some(raw.to_string());
                self.pending_ticks = 1;
            }
            if self.pending_ticks >= needed {
                self.current_workload = raw.to_string();
                self.pending_workload = None;
                self.pending_ticks = 0;
            }
        }
        &self.current_workload
    }

    pub fn record_manual_overlay(&mut self, overlay: &str, on_ac: bool) {
        match &mut self.last_applied {
            Some(last) => {
                last.overlay = overlay.to_string();
                last.on_ac = on_ac;
            }
            None => {
                self.last_applied = Some(AppliedPowerTarget {
                    overlay: overlay.to_string(),
                    epp: if on_ac { 33 } else { 65 },
                    on_ac,
                });
            }
        }
        self.manual_hold_until_ms =
            crate::governor::ledger::now_ms().saturating_add(MANUAL_ENERGY_HOLD_MS);
    }

    pub fn record_manual_epp(&mut self, epp: u32, on_ac: bool) {
        match &mut self.last_applied {
            Some(last) => {
                last.epp = epp;
                last.on_ac = on_ac;
            }
            None => {
                self.last_applied = Some(AppliedPowerTarget {
                    overlay: "balanced".to_string(),
                    epp,
                    on_ac,
                });
            }
        }
        self.manual_hold_until_ms =
            crate::governor::ledger::now_ms().saturating_add(MANUAL_ENERGY_HOLD_MS);
    }

    pub fn record_manual_keep_awake(&mut self, enabled: bool) {
        self.last_keep_awake = Some(enabled);
    }

    pub fn reset_applied_state(&mut self) {
        self.last_applied = None;
        self.manual_hold_until_ms = 0;
    }

    pub fn apply_if_needed(
        &mut self,
        snapshot: &TelemetrySnapshot,
        config: &ArbiterConfig,
        ledger: &mut DecisionLedger,
    ) -> Vec<LedgerEntry> {
        let mut entries = Vec::new();

        // Sync Keep-Awake state whenever config changes; don't log a no-op disable on startup.
        if self.last_keep_awake.is_none() && config.keep_awake == snapshot.power.keep_awake_active {
            self.last_keep_awake = Some(config.keep_awake);
        } else if self.last_keep_awake != Some(config.keep_awake) {
            let prev = self.last_keep_awake.unwrap_or(snapshot.power.keep_awake_active);
            match set_keep_awake(config.keep_awake) {
                Ok(msg) => {
                    self.last_keep_awake = Some(config.keep_awake);
                    entries.push(ledger.push(
                        "Energy",
                        if config.keep_awake {
                            "Enabled Keep-Awake"
                        } else {
                            "Disabled Keep-Awake"
                        },
                        "System Power",
                        None,
                        "Synchronized Keep-Awake setting",
                        "PowerSetRequest / SetThreadExecutionState",
                        true,
                        &msg,
                        Some(UndoAction::RestoreKeepAwake {
                            previous_enabled: prev,
                        }),
                    ));
                }
                Err(err) => {
                    self.last_keep_awake = Some(config.keep_awake);
                    entries.push(ledger.push(
                        "Energy",
                        "Keep-Awake Update Failed",
                        "System Power",
                        None,
                        "Synchronized Keep-Awake setting",
                        "PowerSetRequest / SetThreadExecutionState",
                        false,
                        &err,
                        None,
                    ));
                }
            }
        }

        if !config.energy_governor_enabled {
            return entries;
        }

        if crate::governor::ledger::now_ms() < self.manual_hold_until_ms {
            return entries;
        }

        let on_ac = snapshot.power.on_ac_power;
        let (target_overlay, target_epp) =
            compute_power_target(&config.intent_mode, &self.current_workload, on_ac);

        let desired = AppliedPowerTarget {
            overlay: target_overlay.to_string(),
            epp: target_epp,
            on_ac,
        };

        if self.last_applied.as_ref() == Some(&desired) {
            return entries;
        }

        let prev_overlay = self
            .last_applied
            .as_ref()
            .map(|p| p.overlay.clone())
            .or_else(|| {
                let ov = snapshot.power.active_overlay.as_str();
                if matches!(ov, "efficiency" | "balanced" | "performance") {
                    Some(ov.to_string())
                } else {
                    None
                }
            });

        let prev_epp = self.last_applied.as_ref().map(|p| p.epp).or(if on_ac {
            snapshot.power.epp_ac
        } else {
            snapshot.power.epp_dc
        });

        let need_overlay = self
            .last_applied
            .as_ref()
            .is_none_or(|p| p.overlay != desired.overlay);
        let need_epp = self
            .last_applied
            .as_ref()
            .is_none_or(|p| p.epp != desired.epp || p.on_ac != desired.on_ac);

        let reason = format!(
            "Intent '{}' + workload '{}' ({})",
            config.intent_mode,
            self.current_workload,
            if on_ac { "AC" } else { "Battery" }
        );

        if need_overlay {
            match set_power_overlay(target_overlay) {
                Ok(msg) => {
                    entries.push(ledger.push(
                        "Energy",
                        &format!("Power Overlay -> {target_overlay}"),
                        "System Power",
                        None,
                        &reason,
                        "PowerSetActiveOverlayScheme",
                        true,
                        &msg,
                        prev_overlay.map(|previous_overlay| UndoAction::RestorePowerOverlay {
                            previous_overlay,
                        }),
                    ));
                }
                Err(err) => {
                    entries.push(ledger.push(
                        "Energy",
                        &format!("Power Overlay -> {target_overlay}"),
                        "System Power",
                        None,
                        &reason,
                        "PowerSetActiveOverlayScheme",
                        false,
                        &err,
                        None,
                    ));
                }
            }
        }

        if need_epp {
            match set_epp_value(target_epp, on_ac) {
                Ok(msg) => {
                    entries.push(ledger.push(
                        "Energy",
                        &format!("Hardware EPP -> {target_epp}%"),
                        "System Power",
                        None,
                        &reason,
                        "PowerWriteACValueIndex/PowerWriteDCValueIndex(PERFEPP)",
                        true,
                        &msg,
                        prev_epp.map(|previous_value| UndoAction::RestoreEpp {
                            previous_value,
                            on_ac,
                        }),
                    ));
                }
                Err(err) => {
                    entries.push(ledger.push(
                        "Energy",
                        &format!("Hardware EPP -> {target_epp}%"),
                        "System Power",
                        None,
                        &reason,
                        "PowerWriteACValueIndex/PowerWriteDCValueIndex(PERFEPP)",
                        false,
                        &err,
                        None,
                    ));
                }
            }
        }

        self.last_applied = Some(desired);
        entries
    }
}

pub fn classify_raw_workload(snapshot: &TelemetrySnapshot, config: &ArbiterConfig) -> &'static str {
    let power = &snapshot.power;
    if !power.on_ac_power && (power.battery_saver || power.battery_pct.is_some_and(|pct| pct <= 25))
    {
        return "BatterySaving";
    }

    // Active gaming takes priority over Idle (controllers/gamepads don't reset GetLastInputInfo).
    if snapshot.active_game_pid.is_some() {
        return "Gaming";
    }

    if power.idle_seconds >= config.idle_saver_seconds
        && snapshot.total_cpu_pct < 20.0
        && !config.keep_awake
    {
        return "Idle";
    }

    if snapshot.total_cpu_pct >= 65.0 || has_active_heavy_compute(snapshot) {
        return "HeavyCompute";
    }

    "Interactive"
}

fn has_active_heavy_compute(snapshot: &TelemetrySnapshot) -> bool {
    if snapshot.total_cpu_pct < 35.0 {
        return false;
    }
    snapshot.processes.iter().any(|p| {
        p.cpu_pct >= 15.0
            && HEAVY_COMPUTE_EXES
                .iter()
                .any(|exe| p.name.eq_ignore_ascii_case(exe))
    })
}

pub fn compute_power_target(
    intent_mode: &str,
    workload: &str,
    on_ac_power: bool,
) -> (&'static str, u32) {
    match intent_mode {
        "quiet" => ("efficiency", if on_ac_power { 80 } else { 90 }),
        "throughput" => {
            if on_ac_power {
                ("performance", 0)
            } else {
                ("balanced", 30)
            }
        }
        "focus" => {
            if workload == "Gaming" {
                if on_ac_power {
                    ("performance", 0)
                } else {
                    ("balanced", 25)
                }
            } else if workload == "Idle" {
                ("efficiency", 75)
            } else if on_ac_power {
                ("balanced", 25)
            } else {
                ("balanced", 45)
            }
        }
        // "adaptive" (default)
        _ => match workload {
            "BatterySaving" => ("efficiency", 85),
            "Gaming" => {
                if on_ac_power {
                    ("performance", 0)
                } else {
                    ("balanced", 25)
                }
            }
            "Idle" => ("efficiency", 80),
            "HeavyCompute" => {
                if on_ac_power {
                    ("performance", 10)
                } else {
                    ("balanced", 35)
                }
            }
            _ => {
                if on_ac_power {
                    ("balanced", 40)
                } else {
                    ("efficiency", 65)
                }
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governor::config::default_config;
    use crate::sys::types::{MemoryTelemetry, PowerTelemetry};

    fn make_snap(cpu: f32, idle_s: u64, on_ac: bool, battery_pct: Option<u8>) -> TelemetrySnapshot {
        TelemetrySnapshot {
            network: Default::default(),
            timestamp_ms: 1000,
            total_cpu_pct: cpu,
            total_dpc_pct: 0.1,
            total_io_kb_s: 0.0,
            process_count: 10,
            thread_count: 100,
            handle_count: 1000,
            foreground_pid: 1,
            foreground_name: "code.exe".into(),
            detected_workload: "Interactive".into(),
            active_intent_mode: "adaptive".into(),
            cores: vec![],
            memory: MemoryTelemetry {
                total_mb: 16384,
                used_mb: 8000,
                available_mb: 8384,
                load_pct: 48,
                commit_used_mb: 9000,
                commit_limit_mb: 24000,
                cached_standby_mb: 3000,
                modified_mb: 100,
                free_zero_mb: 5000,
                kernel_paged_mb: 400,
                kernel_nonpaged_mb: 200,
                standby_by_priority_mb: [0; 8],
                standby_breakdown_available: false,
            },
            power: PowerTelemetry {
                on_ac_power: on_ac,
                battery_pct,
                battery_saver: false,
                active_scheme_guid: String::new(),
                active_scheme_name: "Balanced".into(),
                active_overlay: "balanced".into(),
                epp_ac: Some(40),
                epp_dc: Some(60),
                idle_seconds: idle_s,
                keep_awake_active: false,
            },
            processes: vec![],
            ..Default::default()
        }
    }

    #[test]
    fn workload_classifier_requires_three_ticks_to_transition() {
        let mut gov = EnergyGovernor::new();
        let cfg = default_config();

        let heavy = make_snap(80.0, 0, true, None);
        assert_eq!(gov.classify_workload(&heavy, &cfg), "Interactive"); // tick 1
        assert_eq!(gov.classify_workload(&heavy, &cfg), "Interactive"); // tick 2
        assert_eq!(gov.classify_workload(&heavy, &cfg), "HeavyCompute"); // tick 3 -> commit!

        // Transient idle tick followed by heavy resets pending counter
        let idle = make_snap(5.0, 240, true, None);
        assert_eq!(gov.classify_workload(&idle, &cfg), "HeavyCompute");
        assert_eq!(gov.classify_workload(&heavy, &cfg), "HeavyCompute");
        assert_eq!(gov.classify_workload(&idle, &cfg), "HeavyCompute"); // restarted at 1
        assert_eq!(gov.classify_workload(&idle, &cfg), "HeavyCompute"); // 2
        assert_eq!(gov.classify_workload(&idle, &cfg), "Idle"); // 3 -> commit!

        // Battery saving on DC <= 25%
        let low_bat = make_snap(15.0, 0, false, Some(20));
        gov.classify_workload(&low_bat, &cfg);
        gov.classify_workload(&low_bat, &cfg);
        assert_eq!(gov.classify_workload(&low_bat, &cfg), "BatterySaving");
    }

    #[test]
    fn intent_and_workload_map_to_expected_overlay_and_epp() {
        assert_eq!(compute_power_target("adaptive", "HeavyCompute", true), ("performance", 10));
        assert_eq!(compute_power_target("adaptive", "Gaming", true), ("performance", 0));
        assert_eq!(compute_power_target("adaptive", "Gaming", false), ("balanced", 25));
        assert_eq!(compute_power_target("adaptive", "Idle", true), ("efficiency", 80));
        assert_eq!(compute_power_target("throughput", "Interactive", true), ("performance", 0));
        assert_eq!(compute_power_target("quiet", "HeavyCompute", false), ("efficiency", 90));
    }

    #[test]
    fn gaming_enters_immediately_overrides_gamepad_idle_and_exits_calmly() {
        let mut gov = EnergyGovernor::new();
        let cfg = default_config();

        // Gamepad user: idle_seconds > 180 and low CPU, but active game is running -> immediate Gaming!
        let mut game_snap = make_snap(14.0, 420, true, None);
        game_snap.active_game_pid = Some(777);
        game_snap.active_game_name = Some("VictoryBody.exe".into());
        assert_eq!(gov.classify_workload(&game_snap, &cfg), "Gaming");

        // Exit requires 5 calm non-gaming ticks so brief alt-tabs don't flap power overlay/EPP.
        let desktop = make_snap(15.0, 0, true, None);
        for _ in 0..4 {
            assert_eq!(gov.classify_workload(&desktop, &cfg), "Gaming");
        }
        assert_eq!(gov.classify_workload(&desktop, &cfg), "Interactive");
    }

    #[test]
    fn manual_overlay_holds_governor_and_startup_keep_awake_is_silent() {
        let mut gov = EnergyGovernor::new();
        let mut ledger = DecisionLedger::new();
        let cfg = default_config();
        let snap = make_snap(25.0, 0, true, None);

        // Record a manual overlay before any governor tick (last_applied was None).
        gov.record_manual_overlay("performance", true);
        assert_eq!(
            gov.last_applied.as_ref().map(|a| a.overlay.as_str()),
            Some("performance")
        );

        // Next tick must neither log a bogus "Disabled Keep-Awake" nor overwrite manual overlay.
        let entries = gov.apply_if_needed(&snap, &cfg, &mut ledger);
        assert!(entries.is_empty());
        assert_eq!(gov.last_keep_awake, Some(false));

        // Explicit reset (e.g. intent mode switch) clears the manual hold.
        gov.reset_applied_state();
        assert_eq!(gov.manual_hold_until_ms, 0);
        assert!(gov.last_applied.is_none());
    }
}
