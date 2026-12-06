//! Reversible per-process scheduling controls: priority class, EcoQoS, I/O priority,
//! memory priority, and soft CPU sets. Every mutator passes the protected-process shield first.

use super::nt::{nt_msg, NtQueryInformationProcess, NtSetInformationProcess, PROCESS_IO_PRIORITY};
use super::safety::guard;
use super::{open_process, win_msg, OwnedHandle};
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::System::Threading::{
    GetPriorityClass, GetProcessInformation, ProcessMemoryPriority, ProcessPowerThrottling, SetPriorityClass,
    SetProcessDefaultCpuSets, SetProcessInformation, ABOVE_NORMAL_PRIORITY_CLASS, BELOW_NORMAL_PRIORITY_CLASS,
    HIGH_PRIORITY_CLASS, IDLE_PRIORITY_CLASS, MEMORY_PRIORITY, MEMORY_PRIORITY_INFORMATION, NORMAL_PRIORITY_CLASS,
    PROCESS_ACCESS_RIGHTS, PROCESS_CREATION_FLAGS, PROCESS_POWER_THROTTLING_CURRENT_VERSION,
    PROCESS_POWER_THROTTLING_EXECUTION_SPEED, PROCESS_POWER_THROTTLING_STATE, PROCESS_QUERY_INFORMATION,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_INFORMATION, PROCESS_SET_LIMITED_INFORMATION,
    REALTIME_PRIORITY_CLASS,
};

/// Bumped after every successful mutation so telemetry refreshes cached attributes immediately.
pub(crate) static ATTR_GENERATION: AtomicU64 = AtomicU64::new(0);

#[derive(Debug, Clone, Default)]
pub struct SavedProcessState {
    pub priority: Option<String>,
    pub eco_qos: Option<bool>,
    pub io_priority: Option<String>,
    pub memory_priority: Option<u8>,
}

// ------------------------------------------------------------------ queries (shared with telemetry)

pub(crate) fn open_for_query(pid: u32) -> Result<OwnedHandle, String> {
    open_process(pid, PROCESS_QUERY_INFORMATION).or_else(|_| open_process(pid, PROCESS_QUERY_LIMITED_INFORMATION))
}

/// Holds the kernel process object for the lifetime of a reversible override, pinning its PID.
pub(crate) struct PinnedProcess(pub OwnedHandle);

// SAFETY: Win32 process handles are usable and closable on any thread.
unsafe impl Send for PinnedProcess {}

impl PinnedProcess {
    pub(crate) fn exited(&self) -> bool {
        let mut status = 0;
        // SAFETY: the pinned handle permits querying and status is writable.
        unsafe { windows::Win32::System::Threading::GetExitCodeProcess(self.0.raw(), &mut status) }
            .is_ok() && status != windows::Win32::Foundation::STILL_ACTIVE.0 as u32
    }

    pub(crate) fn open(pid: u32, name: &str) -> Result<Self, String> {
        use windows::core::PWSTR;
        use windows::Win32::System::Threading::{QueryFullProcessImageNameW, PROCESS_NAME_WIN32};
        guard(pid, name)?;
        let handle = open_for_query(pid)?;
        let mut path = vec![0u16; 32768];
        let mut length = path.len() as u32;
        // SAFETY: the handle allows querying and the size describes the writable UTF-16 buffer.
        unsafe { QueryFullProcessImageNameW(handle.raw(), PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length) }
            .map_err(|e| win_msg(&e))?;
        let image = String::from_utf16_lossy(&path[..length as usize]);
        if !image.rsplit('\\').next().is_some_and(|actual| actual.eq_ignore_ascii_case(name)) {
            return Err("The process identity changed since sampling".into());
        }
        Ok(Self(handle))
    }
}

pub(crate) fn priority_name(class: u32) -> &'static str {
    match PROCESS_CREATION_FLAGS(class) {
        IDLE_PRIORITY_CLASS => "Idle",
        BELOW_NORMAL_PRIORITY_CLASS => "BelowNormal",
        NORMAL_PRIORITY_CLASS => "Normal",
        ABOVE_NORMAL_PRIORITY_CLASS => "AboveNormal",
        HIGH_PRIORITY_CLASS => "High",
        REALTIME_PRIORITY_CLASS => "Realtime",
        _ => "Unknown",
    }
}

const IO_NAMES: [&str; 4] = ["VeryLow", "Low", "Normal", "High"];

pub(crate) fn query_priority(h: &OwnedHandle) -> Option<String> {
    // SAFETY: valid handle.
    let c = unsafe { GetPriorityClass(h.raw()) };
    (c != 0).then(|| priority_name(c).to_string())
}

pub(crate) fn query_eco_qos(h: &OwnedHandle) -> Option<bool> {
    query_eco_mode(h).map(|mode| mode == "on")
}

