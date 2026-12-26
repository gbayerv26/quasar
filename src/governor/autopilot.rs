use std::collections::HashSet;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::governor::calibration::{
    commit_calibration_steps, execute_calibration_steps, preview_calibration as build_preview,
    SystemCalibrationOps,
};
use crate::governor::config::{
    default_config, export_config_json, import_config_json, load_config, save_config,
    validate_config, validate_rule, VALID_SURFACE_MATERIALS,
};
use crate::governor::energy::EnergyGovernor;
use crate::governor::ledger::{now_ms, DecisionLedger, UndoAction};
use crate::governor::probalance::ProBalanceGovernor;
use crate::governor::rules::RuleEngine;
use crate::governor::smart_trim::{manual_reclaim, SmartTrimGovernor};
use crate::sys::jobs::JobCapManager;
use crate::sys::memory::trim_process_working_set;
use crate::sys::power::{set_epp_value, set_keep_awake, set_power_overlay, set_power_scheme};
use crate::sys::privileges::{get_privilege_status, init_privileges};
use crate::sys::process_ctl::{
    capture_process_state, set_cpu_sets, set_eco_qos, set_io_priority, set_memory_priority,
    set_priority,
};
use crate::sys::safety::is_protected_process;
use crate::sys::telemetry::TelemetryCollector;
use crate::sys::theme::{apply_window_backdrop, read_windows_theme};
use crate::sys::topology::{discover_topology, resolve_cpu_set_preset};
use crate::sys::types::{
    ArbiterConfig, CalibrationAnswers, CalibrationApplyResult, CalibrationBlueprint,
    DnsBenchmarkResult, HardwareTopology, InterruptChangeRequest, LatencyTuningState, LedgerEntry,
    NicAdvancedState, PrivilegeStatus, ProcessActionRequest, ProcessRule, QosPolicyInfo,
    StartupItem, StorageHealthReport, SystemGraphicsState, TelemetrySnapshot, WindowsThemeInfo,
};

struct EngineInner {
    config: ArbiterConfig,
    latest_snapshot: TelemetrySnapshot,
    ledger: DecisionLedger,
    probalance: ProBalanceGovernor,
    smart_trim: SmartTrimGovernor,
    energy: EnergyGovernor,
    rules: RuleEngine,
    jobs: JobCapManager,
    last_theme: WindowsThemeInfo,
}

#[derive(Debug, Clone)]
pub enum EngineEvent {
    Telemetry(TelemetrySnapshot),
    Ledger(LedgerEntry),
    Theme {
        info: WindowsThemeInfo,
        effective_dark: bool,
        material: String,
    },
}

struct TickOutput {
    snapshot: TelemetrySnapshot,
    ledger_entries: Vec<LedgerEntry>,
    theme_changed: Option<(WindowsThemeInfo, bool, String)>,
}

pub struct ArbiterEngine {
    topology: HardwareTopology,
    privileges: PrivilegeStatus,
    collector: Mutex<TelemetryCollector>,
    inner: Mutex<EngineInner>,
    running: AtomicBool,
    ui_active: AtomicBool,
    explicit_quit: AtomicBool,
}

impl Default for ArbiterEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl ArbiterEngine {
    pub fn new() -> Self {
        let privileges = init_privileges();
        let topology = discover_topology();
        let config = load_config();
        let last_theme = read_windows_theme();

        let mut collector = TelemetryCollector::new(&topology);
        let mut latest_snapshot = collector.sample(&topology, config.keep_awake, config.network_probe_enabled);
        latest_snapshot.active_intent_mode = config.intent_mode.clone();
        latest_snapshot.detected_workload = "Interactive".to_string();

        if config.keep_awake {
            let _ = set_keep_awake(true);
        }
        let mut energy = EnergyGovernor::new();
        energy.record_manual_keep_awake(config.keep_awake);

        let mut probalance = ProBalanceGovernor::new();
        let e_core_sets = resolve_cpu_set_preset(&topology, "eCores");
        let p_core_sets = resolve_cpu_set_preset(&topology, "pCores");
        let ccd0_sets = resolve_cpu_set_preset(&topology, "ccd0");
        probalance.set_topology_sets(e_core_sets, p_core_sets, ccd0_sets);

        let inner = EngineInner {
            config,
            latest_snapshot,
            ledger: DecisionLedger::new(),
            probalance,
            smart_trim: SmartTrimGovernor::new(),
            energy,
            rules: RuleEngine::new(),
            jobs: JobCapManager::new(),
            last_theme,
        };

        Self {
            topology,
            privileges,
            collector: Mutex::new(collector),
            inner: Mutex::new(inner),
            running: AtomicBool::new(true),
            ui_active: AtomicBool::new(true),
            explicit_quit: AtomicBool::new(false),
        }
    }

    pub fn set_ui_active(&self, active: bool) {
        self.ui_active.store(active, Ordering::SeqCst);
    }

    pub fn is_ui_active(&self) -> bool {
        self.ui_active.load(Ordering::Relaxed)
    }

    pub fn request_explicit_quit(&self) {
        self.explicit_quit.store(true, Ordering::SeqCst);
    }

    pub fn is_explicit_quit(&self) -> bool {
        self.explicit_quit.load(Ordering::SeqCst)
    }

    pub fn topology(&self) -> HardwareTopology {
        self.topology.clone()
    }

    pub fn privilege_status(&self) -> PrivilegeStatus {
        let live = get_privilege_status();
        // Preserve startup privilege flags if identical; live query reflects exact token state.
        if live.is_elevated == self.privileges.is_elevated {
            live
        } else {
            self.privileges.clone()
        }
    }

    pub fn latest_snapshot(&self) -> TelemetrySnapshot {
        self.inner
            .lock()
            .expect("engine lock poisoned")
            .latest_snapshot
            .clone()
    }

    pub fn config(&self) -> ArbiterConfig {
        self.inner
            .lock()
            .expect("engine lock poisoned")
            .config
            .clone()
    }

    pub fn windows_theme(&self) -> WindowsThemeInfo {
        read_windows_theme()
    }

    pub fn effective_is_dark(&self) -> bool {
        let inner = self.inner.lock().expect("engine lock poisoned");
        resolve_effective_dark(&inner.last_theme, &inner.config.theme_preference)
    }

    pub fn update_config(&self, new_cfg: ArbiterConfig) -> Result<(ArbiterConfig, bool), String> {
        let validated = validate_config(new_cfg);
        save_config(&validated)?;

        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let intent_or_energy_changed = inner.config.intent_mode != validated.intent_mode
            || inner.config.energy_governor_enabled != validated.energy_governor_enabled;

        inner.config = validated.clone();
        inner.latest_snapshot.active_intent_mode = validated.intent_mode.clone();
        inner.rules.bump_version();
        if intent_or_energy_changed {
            inner.energy.reset_applied_state();
        }

        let is_dark = resolve_effective_dark(&inner.last_theme, &inner.config.theme_preference);
        Ok((validated, is_dark))
    }

    pub fn set_intent_mode(&self, mode: String) -> Result<ArbiterConfig, String> {
        if !matches!(
            mode.as_str(),
            "adaptive" | "focus" | "throughput" | "quiet"
        ) {
            return Err(format!("Unsupported intent mode: {mode}"));
        }

        let mut inner = self.inner.lock().expect("engine lock poisoned");
        inner.config.intent_mode = mode.clone();
        save_config(&inner.config)?;
        inner.latest_snapshot.active_intent_mode = mode;
        inner.energy.reset_applied_state();
        Ok(inner.config.clone())
    }

