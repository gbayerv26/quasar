use std::collections::{HashMap, HashSet};

use crate::governor::ledger::{DecisionLedger, UndoAction};
use crate::sys::process_ctl::{
    query_eco_mode, query_io_priority, query_memory_priority, query_priority, set_cpu_sets,
    set_eco_qos, set_io_priority, set_memory_priority, set_priority, PinnedProcess,
};
use crate::sys::types::{ArbiterConfig, LedgerEntry, ProcessEntry, TelemetrySnapshot};

#[derive(Default)]
struct Pressure {
    high: u8,
    low: u8,
    active: bool,
}

impl Pressure {
    fn update(&mut self, high: bool, low: bool, reset: bool) -> bool {
        if reset {
            *self = Self::default();
        } else {
            self.high = if high { self.high.saturating_add(1) } else { 0 };
            self.low = if low { self.low.saturating_add(1) } else { 0 };
            if self.high >= 2 {
                self.active = true;
            }
            if self.low >= 3 {
                self.active = false;
            }
        }
        self.active
    }
}

#[derive(Default)]
struct History {
    name: String,
    cpu: Pressure,
    cpu_active_ticks: u8,
    io: Pressure,
    browser_ticks: u8,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Hash)]
enum Field {
    Priority,
    Io,
    Eco,
    Memory,
    CpuSet,
}

type Key = (u32, Field);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Request {
    value: &'static str,
    reason: &'static str,
}

#[derive(Default)]
struct Policy {
    history: HashMap<u32, History>,
    /// Online DPC-latency EWMA for adaptive foreground slack protection.
    dpc_ewma: f32,
    /// True when the host CPU is hybrid and has non-empty E-core CPU Set IDs.
    has_e_cores: bool,
    /// Optional topology target (`"p_cores"` on hybrid CPUs, `"ccd0"` on multi-CCD CPUs) for active games.
    game_cpu_set_target: Option<&'static str>,
}

