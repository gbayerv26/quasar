use std::collections::{HashMap, HashSet};

use crate::governor::ledger::{DecisionLedger, UndoAction};
use crate::sys::memory::{purge_standby_list, trim_process_working_set};
use crate::sys::process_ctl::set_memory_priority;
use crate::sys::types::{ArbiterConfig, LedgerEntry, TelemetrySnapshot};

const COOLDOWN_MS: u64 = 120_000;
const MAX_CANDIDATES_PER_TICK: usize = 3;
const MAX_MANUAL_COLD_TARGETS: usize = 12;

#[derive(Debug, Clone)]
pub struct SmartTrimCandidate {
    pub pid: u32,
    pub name: String,
    pub working_set_mb: f64,
    pub page_faults_per_sec: f64,
    pub current_memory_priority: u8,
    pub stage2_trim: bool,
}

pub struct SmartTrimGovernor {
    last_trimmed_ms: HashMap<u32, u64>,
}

impl Default for SmartTrimGovernor {
    fn default() -> Self {
        Self::new()
    }
}

impl SmartTrimGovernor {
    pub fn new() -> Self {
        Self {
            last_trimmed_ms: HashMap::new(),
        }
    }

    pub fn select_candidates(
        &self,
        snapshot: &TelemetrySnapshot,
        config: &ArbiterConfig,
        excluded_pids: &HashSet<u32>,
    ) -> Vec<SmartTrimCandidate> {
        if !config.smart_trim_enabled || snapshot.memory.load_pct < config.smart_trim_pressure_pct {
            return Vec::new();
        }

        let stage2_trim =
            snapshot.memory.load_pct >= config.smart_trim_pressure_pct.saturating_add(5);

        let mut candidates: Vec<SmartTrimCandidate> = snapshot
            .processes
            .iter()
            .filter(|p| {
                p.pid > 4
                    && !p.is_foreground
                    && p.pid != snapshot.foreground_pid
                    && !p.is_protected
                    && !excluded_pids.contains(&p.pid)
                    && p.working_set_mb >= config.smart_trim_min_working_set_mb
                    && p.page_faults_per_sec <= config.smart_trim_max_faults_per_sec
                    && p.cpu_pct < 2.0
                    && (stage2_trim || p.memory_priority == 0 || p.memory_priority > 2)
                    && self
                        .last_trimmed_ms
                        .get(&p.pid)
                        .is_none_or(|&last| snapshot.timestamp_ms.saturating_sub(last) >= COOLDOWN_MS)
            })
            .map(|p| SmartTrimCandidate {
                pid: p.pid,
                name: p.name.clone(),
                working_set_mb: p.working_set_mb,
                page_faults_per_sec: p.page_faults_per_sec,
                current_memory_priority: p.memory_priority,
                stage2_trim,
            })
            .collect();

        candidates.sort_by(|a, b| {
            b.working_set_mb
                .partial_cmp(&a.working_set_mb)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        candidates.truncate(MAX_CANDIDATES_PER_TICK);
        candidates
    }

    pub fn tick(
        &mut self,
        snapshot: &TelemetrySnapshot,
        config: &ArbiterConfig,
        excluded_pids: &HashSet<u32>,
        ledger: &mut DecisionLedger,
    ) -> Vec<LedgerEntry> {
        let alive: HashSet<u32> = snapshot.processes.iter().map(|p| p.pid).collect();
        self.last_trimmed_ms.retain(|pid, _| alive.contains(pid));

        let candidates = self.select_candidates(snapshot, config, excluded_pids);
        let mut entries = Vec::new();

        for c in candidates {
            self.last_trimmed_ms.insert(c.pid, snapshot.timestamp_ms);

            let mut apis = Vec::new();
            let mut details = Vec::new();
            let mut mem_prio_changed = false;
            let mut trim_ok = false;

            // Stage 1: Demote memory priority to 2 (Low) so Windows evicts cold pages cleanly.
            match set_memory_priority(c.pid, &c.name, 2) {
                Ok(msg) => {
                    mem_prio_changed = true;
                    apis.push("SetProcessInformation(ProcessMemoryPriority)");
                    details.push(msg);
                }
                Err(err) => details.push(err),
            }

            // Stage 2: Working-set trim only if RAM load is at least +5% over pressure threshold.
            if c.stage2_trim {
                match trim_process_working_set(c.pid, &c.name) {
                    Ok(msg) => {
                        trim_ok = true;
                        apis.push("SetProcessWorkingSetSizeEx(-1, -1)");
                        details.push(msg);
                    }
                    Err(err) => details.push(err),
                }
            }

            let success = mem_prio_changed || trim_ok;
            let action = if trim_ok {
                "Demoted Memory Priority + Trimmed Cold WS"
            } else {
                "Demoted Memory Priority to Low (2)"
            };

            let prev_mem_prio = if (1..=5).contains(&c.current_memory_priority) {
                c.current_memory_priority
            } else {
                5
            };

            let undo = if mem_prio_changed {
                Some(UndoAction::RestoreProcess {
                    pid: c.pid,
                    name: c.name.clone(),
                    priority: None,
                    eco_qos: None,
                    io_priority: None,
                    memory_priority: Some(prev_mem_prio),
                    cpu_cap: None,
                    reset_cpu_sets: false,
                })
            } else {
                None
            };

            let entry = ledger.push(
                "SmartTrim",
                action,
                &c.name,
                Some(c.pid),
                &format!(
                    "RAM {}%, WS {:.0} MB, cold ({:.1} faults/s)",
                    snapshot.memory.load_pct, c.working_set_mb, c.page_faults_per_sec
                ),
                &apis.join(" + "),
                success,
                &details.join("; "),
                undo,
            );
            entries.push(entry);
        }

        entries
    }
}

pub fn manual_reclaim(
    mode: &str,
    snapshot: &TelemetrySnapshot,
    config: &ArbiterConfig,
    excluded_pids: &HashSet<u32>,
    ledger: &mut DecisionLedger,
) -> Result<LedgerEntry, String> {
    match mode {
        "smartTrimCold" => {
            let mut targets: Vec<&crate::sys::types::ProcessEntry> = snapshot
                .processes
                .iter()
                .filter(|p| {
                    p.pid > 4
                        && !p.is_foreground
                        && p.pid != snapshot.foreground_pid
                        && !p.is_protected
                        && !excluded_pids.contains(&p.pid)
                        && p.working_set_mb >= config.smart_trim_min_working_set_mb
                        && p.page_faults_per_sec <= config.smart_trim_max_faults_per_sec
                        && p.cpu_pct < 2.0
                })
                .collect();

            targets.sort_by(|a, b| {
                b.working_set_mb
                    .partial_cmp(&a.working_set_mb)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            targets.truncate(MAX_MANUAL_COLD_TARGETS);

            let mut trimmed_count = 0usize;
            let mut total_ws_mb = 0.0f64;
            for p in &targets {
                let _ = set_memory_priority(p.pid, &p.name, 2);
                if trim_process_working_set(p.pid, &p.name).is_ok() {
                    trimmed_count += 1;
                    total_ws_mb += p.working_set_mb;
                }
            }

            let detail = if targets.is_empty() {
                "No eligible cold background processes met anti-thrash criteria".to_string()
            } else {
                format!(
                    "Trimmed {trimmed_count}/{} cold processes ({total_ws_mb:.0} MB working set targeted)",
                    targets.len()
                )
            };

            let entry = ledger.push(
                "SmartTrim",
                "Manual Cold SmartTrim",
                "System Memory",
                None,
                &format!(
                    "User-triggered cold trim (faults/s <= {:.1}, WS >= {:.0} MB)",
                    config.smart_trim_max_faults_per_sec, config.smart_trim_min_working_set_mb
                ),
                "SetProcessInformation(ProcessMemoryPriority) + SetProcessWorkingSetSizeEx",
                true,
                &detail,
                None,
            );
            Ok(entry)
        }
        "purgeLowPriorityStandby" => match purge_standby_list(true) {
            Ok(msg) => Ok(ledger.push(
                "SmartTrim",
                "Purged Low-Priority Standby List",
                "System Memory",
                None,
                "User-triggered safe Priority 0-2 Standby purge",
                "NtSetSystemInformation(MemoryPurgeLowPriorityStandbyList)",
                true,
                &msg,
                None,
            )),
            Err(err) => {
                ledger.push(
                    "SmartTrim",
                    "Purge Low-Priority Standby List",
                    "System Memory",
                    None,
                    "User-triggered safe Priority 0-2 Standby purge",
                    "NtSetSystemInformation(MemoryPurgeLowPriorityStandbyList)",
                    false,
                    &err,
                    None,
                );
                Err(err)
            }
        },
        "purgeStandbyEmergency" => match purge_standby_list(false) {
            Ok(msg) => Ok(ledger.push(
                "SmartTrim",
                "Emergency Full Standby Purge",
                "System Memory",
                None,
                "User-triggered emergency full Standby List purge",
                "NtSetSystemInformation(MemoryPurgeStandbyList)",
                true,
                &msg,
                None,
            )),
            Err(err) => {
                ledger.push(
                    "SmartTrim",
                    "Emergency Full Standby Purge",
                    "System Memory",
                    None,
                    "User-triggered emergency full Standby List purge",
                    "NtSetSystemInformation(MemoryPurgeStandbyList)",
                    false,
                    &err,
                    None,
                );
                Err(err)
            }
        },
        _ => Err(format!("Unsupported memory reclaim mode: {mode}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governor::config::default_config;
    use crate::sys::types::{MemoryTelemetry, PowerTelemetry, ProcessEntry};

    fn make_proc(
        pid: u32,
        name: &str,
        ws_mb: f64,
        faults: f64,
        cpu: f32,
        is_fg: bool,
    ) -> ProcessEntry {
        ProcessEntry {
            pid,
            parent_pid: 1,
            name: name.into(),
            cpu_pct: cpu,
            working_set_mb: ws_mb,
            private_mb: ws_mb * 0.8,
            page_faults_per_sec: faults,
            io_read_kb_s: 0.0,
            io_write_kb_s: 0.0,
            threads: 4,
            handles: 40,
            priority: "Normal".into(),
            eco_qos: false,
            io_priority: "Normal".into(),
            memory_priority: 5,
            is_foreground: is_fg,
            is_protected: false,
            restrained_by_probalance: false,
            cpu_cap_pct: None,
            matched_rule_id: None,
        }
    }

    fn make_snapshot(ts_ms: u64, load_pct: u32, procs: Vec<ProcessEntry>) -> TelemetrySnapshot {
        TelemetrySnapshot {
            network: Default::default(),
            timestamp_ms: ts_ms,
            total_cpu_pct: 10.0,
            total_dpc_pct: 0.2,
            total_io_kb_s: 0.0,
            process_count: procs.len() as u32,
            thread_count: 100,
            handle_count: 1000,
            foreground_pid: 10,
            foreground_name: "editor.exe".into(),
            detected_workload: "Interactive".into(),
            active_intent_mode: "adaptive".into(),
            cores: vec![],
            memory: MemoryTelemetry {
                total_mb: 32768,
                used_mb: 28000,
                available_mb: 4768,
                load_pct,
                commit_used_mb: 29000,
                commit_limit_mb: 40000,
                cached_standby_mb: 3000,
                modified_mb: 200,
                free_zero_mb: 1500,
                kernel_paged_mb: 500,
                kernel_nonpaged_mb: 300,
                standby_by_priority_mb: [0; 8],
                standby_breakdown_available: false,
            },
            power: PowerTelemetry {
                on_ac_power: true,
                battery_pct: None,
                battery_saver: false,
                active_scheme_guid: String::new(),
                active_scheme_name: "Balanced".into(),
                active_overlay: "balanced".into(),
                epp_ac: Some(40),
                epp_dc: Some(60),
                idle_seconds: 0,
                keep_awake_active: false,
            },
            processes: procs,
            ..Default::default()
        }
    }

    #[test]
    fn anti_thrash_guard_blocks_high_fault_active_and_cooldown_processes() {
        let mut st = SmartTrimGovernor::new();
        let cfg = default_config(); // pressure=80, min_ws=256, max_faults=5.0
        let excluded = HashSet::new();

        let snap = make_snapshot(
            200_000,
            82, // >= 80, < 85 (Stage 1 only)
            vec![
                make_proc(10, "editor.exe", 900.0, 0.0, 0.5, true), // foreground: skip
                make_proc(20, "thrashing.exe", 800.0, 12.5, 0.5, false), // faults > 5: skip!
                make_proc(30, "busy.exe", 700.0, 0.5, 5.0, false),  // cpu >= 2: skip!
                make_proc(40, "small.exe", 120.0, 0.0, 0.0, false), // ws < 256: skip!
                make_proc(50, "cold_hog.exe", 600.0, 1.0, 0.2, false), // ELIGIBLE!
            ],
        );

        let cands = st.select_candidates(&snap, &cfg, &excluded);
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].pid, 50);
        assert!(!cands[0].stage2_trim);

        // Simulate cooldown recorded at 200_000 -> blocked at 260_000 (60s later), eligible at 325_000 (125s later)
        st.last_trimmed_ms.insert(50, 200_000);
        let snap_soon = make_snapshot(260_000, 86, snap.processes.clone());
        assert!(st.select_candidates(&snap_soon, &cfg, &excluded).is_empty());

        let snap_later = make_snapshot(325_000, 86, snap.processes);
        let cands2 = st.select_candidates(&snap_later, &cfg, &excluded);
        assert_eq!(cands2.len(), 1);
        assert!(cands2[0].stage2_trim); // 86 >= 80 + 5 -> Stage 2 active
    }
}