    pub fn upsert_rule(&self, mut rule: ProcessRule) -> Result<Vec<ProcessRule>, String> {
        if rule.id.trim().is_empty() {
            rule.id = format!("rule-{}", now_ms());
        }
        let clean = validate_rule(rule);
        if clean.process_pattern.is_empty() {
            return Err("Rule process pattern cannot be empty".to_string());
        }

        let mut inner = self.inner.lock().expect("engine lock poisoned");
        if let Some(existing) = inner.config.rules.iter_mut().find(|r| r.id == clean.id) {
            *existing = clean;
        } else {
            inner.config.rules.push(clean);
        }
        save_config(&inner.config)?;
        inner.rules.bump_version();
        Ok(inner.config.rules.clone())
    }

    pub fn delete_rule(&self, rule_id: &str) -> Result<Vec<ProcessRule>, String> {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        inner.config.rules.retain(|r| r.id != rule_id);
        save_config(&inner.config)?;
        inner.rules.bump_version();
        Ok(inner.config.rules.clone())
    }

    pub fn export_config_json(&self) -> Result<String, String> {
        let inner = self.inner.lock().expect("engine lock poisoned");
        export_config_json(&inner.config)
    }

    pub fn import_config_json(&self, json: &str) -> Result<(ArbiterConfig, bool), String> {
        let validated = import_config_json(json)?;
        self.update_config(validated)
    }

    pub fn apply_process_action(
        &self,
        req: ProcessActionRequest,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let name = inner
            .latest_snapshot
            .processes
            .iter()
            .find(|p| p.pid == req.pid)
            .map(|p| p.name.clone())
            .unwrap_or_else(|| format!("PID {}", req.pid));

        if is_protected_process(req.pid, &name) {
            let msg = format!("Blocked by Protected Process Shield: {name} (PID {})", req.pid);
            let entry = inner.ledger.push(
                "Manual",
                "Blocked Protected Process",
                &name,
                Some(req.pid),
                "Immutable OS & anti-cheat safety shield",
                "SafetyGuard",
                false,
                &msg,
                None,
            );
            return (Some(entry), Err(msg));
        }

        let has_any_request = req.priority.is_some()
            || req.eco_qos.is_some()
            || req.io_priority.is_some()
            || req.memory_priority.is_some()
            || req.cpu_set_ids.is_some()
            || req.cpu_cap_pct.is_some()
            || req.trim_working_set.unwrap_or(false);

        if !has_any_request {
            return (None, Err("No process action fields were provided".to_string()));
        }

        let saved = capture_process_state(req.pid);
        let prev_cap = inner.jobs.get_cap(req.pid);

        let mut actions = Vec::new();
        let mut apis = Vec::new();
        let mut details = Vec::new();
        let mut errors = Vec::new();
        let mut any_ok = false;

        let mut undo_prio = None;
        let mut undo_eco = None;
        let mut undo_io = None;
        let mut undo_mem = None;
        let mut undo_cap = None;
        let mut undo_cpu_sets = false;

        if let Some(ref prio) = req.priority {
            match set_priority(req.pid, &name, prio) {
                Ok(msg) => {
                    any_ok = true;
                    actions.push(format!("Priority={prio}"));
                    apis.push("SetPriorityClass");
                    details.push(msg);
                    undo_prio = Some(saved.priority.clone().unwrap_or_else(|| "Normal".into()));
                }
                Err(e) => errors.push(e),
            }
        }

        if let Some(ref eco) = req.eco_qos {
            match set_eco_qos(req.pid, &name, eco) {
                Ok(msg) => {
                    any_ok = true;
                    actions.push(format!("EcoQoS={eco}"));
                    apis.push("SetProcessInformation(ProcessPowerThrottling)");
                    details.push(msg);
                    undo_eco = Some(match saved.eco_qos {
                        Some(true) => "on".into(),
                        Some(false) => "off".into(),
                        None => "auto".into(),
                    });
                }
                Err(e) => errors.push(e),
            }
        }

        if let Some(ref io_prio) = req.io_priority {
            match set_io_priority(req.pid, &name, io_prio) {
                Ok(msg) => {
                    any_ok = true;
                    actions.push(format!("I/O={io_prio}"));
                    apis.push("NtSetInformationProcess(ProcessIoPriority)");
                    details.push(msg);
                    undo_io = Some(saved.io_priority.clone().unwrap_or_else(|| "Normal".into()));
                }
                Err(e) => errors.push(e),
            }
        }

        if let Some(mem_prio) = req.memory_priority {
            match set_memory_priority(req.pid, &name, mem_prio) {
                Ok(msg) => {
                    any_ok = true;
                    actions.push(format!("MemPrio={mem_prio}"));
                    apis.push("SetProcessInformation(ProcessMemoryPriority)");
                    details.push(msg);
                    undo_mem = Some(saved.memory_priority.unwrap_or(5));
                }
                Err(e) => errors.push(e),
            }
        }

        if let Some(ref ids) = req.cpu_set_ids {
            match set_cpu_sets(req.pid, &name, ids) {
                Ok(msg) => {
                    any_ok = true;
                    actions.push(if ids.is_empty() {
                        "CPU Sets=OS Default".to_string()
                    } else {
                        format!("CPU Sets ({} cores)", ids.len())
                    });
                    apis.push("SetProcessDefaultCpuSets");
                    details.push(msg);
                    undo_cpu_sets = !ids.is_empty();
                }
                Err(e) => errors.push(e),
            }
        }

        if let Some(cap) = req.cpu_cap_pct {
            if cap == 0 {
                let cleared = inner.jobs.clear_cpu_cap(req.pid);
                any_ok = true;
                actions.push("Cleared CPU Cap".to_string());
                apis.push("CloseHandle(JobObject)");
                details.push(if cleared {
                    "Removed Job Object CPU cap".to_string()
                } else {
                    "No active CPU cap to clear".to_string()
                });
                if prev_cap.is_some() {
                    undo_cap = Some(prev_cap);
                }
            } else {
                match inner.jobs.set_cpu_cap(req.pid, &name, cap) {
                    Ok(msg) => {
                        any_ok = true;
                        actions.push(format!("CPU Cap={cap}%"));
                        apis.push("SetInformationJobObject(CpuRateControl)");
                        details.push(msg);
                        undo_cap = Some(prev_cap);
                    }
                    Err(e) => errors.push(e),
                }
            }
        }

        if req.trim_working_set.unwrap_or(false) {
            match trim_process_working_set(req.pid, &name) {
                Ok(msg) => {
                    any_ok = true;
                    actions.push("Trimmed Working Set".to_string());
                    apis.push("SetProcessWorkingSetSizeEx(-1, -1)");
                    details.push(msg);
                }
                Err(e) => errors.push(e),
            }
        }

        let has_reversible = undo_prio.is_some()
            || undo_eco.is_some()
            || undo_io.is_some()
            || undo_mem.is_some()
            || undo_cap.is_some()
            || undo_cpu_sets;

        let undo = if any_ok && has_reversible {
            Some(UndoAction::RestoreProcess {
                pid: req.pid,
                name: name.clone(),
                priority: undo_prio,
                eco_qos: undo_eco,
                io_priority: undo_io,
                memory_priority: undo_mem,
                cpu_cap: undo_cap,
                reset_cpu_sets: undo_cpu_sets,
            })
        } else {
            None
        };

        let subsystem = if req.cpu_cap_pct.is_some() && actions.len() == 1 {
            "JobCap"
        } else {
            "Manual"
        };

        let action_label = if actions.is_empty() {
            "Process Action Failed".to_string()
        } else {
            actions.join(", ")
        };

        let touched_scheduling = req.priority.is_some()
            || req.eco_qos.is_some()
            || req.io_priority.is_some()
            || req.memory_priority.is_some()
            || req.cpu_set_ids.is_some();
        if any_ok && touched_scheduling {
            let inner_ref = &mut *inner;
            inner_ref.probalance.defer_pid(
                req.pid,
                now_ms().saturating_add(120_000),
                &mut inner_ref.ledger,
            );
        }
        if any_ok {
            let live = capture_process_state(req.pid);
            let live_cap = inner.jobs.get_cap(req.pid);
            let is_restrained = inner.probalance.is_restrained(req.pid);
            if let Some(p) = inner
                .latest_snapshot
                .processes
                .iter_mut()
                .find(|p| p.pid == req.pid)
            {
                if let Some(prio) = live.priority {
                    p.priority = prio;
                }
                if let Some(eco) = live.eco_qos {
                    p.eco_qos = eco;
                }
                if let Some(io) = live.io_priority {
                    p.io_priority = io;
                }
                if let Some(mem) = live.memory_priority {
                    p.memory_priority = mem;
                }
                p.cpu_cap_pct = live_cap;
                p.restrained_by_probalance = is_restrained;
            }
        }

        let mut combined_detail = details;
        combined_detail.extend(errors.iter().cloned());

        let entry = inner.ledger.push(
            subsystem,
            &action_label,
            &name,
            Some(req.pid),
            "User-initiated process control",
            &apis.join(" + "),
            any_ok,
            &combined_detail.join("; "),
            undo,
        );

        if any_ok {
            (Some(entry.clone()), Ok(entry))
        } else {
            let err_msg = errors.join("; ");
            (Some(entry), Err(err_msg))
        }
    }