impl Policy {
    fn evaluate(
        &mut self,
        snap: &TelemetrySnapshot,
        cfg: &ArbiterConfig,
        excluded: &HashSet<u32>,
        workload: &str,
    ) -> HashMap<Key, Request> {
        let mut desired = HashMap::new();
        let mut groups: HashMap<String, Vec<&ProcessEntry>> = HashMap::new();
        let tree = build_foreground_tree(snap.foreground_pid, &snap.processes);
        let game_pids: HashSet<u32> = snap
            .processes
            .iter()
            .filter(|p| p.is_game || snap.active_game_pid == Some(p.pid))
            .map(|p| p.pid)
            .collect();
        let game_tree = build_process_trees(&game_pids, &snap.processes);
        let gaming = workload == "Gaming" || snap.active_game_pid.is_some();

        let active_call_exes: HashSet<String> = if cfg.call_aware_probalance {
            snap.processes
                .iter()
                .filter(|p| p.cpu_pct > 1.0 && is_call_process(&p.name))
                .map(|p| p.name.to_ascii_lowercase())
                .collect()
        } else {
            HashSet::new()
        };
        let call_active = !active_call_exes.is_empty();
        let focus = cfg.intent_mode == "focus";
        let mut cpu_threshold = if focus {
            (cfg.probalance_cpu_threshold_pct * 0.75).max(10.0)
        } else {
            cfg.probalance_cpu_threshold_pct
        };
        let mut system = if focus {
            (cfg.probalance_system_load_pct - 10.0).max(25.0)
        } else {
            cfg.probalance_system_load_pct
        };
        let mut io_threshold = cfg.probalance_io_threshold_kb_s;
        if call_active {
            cpu_threshold = (cpu_threshold - 5.0).max(5.0);
            system = (system - 5.0).max(15.0);
        }
        if gaming {
            // Aggressively fence background hogs & disk floods so game frame times and loading never stall.
            cpu_threshold = (cpu_threshold - 8.0).max(8.0);
            system = (system - 15.0).max(20.0);
            io_threshold = (io_threshold * 0.5).max(8_000.0);
        }
        // Online DPC-latency EWMA: tighten restraint threshold smoothly when kernel DPC latency spikes.
        self.dpc_ewma = if self.dpc_ewma == 0.0 {
            snap.total_dpc_pct
        } else {
            self.dpc_ewma * 0.75 + snap.total_dpc_pct * 0.25
        };
        if self.dpc_ewma > 1.5 {
            let tighten = ((self.dpc_ewma - 1.5) * 1.5).clamp(0.0, 5.0);
            cpu_threshold = (cpu_threshold - tighten).max(5.0);
        }
        let alive: HashSet<_> = snap.processes.iter().map(|p| p.pid).collect();
        self.history.retain(|pid, _| alive.contains(pid));
        for p in &snap.processes {
            let pid = p.pid;
            let mut request = |field, value, reason| {
                desired.insert((pid, field), Request { value, reason });
            };
            if pid <= 4 || p.is_protected || excluded.contains(&pid) {
                self.history.remove(&pid);
                continue;
            }
            let is_fg = p.is_foreground || pid == snap.foreground_pid;
            // Detected games and their process trees are NEVER restrained, even while alt-tabbed or loading.
            if game_tree.contains(&pid) {
                self.history.remove(&pid);
                let is_primary_game = p.is_game || snap.active_game_pid == Some(pid);
                if is_primary_game && p.matched_rule_id.is_none() {
                    request(
                        Field::Eco,
                        "off",
                        "Game Mode: prevent Efficiency throttling",
                    );
                    request(
                        Field::Memory,
                        "5",
                        "Game Mode: protect game working set",
                    );
                    if is_fg {
                        request(
                            Field::Priority,
                            "AboveNormal",
                            "Game Mode: foreground game priority boost",
                        );
                        request(
                            Field::Io,
                            "High",
                            "Game Mode: fast asset & level streaming I/O",
                        );
                        if let Some(target_set) = self.game_cpu_set_target {
                            request(
                                Field::CpuSet,
                                target_set,
                                "Game Mode: steer game to optimal P-Cores / primary CCD",
                            );
                        }
                    }
                }
                continue;
            }
            if is_fg {
                self.history.remove(&pid);
                if cfg.foreground_boost_enabled {
                    request(
                        Field::Priority,
                        "AboveNormal",
                        "Foreground responsiveness boost",
                    );
                }
                continue;
            }
            if tree.contains(&pid) {
                self.history.remove(&pid);
                continue;
            }
            let name = p.name.to_ascii_lowercase();
            if active_call_exes.contains(&name) {
                self.history.remove(&pid);
                continue;
            }
            let h = self.history.entry(pid).or_default();
            if h.name != p.name {
                *h = History {
                    name: p.name.clone(),
                    ..History::default()
                };
            }
            if h.cpu.update(
                snap.total_cpu_pct >= system && p.cpu_pct >= cpu_threshold,
                p.cpu_pct < cpu_threshold * 0.5,
                !cfg.probalance_enabled || snap.total_cpu_pct < (system - 15.0).max(0.0),
            ) {
                h.cpu_active_ticks = h.cpu_active_ticks.saturating_add(1);
                request(
                    Field::Priority,
                    "BelowNormal",
                    if gaming {
                        "Game Mode: restrained background CPU hog"
                    } else {
                        "Sustained background CPU under system load"
                    },
                );
                if cfg.probalance_apply_io_low || gaming {
                    request(
                        Field::Io,
                        "Low",
                        if gaming {
                            "Game Mode: restrained background CPU hog"
                        } else {
                            "Sustained background CPU under system load"
                        },
                    );
                }
                if cfg.probalance_apply_eco_qos || gaming {
                    request(
                        Field::Eco,
                        "on",
                        if gaming {
                            "Game Mode: restrained background CPU hog"
                        } else {
                            "Sustained background CPU under system load"
                        },
                    );
                }
                // Multi-primitive isolation: steer persistently saturated hogs to E-cores on hybrid silicon
                // unless a user process rule owns this process.
                let e_core_ticks = if gaming { 2 } else { 3 };
                if self.has_e_cores && h.cpu_active_ticks >= e_core_ticks && p.matched_rule_id.is_none() {
                    request(
                        Field::CpuSet,
                        "e_cores",
                        "Persistent background saturation steered to E-cores",
                    );
                }
            } else {
                h.cpu_active_ticks = 0;
            }
            let io = p.io_read_kb_s + p.io_write_kb_s;
            if h.io.update(
                io >= io_threshold,
                io < io_threshold * 0.4,
                !cfg.probalance_enabled,
            ) {
                request(
                    Field::Io,
                    "Low",
                    if gaming {
                        "Game Mode: restrained background disk I/O flood"
                    } else {
                        "Sustained background I/O flood"
                    },
                );
            }
            let browser = matches!(
                name.as_str(),
                "chrome.exe"
                    | "msedge.exe"
                    | "brave.exe"
                    | "firefox.exe"
                    | "opera.exe"
                    | "vivaldi.exe"
                    | "discord.exe"
                    | "slack.exe"
                    | "spotify.exe"
                    | "teams.exe"
                    | "ms-teams.exe"
            );
            h.browser_ticks = if browser && cfg.background_browser_eco_enabled {
                h.browser_ticks.saturating_add(1)
            } else {
                0
            };
            if h.browser_ticks >= 3 {
                request(Field::Eco, "on", "Background browser or Electron worker");
                request(Field::Memory, "2", "Background browser or Electron worker");
            }
            if cfg.instance_balancer_enabled {
                groups.entry(name).or_default().push(p);
            }
        }
        for mut group in groups.into_values().filter(|g| g.len() >= 4) {
            let mut remaining: f32 = group.iter().map(|p| p.cpu_pct).sum();
            if remaining < 40.0 {
                continue;
            }
            group.sort_unstable_by(|a, b| b.cpu_pct.total_cmp(&a.cpu_pct).then(a.pid.cmp(&b.pid)));
            for p in group {
                desired.entry((p.pid, Field::Priority)).or_insert(Request {
                    value: "BelowNormal",
                    reason: "Four or more background instances collectively use at least 40% CPU",
                });
                remaining -= p.cpu_pct;
                if remaining < 40.0 {
                    break;
                }
            }
        }
        desired
    }
}

