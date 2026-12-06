//! Memory telemetry (including 8-bucket Standby List), guarded working-set trim, and Standby purge.

use super::nt::{
    nt_msg, query_system_struct, NtSetSystemInformation, SystemMemoryListInformation,
    MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST, MEMORY_PURGE_STANDBY_LIST, SYSTEM_MEMORY_LIST_INFORMATION,
};
use super::privileges::enable_privilege;
use super::safety::guard;
use super::types::MemoryTelemetry;
use super::{open_process, win_msg, MB};
use windows::Win32::System::Memory::{SetProcessWorkingSetSizeEx, SETPROCESSWORKINGSETSIZEEX_FLAGS};
use windows::Win32::System::ProcessStatus::{
    K32EmptyWorkingSet, K32GetPerformanceInfo, K32GetProcessMemoryInfo, PERFORMANCE_INFORMATION,
    PROCESS_MEMORY_COUNTERS,
};
use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows::Win32::System::Threading::{
    PROCESS_QUERY_INFORMATION, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
};

#[inline]
fn pages_to_mb(pages: usize, page_size: u64) -> u64 {
    ((pages as u128 * page_size as u128) / (1024 * 1024)) as u64
}

pub fn query_memory_telemetry() -> MemoryTelemetry {
    let mut ms = MEMORYSTATUSEX { dwLength: std::mem::size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    let mut out = MemoryTelemetry::default();

    // SAFETY: dwLength initialized to size_of::<MEMORYSTATUSEX>().
    if unsafe { GlobalMemoryStatusEx(&mut ms) }.is_ok() {
        out.total_mb = ms.ullTotalPhys / (1024 * 1024);
        out.available_mb = ms.ullAvailPhys / (1024 * 1024);
        out.used_mb = out.total_mb.saturating_sub(out.available_mb);
        out.load_pct = ms.dwMemoryLoad.min(100);
    }

    let mut pi = PERFORMANCE_INFORMATION { cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32, ..Default::default() };
    let mut page_size = 4096u64;
    // SAFETY: cb initialized to size_of::<PERFORMANCE_INFORMATION>().
    if unsafe { K32GetPerformanceInfo(&mut pi, pi.cb) }.as_bool() {
        page_size = (pi.PageSize as u64).max(4096);
        out.commit_used_mb = pages_to_mb(pi.CommitTotal, page_size);
        out.commit_limit_mb = pages_to_mb(pi.CommitLimit, page_size);
        out.kernel_paged_mb = pages_to_mb(pi.KernelPaged, page_size);
        out.kernel_nonpaged_mb = pages_to_mb(pi.KernelNonpaged, page_size);
        out.cached_standby_mb = pages_to_mb(pi.SystemCache, page_size);
    }

    // 8-bucket Windows Standby List breakdown (requires SeProfileSingleProcessPrivilege when elevated).
    if let Ok(ml) = query_system_struct::<SystemMemoryListInformation>(SYSTEM_MEMORY_LIST_INFORMATION) {
        let mut standby_pages = 0usize;
        for (i, &pages) in ml.page_count_by_priority.iter().enumerate() {
            out.standby_by_priority_mb[i] = pages_to_mb(pages, page_size);
            standby_pages = standby_pages.saturating_add(pages);
        }
        out.cached_standby_mb = pages_to_mb(standby_pages, page_size);
        out.modified_mb = pages_to_mb(
            ml.modified_page_count.saturating_add(ml.modified_no_write_page_count),
            page_size,
        );
        out.free_zero_mb = pages_to_mb(ml.free_page_count.saturating_add(ml.zero_page_count), page_size);
        out.standby_breakdown_available = true;
    } else {
        out.free_zero_mb = out.available_mb.saturating_sub(out.cached_standby_mb);
    }

    out
}

fn read_working_set_mb(h: &super::OwnedHandle) -> Option<f64> {
    let mut pmc = PROCESS_MEMORY_COUNTERS { cb: std::mem::size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: valid handle and initialized cb.
    unsafe { K32GetProcessMemoryInfo(h.raw(), &mut pmc, pmc.cb) }
        .as_bool()
        .then_some(pmc.WorkingSetSize as f64 / MB)
}

/// Trim cold pages from a single non-protected process working set.
pub fn trim_process_working_set(pid: u32, name: &str) -> Result<String, String> {
    guard(pid, name)?;
    let h = open_process(pid, PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION)
        .or_else(|_| open_process(pid, PROCESS_SET_QUOTA | PROCESS_QUERY_INFORMATION))?;

    let before = read_working_set_mb(&h);
    // SAFETY: valid handle with PROCESS_SET_QUOTA.
    let ok = unsafe { K32EmptyWorkingSet(h.raw()) }.as_bool();
    if !ok {
        // Fallback to SetProcessWorkingSetSizeEx(-1, -1) which invokes the same kernel trim path.
        // SAFETY: valid handle with PROCESS_SET_QUOTA.
        unsafe { SetProcessWorkingSetSizeEx(h.raw(), usize::MAX, usize::MAX, SETPROCESSWORKINGSETSIZEEX_FLAGS(0)) }
            .map_err(|e| format!("Working-set trim failed for {name}: {}", win_msg(&e)))?;
    }
    let after = read_working_set_mb(&h);
    Ok(match (before, after) {
        (Some(b), Some(a)) => format!(
            "Trimmed {name} working set ({b:.1} MB -> {a:.1} MB, freed {:.1} MB)",
            (b - a).max(0.0)
        ),
        _ => format!("Trimmed {name} working set"),
    })
}

/// Purge the Windows Standby List. Prefer `low_priority_only = true` (priorities 0-2) to preserve warm cache.
/// Requires `SeProfileSingleProcessPrivilege` (elevated).
pub fn purge_standby_list(low_priority_only: bool) -> Result<String, String> {
    let _ = enable_privilege("SeProfileSingleProcessPrivilege");
    let mut cmd = if low_priority_only {
        MEMORY_PURGE_LOW_PRIORITY_STANDBY_LIST
    } else {
        MEMORY_PURGE_STANDBY_LIST
    };
    let label = if low_priority_only {
        "Low-Priority Standby List (P0-P2)"
    } else {
        "Full Standby List"
    };
    // SAFETY: 4-byte SYSTEM_MEMORY_LIST_COMMAND.
    let st = unsafe {
        NtSetSystemInformation(
            SYSTEM_MEMORY_LIST_INFORMATION,
            (&mut cmd as *mut i32).cast(),
            std::mem::size_of::<i32>() as u32,
        )
    };
    if st >= 0 {
        Ok(format!("Purged {label}"))
    } else {
        Err(format!("Failed to purge {label}: {}", nt_msg(st)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn live_memory_query() {
        let m = query_memory_telemetry();
        assert!(m.total_mb > 512, "expected >512 MB RAM, got {}", m.total_mb);
        assert!(m.used_mb <= m.total_mb);
        assert!(m.available_mb <= m.total_mb);
        assert!(m.load_pct <= 100);
        assert!(m.commit_limit_mb >= m.commit_used_mb);
        println!(
            "RAM: {}/{} MB ({}%), standby={} MB (breakdown={})",
            m.used_mb, m.total_mb, m.load_pct, m.cached_standby_mb, m.standby_breakdown_available
        );
    }

    #[test]
    fn trim_refuses_protected() {
        assert!(trim_process_working_set(4, "System").is_err());
        assert!(trim_process_working_set(1234, "lsass.exe").is_err());
    }
}