    pub fn set_power_overlay(
        &self,
        overlay: &str,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let prev = inner.latest_snapshot.power.active_overlay.clone();
        let on_ac = inner.latest_snapshot.power.on_ac_power;

        match set_power_overlay(overlay) {
            Ok(msg) => {
                inner.energy.record_manual_overlay(overlay, on_ac);
                inner.latest_snapshot.power.active_overlay = overlay.to_string();
                let undo = if matches!(prev.as_str(), "efficiency" | "balanced" | "performance") {
                    Some(UndoAction::RestorePowerOverlay {
                        previous_overlay: prev,
                    })
                } else {
                    None
                };
                let entry = inner.ledger.push(
                    "Energy",
                    &format!("Power Overlay -> {overlay}"),
                    "System Power",
                    None,
                    "User selected Windows 11 Power Overlay",
                    "PowerSetActiveOverlayScheme",
                    true,
                    &msg,
                    undo,
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => {
                let entry = inner.ledger.push(
                    "Energy",
                    &format!("Power Overlay -> {overlay}"),
                    "System Power",
                    None,
                    "User selected Windows 11 Power Overlay",
                    "PowerSetActiveOverlayScheme",
                    false,
                    &err,
                    None,
                );
                (Some(entry), Err(err))
            }
        }
    }

    pub fn set_power_scheme(
        &self,
        guid: &str,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let prev_guid = inner.latest_snapshot.power.active_scheme_guid.clone();

        match set_power_scheme(guid) {
            Ok(msg) => {
                let undo = if !prev_guid.is_empty() {
                    Some(UndoAction::RestorePowerScheme {
                        previous_guid: prev_guid,
                    })
                } else {
                    None
                };
                let entry = inner.ledger.push(
                    "Energy",
                    "Switched Power Plan",
                    "System Power",
                    None,
                    "User switched Windows power scheme",
                    "PowerSetActiveScheme",
                    true,
                    &msg,
                    undo,
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => {
                let entry = inner.ledger.push(
                    "Energy",
                    "Switch Power Plan Failed",
                    "System Power",
                    None,
                    "User switched Windows power scheme",
                    "PowerSetActiveScheme",
                    false,
                    &err,
                    None,
                );
                (Some(entry), Err(err))
            }
        }
    }

    pub fn set_epp_value(
        &self,
        value: u32,
        on_ac: bool,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let clamped = value.min(100);
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let prev = if on_ac {
            inner.latest_snapshot.power.epp_ac
        } else {
            inner.latest_snapshot.power.epp_dc
        };

        match set_epp_value(clamped, on_ac) {
            Ok(msg) => {
                inner.energy.record_manual_epp(clamped, on_ac);
                if on_ac {
                    inner.latest_snapshot.power.epp_ac = Some(clamped);
                } else {
                    inner.latest_snapshot.power.epp_dc = Some(clamped);
                }
                let undo = prev.map(|previous_value| UndoAction::RestoreEpp {
                    previous_value,
                    on_ac,
                });
                let entry = inner.ledger.push(
                    "Energy",
                    &format!(
                        "Hardware EPP ({}) -> {clamped}%",
                        if on_ac { "AC" } else { "DC" }
                    ),
                    "System Power",
                    None,
                    "User tuned hardware Energy Performance Preference",
                    "PowerWriteACValueIndex/PowerWriteDCValueIndex(PERFEPP)",
                    true,
                    &msg,
                    undo,
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => {
                let entry = inner.ledger.push(
                    "Energy",
                    &format!("Hardware EPP -> {clamped}%"),
                    "System Power",
                    None,
                    "User tuned hardware Energy Performance Preference",
                    "PowerWriteACValueIndex/PowerWriteDCValueIndex(PERFEPP)",
                    false,
                    &err,
                    None,
                );
                (Some(entry), Err(err))
            }
        }
    }

    pub fn set_keep_awake(
        &self,
        enabled: bool,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let prev = inner.config.keep_awake;

        match set_keep_awake(enabled) {
            Ok(msg) => {
                inner.config.keep_awake = enabled;
                let _ = save_config(&inner.config);
                inner.energy.record_manual_keep_awake(enabled);
                inner.latest_snapshot.power.keep_awake_active = enabled;

                let entry = inner.ledger.push(
                    "Energy",
                    if enabled {
                        "Enabled Keep-Awake"
                    } else {
                        "Disabled Keep-Awake"
                    },
                    "System Power",
                    None,
                    "User toggled Keep-Awake",
                    "PowerSetRequest / SetThreadExecutionState",
                    true,
                    &msg,
                    Some(UndoAction::RestoreKeepAwake {
                        previous_enabled: prev,
                    }),
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => {
                let entry = inner.ledger.push(
                    "Energy",
                    "Keep-Awake Toggle Failed",
                    "System Power",
                    None,
                    "User toggled Keep-Awake",
                    "PowerSetRequest / SetThreadExecutionState",
                    false,
                    &err,
                    None,
                );
                (Some(entry), Err(err))
            }
        }
    }

    pub fn run_memory_reclaim(
        &self,
        mode: &str,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let excluded: HashSet<u32> = inner
            .latest_snapshot
            .processes
            .iter()
            .filter(|p| {
                p.matched_rule_id.as_ref().is_some_and(|rid| {
                    inner
                        .config
                        .rules
                        .iter()
                        .any(|r| r.id == *rid && r.enabled && r.exclude_smart_trim)
                })
            })
            .map(|p| p.pid)
            .collect();

        let snap_clone = inner.latest_snapshot.clone();
        let cfg_clone = inner.config.clone();
        let prev_ledger_id = inner.ledger.list(Some(1)).first().map(|e| e.id);
        match manual_reclaim(mode, &snap_clone, &cfg_clone, &excluded, &mut inner.ledger) {
            Ok(entry) => (Some(entry.clone()), Ok(entry)),
            Err(err) => {
                let emitted = inner
                    .ledger
                    .list(Some(1))
                    .into_iter()
                    .next()
                    .filter(|e| Some(e.id) != prev_ledger_id);
                (emitted, Err(err))
            }
        }
    }

    pub fn network_action(
        &self,
        action: &str,
        api: &str,
        apply: impl FnOnce() -> Result<(String, Option<crate::sys::network::NetworkUndo>), String>,
    ) -> LedgerEntry {
        let outcome = apply();
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let (detail, ok, undo) = match outcome {
            Ok((msg, undo)) => (msg, true, undo.map(UndoAction::RestoreNetwork)),
            Err(msg) => (msg, false, None),
        };
        inner.ledger.push("Network", action, "Windows network stack", None, "User request",
            api, ok, &detail, undo)
    }

    fn record_system_action(
        &self,
        subsystem: &str,
        action: &str,
        target_name: &str,
        reason: &str,
        api_call: &str,
        op: impl FnOnce() -> Result<(String, Option<UndoAction>), String>,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        let outcome = op();
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let (success, detail, undo) = match outcome {
            Ok((msg, undo)) => (true, msg, undo),
            Err(err) => (false, err, None),
        };
        let entry = inner.ledger.push(
            subsystem,
            action,
            target_name,
            None,
            reason,
            api_call,
            success,
            &detail,
            undo,
        );
        if success {
            (entry.clone(), Ok(entry))
        } else {
            (entry, Err(detail))
        }
    }

    pub fn set_surface_material(&self, material: String) -> Result<(ArbiterConfig, bool), String> {
        if !VALID_SURFACE_MATERIALS.contains(&material.as_str()) {
            return Err(format!("Unsupported surface material: {material}"));
        }
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        inner.config.surface_material = material;
        save_config(&inner.config)?;
        let is_dark = resolve_effective_dark(&inner.last_theme, &inner.config.theme_preference);
        Ok((inner.config.clone(), is_dark))
    }

    pub fn get_storage_health(&self) -> StorageHealthReport {
        crate::sys::storage::query_storage_health()
    }

    pub fn optimize_volume(
        &self,
        drive_letter: &str,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Storage",
            &format!("Optimize Volume ({drive_letter})"),
            drive_letter,
            "User requested safe SSD ReTrim / HDD Optimize",
            "Optimize-Volume",
            || crate::sys::storage::optimize_volume(drive_letter).map(|m| (m, None)),
        )
    }

    pub fn ensure_trim_enabled(&self) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Storage",
            "Ensure NTFS TRIM Enabled",
            "NTFS Filesystem",
            "User verified SSD TRIM (DisableDeleteNotify=0)",
            "fsutil behavior set DisableDeleteNotify 0",
            || crate::sys::storage::ensure_trim_enabled().map(|m| (m, None)),
        )
    }

    pub fn set_disable_last_access(
        &self,
        disabled: bool,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Storage",
            if disabled {
                "Disable NTFS LastAccess Updates"
            } else {
                "Enable NTFS LastAccess Updates"
            },
            "NTFS Filesystem",
            "User toggled NTFS DisableLastAccess policy",
            "fsutil behavior set DisableLastAccess",
            || {
                crate::sys::storage::set_disable_last_access(disabled).map(|(m, prev)| {
                    (
                        m,
                        Some(UndoAction::RestoreDisableLastAccess {
                            previous_value: prev,
                        }),
                    )
                })
            },
        )
    }

    pub fn set_volume_8dot3(
        &self,
        drive_letter: &str,
        disable: bool,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Storage",
            if disable {
                "Disable 8dot3 Short Names"
            } else {
                "Enable 8dot3 Short Names"
            },
            drive_letter,
            "User configured volume 8dot3 filename creation",
            "fsutil 8dot3name set",
            || crate::sys::storage::set_8dot3_volume(drive_letter, disable).map(|m| (m, None)),
        )
    }

    pub fn clean_safe_caches(
        &self,
        include_shader: bool,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Storage",
            "Clean Safe Temp & Shader Caches",
            "Local Caches",
            "User triggered safe cache hygiene",
            "Remove-Item (TEMP / D3DSCache)",
            || crate::sys::storage::clean_safe_caches(include_shader).map(|m| (m, None)),
        )
    }

    pub fn benchmark_dns(&self) -> Vec<DnsBenchmarkResult> {
        crate::sys::network::benchmark_dns_providers()
    }

    pub fn set_dns_doh(
        &self,
        provider_id: &str,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        let target = provider_id.to_string();
        self.record_system_action(
            "Network",
            &format!("Set DNS / DoH -> {provider_id}"),
            &target,
            "User configured encrypted DNS-over-HTTPS resolver",
            "netsh dns set encryption + interface DNS",
            || {
                crate::sys::network::set_dns_provider_doh(provider_id).map(|m| {
                    let undo = if provider_id != "dhcp" {
                        Some(UndoAction::RestoreDnsDhcp)
                    } else {
                        None
                    };
                    (m, undo)
                })
            },
        )
    }

    pub fn get_nic_advanced(&self) -> NicAdvancedState {
        crate::sys::network::query_nic_advanced()
    }

    pub fn set_nic_eee(&self, enabled: bool) -> (LedgerEntry, Result<LedgerEntry, String>) {
        let prev = crate::sys::network::query_nic_advanced()
            .eee_enabled
            .unwrap_or(!enabled);
        self.record_system_action(
            "Network",
            if enabled {
                "Enable NIC Energy-Efficient Ethernet"
            } else {
                "Disable NIC Energy-Efficient Ethernet"
            },
            "Active Network Adapter",
            "User tuned NIC Energy-Efficient Ethernet (EEE)",
            "Set-NetAdapterAdvancedProperty (EEE)",
            || {
                crate::sys::network::set_nic_eee(enabled).map(|m| {
                    (
                        m,
                        Some(UndoAction::RestoreNicEee {
                            previous_enabled: prev,
                        }),
                    )
                })
            },
        )
    }

    pub fn set_nic_interrupt_moderation(
        &self,
        enabled: bool,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        let prev = crate::sys::network::query_nic_advanced()
            .interrupt_moderation
            .as_deref()
            .map(|s| s.eq_ignore_ascii_case("enabled"))
            .unwrap_or(!enabled);
        self.record_system_action(
            "Network",
            if enabled {
                "Enable NIC Interrupt Moderation"
            } else {
                "Disable NIC Interrupt Moderation"
            },
            "Active Network Adapter",
            "User tuned NIC Interrupt Moderation",
            "Set-NetAdapterAdvancedProperty (InterruptModeration)",
            || {
                crate::sys::network::set_nic_interrupt_moderation(enabled).map(|m| {
                    (
                        m,
                        Some(UndoAction::RestoreNicInterruptMod {
                            previous_enabled: prev,
                        }),
                    )
                })
            },
        )
    }

    pub fn set_nic_property(
        &self,
        keyword: &str,
        value: &str,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Network",
            &format!("Set NIC {keyword} -> {value}"),
            "Active Network Adapter",
            &format!("User configured NIC advanced property {keyword}"),
            "Set-NetAdapterAdvancedProperty",
            || {
                crate::sys::network::set_nic_property(keyword, value).map(
                    |(msg, interface_index, previous_value)| {
                        (
                            msg,
                            Some(UndoAction::RestoreNicProperty {
                                interface_index,
                                keyword: keyword.to_string(),
                                previous_value,
                            }),
                        )
                    },
                )
            },
        )
    }

    pub fn get_qos_policies(&self) -> Vec<QosPolicyInfo> {
        crate::sys::network::list_qos_policies()
    }

    pub fn add_qos_policy(
        &self,
        name: &str,
        app_name: &str,
        dscp_value: u8,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Network",
            &format!("Add QoS DSCP {dscp_value} Policy"),
            app_name,
            &format!("User prioritized {app_name} with DSCP {dscp_value}"),
            "New-NetQosPolicy",
            || {
                crate::sys::network::add_qos_policy(name, app_name, dscp_value).map(|m| {
                    (
                        m,
                        Some(UndoAction::RemoveQosPolicy {
                            name: name.to_string(),
                        }),
                    )
                })
            },
        )
    }