impl Field {
    fn read(self, process: &PinnedProcess) -> Option<String> {
        match self {
            Self::Priority => query_priority(&process.0),
            Self::Io => query_io_priority(&process.0),
            Self::Eco => query_eco_mode(&process.0).map(str::to_owned),
            Self::Memory => query_memory_priority(&process.0).map(|v| v.to_string()),
            Self::CpuSet => Some("default".to_string()),
        }
    }

    fn should_change(self, original: &str, target: &str) -> bool {
        match (self, target) {
            (Self::Priority, "BelowNormal") => {
                matches!(original, "Normal" | "AboveNormal" | "High")
            }
            (Self::Priority, "AboveNormal") => {
                matches!(original, "Normal" | "BelowNormal" | "Idle")
            }
            (Self::Io, "Low") => matches!(original, "Normal" | "High"),
            (Self::Io, "High") => matches!(original, "Normal" | "Low" | "VeryLow"),
            (Self::Memory, "2") => matches!(original, "3" | "4" | "5"),
            (Self::Memory, "5") => matches!(original, "1" | "2" | "3" | "4"),
            (Self::Eco, "on") => matches!(original, "off" | "auto"),
            (Self::Eco, "off") => matches!(original, "on" | "auto"),
            (Self::CpuSet, "e_cores" | "p_cores" | "ccd0") => original == "default",
            _ => false,
        }
    }

    fn set(
        self,
        pid: u32,
        name: &str,
        value: &str,
        e_cores: &[u32],
        p_cores: &[u32],
        ccd0: &[u32],
    ) -> Result<String, String> {
        match self {
            Self::Priority => set_priority(pid, name, value),
            Self::Io => set_io_priority(pid, name, value),
            Self::Eco => set_eco_qos(pid, name, value),
            Self::Memory => set_memory_priority(
                pid,
                name,
                value.parse().map_err(|_| "Invalid memory priority")?,
            ),
            Self::CpuSet => match value {
                "e_cores" if !e_cores.is_empty() => set_cpu_sets(pid, name, e_cores),
                "p_cores" if !p_cores.is_empty() => set_cpu_sets(pid, name, p_cores),
                "ccd0" if !ccd0.is_empty() => set_cpu_sets(pid, name, ccd0),
                _ => set_cpu_sets(pid, name, &[]),
            },
        }
    }

    fn api(self) -> &'static str {
        match self {
            Self::Priority => "SetPriorityClass",
            Self::Io => "NtSetInformationProcess(ProcessIoPriority)",
            Self::Eco => "SetProcessInformation(ProcessPowerThrottling)",
            Self::Memory => "SetProcessInformation(ProcessMemoryPriority)",
            Self::CpuSet => "SetProcessDefaultCpuSets",
        }
    }
}

struct Applied {
    process: PinnedProcess,
    name: String,
    target: &'static str,
    original: String,
    entry_id: u64,
}

#[derive(Default)]
pub struct ProBalanceGovernor {
    policy: Policy,
    applied: HashMap<Key, Applied>,
    retry_after: HashMap<Key, u64>,
    e_core_cpu_sets: Vec<u32>,
    p_core_cpu_sets: Vec<u32>,
    ccd0_cpu_sets: Vec<u32>,
}

impl ProBalanceGovernor {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_e_core_sets(&mut self, ids: Vec<u32>) {
        self.policy.has_e_cores = !ids.is_empty();
        self.e_core_cpu_sets = ids;
    }

    pub fn set_topology_sets(&mut self, e_cores: Vec<u32>, p_cores: Vec<u32>, ccd0: Vec<u32>) {
        self.policy.has_e_cores = !e_cores.is_empty();
        self.policy.game_cpu_set_target = if !p_cores.is_empty() {
            Some("p_cores")
        } else if !ccd0.is_empty() {
            Some("ccd0")
        } else {
            None
        };
        self.e_core_cpu_sets = e_cores;
        self.p_core_cpu_sets = p_cores;
        self.ccd0_cpu_sets = ccd0;
    }

