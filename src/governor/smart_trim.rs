use std::collections::{HashMap, HashSet};

use crate::governor::ledger::{DecisionLedger, UndoAction};
use crate::sys::memory::{purge_standby_list, trim_process_working_set};
use crate::sys::process_ctl::set_memory_priority;
use crate::sys::types::{ArbiterConfig, LedgerEntry, TelemetrySnapshot};

const COOLDOWN_MS: u64 = 120_000;
const RECENT_FOCUS_GRACE_MS: u64 = 60_000;
const ACTIVE_IO_GUARD_KB_S: f64 = 512.0;
const MAX_PI_CANDIDATES_PER_TICK: usize = 4;
const MAX_MANUAL_COLD_TARGETS: usize = 12;

/// Rolling Memory-Fit stability estimate per PID (EWMA working set, churn MAD, fault EMA).
#[derive(Debug, Clone, Copy)]
struct MemoryFitState {
    ws_ema_mb: f64,
    ws_mad_mb: f64,
    fault_ema: f64,
    samples: u32,
}

#[derive(Debug, Clone)]
pub struct SmartTrimCandidate {
    pub pid: u32,
    pub name: String,
    pub working_set_mb: f64,
    pub page_faults_per_sec: f64,
    pub current_memory_priority: u8,
    pub stage2_trim: bool,
    pub coldness_score: f64,
}

