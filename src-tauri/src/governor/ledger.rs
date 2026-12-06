use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::sys::types::LedgerEntry;

pub const MAX_LEDGER_ENTRIES: usize = 500;

pub fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

#[derive(Debug, Clone, PartialEq)]
pub enum UndoAction {
    ReleaseScheduling { pid: u32 },
    RestoreProcess {
        pid: u32,
        name: String,
        priority: Option<String>,
        eco_qos: Option<String>,
        io_priority: Option<String>,
        memory_priority: Option<u8>,
        /// `None` = do not change cap; `Some(None)` = clear cap; `Some(Some(pct))` = restore cap.
        cpu_cap: Option<Option<u8>>,
        reset_cpu_sets: bool,
    },
    RestoreNetwork(crate::sys::network::NetworkUndo),
    RestorePowerOverlay {
        previous_overlay: String,
    },
    RestorePowerScheme {
        previous_guid: String,
    },
    RestoreEpp {
        previous_value: u32,
        on_ac: bool,
    },
    RestoreKeepAwake {
        previous_enabled: bool,
    },
    RestoreDisableLastAccess {
        previous_value: u32,
    },
    RestoreDnsDhcp,
    RestoreNicEee {
        previous_enabled: bool,
    },
    RestoreNicInterruptMod {
        previous_enabled: bool,
    },
    RestoreNicProperty {
        interface_index: u32,
        keyword: String,
        previous_value: String,
    },
    RemoveQosPolicy {
        name: String,
    },
    RestoreGpuPref {
        exe_path: String,
        previous: Option<u8>,
    },
    RestoreStartupItem {
        id: String,
        previous_enabled: bool,
    },
}

struct LedgerRecord {
    entry: LedgerEntry,
    undo: Option<UndoAction>,
}

pub struct DecisionLedger {
    next_id: u64,
    records: VecDeque<LedgerRecord>,
}

impl Default for DecisionLedger {
    fn default() -> Self {
        Self::new()
    }
}

