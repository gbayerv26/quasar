//! Kernel Job Object CPU rate caps (`JOBOBJECT_CPU_RATE_CONTROL_INFORMATION`).
//!
//! Each capped process is placed in an owned Job Object whose CPU rate cap is explicitly
//! disabled before closing the handle (on clear, prune, or Drop) so processes are never
//! left permanently throttled when a cap is cleared or Arbiter exits.

use super::safety::guard;
use super::{open_process, win_msg};
use std::collections::{HashMap, HashSet};
use std::ffi::c_void;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, HANDLE};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectCpuRateControlInformation, SetInformationJobObject,
    JOBOBJECT_CPU_RATE_CONTROL_INFORMATION, JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0, JOB_OBJECT_CPU_RATE_CONTROL,
    JOB_OBJECT_CPU_RATE_CONTROL_ENABLE, JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
};
use windows::Win32::System::Threading::{PROCESS_SET_QUOTA, PROCESS_TERMINATE};

/// `Send`-safe RAII owner of a Win32 Job Object handle (`isize` raw handle).
struct SendJobHandle(isize);

impl SendJobHandle {
    #[inline]
    fn raw(&self) -> HANDLE {
        HANDLE(self.0 as *mut c_void)
    }

    fn set_rate(&self, pct: Option<u8>) -> Result<(), String> {
        let info = match pct {
            Some(p) => JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
                ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL_ENABLE | JOB_OBJECT_CPU_RATE_CONTROL_HARD_CAP,
                Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 { CpuRate: (p as u32) * 100 },
            },
            None => JOBOBJECT_CPU_RATE_CONTROL_INFORMATION {
                ControlFlags: JOB_OBJECT_CPU_RATE_CONTROL(0),
                Anonymous: JOBOBJECT_CPU_RATE_CONTROL_INFORMATION_0 { CpuRate: 0 },
            },
        };
        // SAFETY: valid owned job handle and properly sized struct.
        unsafe {
            SetInformationJobObject(
                self.raw(),
                JobObjectCpuRateControlInformation,
                (&info as *const JOBOBJECT_CPU_RATE_CONTROL_INFORMATION).cast(),
                std::mem::size_of::<JOBOBJECT_CPU_RATE_CONTROL_INFORMATION>() as u32,
            )
        }
        .map_err(|e| format!("SetInformationJobObject(CpuRateControl) failed: {}", win_msg(&e)))
    }
}

impl Drop for SendJobHandle {
    fn drop(&mut self) {
        if self.0 != 0 && self.0 != -1 {
            // Clear rate control before closing so the kernel does not keep enforcing the cap.
            let _ = self.set_rate(None);
            // SAFETY: we exclusively own this handle.
            unsafe {
                let _ = CloseHandle(self.raw());
            }
        }
    }
}

struct JobEntry {
    job: SendJobHandle,
    cap_pct: Option<u8>,
}

/// Manages per-PID Job Object hard CPU rate caps. Safe to send across threads.
pub struct JobCapManager {
    jobs: HashMap<u32, JobEntry>,
}

impl Default for JobCapManager {
    fn default() -> Self {
        Self::new()
    }
}

impl JobCapManager {
    pub fn new() -> Self {
        Self { jobs: HashMap::new() }
    }

    /// Enforce a `1..=100`% hard CPU rate cap via a kernel Job Object, or clear it when `pct == 0`.
    pub fn set_cpu_cap(&mut self, pid: u32, name: &str, pct: u8) -> Result<String, String> {
        guard(pid, name)?;
        if pct == 0 {
            let cleared = self.clear_cpu_cap(pid);
            return Ok(if cleared {
                format!("{name} CPU rate cap cleared")
            } else {
                format!("{name} had no active CPU rate cap")
            });
        }
        if pct > 100 {
            return Err(format!("CPU cap {pct}% out of range (1..=100, or 0 to clear)"));
        }

        // Reuse the existing job for this PID to avoid unnecessary nested jobs.
        if let Some(entry) = self.jobs.get_mut(&pid) {
            entry.job.set_rate(Some(pct))?;
            entry.cap_pct = Some(pct);
            return Ok(format!("{name} CPU hard cap updated -> {pct}%"));
        }

        // AssignProcessToJobObject requires PROCESS_SET_QUOTA | PROCESS_TERMINATE on the target.
        let proc_h = open_process(pid, PROCESS_SET_QUOTA | PROCESS_TERMINATE)?;
        // SAFETY: anonymous job object, immediately wrapped in RAII SendJobHandle.
        let raw_job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
            .map_err(|e| format!("CreateJobObjectW failed: {}", win_msg(&e)))?;
        let job = SendJobHandle(raw_job.0 as isize);

        // Configure rate control before assignment so it takes effect atomically.
        job.set_rate(Some(pct))?;
        // SAFETY: both handles are valid and owned.
        unsafe { AssignProcessToJobObject(job.raw(), proc_h.raw()) }
            .map_err(|e| format!("AssignProcessToJobObject(PID {pid}) failed: {}", win_msg(&e)))?;

        self.jobs.insert(pid, JobEntry { job, cap_pct: Some(pct) });
        Ok(format!("{name} CPU hard cap -> {pct}%"))
    }

    /// Disable an active CPU rate cap for `pid`. Returns `true` if a cap was active.
    pub fn clear_cpu_cap(&mut self, pid: u32) -> bool {
        if let Some(entry) = self.jobs.get_mut(&pid) {
            let had = entry.cap_pct.take().is_some();
            if had {
                let _ = entry.job.set_rate(None);
            }
            had
        } else {
            false
        }
    }

    pub fn get_cap(&self, pid: u32) -> Option<u8> {
        self.jobs.get(&pid).and_then(|e| e.cap_pct)
    }

    /// Drop Job Object handles for processes that have exited.
    pub fn prune_dead(&mut self, alive: &HashSet<u32>) {
        self.jobs.retain(|pid, _| alive.contains(pid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn job_cap_manager_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<JobCapManager>();
    }

    #[test]
    fn refuses_protected_and_caps_child_process() {
        let mut mgr = JobCapManager::new();
        assert!(mgr.set_cpu_cap(4, "System", 50).is_err());
        assert!(mgr.set_cpu_cap(1234, "dwm.exe", 50).is_err());

        let mut child = std::process::Command::new("cmd.exe")
            .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
            .spawn()
            .expect("spawn cmd.exe");
        let pid = child.id();

        mgr.set_cpu_cap(pid, "cmd.exe", 25).unwrap();
        assert_eq!(mgr.get_cap(pid), Some(25));
        mgr.set_cpu_cap(pid, "cmd.exe", 60).unwrap();
        assert_eq!(mgr.get_cap(pid), Some(60));
        assert!(mgr.clear_cpu_cap(pid));
        assert_eq!(mgr.get_cap(pid), None);
        assert!(!mgr.clear_cpu_cap(pid));

        // Re-cap reuses the same job cleanly, then prune removes exited PIDs.
        mgr.set_cpu_cap(pid, "cmd.exe", 40).unwrap();
        assert_eq!(mgr.get_cap(pid), Some(40));
        mgr.prune_dead(&HashSet::new());
        assert_eq!(mgr.get_cap(pid), None);

        let _ = child.kill();
        let _ = child.wait();
    }
}