    pub fn remove_qos_policy(&self, name: &str) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Network",
            &format!("Remove QoS Policy ({name})"),
            name,
            "User removed per-app QoS DSCP policy",
            "Remove-NetQosPolicy",
            || crate::sys::network::remove_qos_policy(name).map(|m| (m, None)),
        )
    }

    pub fn reset_tcp_defaults(&self) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Network",
            "Reset Windows TCP Defaults",
            "Windows network stack",
            "User restored Windows default TCP/DNS settings",
            "netsh int tcp reset / set supplemental cubic",
            || crate::sys::network::reset_tcp_defaults().map(|m| (m, None)),
        )
    }

    pub fn get_graphics_state(&self) -> SystemGraphicsState {
        crate::sys::gpu::query_graphics_state()
    }

    pub fn set_app_gpu_preference(
        &self,
        exe_path: &str,
        preference: u8,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        let label = match preference {
            1 => "iGPU Power Saving",
            2 => "dGPU High Performance",
            _ => "System Default",
        };
        self.record_system_action(
            "GPU",
            &format!("Set GPU Preference -> {label}"),
            exe_path,
            "User configured per-app Windows GPU preference",
            "RegSetKeyValueW(DirectX\\UserGpuPreferences)",
            || {
                crate::sys::gpu::set_app_gpu_preference(exe_path, preference).map(
                    |(m, previous)| {
                        (
                            m,
                            Some(UndoAction::RestoreGpuPref {
                                exe_path: exe_path.to_string(),
                                previous,
                            }),
                        )
                    },
                )
            },
        )
    }

    pub fn get_startup_items(&self) -> Vec<StartupItem> {
        crate::sys::startup::list_startup_items()
    }

    pub fn get_latency_tuning_state(&self) -> LatencyTuningState {
        crate::sys::interrupts::query_latency_tuning_state()
    }

    pub fn apply_device_interrupt_change(
        &self,
        req: InterruptChangeRequest,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let res = crate::sys::interrupts::apply_interrupt_change(&req, &self.topology);
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        match res {
            Ok((baseline, detail)) => {
                let target = baseline.device_name.clone();
                let entry = inner.ledger.push(
                    "Interrupts",
                    "Updated PCIe Interrupt Policy",
                    &target,
                    None,
                    "User tuned PCIe MSI / IRQ Core Affinity",
                    "RegSetValueExW(Interrupt Management)",
                    true,
                    &detail,
                    Some(UndoAction::RestoreDeviceInterrupts { baseline }),
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => {
                let entry = inner.ledger.push(
                    "Interrupts",
                    "PCIe Interrupt Update Blocked/Failed",
                    &req.instance_id,
                    None,
                    "User tuned PCIe MSI / IRQ Core Affinity",
                    "RegSetValueExW(Interrupt Management)",
                    false,
                    &err,
                    None,
                );
                (Some(entry), Err(err))
            }
        }
    }

    pub fn apply_optimal_irq_plan(&self) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let state = crate::sys::interrupts::query_latency_tuning_state();
        let plan = crate::sys::interrupts::compute_optimal_irq_plan(&state.devices, &self.topology);
        if let Some(reason) = plan.skipped_reason {
            return (None, Err(reason));
        }
        if plan.steps.is_empty() {
            return (
                None,
                Err("All eligible PCIe devices already match the optimal IRQ balance plan".into()),
            );
        }

        let mut applied = 0usize;
        let mut last_entry: Option<LedgerEntry> = None;
        let mut errors = Vec::new();
        for step in plan.steps {
            match self.apply_device_interrupt_change(step.request) {
                (_, Ok(e)) => {
                    applied += 1;
                    last_entry = Some(e);
                }
                (_, Err(err)) => errors.push(err),
            }
        }
        if applied > 0 {
            let mut inner = self.inner.lock().expect("engine lock poisoned");
            let summary = format!(
                "Applied Smart IRQ Balance to {applied} device(s) (reboot required to activate)"
            );
            let entry = inner.ledger.push(
                "Interrupts",
                "Applied Smart IRQ Balance Plan",
                "PCIe Interrupt Topology",
                None,
                "Topology-aware Core-0 offloading for GPU/USB/NIC/Audio",
                "RegSetValueExW(Interrupt Management)",
                true,
                &summary,
                None,
            );
            (Some(entry.clone()), Ok(entry))
        } else {
            (last_entry, Err(errors.join("; ")))
        }
    }

    pub fn revert_all_interrupt_changes(&self) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let res = crate::sys::interrupts::revert_all_interrupt_backups();
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        match res {
            Ok(cnt) => {
                let detail = if cnt == 0 {
                    "No backed-up PCIe interrupt overrides to revert".to_string()
                } else {
                    format!("Reverted {cnt} PCIe device(s) to original Windows defaults (reboot to re-apply)")
                };
                let entry = inner.ledger.push(
                    "Interrupts",
                    "Reverted PCIe Interrupts to OS Default",
                    "PCIe Interrupt Management",
                    None,
                    "User requested factory IRQ baseline restore",
                    "RegSetValueExW / RegDeleteValueW",
                    true,
                    &detail,
                    None,
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => (None, Err(err)),
        }
    }

    pub fn set_pcie_aspm(
        &self,
        mode: u32,
        on_ac: bool,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let (prev_ac, prev_dc) = crate::sys::power::get_pcie_aspm();
        let prev = if on_ac { prev_ac } else { prev_dc };
        let res = crate::sys::power::set_pcie_aspm(mode, on_ac);
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        match res {
            Ok(msg) => {
                let entry = inner.ledger.push(
                    "Interrupts",
                    &format!("PCIe ASPM ({}) -> {}", if on_ac { "AC" } else { "DC" }, match mode { 0 => "Off", 1 => "Moderate", _ => "Max" }),
                    "PCI Express Link",
                    None,
                    "User tuned PCIe Link State Power Management",
                    "PowerWriteACValueIndex/PowerWriteDCValueIndex(ASPM)",
                    true,
                    &msg,
                    prev.map(|previous_mode| UndoAction::RestorePcieAspm {
                        previous_mode,
                        on_ac,
                    }),
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => (None, Err(err)),
        }
    }

    pub fn set_usb_selective_suspend(
        &self,
        enabled: bool,
        on_ac: bool,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let (prev_ac, prev_dc) = crate::sys::power::get_usb_selective_suspend();
        let prev = if on_ac { prev_ac } else { prev_dc };
        let res = crate::sys::power::set_usb_selective_suspend(enabled, on_ac);
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        match res {
            Ok(msg) => {
                let entry = inner.ledger.push(
                    "Interrupts",
                    &format!("USB Selective Suspend ({}) -> {}", if on_ac { "AC" } else { "DC" }, if enabled { "On" } else { "Off" }),
                    "USB Bus",
                    None,
                    "User tuned USB Selective Suspend for HID latency",
                    "PowerWriteACValueIndex/PowerWriteDCValueIndex(USBSELECTIVESUSPEND)",
                    true,
                    &msg,
                    prev.map(|previous_enabled| UndoAction::RestoreUsbSuspend {
                        previous_enabled,
                        on_ac,
                    }),
                );
                (Some(entry.clone()), Ok(entry))
            }
            Err(err) => (None, Err(err)),
        }
    }

    pub fn set_startup_item_enabled(
        &self,
        id: &str,
        enabled: bool,
    ) -> (LedgerEntry, Result<LedgerEntry, String>) {
        self.record_system_action(
            "Startup",
            if enabled {
                "Enabled Startup App"
            } else {
                "Disabled Startup App"
            },
            id,
            "User toggled Windows StartupApproved entry",
            "RegSetKeyValueW(StartupApproved)",
            || {
                crate::sys::startup::set_startup_item_enabled(id, enabled).map(|m| {
                    (
                        m,
                        Some(UndoAction::RestoreStartupItem {
                            id: id.to_string(),
                            previous_enabled: !enabled,
                        }),
                    )
                })
            },
        )
    }

    pub fn preview_calibration(&self, answers: CalibrationAnswers) -> CalibrationBlueprint {
        let storage = crate::sys::storage::query_storage_health();
        build_preview(&answers, &self.topology, &storage)
    }

    pub fn apply_calibration(
        &self,
        answers: CalibrationAnswers,
    ) -> Result<(CalibrationApplyResult, bool), String> {
        let (base_config, prev_epp_ac) = {
            let inner = self.inner.lock().expect("engine lock poisoned");
            (inner.config.clone(), inner.latest_snapshot.power.epp_ac)
        };
        let storage = crate::sys::storage::query_storage_health();
        let (new_config, applied_count, skipped_elevation_count, steps) =
            execute_calibration_steps(
                &answers,
                &self.topology,
                &storage,
                &self.privileges,
                prev_epp_ac,
                &base_config,
                &SystemCalibrationOps,
            );
        save_config(&new_config)?;

        let mut inner = self.inner.lock().expect("engine lock poisoned");
        inner.config = new_config.clone();
        inner.latest_snapshot.active_intent_mode = new_config.intent_mode.clone();
        inner.energy.reset_applied_state();
        inner.rules.bump_version();
        let entries = commit_calibration_steps(&mut inner.ledger, steps);
        let is_dark = resolve_effective_dark(&inner.last_theme, &inner.config.theme_preference);

        Ok((
            CalibrationApplyResult {
                applied_count,
                skipped_elevation_count,
                entries,
                config: new_config,
            },
            is_dark,
        ))
    }

    pub fn restore_windows_defaults(&self) -> Result<(Vec<LedgerEntry>, ArbiterConfig, bool), String> {
        let mut entries = Vec::new();
        {
            let mut inner = self.inner.lock().expect("engine lock poisoned");
            let EngineInner {
                probalance,
                jobs,
                ledger,
                config,
                energy,
                rules,
                latest_snapshot,
                ..
            } = &mut *inner;

            entries.extend(probalance.release_all(ledger));
            jobs.prune_dead(&HashSet::new());

            let ka_res = set_keep_awake(false);
            entries.push(ledger.push(
                "System",
                "Disabled Keep-Awake",
                "System Power",
                None,
                "Global Restore Windows Defaults",
                "PowerClearRequest / SetThreadExecutionState",
                ka_res.is_ok(),
                &ka_res.unwrap_or_else(|e| e),
                None,
            ));

            let ov_res = set_power_overlay("balanced");
            entries.push(ledger.push(
                "System",
                "Restored Balanced Power Overlay",
                "System Power",
                None,
                "Global Restore Windows Defaults",
                "PowerSetActiveOverlayScheme",
                ov_res.is_ok(),
                &ov_res.unwrap_or_else(|e| e),
                None,
            ));

            if let Ok(cnt) = crate::sys::interrupts::revert_all_interrupt_backups() {
                if cnt > 0 {
                    entries.push(ledger.push(
                        "Interrupts",
                        &format!("Reverted {cnt} PCIe Interrupt override(s)"),
                        "PCIe Interrupt Management",
                        None,
                        "Global Restore Windows Defaults",
                        "RegSetValueExW / RegDeleteValueW",
                        true,
                        "Restored factory MSI & Interrupt Affinity settings (reboot to re-apply)",
                        None,
                    ));
                }
            }
            let _ = crate::sys::power::set_pcie_aspm(1, true);
            let _ = crate::sys::power::set_usb_selective_suspend(true, true);

            let mut reset_cfg = default_config();
            reset_cfg.onboarding_completed = config.onboarding_completed;
            *config = reset_cfg;
            latest_snapshot.active_intent_mode = config.intent_mode.clone();
            latest_snapshot.power.keep_awake_active = false;
            energy.record_manual_keep_awake(false);
            energy.reset_applied_state();
            rules.bump_version();
            let _ = save_config(config);

            entries.push(ledger.push(
                "System",
                "Reset Arbiter Profile to Defaults",
                "ArbiterConfig",
                None,
                "Global Restore Windows Defaults",
                "ArbiterConfig::default",
                true,
                "Restored adaptive intent, default thresholds, and cleared custom rules",
                None,
            ));
        }

        if self.privileges.is_elevated {
            let tcp_res = crate::sys::network::reset_tcp_defaults();
            let dns_res = crate::sys::network::set_dns_provider_doh("dhcp");
            let thr_res = crate::sys::network::set_network_throttling_disabled(false);
            let mut inner = self.inner.lock().expect("engine lock poisoned");
            entries.push(inner.ledger.push(
                "Network",
                "Restored Windows TCP Stack Defaults",
                "Windows network stack",
                None,
                "Global Restore Windows Defaults",
                "netsh int tcp reset + cubic",
                tcp_res.is_ok(),
                &tcp_res.unwrap_or_else(|e| e),
                None,
            ));
            entries.push(inner.ledger.push(
                "Network",
                "Restored DHCP DNS Settings",
                "Active Network Adapter",
                None,
                "Global Restore Windows Defaults",
                "netsh interface set dns dhcp",
                dns_res.is_ok(),
                &dns_res.unwrap_or_else(|e| e),
                None,
            ));
            entries.push(inner.ledger.push(
                "Network",
                "Restored MMCSS NetworkThrottlingIndex",
                "Windows network stack",
                None,
                "Global Restore Windows Defaults",
                "RegSetKeyValueW(NetworkThrottlingIndex=10)",
                thr_res.is_ok(),
                &thr_res.map(|(m, _)| m).unwrap_or_else(|e| e),
                None,
            ));
        }

        let inner = self.inner.lock().expect("engine lock poisoned");
        let is_dark = resolve_effective_dark(&inner.last_theme, &inner.config.theme_preference);
        Ok((entries, inner.config.clone(), is_dark))
    }

    pub fn get_ledger(&self, limit: Option<usize>) -> Vec<LedgerEntry> {
        self.inner
            .lock()
            .expect("engine lock poisoned")
            .ledger
            .list(limit)
    }

    pub fn undo_ledger_entry(
        &self,
        entry_id: u64,
    ) -> (Option<LedgerEntry>, Result<LedgerEntry, String>) {
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let (orig, undo) = match inner.ledger.take_undo(entry_id) {
            Ok(pair) => pair,
            Err(err) => return (None, Err(err)),
        };

        let mut apis = Vec::new();
        let mut details = Vec::new();
        let mut errors = Vec::new();
        let mut any_ok = false;

        match undo {
            UndoAction::ReleaseScheduling { pid } => match inner.probalance.undo(pid, orig.id) {
                Ok(detail) => {
                    any_ok = true;
                    apis.push(orig.api_call.as_str());
                    details.push(detail);
                }
                Err(err) => errors.push(err),
            },
            UndoAction::RestoreNetwork(action) => {
                apis.push("Windows network stack");
                match action.restore() {
                    Ok(detail) => { any_ok = true; details.push(detail); }
                    Err(e) => {
                        inner.ledger.retry_undo(entry_id, UndoAction::RestoreNetwork(action));
                        errors.push(e);
                    }
                }
            }
            UndoAction::RestoreProcess {
                pid,
                name,
                priority,
                eco_qos,
                io_priority,
                memory_priority,
                cpu_cap,
                reset_cpu_sets,
            } => {
                if let Some(prio) = priority {
                    match set_priority(pid, &name, &prio) {
                        Ok(m) => {
                            any_ok = true;
                            apis.push("SetPriorityClass");
                            details.push(m);
                        }
                        Err(e) => errors.push(e),
                    }
                }
                if let Some(eco) = eco_qos {
                    match set_eco_qos(pid, &name, &eco) {
                        Ok(m) => {
                            any_ok = true;
                            apis.push("SetProcessInformation(ProcessPowerThrottling)");
                            details.push(m);
                        }
                        Err(e) => errors.push(e),
                    }
                }
                if let Some(io) = io_priority {
                    match set_io_priority(pid, &name, &io) {
                        Ok(m) => {
                            any_ok = true;
                            apis.push("NtSetInformationProcess(ProcessIoPriority)");
                            details.push(m);
                        }
                        Err(e) => errors.push(e),
                    }
                }
                if let Some(mem) = memory_priority {
                    match set_memory_priority(pid, &name, mem) {
                        Ok(m) => {
                            any_ok = true;
                            apis.push("SetProcessInformation(ProcessMemoryPriority)");
                            details.push(m);
                        }
                        Err(e) => errors.push(e),
                    }
                }
                if reset_cpu_sets {
                    match set_cpu_sets(pid, &name, &[]) {
                        Ok(m) => {
                            any_ok = true;
                            apis.push("SetProcessDefaultCpuSets");
                            details.push(m);
                        }
                        Err(e) => errors.push(e),
                    }
                }
                if let Some(prev_cap) = cpu_cap {
                    match prev_cap {
                        Some(pct) => match inner.jobs.set_cpu_cap(pid, &name, pct) {
                            Ok(m) => {
                                any_ok = true;
                                apis.push("SetInformationJobObject(CpuRateControl)");
                                details.push(m);
                            }
                            Err(e) => errors.push(e),
                        },
                        None => {
                            inner.jobs.clear_cpu_cap(pid);
                            any_ok = true;
                            apis.push("CloseHandle(JobObject)");
                            details.push("Cleared Job Object CPU cap".to_string());
                        }
                    }
                }
            }
            UndoAction::RestorePowerOverlay { previous_overlay } => {
                let on_ac = inner.latest_snapshot.power.on_ac_power;
                match set_power_overlay(&previous_overlay) {
                    Ok(m) => {
                        any_ok = true;
                        inner.energy.record_manual_overlay(&previous_overlay, on_ac);
                        apis.push("PowerSetActiveOverlayScheme");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestorePowerScheme { previous_guid } => {
                match set_power_scheme(&previous_guid) {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("PowerSetActiveScheme");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreEpp {
                previous_value,
                on_ac,
            } => match set_epp_value(previous_value, on_ac) {
                Ok(m) => {
                    any_ok = true;
                    inner.energy.record_manual_epp(previous_value, on_ac);
                    apis.push("PowerWriteACValueIndex/PowerWriteDCValueIndex(PERFEPP)");
                    details.push(m);
                }
                Err(e) => errors.push(e),
            },
            UndoAction::RestoreKeepAwake { previous_enabled } => {
                match set_keep_awake(previous_enabled) {
                    Ok(m) => {
                        any_ok = true;
                        inner.config.keep_awake = previous_enabled;
                        let _ = save_config(&inner.config);
                        inner.energy.record_manual_keep_awake(previous_enabled);
                        apis.push("SetThreadExecutionState");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreDisableLastAccess { previous_value } => {
                let should_disable = matches!(previous_value, 1 | 3);
                match crate::sys::storage::set_disable_last_access(should_disable) {
                    Ok((m, _)) => {
                        any_ok = true;
                        apis.push("fsutil behavior set DisableLastAccess");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreDnsDhcp => {
                match crate::sys::network::set_dns_provider_doh("dhcp") {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("netsh interface set dns dhcp");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreNicEee { previous_enabled } => {
                match crate::sys::network::set_nic_eee(previous_enabled) {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("Set-NetAdapterAdvancedProperty (EEE)");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreNicInterruptMod { previous_enabled } => {
                match crate::sys::network::set_nic_interrupt_moderation(previous_enabled) {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("Set-NetAdapterAdvancedProperty (InterruptModeration)");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreNicProperty {
                interface_index,
                keyword,
                previous_value,
            } => {
                match crate::sys::network::set_nic_property_on_index(
                    interface_index,
                    &keyword,
                    &previous_value,
                ) {
                    Ok((m, _, _)) => {
                        any_ok = true;
                        apis.push("Set-NetAdapterAdvancedProperty");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RemoveQosPolicy { name } => {
                match crate::sys::network::remove_qos_policy(&name) {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("Remove-NetQosPolicy");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreGpuPref { exe_path, previous } => {
                match crate::sys::gpu::set_app_gpu_preference(&exe_path, previous.unwrap_or(0)) {
                    Ok((m, _)) => {
                        any_ok = true;
                        apis.push("RegSetKeyValueW(DirectX\\UserGpuPreferences)");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreStartupItem {
                id,
                previous_enabled,
            } => {
                match crate::sys::startup::set_startup_item_enabled(&id, previous_enabled) {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("RegSetKeyValueW(StartupApproved)");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestoreDeviceInterrupts { baseline } => {
                match crate::sys::interrupts::restore_device_baseline(&baseline) {
                    Ok(m) => {
                        any_ok = true;
                        apis.push("RegSetValueExW / RegDeleteValueW(Interrupt Management)");
                        details.push(m);
                    }
                    Err(e) => errors.push(e),
                }
            }
            UndoAction::RestorePcieAspm {
                previous_mode,
                on_ac,
            } => match crate::sys::power::set_pcie_aspm(previous_mode, on_ac) {
                Ok(m) => {
                    any_ok = true;
                    apis.push("PowerWriteACValueIndex/PowerWriteDCValueIndex(ASPM)");
                    details.push(m);
                }
                Err(e) => errors.push(e),
            },
            UndoAction::RestoreUsbSuspend {
                previous_enabled,
                on_ac,
            } => match crate::sys::power::set_usb_selective_suspend(previous_enabled, on_ac) {
                Ok(m) => {
                    any_ok = true;
                    apis.push("PowerWriteACValueIndex/PowerWriteDCValueIndex(USBSELECTIVESUSPEND)");
                    details.push(m);
                }
                Err(e) => errors.push(e),
            },
        }

        details.extend(errors.iter().cloned());
        let entry = inner.ledger.push(
            "Manual",
            &format!("Undid: {}", orig.action),
            &orig.target_name,
            orig.target_pid,
            &format!("Reverted ledger entry #{}", orig.id),
            &apis.join(" + "),
            any_ok,
            &details.join("; "),
            None,
        );

        if any_ok {
            (Some(entry.clone()), Ok(entry))
        } else {
            (Some(entry), Err(errors.join("; ")))
        }
    }

    pub fn clear_ledger(&self) {
        self.inner
            .lock()
            .expect("engine lock poisoned")
            .ledger
            .clear();
    }

    pub fn shutdown(&self) {
        self.running.store(false, Ordering::SeqCst);
        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let EngineInner {
            probalance, ledger, ..
        } = &mut *inner;
        let _ = probalance.release_all(ledger);
    }

    pub fn start_background_loop<F>(self: &Arc<Self>, on_event: F)
    where
        F: Fn(EngineEvent) + Send + Sync + 'static,
    {
        let engine = Arc::clone(self);
        let _ = std::thread::Builder::new()
            .name("arbiter-governor".to_string())
            .spawn(move || {
                let mut last_busy = false;
                let mut last_gaming = false;
                while engine.running.load(Ordering::Relaxed) {
                    let base_ms = engine
                        .inner
                        .lock()
                        .expect("engine lock poisoned")
                        .config
                        .sample_interval_ms;

                    // Adaptive backoff polling: fast when UI is visible; calm 1.5s cadence during
                    // tray Gaming (zero 500ms jitter spikes), 2.5s when idle in tray.
                    let ui_visible = engine.is_ui_active();
                    let interval_ms = if ui_visible {
                        base_ms
                    } else if last_gaming {
                        base_ms.max(1500)
                    } else if last_busy {
                        base_ms
                    } else {
                        base_ms.max(2500)
                    };

                    // Sleep in 200ms slices so shutdown or UI wakeup responds promptly.
                    let mut remaining = interval_ms;
                    while remaining > 0 && engine.running.load(Ordering::Relaxed) {
                        if !ui_visible && engine.is_ui_active() {
                            break;
                        }
                        let step = remaining.min(200);
                        std::thread::sleep(Duration::from_millis(step));
                        remaining = remaining.saturating_sub(step);
                    }

                    if !engine.running.load(Ordering::Relaxed) {
                        break;
                    }

                    let tick = engine.run_single_tick();
                    last_gaming = tick.snapshot.detected_workload == "Gaming"
                        || tick.snapshot.active_game_pid.is_some();
                    last_busy = tick.snapshot.total_cpu_pct >= 45.0
                        || tick.snapshot.memory.load_pct >= 78
                        || tick.snapshot.processes.iter().any(|p| p.restrained_by_probalance);

                    if engine.is_ui_active() {
                        on_event(EngineEvent::Telemetry(tick.snapshot));
                        for entry in tick.ledger_entries {
                            on_event(EngineEvent::Ledger(entry));
                        }
                        if let Some((info, effective_dark, material)) = tick.theme_changed {
                            on_event(EngineEvent::Theme {
                                info,
                                effective_dark,
                                material,
                            });
                        }
                    }
                }
            });
    }

    fn run_single_tick(&self) -> TickOutput {
        // Sample telemetry outside `self.inner` so slow OS probes (DXGI, SMART, ICMP, OpenProcess)
        // never stall UI config edits or process actions. Suppress background ICMP probes while
        // Gaming in tray so online games never see unsolicited probe traffic.
        let (keep_awake, net_probe) = {
            let inner = self.inner.lock().expect("engine lock poisoned");
            let tray_gaming = !self.is_ui_active()
                && (inner.latest_snapshot.detected_workload == "Gaming"
                    || inner.latest_snapshot.active_game_pid.is_some());
            (
                inner.config.keep_awake,
                inner.config.network_probe_enabled && !tray_gaming,
            )
        };
        let mut snapshot = self
            .collector
            .lock()
            .expect("collector lock poisoned")
            .sample(&self.topology, keep_awake, net_probe);

        let mut inner = self.inner.lock().expect("engine lock poisoned");
        let EngineInner {
            config,
            latest_snapshot,
            ledger,
            probalance,
            smart_trim,
            energy,
            rules,
            jobs,
            last_theme,
        } = &mut *inner;

        let alive_pids: HashSet<u32> = snapshot.processes.iter().map(|p| p.pid).collect();
        jobs.prune_dead(&alive_pids);

        let workload = energy.classify_workload(&snapshot, config).to_string();
        snapshot.detected_workload = workload.clone();
        snapshot.active_intent_mode = config.intent_mode.clone();

        let mut ledger_entries = Vec::new();

        // 1. Persistent Process Rules
        let rule_out = rules.evaluate_and_apply(&snapshot, config, &self.topology, jobs, ledger);
        ledger_entries.extend(rule_out.ledger_entries);
        for proc_entry in &mut snapshot.processes {
            proc_entry.matched_rule_id = rule_out.matched_rules.get(&proc_entry.pid).cloned();
        }

        // 2. ProBalance 3.0
        let pb_entries =
            probalance.tick(&snapshot, config, &rule_out.probalance_excluded, &workload, ledger);
        ledger_entries.extend(pb_entries);

        // 3. SmartTrim 2.0
        let st_entries = smart_trim.tick(&snapshot, config, &rule_out.smart_trim_excluded, ledger);
        ledger_entries.extend(st_entries);

        // 4. Adaptive Silicon Energy Governor
        let en_entries = energy.apply_if_needed(&snapshot, config, ledger);
        ledger_entries.extend(en_entries);

        // Enrich per-process governor metadata for UI display
        for proc_entry in &mut snapshot.processes {
            proc_entry.restrained_by_probalance = probalance.is_restrained(proc_entry.pid);
            proc_entry.cpu_cap_pct = jobs.get_cap(proc_entry.pid);
        }

        *latest_snapshot = snapshot.clone();

        // Check Windows theme / accent changes
        let current_theme = read_windows_theme();
        let theme_changed = if current_theme.is_dark != last_theme.is_dark
            || current_theme.accent_hex != last_theme.accent_hex
        {
            *last_theme = current_theme.clone();
            let effective_dark =
                resolve_effective_dark(&current_theme, &config.theme_preference);
            Some((current_theme, effective_dark, config.surface_material.clone()))
        } else {
            None
        };

        TickOutput {
            snapshot,
            ledger_entries,
            theme_changed,
        }
    }
}

pub fn resolve_effective_dark(theme: &WindowsThemeInfo, preference: &str) -> bool {
    match preference {
        "dark" => true,
        "light" => false,
        _ => theme.is_dark,
    }
}

pub fn apply_backdrop_to_hwnd(hwnd: isize, is_dark: bool, material: &str) {
    #[cfg(windows)]
    {
        apply_window_backdrop(hwnd, is_dark, material);
    }
    #[cfg(not(windows))]
    {
        let _ = (hwnd, is_dark, material);
    }
}