    pub fn is_restrained(&self, pid: u32) -> bool {
        [Field::Priority, Field::Io, Field::Eco, Field::Memory, Field::CpuSet]
            .iter()
            .any(|field| {
                self.applied.get(&(pid, *field)).is_some_and(|a| {
                    matches!(
                        a.target,
                        "BelowNormal" | "Low" | "on" | "2" | "e_cores"
                    )
                })
            })
    }

    /// Yield control of `pid` to a manual user adjustment until `until_ms` so ProBalance
    /// neither reverts nor immediately overwrites user-chosen scheduling settings.
    pub fn defer_pid(&mut self, pid: u32, until_ms: u64, ledger: &mut DecisionLedger) {
        self.policy.history.remove(&pid);
        for field in [Field::Priority, Field::Io, Field::Eco, Field::Memory, Field::CpuSet] {
            if let Some(a) = self.applied.remove(&(pid, field)) {
                ledger.expire_undo(a.entry_id);
            }
            self.retry_after.insert((pid, field), until_ms);
        }
    }

    pub fn undo(&mut self, pid: u32, entry_id: u64) -> Result<String, String> {
        let (&key, a) = self
            .applied
            .iter()
            .find(|((p, _), a)| *p == pid && a.entry_id == entry_id)
            .ok_or("This scheduling change has already been released")?;
        let result = key.1.set(
            pid,
            &a.name,
            &a.original,
            &self.e_core_cpu_sets,
            &self.p_core_cpu_sets,
            &self.ccd0_cpu_sets,
        )?;
        self.applied.remove(&key);
        self.retry_after.insert(
            key,
            crate::governor::ledger::now_ms().saturating_add(60_000),
        );
        Ok(result)
    }

    fn release(&mut self, key: Key, ledger: &mut DecisionLedger, reason: &str) -> LedgerEntry {
        let a = &self.applied[&key];
        let result = key.1.set(
            key.0,
            &a.name,
            &a.original,
            &self.e_core_cpu_sets,
            &self.p_core_cpu_sets,
            &self.ccd0_cpu_sets,
        );
        let ok = result.is_ok();
        let entry = ledger.push(
            "ProBalance",
            "Released scheduling change",
            &a.name,
            Some(key.0),
            reason,
            key.1.api(),
            ok,
            &result.unwrap_or_else(|e| e),
            None,
        );
        if ok {
            ledger.expire_undo(a.entry_id);
            self.applied.remove(&key);
        }
        entry
    }

    pub fn tick(
        &mut self,
        snap: &TelemetrySnapshot,
        cfg: &ArbiterConfig,
        excluded: &HashSet<u32>,
        workload: &str,
        ledger: &mut DecisionLedger,
    ) -> Vec<LedgerEntry> {
        let desired = self.policy.evaluate(snap, cfg, excluded, workload);
        let names: HashMap<_, _> = snap
            .processes
            .iter()
            .map(|p| (p.pid, p.name.as_str()))
            .collect();
        let mut entries = Vec::new();
        self.applied.retain(|(pid, _), a| {
            let exited = !names.contains_key(pid) && a.process.exited();
            if exited {
                ledger.expire_undo(a.entry_id);
            }
            !exited
        });
        self.retry_after
            .retain(|(pid, _), until| names.contains_key(pid) && *until > snap.timestamp_ms);
        let releasing: Vec<_> = self
            .applied
            .iter()
            .filter_map(|(key, a)| {
                (desired.get(key).is_none_or(|d| d.value != a.target)).then_some(*key)
            })
            .collect();
        for key in releasing {
            if self.retry_after.contains_key(&key) {
                continue;
            }
            let entry = self.release(
                key,
                ledger,
                "Scheduling condition cleared or foreground changed",
            );
            if !entry.success {
                self.retry_after
                    .insert(key, snap.timestamp_ms.saturating_add(3_000));
            }
            entries.push(entry);
        }
        for (key @ (pid, field), d) in desired {
            if self.applied.contains_key(&key) || self.retry_after.contains_key(&key) {
                continue;
            }
            let name = names[&pid];
            let result: Result<_, String> = (|| {
                let process = PinnedProcess::open(pid, name)?;
                let original = field
                    .read(&process)
                    .ok_or("Could not capture original scheduling state")?;
                if !field.should_change(&original, d.value) {
                    return Ok(None);
                }
                let detail = field.set(
                    pid,
                    name,
                    d.value,
                    &self.e_core_cpu_sets,
                    &self.p_core_cpu_sets,
                    &self.ccd0_cpu_sets,
                )?;
                Ok(Some((process, original, detail)))
            })();
            match result {
                Ok(None) => {}
                Ok(Some((process, original, detail))) => {
                    let entry = ledger.push(
                        "ProBalance",
                        "Applied scheduling change",
                        name,
                        Some(pid),
                        d.reason,
                        field.api(),
                        true,
                        &detail,
                        Some(UndoAction::ReleaseScheduling { pid }),
                    );
                    self.applied.insert(
                        key,
                        Applied {
                            process,
                            name: name.into(),
                            target: d.value,
                            original,
                            entry_id: entry.id,
                        },
                    );
                    entries.push(entry);
                }
                Err(err) => {
                    self.retry_after
                        .insert(key, snap.timestamp_ms.saturating_add(60_000));
                    entries.push(ledger.push(
                        "ProBalance",
                        "Scheduling change failed",
                        name,
                        Some(pid),
                        d.reason,
                        field.api(),
                        false,
                        &err,
                        None,
                    ));
                }
            }
        }
        entries
    }

