use std::collections::{HashMap, HashSet};

use crate::governor::ledger::{DecisionLedger, UndoAction};
use crate::sys::jobs::JobCapManager;
use crate::sys::process_ctl::{
    capture_process_state, set_cpu_sets, set_eco_qos, set_io_priority, set_memory_priority,
    set_priority,
};
use crate::sys::safety::matches_pattern;
use crate::sys::topology::resolve_cpu_set_preset;
use crate::sys::types::{
    ArbiterConfig, HardwareTopology, LedgerEntry, ProcessRule, TelemetrySnapshot,
};

#[derive(Debug, Clone, PartialEq, Eq)]
struct AppliedRuleKey {
    rule_id: String,
    rule_version: u64,
    is_foreground: bool,
}

pub struct RuleEvaluationOutput {
    pub matched_rules: HashMap<u32, String>,
    pub probalance_excluded: HashSet<u32>,
    pub smart_trim_excluded: HashSet<u32>,
    pub ledger_entries: Vec<LedgerEntry>,
}

pub struct RuleEngine {
    rule_version: u64,
    applied: HashMap<u32, AppliedRuleKey>,
}

impl Default for RuleEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl RuleEngine {
    pub fn new() -> Self {
        Self {
            rule_version: 1,
            applied: HashMap::new(),
        }
    }

    pub fn bump_version(&mut self) {
        self.rule_version = self.rule_version.saturating_add(1);
    }