pub(crate) fn query_eco_mode(h: &OwnedHandle) -> Option<&'static str> {
    let mut st = PROCESS_POWER_THROTTLING_STATE { Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION, ..Default::default() };
    // SAFETY: correctly sized, versioned struct.
    unsafe {
        GetProcessInformation(
            h.raw(),
            ProcessPowerThrottling,
            (&mut st as *mut PROCESS_POWER_THROTTLING_STATE).cast(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .ok()?;
    let bit = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    Some(if st.ControlMask & bit == 0 { "auto" } else if st.StateMask & bit != 0 { "on" } else { "off" })
}

pub(crate) fn query_io_priority(h: &OwnedHandle) -> Option<String> {
    let mut v = 0u32;
    let mut ret = 0u32;
    // SAFETY: 4-byte out buffer.
    let st = unsafe { NtQueryInformationProcess(h.raw(), PROCESS_IO_PRIORITY, (&mut v as *mut u32).cast(), 4, &mut ret) };
    (st >= 0).then(|| IO_NAMES.get(v as usize).copied().unwrap_or("High").to_string())
}

pub(crate) fn query_memory_priority(h: &OwnedHandle) -> Option<u8> {
    let mut mp = MEMORY_PRIORITY_INFORMATION::default();
    // SAFETY: correctly sized struct.
    unsafe {
        GetProcessInformation(
            h.raw(),
            ProcessMemoryPriority,
            (&mut mp as *mut MEMORY_PRIORITY_INFORMATION).cast(),
            std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        )
    }
    .ok()?;
    Some(mp.MemoryPriority.0.min(5) as u8)
}

pub fn capture_process_state(pid: u32) -> SavedProcessState {
    match open_for_query(pid) {
        Ok(h) => SavedProcessState {
            priority: query_priority(&h),
            eco_qos: query_eco_qos(&h),
            io_priority: query_io_priority(&h),
            memory_priority: query_memory_priority(&h),
        },
        Err(_) => SavedProcessState::default(),
    }
}

// ------------------------------------------------------------------ mutators

fn open_for_set(pid: u32, name: &str, access: PROCESS_ACCESS_RIGHTS) -> Result<OwnedHandle, String> {
    guard(pid, name)?;
    open_process(pid, access | PROCESS_QUERY_LIMITED_INFORMATION)
}

fn bump() {
    ATTR_GENERATION.fetch_add(1, Ordering::Relaxed);
}

pub fn set_priority(pid: u32, name: &str, priority: &str) -> Result<String, String> {
    let class = match priority {
        "Idle" => IDLE_PRIORITY_CLASS,
        "BelowNormal" => BELOW_NORMAL_PRIORITY_CLASS,
        "Normal" => NORMAL_PRIORITY_CLASS,
        "AboveNormal" => ABOVE_NORMAL_PRIORITY_CLASS,
        "High" => HIGH_PRIORITY_CLASS,
        "Realtime" => return Err("Refused: Realtime priority starves input/storage threads and is never applied".into()),
        other => return Err(format!("Unknown priority '{other}'")),
    };
    let h = open_for_set(pid, name, PROCESS_SET_INFORMATION)?;
    let before = query_priority(&h).unwrap_or_else(|| "Unknown".into());
    // SAFETY: valid handle with PROCESS_SET_INFORMATION.
    unsafe { SetPriorityClass(h.raw(), class) }.map_err(|e| format!("SetPriorityClass failed: {}", win_msg(&e)))?;
    bump();
    Ok(format!("{name} priority {before} -> {priority}"))
}

pub fn set_eco_qos(pid: u32, name: &str, mode: &str) -> Result<String, String> {
    let bit = PROCESS_POWER_THROTTLING_EXECUTION_SPEED;
    let (control, state) = match mode {
        "on" => (bit, bit),
        "off" => (bit, 0),
        "auto" => (0, 0),
        other => return Err(format!("Unknown EcoQoS mode '{other}' (expected on|off|auto)")),
    };
    let h = open_for_set(pid, name, PROCESS_SET_INFORMATION)?;
    let st = PROCESS_POWER_THROTTLING_STATE {
        Version: PROCESS_POWER_THROTTLING_CURRENT_VERSION,
        ControlMask: control,
        StateMask: state,
    };
    // SAFETY: correctly sized, versioned struct.
    unsafe {
        SetProcessInformation(
            h.raw(),
            ProcessPowerThrottling,
            (&st as *const PROCESS_POWER_THROTTLING_STATE).cast(),
            std::mem::size_of::<PROCESS_POWER_THROTTLING_STATE>() as u32,
        )
    }
    .map_err(|e| format!("SetProcessInformation(ProcessPowerThrottling) failed: {}", win_msg(&e)))?;
    bump();
    Ok(format!("{name} EcoQoS -> {mode}"))
}

pub fn set_io_priority(pid: u32, name: &str, io_prio: &str) -> Result<String, String> {
    let mut v: u32 = match IO_NAMES.iter().position(|n| *n == io_prio) {
        Some(i) => i as u32,
        None => return Err(format!("Unknown I/O priority '{io_prio}'")),
    };
    let h = open_for_set(pid, name, PROCESS_SET_INFORMATION)?;
    let before = query_io_priority(&h).unwrap_or_else(|| "Unknown".into());
    // SAFETY: 4-byte IO_PRIORITY_HINT value.
    let st = unsafe { NtSetInformationProcess(h.raw(), PROCESS_IO_PRIORITY, (&mut v as *mut u32).cast(), 4) };
    if st < 0 {
        return Err(format!("NtSetInformationProcess(ProcessIoPriority) failed: {}", nt_msg(st)));
    }
    bump();
    Ok(format!("{name} I/O priority {before} -> {io_prio}"))
}

pub fn set_memory_priority(pid: u32, name: &str, mem_prio: u8) -> Result<String, String> {
    if !(1..=5).contains(&mem_prio) {
        return Err(format!("Memory priority {mem_prio} out of range 1..=5"));
    }
    let h = open_for_set(pid, name, PROCESS_SET_INFORMATION)?;
    let before = query_memory_priority(&h).unwrap_or(0);
    let mp = MEMORY_PRIORITY_INFORMATION { MemoryPriority: MEMORY_PRIORITY(mem_prio as u32) };
    // SAFETY: correctly sized struct.
    unsafe {
        SetProcessInformation(
            h.raw(),
            ProcessMemoryPriority,
            (&mp as *const MEMORY_PRIORITY_INFORMATION).cast(),
            std::mem::size_of::<MEMORY_PRIORITY_INFORMATION>() as u32,
        )
    }
    .map_err(|e| format!("SetProcessInformation(ProcessMemoryPriority) failed: {}", win_msg(&e)))?;
    bump();
    Ok(format!("{name} memory priority {before} -> {mem_prio}"))
}

/// Soft CPU sets. An empty slice resets the process to the OS default (all cores).
pub fn set_cpu_sets(pid: u32, name: &str, cpu_set_ids: &[u32]) -> Result<String, String> {
    let h = open_for_set(pid, name, PROCESS_SET_LIMITED_INFORMATION)?;
    let ids = (!cpu_set_ids.is_empty()).then_some(cpu_set_ids);
    // SAFETY: valid handle; slice alive for the call.
    let ok = unsafe { SetProcessDefaultCpuSets(h.raw(), ids) };
    if !ok.as_bool() {
        let e = windows::core::Error::from_win32();
        return Err(format!("SetProcessDefaultCpuSets failed: {}", win_msg(&e)));
    }
    bump();
    Ok(match ids {
        Some(v) => format!("{name} soft CPU sets -> {v:?}"),
        None => format!("{name} CPU sets reset to OS default"),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::process::CommandExt;

    fn spawn_child() -> std::process::Child {
        // A real, short-lived, user-owned process to exercise mutators against.
        std::process::Command::new("cmd.exe")
            .creation_flags(NORMAL_PRIORITY_CLASS.0)
            .args(["/C", "ping -n 30 127.0.0.1 >NUL"])
            .spawn()
            .expect("spawn cmd.exe")
    }

    #[test]
    fn refuses_protected_and_realtime() {
        assert!(set_priority(4, "System", "Normal").is_err());
        assert!(set_priority(1234, "lsass.exe", "Idle").is_err());
        assert!(set_eco_qos(1234, "dwm.exe", "on").is_err());
        assert!(set_priority(999_999, "notepad.exe", "Realtime").unwrap_err().contains("Realtime"));
    }

    #[test]
    fn mutates_and_restores_child_process() {
        let mut child = spawn_child();
        let pid = child.id();
        let before = capture_process_state(pid);
        assert_eq!(before.priority.as_deref(), Some("Normal"));
        set_priority(pid, "cmd.exe", "BelowNormal").unwrap();
        set_eco_qos(pid, "cmd.exe", "on").unwrap();
        set_io_priority(pid, "cmd.exe", "Low").unwrap();
        set_memory_priority(pid, "cmd.exe", 2).unwrap();
        let after = capture_process_state(pid);
        assert_eq!(after.priority.as_deref(), Some("BelowNormal"));
        assert_eq!(after.eco_qos, Some(true));
        assert_eq!(after.io_priority.as_deref(), Some("Low"));
        assert_eq!(after.memory_priority, Some(2));
        let topo = crate::sys::topology::discover_topology();
        if let Some(first) = topo.cores.first() {
            set_cpu_sets(pid, "cmd.exe", &[first.cpu_set_id]).unwrap();
        }
        set_cpu_sets(pid, "cmd.exe", &[]).unwrap();
        set_priority(pid, "cmd.exe", "Normal").unwrap();
        set_eco_qos(pid, "cmd.exe", "auto").unwrap();
        assert_eq!(capture_process_state(pid).eco_qos, Some(false));
        let _ = child.kill();
        let _ = child.wait();
    }
}