pub struct SmartTrimGovernor {
    last_trimmed_ms: HashMap<u32, u64>,
    last_foreground_ms: HashMap<u32, u64>,
    mem_fit: HashMap<u32, MemoryFitState>,
    /// TMO-inspired integral memory pressure accumulator (0..=20).
    pressure_integral: f64,
    /// Exponentially decayed refault-stall backoff (0..=1); pauses trims when recently trimmed apps refault.
    refault_backoff: f64,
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
            last_foreground_ms: HashMap::new(),
            mem_fit: HashMap::new(),
            pressure_integral: 0.0,
            refault_backoff: 0.0,
        }
    }

    /// Update Memory-Fit per-PID working-set stability and TMO-style PI pressure controller.
    pub fn observe(&mut self, snapshot: &TelemetrySnapshot, config: &ArbiterConfig) {
        let alive: HashSet<u32> = snapshot.processes.iter().map(|p| p.pid).collect();
        self.last_trimmed_ms.retain(|pid, _| alive.contains(pid));
        self.last_foreground_ms.retain(|pid, _| alive.contains(pid));
        self.mem_fit.retain(|pid, _| alive.contains(pid));
        if snapshot.foreground_pid > 4 {
            self.last_foreground_ms
                .insert(snapshot.foreground_pid, snapshot.timestamp_ms);
        }

        let mut recently_trimmed_refaulting = false;
        let refault_trip = (config.smart_trim_max_faults_per_sec * 2.0).max(8.0);

        for p in &snapshot.processes {
            if p.pid <= 4 {
                continue;
            }
            if p.is_foreground {
                self.last_foreground_ms.insert(p.pid, snapshot.timestamp_ms);
            }
            self.mem_fit
                .entry(p.pid)
                .and_modify(|s| {
                    let delta = p.working_set_mb - s.ws_ema_mb;
                    s.ws_ema_mb += 0.25 * delta;
                    s.ws_mad_mb = 0.75 * s.ws_mad_mb + 0.25 * delta.abs();
                    s.fault_ema = 0.70 * s.fault_ema + 0.30 * p.page_faults_per_sec;
                    s.samples = s.samples.saturating_add(1);
                })
                .or_insert(MemoryFitState {
                    ws_ema_mb: p.working_set_mb,
                    ws_mad_mb: 0.0,
                    fault_ema: p.page_faults_per_sec,
                    samples: 1,
                });

            if let Some(&trimmed_at) = self.last_trimmed_ms.get(&p.pid) {
                if snapshot.timestamp_ms.saturating_sub(trimmed_at) < COOLDOWN_MS
                    && p.page_faults_per_sec >= refault_trip
                {
                    recently_trimmed_refaulting = true;
                }
            }
        }

        if recently_trimmed_refaulting {
            self.refault_backoff = (self.refault_backoff + 0.50).min(1.0);
            self.pressure_integral *= 0.50;
        } else {
            self.refault_backoff *= 0.75;
            if self.refault_backoff < 0.02 {
                self.refault_backoff = 0.0;
            }
        }

        let err = snapshot.memory.load_pct as f64 - config.smart_trim_pressure_pct as f64;
        if err >= 0.0 {
            self.pressure_integral = (self.pressure_integral + err * 0.15).clamp(0.0, 20.0);
        } else {
            self.pressure_integral = (self.pressure_integral * 0.75).max(0.0);
        }
    }

    fn trim_budget(&self, snapshot: &TelemetrySnapshot, config: &ArbiterConfig) -> usize {
        if self.refault_backoff >= 0.65 {
            return 0;
        }
        let prop = (snapshot.memory.load_pct as f64 - config.smart_trim_pressure_pct as f64).max(0.0);
        let pi_out = prop + self.pressure_integral * 0.50;
        if pi_out >= 12.0 {
            MAX_PI_CANDIDATES_PER_TICK
        } else if pi_out >= 6.0 {
            3
        } else if pi_out >= 2.0 {
            2
        } else {
            1
        }
    }

    fn coldness_score(&self, pid: u32, ws_mb: f64, faults_per_sec: f64) -> Option<f64> {
        if let Some(s) = self.mem_fit.get(&pid) {
            let churn_ratio = s.ws_mad_mb / s.ws_ema_mb.max(1.0);
            // Block actively oscillating working sets once observed across >=2 ticks.
            if s.samples >= 2 && churn_ratio > 0.15 {
                return None;
            }
            let eff_faults = faults_per_sec.max(s.fault_ema);
            Some(ws_mb / (1.0 + eff_faults * 1.5 + churn_ratio * 8.0))
        } else {
            Some(ws_mb / (1.0 + faults_per_sec * 1.5))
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

        let budget = self.trim_budget(snapshot, config);
        if budget == 0 {
            return Vec::new();
        }

        let gaming = snapshot.detected_workload == "Gaming" || snapshot.active_game_pid.is_some();
        let stage2_trim = if gaming {
            // Avoid kernel TLB-shootdown micro-stutters from forced WS dumps mid-game unless RAM is critical.
            snapshot.memory.load_pct >= 88
        } else {
            snapshot.memory.load_pct >= config.smart_trim_pressure_pct.saturating_add(5)
                || self.pressure_integral >= 10.0
        };

        let mut candidates: Vec<SmartTrimCandidate> = snapshot
            .processes
            .iter()
            .filter_map(|p| {
                let hist_fault_ok = self
                    .mem_fit
                    .get(&p.pid)
                    .is_none_or(|s| s.samples < 2 || s.fault_ema <= config.smart_trim_max_faults_per_sec);
                let recently_focused = self.last_foreground_ms.get(&p.pid).is_some_and(|&ts| {
                    snapshot.timestamp_ms.saturating_sub(ts) < RECENT_FOCUS_GRACE_MS
                });
                let active_io = (p.io_read_kb_s + p.io_write_kb_s) >= ACTIVE_IO_GUARD_KB_S;
                let voice_during_game = gaming && is_voice_or_capture_app(&p.name);
                let eligible = p.pid > 4
                    && !p.is_foreground
                    && p.pid != snapshot.foreground_pid
                    && !p.is_protected
                    && !p.is_game
                    && snapshot.active_game_pid != Some(p.pid)
                    && !recently_focused
                    && !active_io
                    && !voice_during_game
                    && !excluded_pids.contains(&p.pid)
                    && p.working_set_mb >= config.smart_trim_min_working_set_mb
                    && p.page_faults_per_sec <= config.smart_trim_max_faults_per_sec
                    && hist_fault_ok
                    && p.cpu_pct < 2.0
                    && (stage2_trim || p.memory_priority == 0 || p.memory_priority > 2)
                    && self
                        .last_trimmed_ms
                        .get(&p.pid)
                        .is_none_or(|&last| snapshot.timestamp_ms.saturating_sub(last) >= COOLDOWN_MS);
                if !eligible {
                    return None;
                }
                let coldness_score = self.coldness_score(p.pid, p.working_set_mb, p.page_faults_per_sec)?;
                Some(SmartTrimCandidate {
                    pid: p.pid,
                    name: p.name.clone(),
                    working_set_mb: p.working_set_mb,
                    page_faults_per_sec: p.page_faults_per_sec,
                    current_memory_priority: p.memory_priority,
                    stage2_trim,
                    coldness_score,
                })
            })
            .collect();

        candidates.sort_by(|a, b| {
            b.coldness_score
                .partial_cmp(&a.coldness_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        candidates.truncate(budget);
        candidates
    }

    pub fn tick(
        &mut self,
        snapshot: &TelemetrySnapshot,
        config: &ArbiterConfig,
        excluded_pids: &HashSet<u32>,
        ledger: &mut DecisionLedger,
    ) -> Vec<LedgerEntry> {
        self.observe(snapshot, config);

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
                        && !p.is_game
                        && snapshot.active_game_pid != Some(p.pid)
                        && (p.io_read_kb_s + p.io_write_kb_s) < ACTIVE_IO_GUARD_KB_S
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

fn is_voice_or_capture_app(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "discord.exe"
            | "discordptb.exe"
            | "discordcanary.exe"
            | "teams.exe"
            | "ms-teams.exe"
            | "zoom.exe"
            | "obs64.exe"
            | "obs32.exe"
    )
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
            is_game: false,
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

    #[test]
    fn memory_fit_deprioritizes_churning_apps_and_prefers_stagnant_bloat() {
        let mut st = SmartTrimGovernor::new();
        let cfg = default_config();
        let excluded = HashSet::new();

        // PID 60 fluctuates wildly in working set (active heap churn) while PID 70 sits flat & cold.
        for i in 0..4u64 {
            let churn_ws = if i % 2 == 0 { 900.0 } else { 420.0 };
            let snap = make_snapshot(
                100_000 + i * 1_000,
                84,
                vec![
                    make_proc(60, "churner.exe", churn_ws, 0.5, 0.2, false),
                    make_proc(70, "stagnant.exe", 500.0, 0.0, 0.0, false),
                    make_proc(80, "slightly_warm.exe", 550.0, 3.5, 0.1, false),
                ],
            );
            st.observe(&snap, &cfg);
        }

        let eval_snap = make_snapshot(
            105_000,
            84,
            vec![
                make_proc(60, "churner.exe", 900.0, 0.5, 0.2, false),
                make_proc(70, "stagnant.exe", 500.0, 0.0, 0.0, false),
                make_proc(80, "slightly_warm.exe", 550.0, 3.5, 0.1, false),
            ],
        );
        let cands = st.select_candidates(&eval_snap, &cfg, &excluded);
        // Churner (MAD/EMA > 15%) is filtered out; stagnant 500 MB (0 faults) outranks slightly_warm 550 MB (3.5 faults).
        assert!(!cands.iter().any(|c| c.pid == 60));
        assert_eq!(cands[0].pid, 70);
    }

    #[test]
    fn pi_controller_scales_budget_and_backs_off_on_refault_stalls() {
        let mut st = SmartTrimGovernor::new();
        let cfg = default_config(); // pressure = 80
        let excluded = HashSet::new();

        let make_five_cold = |ts: u64, load: u32| {
            make_snapshot(
                ts,
                load,
                (1..=5)
                    .map(|i| make_proc(100 + i, "cold.exe", 400.0 + i as f64 * 20.0, 0.0, 0.0, false))
                    .collect(),
            )
        };

        // Sustained high pressure builds PI integral -> budget scales up to 4 and unlocks Stage 2.
        for i in 0..12u64 {
            let s = make_five_cold(10_000 + i * 1_000, 88);
            st.observe(&s, &cfg);
        }
        let cands = st.select_candidates(&make_five_cold(25_000, 88), &cfg, &excluded);
        assert_eq!(cands.len(), 4);
        assert!(cands[0].stage2_trim);

        // Simulate recently-trimmed PID refaulting heavily -> TMO refault backoff pauses trimming!
        st.last_trimmed_ms.insert(101, 25_000);
        for i in 0..2u64 {
            let mut s = make_five_cold(26_000 + i * 1_000, 88);
            s.processes[0].page_faults_per_sec = 40.0;
            st.observe(&s, &cfg);
        }
        assert!(st
            .select_candidates(&make_five_cold(28_000, 88), &cfg, &excluded)
            .is_empty());
    }

    #[test]
    fn games_recent_focus_and_active_io_are_never_auto_trimmed() {
        let mut st = SmartTrimGovernor::new();
        let cfg = default_config();
        let excluded = HashSet::new();

        // Tick 1: PID 200 ("VictoryBody.exe", is_game) and PID 210 ("alt_tabbed.exe") was foreground.
        let mut game = make_proc(200, "VictoryBody.exe", 4200.0, 0.0, 0.1, false);
        game.is_game = true;
        let fg_app = make_proc(210, "alt_tabbed.exe", 900.0, 0.0, 0.0, true);
        let mut loading = make_proc(220, "loader.exe", 800.0, 0.0, 0.5, false);
        loading.io_read_kb_s = 12_000.0;
        let bloat = make_proc(230, "cold_bloat.exe", 600.0, 0.0, 0.0, false);

        let mut snap1 = make_snapshot(100_000, 86, vec![game.clone(), fg_app.clone(), loading.clone(), bloat.clone()]);
        snap1.foreground_pid = 210;
        snap1.detected_workload = "Gaming".into();
        snap1.active_game_pid = Some(200);
        st.observe(&snap1, &cfg);

        // Tick 2 (15s later): user switched away from PID 210 to PID 10.
        // Game (PID 200), recently-focused PID 210 (<60s), and active-IO PID 220 must ALL be skipped;
        // only cold_bloat (PID 230) is eligible, and Stage-2 WS dump is withheld below 88% during Gaming.
        let mut fg_app_bg = fg_app;
        fg_app_bg.is_foreground = false;
        let mut snap2 = make_snapshot(115_000, 86, vec![game, fg_app_bg, loading, bloat]);
        snap2.foreground_pid = 10;
        snap2.detected_workload = "Gaming".into();
        snap2.active_game_pid = Some(200);
        let cands = st.select_candidates(&snap2, &cfg, &excluded);
        assert_eq!(cands.len(), 1);
        assert_eq!(cands[0].pid, 230);
        assert!(!cands[0].stage2_trim);
    }
}