    pub fn evaluate_and_apply(
        &mut self,
        snapshot: &TelemetrySnapshot,
        config: &ArbiterConfig,
        topology: &HardwareTopology,
        jobs: &mut JobCapManager,
        ledger: &mut DecisionLedger,
    ) -> RuleEvaluationOutput {
        let mut matched_rules = HashMap::new();
        let mut probalance_excluded = HashSet::new();
        let mut smart_trim_excluded = HashSet::new();
        let mut ledger_entries = Vec::new();

        let alive: HashSet<u32> = snapshot.processes.iter().map(|p| p.pid).collect();
        self.applied.retain(|pid, _| alive.contains(pid));

        let enabled_rules: Vec<&ProcessRule> = config.rules.iter().filter(|r| r.enabled).collect();
        if enabled_rules.is_empty() {
            self.applied.clear();
            return RuleEvaluationOutput {
                matched_rules,
                probalance_excluded,
                smart_trim_excluded,
                ledger_entries,
            };
        }

        for proc_entry in &snapshot.processes {
            if proc_entry.is_protected || proc_entry.pid <= 4 {
                continue;
            }

            let Some(rule) = enabled_rules
                .iter()
                .find(|r| matches_pattern(&proc_entry.name, &r.process_pattern))
            else {
                self.applied.remove(&proc_entry.pid);
                continue;
            };

            let pid = proc_entry.pid;
            let is_fg = proc_entry.is_foreground || pid == snapshot.foreground_pid;
            matched_rules.insert(pid, rule.id.clone());

            if rule.exclude_probalance {
                probalance_excluded.insert(pid);
            }
            if rule.exclude_smart_trim {
                smart_trim_excluded.insert(pid);
            }

            let desired_key = AppliedRuleKey {
                rule_id: rule.id.clone(),
                rule_version: self.rule_version,
                is_foreground: is_fg,
            };

            if let Some(prev) = self.applied.get(&pid) {
                if prev == &desired_key {
                    continue;
                }

                // If only foreground state flipped for the same rule version, only toggle backgroundOnly EcoQoS.
                if prev.rule_id == desired_key.rule_id
                    && prev.rule_version == desired_key.rule_version
                {
                    if rule.eco_qos.as_deref() == Some("backgroundOnly") {
                        let eco_mode = if is_fg { "off" } else { "on" };
                        match set_eco_qos(pid, &proc_entry.name, eco_mode) {
                            Ok(msg) => {
                                ledger_entries.push(ledger.push(
                                    "Rule",
                                    if is_fg {
                                        "Auto-Background EcoQoS Lifted (Focus)"
                                    } else {
                                        "Auto-Background EcoQoS Enabled"
                                    },
                                    &proc_entry.name,
                                    Some(pid),
                                    &format!("Rule '{}' foreground transition", rule.process_pattern),
                                    "SetProcessInformation(ProcessPowerThrottling)",
                                    true,
                                    &msg,
                                    Some(UndoAction::RestoreProcess {
                                        pid,
                                        name: proc_entry.name.clone(),
                                        priority: None,
                                        eco_qos: Some(if is_fg { "on" } else { "off" }.to_string()),
                                        io_priority: None,
                                        memory_priority: None,
                                        cpu_cap: None,
                                        reset_cpu_sets: false,
                                    }),
                                ));
                            }
                            Err(err) => {
                                ledger_entries.push(ledger.push(
                                    "Rule",
                                    "Auto-Background EcoQoS Failed",
                                    &proc_entry.name,
                                    Some(pid),
                                    &format!("Rule '{}' foreground transition", rule.process_pattern),
                                    "SetProcessInformation(ProcessPowerThrottling)",
                                    false,
                                    &err,
                                    None,
                                ));
                            }
                        }
                    }
                    self.applied.insert(pid, desired_key);
                    continue;
                }
            }

            // Full rule application for this PID / rule version.
            let has_controls = rule.priority.is_some()
                || rule.eco_qos.is_some()
                || rule.io_priority.is_some()
                || rule.memory_priority.is_some()
                || rule.cpu_set_preset.is_some()
                || rule.cpu_cap_pct.is_some();

            if has_controls {
                let saved = capture_process_state(pid);
                let prev_cap = jobs.get_cap(pid);

                let mut apis = Vec::new();
                let mut details = Vec::new();
                let mut any_ok = false;

                let mut undo_prio = None;
                let mut undo_eco = None;
                let mut undo_io = None;
                let mut undo_mem = None;
                let mut undo_cap = None;
                let mut undo_cpu_sets = false;

                if let Some(ref prio) = rule.priority {
                    match set_priority(pid, &proc_entry.name, prio) {
                        Ok(msg) => {
                            any_ok = true;
                            apis.push("SetPriorityClass");
                            details.push(msg);
                            undo_prio = Some(saved.priority.clone().unwrap_or_else(|| "Normal".into()));
                        }
                        Err(e) => details.push(e),
                    }
                }

                if let Some(ref eco) = rule.eco_qos {
                    let effective_mode = match eco.as_str() {
                        "on" => "on",
                        "off" => "off",
                        "backgroundOnly" => {
                            if is_fg {
                                "off"
                            } else {
                                "on"
                            }
                        }
                        _ => "auto",
                    };
                    match set_eco_qos(pid, &proc_entry.name, effective_mode) {
                        Ok(msg) => {
                            any_ok = true;
                            apis.push("SetProcessInformation(ProcessPowerThrottling)");
                            details.push(msg);
                            undo_eco = Some(match saved.eco_qos {
                                Some(true) => "on".into(),
                                Some(false) => "off".into(),
                                None => "auto".into(),
                            });
                        }
                        Err(e) => details.push(e),
                    }
                }

                if let Some(ref io_prio) = rule.io_priority {
                    match set_io_priority(pid, &proc_entry.name, io_prio) {
                        Ok(msg) => {
                            any_ok = true;
                            apis.push("NtSetInformationProcess(ProcessIoPriority)");
                            details.push(msg);
                            undo_io = Some(saved.io_priority.clone().unwrap_or_else(|| "Normal".into()));
                        }
                        Err(e) => details.push(e),
                    }
                }

                if let Some(mem_prio) = rule.memory_priority {
                    match set_memory_priority(pid, &proc_entry.name, mem_prio) {
                        Ok(msg) => {
                            any_ok = true;
                            apis.push("SetProcessInformation(ProcessMemoryPriority)");
                            details.push(msg);
                            undo_mem = Some(saved.memory_priority.unwrap_or(5));
                        }
                        Err(e) => details.push(e),
                    }
                }

                if let Some(ref preset) = rule.cpu_set_preset {
                    let ids = if preset == "custom" {
                        rule.custom_cpu_set_ids.clone().unwrap_or_default()
                    } else {
                        resolve_cpu_set_preset(topology, preset)
                    };
                    if !ids.is_empty() {
                        match set_cpu_sets(pid, &proc_entry.name, &ids) {
                            Ok(msg) => {
                                any_ok = true;
                                apis.push("SetProcessDefaultCpuSets");
                                details.push(msg);
                                undo_cpu_sets = true;
                            }
                            Err(e) => details.push(e),
                        }
                    }
                }

                if let Some(cap_pct) = rule.cpu_cap_pct {
                    if (1..=100).contains(&cap_pct) {
                        match jobs.set_cpu_cap(pid, &proc_entry.name, cap_pct) {
                            Ok(msg) => {
                                any_ok = true;
                                apis.push("SetInformationJobObject(CpuRateControl)");
                                details.push(msg);
                                undo_cap = Some(prev_cap);
                            }
                            Err(e) => details.push(e),
                        }
                    }
                }

                let undo = if any_ok {
                    Some(UndoAction::RestoreProcess {
                        pid,
                        name: proc_entry.name.clone(),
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

                ledger_entries.push(ledger.push(
                    "Rule",
                    &format!("Applied Rule ({})", rule.process_pattern),
                    &proc_entry.name,
                    Some(pid),
                    if rule.notes.is_empty() {
                        "Matched persistent process rule"
                    } else {
                        &rule.notes
                    },
                    &apis.join(" + "),
                    any_ok,
                    &details.join("; "),
                    undo,
                ));
            }

            self.applied.insert(pid, desired_key);
        }

        RuleEvaluationOutput {
            matched_rules,
            probalance_excluded,
            smart_trim_excluded,
            ledger_entries,
        }
    }
}