    pub fn release_all(&mut self, ledger: &mut DecisionLedger) -> Vec<LedgerEntry> {
        let keys: Vec<_> = self.applied.keys().copied().collect();
        keys.into_iter()
            .map(|key| self.release(key, ledger, "Arbiter shutting down"))
            .collect()
    }
}

fn is_call_process(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    matches!(
        lower.as_str(),
        "zoom.exe" | "teams.exe" | "ms-teams.exe" | "discord.exe" | "obs64.exe"
    ) || (lower.starts_with("webex") && lower.ends_with(".exe"))
}

fn build_foreground_tree(fg_pid: u32, processes: &[ProcessEntry]) -> HashSet<u32> {
    if fg_pid == 0 {
        return HashSet::new();
    }
    build_process_trees(&HashSet::from([fg_pid]), processes)
}

fn build_process_trees(roots: &HashSet<u32>, processes: &[ProcessEntry]) -> HashSet<u32> {
    let mut tree = roots.clone();
    if tree.is_empty() {
        return tree;
    }
    for _ in 0..5 {
        let mut added = false;
        for p in processes {
            if p.parent_pid != 0 && tree.contains(&p.parent_pid) && tree.insert(p.pid) {
                added = true;
            }
        }
        if !added {
            break;
        }
    }
    tree
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governor::config::default_config;
    use crate::sys::types::{MemoryTelemetry, PowerTelemetry};

    fn make_proc(pid: u32, name: &str, cpu_pct: f32, is_fg: bool, is_prot: bool) -> ProcessEntry {
        ProcessEntry {
            pid,
            parent_pid: 1,
            name: name.to_string(),
            cpu_pct,
            working_set_mb: 100.0,
            private_mb: 80.0,
            page_faults_per_sec: 0.0,
            io_read_kb_s: 0.0,
            io_write_kb_s: 0.0,
            threads: 4,
            handles: 50,
            priority: "Normal".to_string(),
            eco_qos: false,
            io_priority: "Normal".to_string(),
            memory_priority: 5,
            is_foreground: is_fg,
            is_protected: is_prot,
            is_game: false,
            restrained_by_probalance: false,
            cpu_cap_pct: None,
            matched_rule_id: None,
        }
    }

    fn make_snapshot(total_cpu: f32, fg_pid: u32, procs: Vec<ProcessEntry>) -> TelemetrySnapshot {
        TelemetrySnapshot {
            network: Default::default(),
            timestamp_ms: 10_000,
            total_cpu_pct: total_cpu,
            total_dpc_pct: 0.5,
            total_io_kb_s: 0.0,
            process_count: procs.len() as u32,
            thread_count: 100,
            handle_count: 1000,
            foreground_pid: fg_pid,
            foreground_name: "code.exe".into(),
            detected_workload: "Interactive".into(),
            active_intent_mode: "adaptive".into(),
            cores: vec![],
            memory: MemoryTelemetry {
                total_mb: 32768,
                used_mb: 16000,
                available_mb: 16768,
                load_pct: 48,
                commit_used_mb: 18000,
                commit_limit_mb: 40000,
                cached_standby_mb: 6000,
                modified_mb: 200,
                free_zero_mb: 10000,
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
    fn hysteresis_restrains_after_two_ticks_and_releases_on_foreground() {
        let mut pb = Policy::default();
        let cfg = default_config(); // cpu_thresh = 25, sys_load = 55
        let excluded = HashSet::new();

        // Tick 1: hog at 40% CPU, total 70% -> should NOT restrain yet (needs 2 ticks)
        let s1 = make_snapshot(
            70.0,
            100,
            vec![
                make_proc(100, "code.exe", 15.0, true, false),
                make_proc(200, "indexer.exe", 40.0, false, false),
                make_proc(300, "dwm.exe", 35.0, false, true), // protected!
            ],
        );
        let d1 = pb.evaluate(&s1, &cfg, &excluded, "Interactive");
        assert!(d1.is_empty());

        // Tick 2: sustained -> restrains PID 200, never touches protected PID 300 or fg PID 100
        let d2 = pb.evaluate(&s1, &cfg, &excluded, "Interactive");
        assert_eq!(d2.len(), 3);
        assert!(d2.contains_key(&(200, Field::Priority)));
        assert!(d2.keys().all(|(pid, _)| *pid == 200));

        // Tick 3: PID 200 becomes foreground -> immediate release!
        let s3 = make_snapshot(
            70.0,
            200,
            vec![
                make_proc(100, "code.exe", 15.0, false, false),
                make_proc(200, "indexer.exe", 40.0, true, false),
            ],
        );
        let d3 = pb.evaluate(&s3, &cfg, &excluded, "Interactive");
        assert!(d3.is_empty());
    }

    #[test]
    fn releases_after_three_low_cpu_ticks_or_system_load_drop() {
        let mut pb = Policy::default();
        let cfg = default_config(); // cpu_thresh = 25 (release < 12.5), sys_load = 55 (release < 40)
        let excluded = HashSet::new();

        let high = make_snapshot(
            65.0,
            100,
            vec![make_proc(200, "hog.exe", 35.0, false, false)],
        );
        pb.evaluate(&high, &cfg, &excluded, "Interactive");
        let d = pb.evaluate(&high, &cfg, &excluded, "Interactive");
        assert!(d.contains_key(&(200, Field::Priority)));

        // Low process CPU (5%) while system load still 50% -> needs 3 consecutive ticks
        let low_proc = make_snapshot(
            50.0,
            100,
            vec![make_proc(200, "hog.exe", 5.0, false, false)],
        );
        for _ in 0..2 {
            assert!(pb
                .evaluate(&low_proc, &cfg, &excluded, "Interactive")
                .contains_key(&(200, Field::Priority)));
        }
        assert!(pb
            .evaluate(&low_proc, &cfg, &excluded, "Interactive")
            .is_empty());
    }

    #[test]
    fn io_browser_and_foreground_policies_share_fields_and_release_independently() {
        let mut policy = Policy::default();
        let mut cfg = default_config();
        cfg.foreground_boost_enabled = true;
        let mut snap = make_snapshot(
            10.0,
            100,
            vec![make_proc(200, "CHROME.exe", 5.0, false, false)],
        );
        let excluded = HashSet::new();
        snap.processes[0].io_write_kb_s = 25_000.0;
        assert!(policy.evaluate(&snap, &cfg, &excluded, "").is_empty());
        assert_eq!(policy.evaluate(&snap, &cfg, &excluded, "").len(), 1);
        snap.processes[0].io_write_kb_s = 0.0;
        for _ in 0..2 {
            let desired = policy.evaluate(&snap, &cfg, &excluded, "");
            assert!(desired.contains_key(&(200, Field::Io)));
            assert_eq!(desired[&(200, Field::Memory)].value, "2");
            assert_eq!(desired[&(200, Field::Eco)].value, "on");
        }
        assert!(!policy
            .evaluate(&snap, &cfg, &excluded, "")
            .contains_key(&(200, Field::Io)));
        snap.foreground_pid = 200;
        let desired = policy.evaluate(&snap, &cfg, &excluded, "");
        assert_eq!(desired.len(), 1);
        assert_eq!(desired[&(200, Field::Priority)].value, "AboveNormal");
        assert!(policy
            .evaluate(&snap, &cfg, &HashSet::from([200]), "")
            .is_empty());
    }

    #[test]
    fn foreground_boost_restores_real_child_on_focus_loss() {
        use std::process::{Command, Stdio};
        let mut child = Command::new("cmd.exe")
            .args(["/D", "/Q"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let pid = child.id();
        let mut governor = ProBalanceGovernor::new();
        let mut ledger = DecisionLedger::new();
        let cfg = ArbiterConfig {
            foreground_boost_enabled: true,
            ..default_config()
        };
        let mut snap = make_snapshot(0.0, pid, vec![make_proc(pid, "cmd.exe", 0.0, true, false)]);
        let pinned = PinnedProcess::open(pid, "cmd.exe").unwrap();
        set_priority(pid, "cmd.exe", "BelowNormal").unwrap();
        let applied = governor.tick(&snap, &cfg, &HashSet::new(), "", &mut ledger);
        let boosted = Field::Priority.read(&pinned);
        snap.foreground_pid = 0;
        snap.processes[0].is_foreground = false;
        let released = governor.tick(&snap, &cfg, &HashSet::new(), "", &mut ledger);
        let restored = Field::Priority.read(&pinned);
        drop(child.stdin.take());
        child.wait().unwrap();
        assert_eq!(boosted.as_deref(), Some("AboveNormal"));
        assert_eq!(restored.as_deref(), Some("BelowNormal"));
        assert!(applied[0].success && released[0].success);
        assert!(ledger.take_undo(applied[0].id).is_err());
    }

    #[test]
    fn collective_pressure_demotes_highest_cpu_and_releases_below_threshold() {
        let mut policy = Policy::default();
        let cfg = default_config();
        let mut snap = make_snapshot(
            45.0,
            100,
            (0..4)
                .map(|i| make_proc(200 + i, "worker.exe", (7 + i * 2) as f32, false, false))
                .collect(),
        );
        let excluded = HashSet::new();
        let desired = policy.evaluate(&snap, &cfg, &excluded, "");
        assert_eq!(desired.len(), 1);
        assert_eq!(desired[&(203, Field::Priority)].value, "BelowNormal");
        snap.processes[0].cpu_pct -= 0.1;
        assert!(policy.evaluate(&snap, &cfg, &excluded, "").is_empty());
    }

    #[test]
    fn probalance_35_protects_active_call_processes_and_tightens_thresholds() {
        let mut policy = Policy::default();
        let cfg = default_config(); // cpu_thresh = 25 (tightened -> 20), sys_load = 55 (tightened -> 50)
        let excluded = HashSet::new();

        // Active zoom.exe at 30% CPU + discord.exe at 4% CPU + hog.exe at 22% CPU, total = 52%
        // Without call awareness, 22% < 25% and 52% < 55% would NOT trigger; zoom.exe at 30% would trigger.
        // With call awareness: zoom.exe & discord.exe are protected (even after 4 ticks), while hog.exe IS restrained!
        let snap = make_snapshot(
            52.0,
            100,
            vec![
                make_proc(100, "code.exe", 4.0, true, false),
                make_proc(200, "zoom.exe", 30.0, false, false),
                make_proc(201, "discord.exe", 4.0, false, false),
                make_proc(202, "webexhost.exe", 2.0, false, false),
                make_proc(300, "hog.exe", 22.0, false, false),
            ],
        );

        for _ in 0..4 {
            policy.evaluate(&snap, &cfg, &excluded, "Interactive");
        }
        let desired = policy.evaluate(&snap, &cfg, &excluded, "Interactive");
        assert!(desired.contains_key(&(300, Field::Priority)));
        assert!(!desired.keys().any(|(pid, _)| *pid == 200));
        assert!(!desired.keys().any(|(pid, _)| *pid == 201));
        assert!(!desired.keys().any(|(pid, _)| *pid == 202));

        // When call_aware_probalance is disabled, zoom.exe is NOT protected after 2 ticks
        let mut cfg_off = default_config();
        cfg_off.call_aware_probalance = false;
        let mut policy_off = Policy::default();
        let high = make_snapshot(
            65.0,
            100,
            vec![
                make_proc(100, "code.exe", 10.0, true, false),
                make_proc(200, "zoom.exe", 30.0, false, false),
            ],
        );
        policy_off.evaluate(&high, &cfg_off, &excluded, "Interactive");
        let d_off = policy_off.evaluate(&high, &cfg_off, &excluded, "Interactive");
        assert!(d_off.contains_key(&(200, Field::Priority)));
    }

    #[test]
    fn hybrid_e_core_escalation_fires_after_sustained_restraint_and_releases_on_focus() {
        let mut policy = Policy {
            has_e_cores: true,
            ..Policy::default()
        };
        let cfg = default_config(); // cpu_thresh = 25, sys_load = 55
        let excluded = HashSet::new();

        let snap = make_snapshot(
            75.0,
            100,
            vec![
                make_proc(100, "code.exe", 10.0, true, false),
                make_proc(200, "encoder.exe", 45.0, false, false),
            ],
        );

        // Tick 1: pending hysteresis
        assert!(policy.evaluate(&snap, &cfg, &excluded, "Interactive").is_empty());
        // Tick 2 (cpu_active_ticks=1) & Tick 3 (cpu_active_ticks=2): Priority/Io/Eco only, no CpuSet yet
        for _ in 0..2 {
            let d = policy.evaluate(&snap, &cfg, &excluded, "Interactive");
            assert!(d.contains_key(&(200, Field::Priority)));
            assert!(!d.contains_key(&(200, Field::CpuSet)));
        }
        // Tick 4 (cpu_active_ticks=3): escalates to E-core CPU Set isolation!
        let d4 = policy.evaluate(&snap, &cfg, &excluded, "Interactive");
        assert_eq!(d4.get(&(200, Field::CpuSet)).map(|r| r.value), Some("e_cores"));

        // Focusing PID 200 immediately drops E-core CPU Set steering!
        let fg_snap = make_snapshot(
            75.0,
            200,
            vec![make_proc(200, "encoder.exe", 45.0, true, false)],
        );
        assert!(policy.evaluate(&fg_snap, &cfg, &excluded, "Interactive").is_empty());
    }

    #[test]
    fn dpc_ewma_tightens_cpu_restraint_threshold_under_kernel_pressure() {
        let mut policy = Policy::default();
        let cfg = default_config(); // cpu_thresh = 25.0, sys_load = 55.0
        let excluded = HashSet::new();

        // Background hog sits at 21.5% CPU (below 25% normal threshold) while DPC spikes to 5.0%
        let mut snap = make_snapshot(
            62.0,
            100,
            vec![
                make_proc(100, "game.exe", 20.0, true, false),
                make_proc(200, "updater.exe", 21.5, false, false),
            ],
        );
        snap.total_dpc_pct = 5.0; // DPC EWMA > 1.5 -> tightens threshold from 25% down to 20%

        assert!(policy.evaluate(&snap, &cfg, &excluded, "Interactive").is_empty());
        let d2 = policy.evaluate(&snap, &cfg, &excluded, "Interactive");
        assert!(d2.contains_key(&(200, Field::Priority)));
    }

    #[test]
    fn defer_pid_blocks_probalance_reapplication_until_cooldown_expires() {
        let mut gov = ProBalanceGovernor::new();
        let mut ledger = DecisionLedger::new();
        let cfg = default_config();
        let excluded = HashSet::new();

        gov.defer_pid(200, 10_000, &mut ledger);

        let mut snap = make_snapshot(
            80.0,
            100,
            vec![
                make_proc(100, "code.exe", 10.0, true, false),
                make_proc(200, "hog.exe", 50.0, false, false),
            ],
        );
        snap.timestamp_ms = 5_000;

        // Even after sustained ticks during cooldown, ProBalance must not touch PID 200.
        assert!(gov.tick(&snap, &cfg, &excluded, "Interactive", &mut ledger).is_empty());
        assert!(gov.tick(&snap, &cfg, &excluded, "Interactive", &mut ledger).is_empty());
        assert!(!gov.is_restrained(200));
        assert!(gov.retry_after.contains_key(&(200, Field::Priority)));

        // Once timestamp passes until_ms, cooldown expires and ProBalance attempts to schedule PID 200 again.
        snap.timestamp_ms = 10_001;
        let after = gov.tick(&snap, &cfg, &excluded, "Interactive", &mut ledger);
        assert!(!after.is_empty());
    }

    #[test]
    fn game_mode_boosts_game_protects_alt_tab_loading_and_tightens_background_hogs() {
        let mut policy = Policy {
            has_e_cores: true,
            game_cpu_set_target: Some("p_cores"),
            ..Policy::default()
        };
        let cfg = default_config(); // cpu_thresh = 25 (Gaming -> 17), sys_load = 55 (Gaming -> 40)
        let excluded = HashSet::new();

        // Alt-tabbed game (PID 500) + child shader compiler (PID 501) loading hard + background hog (PID 600).
        let mut game = make_proc(500, "VictoryBody.exe", 42.0, false, false);
        game.is_game = true;
        game.io_read_kb_s = 60_000.0;
        let mut child = make_proc(501, "ShaderCompiler.exe", 35.0, false, false);
        child.parent_pid = 500;
        let hog = make_proc(600, "updater.exe", 19.0, false, false);

        let mut snap = make_snapshot(
            48.0,
            100,
            vec![make_proc(100, "discord.exe", 2.0, true, false), game.clone(), child.clone(), hog.clone()],
        );
        snap.detected_workload = "Gaming".into();
        snap.active_game_pid = Some(500);

        policy.evaluate(&snap, &cfg, &excluded, "Gaming");
        let d2 = policy.evaluate(&snap, &cfg, &excluded, "Gaming");
        // Game and its child shader worker are NEVER restrained even when alt-tabbed under high CPU/IO.
        assert_eq!(d2.get(&(500, Field::Eco)).map(|r| r.value), Some("off"));
        assert_eq!(d2.get(&(500, Field::Memory)).map(|r| r.value), Some("5"));
        assert!(!d2.contains_key(&(500, Field::Priority)));
        assert!(!d2.keys().any(|(pid, _)| *pid == 501));
        // Background hog at 19% CPU / 48% system load IS restrained under tightened Gaming thresholds.
        assert_eq!(d2.get(&(600, Field::Priority)).map(|r| r.value), Some("BelowNormal"));

        // Focusing the game applies AboveNormal, High I/O, and P-Core steering.
        snap.foreground_pid = 500;
        snap.processes[0].is_foreground = false;
        snap.processes[1].is_foreground = true;
        let d_fg = policy.evaluate(&snap, &cfg, &excluded, "Gaming");
        assert_eq!(d_fg.get(&(500, Field::Priority)).map(|r| r.value), Some("AboveNormal"));
        assert_eq!(d_fg.get(&(500, Field::Io)).map(|r| r.value), Some("High"));
        assert_eq!(d_fg.get(&(500, Field::CpuSet)).map(|r| r.value), Some("p_cores"));
    }
}