impl DecisionLedger {
    pub fn new() -> Self {
        Self {
            next_id: 1,
            records: VecDeque::with_capacity(MAX_LEDGER_ENTRIES),
        }
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push(
        &mut self,
        subsystem: &str,
        action: &str,
        target_name: &str,
        target_pid: Option<u32>,
        reason: &str,
        api_call: &str,
        success: bool,
        detail: &str,
        undo: Option<UndoAction>,
    ) -> LedgerEntry {
        let id = self.next_id;
        self.next_id = self.next_id.saturating_add(1);

        let effective_undo = if success { undo } else { None };
        let entry = LedgerEntry {
            id,
            timestamp_ms: now_ms(),
            subsystem: subsystem.to_string(),
            action: action.to_string(),
            target_name: target_name.to_string(),
            target_pid,
            reason: reason.to_string(),
            api_call: api_call.to_string(),
            success,
            detail: detail.to_string(),
            undoable: effective_undo.is_some(),
        };

        if self.records.len() >= MAX_LEDGER_ENTRIES {
            self.records.pop_front();
        }
        self.records.push_back(LedgerRecord {
            entry: entry.clone(),
            undo: effective_undo,
        });
        entry
    }

    pub fn list(&self, limit: Option<usize>) -> Vec<LedgerEntry> {
        let iter = self.records.iter().rev().map(|r| r.entry.clone());
        match limit {
            Some(n) => iter.take(n).collect(),
            None => iter.collect(),
        }
    }

    pub fn take_undo(&mut self, id: u64) -> Result<(LedgerEntry, UndoAction), String> {
        let record = self
            .records
            .iter_mut()
            .find(|r| r.entry.id == id)
            .ok_or_else(|| format!("Ledger entry #{id} not found"))?;

        let undo = record
            .undo
            .take()
            .ok_or_else(|| format!("Ledger entry #{id} is not undoable or was already undone"))?;

        record.entry.undoable = false;
        Ok((record.entry.clone(), undo))
    }

    pub fn retry_undo(&mut self, id: u64, undo: UndoAction) {
        if let Some(record) = self.records.iter_mut().find(|r| r.entry.id == id) {
            record.entry.undoable = true;
            record.undo = Some(undo);
        }
    }

    pub fn expire_undo(&mut self, id: u64) {
        if let Some(record) = self.records.iter_mut().find(|r| r.entry.id == id) {
            record.undo = None;
            record.entry.undoable = false;
        }
    }

    pub fn clear(&mut self) {
        self.records.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ring_buffer_caps_at_500_and_returns_newest_first() {
        let mut ledger = DecisionLedger::new();
        for i in 0..520 {
            ledger.push(
                "ProBalance",
                "Restrained",
                &format!("proc_{i}.exe"),
                Some(i as u32),
                "high cpu",
                "SetPriorityClass",
                true,
                "ok",
                None,
            );
        }

        let all = ledger.list(None);
        assert_eq!(all.len(), MAX_LEDGER_ENTRIES);
        assert_eq!(all[0].id, 520);
        assert_eq!(all[MAX_LEDGER_ENTRIES - 1].id, 21);

        let top5 = ledger.list(Some(5));
        assert_eq!(top5.len(), 5);
        assert_eq!(top5[0].id, 520);
        assert_eq!(top5[4].id, 516);
    }

    #[test]
    fn undo_consumes_action_once_and_clears_monotonic_ids() {
        let mut ledger = DecisionLedger::new();
        let e = ledger.push(
            "Manual",
            "Set Priority",
            "chrome.exe",
            Some(4242),
            "User request",
            "SetPriorityClass",
            true,
            "BelowNormal",
            Some(UndoAction::RestoreProcess {
                pid: 4242,
                name: "chrome.exe".into(),
                priority: Some("Normal".into()),
                eco_qos: None,
                io_priority: None,
                memory_priority: None,
                cpu_cap: None,
                reset_cpu_sets: false,
            }),
        );
        assert!(e.undoable);

        let (orig, undo) = ledger.take_undo(e.id).expect("undo should exist");
        assert!(!orig.undoable);
        assert!(matches!(undo, UndoAction::RestoreProcess { pid: 4242, .. }));

        // Second undo must fail cleanly
        assert!(ledger.take_undo(e.id).is_err());

        // Clear keeps IDs monotonic
        ledger.clear();
        assert!(ledger.list(None).is_empty());
        let next = ledger.push(
            "Energy",
            "Overlay",
            "System Power",
            None,
            "idle",
            "PowerSetActiveOverlayScheme",
            true,
            "efficiency",
            None,
        );
        assert_eq!(next.id, 2);
    }

    #[test]
    fn v3_undo_variants_roundtrip_and_consume_once() {
        let mut ledger = DecisionLedger::new();
        let variants = vec![
            UndoAction::RestoreDisableLastAccess { previous_value: 2 },
            UndoAction::RestoreDnsDhcp,
            UndoAction::RestoreNicEee {
                previous_enabled: true,
            },
            UndoAction::RestoreNicInterruptMod {
                previous_enabled: false,
            },
            UndoAction::RestoreNicProperty {
                interface_index: 10,
                keyword: "MIMOPowerSaveMode".into(),
                previous_value: "No SMPS".into(),
            },
            UndoAction::RemoveQosPolicy {
                name: "Arbiter_Game".into(),
            },
            UndoAction::RestoreGpuPref {
                exe_path: r"C:\Apps\app.exe".into(),
                previous: Some(1),
            },
            UndoAction::RestoreStartupItem {
                id: "hkcu:Discord".into(),
                previous_enabled: true,
            },
        ];

        for (idx, undo) in variants.into_iter().enumerate() {
            let entry = ledger.push(
                "System",
                &format!("Action {idx}"),
                "Target",
                None,
                "Test v3 undo",
                "TestApi",
                true,
                "ok",
                Some(undo.clone()),
            );
            assert!(entry.undoable);
            let (orig, taken) = ledger.take_undo(entry.id).expect("undo should exist");
            assert!(!orig.undoable);
            assert_eq!(taken, undo);
            assert!(ledger.take_undo(entry.id).is_err());
        }
    }
}
