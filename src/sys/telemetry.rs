//! Low-overhead single-syscall Windows 11 telemetry collector.
//!
//! Uses `NtQuerySystemInformation(5)` for all processes, `(8)` for per-core CPU/DPC times,
//! `CallNtPowerInformation(ProcessorInformation)` for per-core clocks, and a TTL + generation
//! cache for per-process Priority / EcoQoS / I/O / Memory Priority attributes.

use super::memory::query_memory_telemetry;
use super::nt::{
    query_system_info, AlignedBuf, NtQuerySystemInformation, SystemProcessInformation,
    SystemProcessorPerformanceInformation, SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION, SYSTEM_PROCESS_INFORMATION,
};
use super::power::query_power_telemetry;
use super::process_ctl::{
    open_for_query, query_eco_qos, query_io_priority, query_memory_priority, query_priority, ATTR_GENERATION,
};
use super::safety::is_protected_process;
use super::storage::{live_counters_available, query_storage_live};
use super::types::{
    CoreTelemetry, HardwareTopology, NetworkTelemetry, ProcessEntry, TelemetrySnapshot,
};
use super::{now_ms, MB};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use windows::Win32::System::Power::{CallNtPowerInformation, ProcessorInformation, PROCESSOR_POWER_INFORMATION};
use windows::Win32::System::SystemInformation::GetTickCount;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

struct PrevProc {
    create_time: i64,
    cpu_100ns: u64,
    faults: u32,
    read_bytes: u64,
    write_bytes: u64,
    // Last computed rates (reused if sample() is called again within <50 ms).
    cpu_pct: f32,
    faults_s: f64,
    io_read_kb_s: f64,
    io_write_kb_s: f64,
}

struct CachedAttrs {
    create_time: i64,
    priority: String,
    eco_qos: bool,
    io_priority: String,
    memory_priority: u8,
    refreshed_at: Instant,
    attr_gen: u64,
}

/// Stateful, `Send`-safe live telemetry sampler.
pub struct TelemetryCollector {
    network: super::network::NetworkCollector,
    gpu: super::gpu::GpuCollector,
    game_detector: super::game_detect::GameDetector,
    proc_buf: AlignedBuf,
    core_buf: Vec<SystemProcessorPerformanceInformation>,
    mhz_buf: Vec<PROCESSOR_POWER_INFORMATION>,
    prev_cores: Vec<SystemProcessorPerformanceInformation>,
    prev_core_rates: Vec<(f32, f32, f32, u32)>,
    prev_procs: HashMap<u32, PrevProc>,
    attrs: HashMap<u32, CachedAttrs>,
    last_sample: Option<Instant>,
}

fn base_priority_fallback(base: i32) -> &'static str {
    match base {
        4 => "Idle",
        6 => "BelowNormal",
        8 => "Normal",
        10 => "AboveNormal",
        13 => "High",
        24 => "Realtime",
        _ => "Unknown",
    }
}

fn foreground_pid() -> u32 {
    // SAFETY: plain Win32 query.
    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.0.is_null() {
        return 0;
    }
    let mut pid = 0u32;
    // SAFETY: valid hwnd and out-pointer.
    unsafe {
        let _ = GetWindowThreadProcessId(hwnd, Some(&mut pid));
    }
    pid
}

fn idle_seconds() -> u64 {
    let mut lii = LASTINPUTINFO { cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: cbSize initialized.
    if unsafe { GetLastInputInfo(&mut lii) }.as_bool() {
        // Both dwTime and GetTickCount() are 32-bit ms; wrapping_sub handles the 49.7-day wrap.
        let now = unsafe { GetTickCount() };
        now.wrapping_sub(lii.dwTime) as u64 / 1000
    } else {
        0
    }
}

/// Query `SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION` (class 8) with an exact-sized buffer.
fn query_core_perf(buf: &mut Vec<SystemProcessorPerformanceInformation>, n_cores: usize) -> Vec<SystemProcessorPerformanceInformation> {
    let want = n_cores.max(1);
    if buf.len() < want {
        buf.resize(want, SystemProcessorPerformanceInformation::default());
    }
    let rec_sz = std::mem::size_of::<SystemProcessorPerformanceInformation>();
    let byte_len = (buf.len() * rec_sz) as u32;
    let mut ret = 0u32;
    // SAFETY: `buf` is validly allocated for `byte_len` bytes.
    let st = unsafe {
        NtQuerySystemInformation(
            SYSTEM_PROCESSOR_PERFORMANCE_INFORMATION,
            buf.as_mut_ptr().cast(),
            byte_len,
            &mut ret,
        )
    };
    if st < 0 {
        return Vec::new();
    }
    let count = (ret as usize / rec_sz).min(buf.len());
    buf[..count].to_vec()
}

struct RawProc {
    pid: u32,
    parent_pid: u32,
    name: String,
    create_time: i64,
    cpu_100ns: u64,
    working_set_bytes: usize,
    private_bytes: usize,
    faults: u32,
    read_bytes: u64,
    write_bytes: u64,
    threads: u32,
    handles: u32,
    base_priority: i32,
}

fn query_raw_procs(buf: &mut AlignedBuf) -> Vec<RawProc> {
    let Ok(valid_len) = query_system_info(SYSTEM_PROCESS_INFORMATION, buf) else {
        return Vec::new();
    };
    let bytes = buf.bytes();
    let limit = valid_len.min(bytes.len());
    let base_addr = bytes.as_ptr() as usize;
    let end_addr = base_addr + limit;
    let rec_sz = std::mem::size_of::<SystemProcessInformation>();

    let mut out = Vec::with_capacity(256);
    let mut off = 0usize;
    while off + rec_sz <= limit {
        // SAFETY: `off + rec_sz <= limit`; kernel guarantees 8-byte aligned next_entry_offset.
        let p = unsafe { &*(bytes.as_ptr().add(off) as *const SystemProcessInformation) };
        let pid = p.unique_process_id as u32;

        // Exclude PID 0 (System Idle Process) so idle CPU does not pollute process tables/governors.
        if pid != 0 {
            let name = if p.image_name.length > 0 && !p.image_name.buffer.is_null() {
                let ptr_addr = p.image_name.buffer as usize;
                let byte_len = p.image_name.length as usize;
                // Bounds-check that the kernel's inline UnicodeString buffer lies inside our slice.
                if ptr_addr >= base_addr && ptr_addr + byte_len <= end_addr && ptr_addr.is_multiple_of(2) {
                    // SAFETY: pointer is aligned and verified to lie within `bytes[..limit]`.
                    let slice = unsafe { std::slice::from_raw_parts(p.image_name.buffer, byte_len / 2) };
                    String::from_utf16_lossy(slice)
                } else {
                    String::new()
                }
            } else if pid == 4 {
                "System".into()
            } else {
                String::new()
            };

            let cpu_100ns = p.kernel_time.max(0).saturating_add(p.user_time.max(0)) as u64;
            out.push(RawProc {
                pid,
                parent_pid: p.inherited_from_unique_process_id as u32,
                name: if name.is_empty() { format!("PID {pid}") } else { name },
                create_time: p.create_time,
                cpu_100ns,
                working_set_bytes: p.working_set_size,
                // On Windows `PagefileUsage` / `PrivatePageCount` in SYSTEM_PROCESS_INFORMATION is in bytes.
                private_bytes: p.private_page_count.max(p.pagefile_usage),
                faults: p.page_fault_count,
                read_bytes: p.read_transfer_count.max(0) as u64,
                write_bytes: p.write_transfer_count.max(0) as u64,
                threads: p.number_of_threads,
                handles: p.handle_count,
                base_priority: p.base_priority,
            });
        }

        if p.next_entry_offset == 0 {
            break;
        }
        let next = off.saturating_add(p.next_entry_offset as usize);
        if next <= off {
            break;
        }
        off = next;
    }
    out
}

fn query_process_attrs(pid: u32, base_priority: i32, create_time: i64, now: Instant, attr_gen: u64) -> CachedAttrs {
    if let Ok(h) = open_for_query(pid) {
        CachedAttrs {
            create_time,
            priority: query_priority(&h).unwrap_or_else(|| base_priority_fallback(base_priority).into()),
            eco_qos: query_eco_qos(&h).unwrap_or(false),
            io_priority: query_io_priority(&h).unwrap_or_else(|| "Unknown".into()),
            memory_priority: query_memory_priority(&h).unwrap_or(0),
            refreshed_at: now,
            attr_gen,
        }
    } else {
        CachedAttrs {
            create_time,
            priority: base_priority_fallback(base_priority).into(),
            eco_qos: false,
            io_priority: "Unknown".into(),
            memory_priority: 0,
            refreshed_at: now,
            attr_gen,
        }
    }
}

impl TelemetryCollector {
    pub fn new(topology: &HardwareTopology) -> Self {
        let n_cores = topology.logical_processors.max(1) as usize;
        let mut proc_buf = AlignedBuf::new();
        let mut core_buf = vec![SystemProcessorPerformanceInformation::default(); n_cores];

        // Prime baselines immediately so the very first `sample()` has real CPU/IO deltas.
        let prev_cores = query_core_perf(&mut core_buf, n_cores);
        let raw = query_raw_procs(&mut proc_buf);
        let mut prev_procs = HashMap::with_capacity(raw.len());
        for r in raw {
            prev_procs.insert(
                r.pid,
                PrevProc {
                    create_time: r.create_time,
                    cpu_100ns: r.cpu_100ns,
                    faults: r.faults,
                    read_bytes: r.read_bytes,
                    write_bytes: r.write_bytes,
                    cpu_pct: 0.0,
                    faults_s: 0.0,
                    io_read_kb_s: 0.0,
                    io_write_kb_s: 0.0,
                },
            );
        }

        Self {
            network: Default::default(),
            gpu: super::gpu::GpuCollector::new(),
            game_detector: super::game_detect::GameDetector::new(),
            proc_buf,
            core_buf,
            mhz_buf: vec![PROCESSOR_POWER_INFORMATION::default(); n_cores],
            prev_cores,
            prev_core_rates: vec![(0.0, 0.0, 0.0, 0); n_cores],
            prev_procs,
            attrs: HashMap::with_capacity(256),
            last_sample: Some(Instant::now()),
        }
    }

    pub fn sample(&mut self, topology: &HardwareTopology, keep_awake_active: bool, probe_enabled: bool) -> TelemetrySnapshot {
        let now = Instant::now();
        let n_cores = topology.logical_processors.max(1) as usize;
        let dt_secs = self.last_sample.map(|t| now.duration_since(t).as_secs_f64()).unwrap_or(0.0);
        let update_deltas = dt_secs >= 0.05;
        if update_deltas || self.last_sample.is_none() {
            self.last_sample = Some(now);
        }

        // 1. Per-core CPU, DPC, ISR %, and interrupts/sec via NtQuerySystemInformation(8).
        let cur_cores = query_core_perf(&mut self.core_buf, n_cores);
        if self.prev_core_rates.len() < n_cores {
            self.prev_core_rates.resize(n_cores, (0.0, 0.0, 0.0, 0));
        }
        if update_deltas && !cur_cores.is_empty() {
            for (slot, (c, p)) in self
                .prev_core_rates
                .iter_mut()
                .zip(cur_cores.iter().zip(self.prev_cores.iter()))
            {
                let d_idle = (c.idle_time - p.idle_time).max(0) as f64;
                let d_kern = (c.kernel_time - p.kernel_time).max(0) as f64;
                let d_user = (c.user_time - p.user_time).max(0) as f64;
                let d_dpc = (c.dpc_time - p.dpc_time).max(0) as f64;
                let d_int = (c.interrupt_time - p.interrupt_time).max(0) as f64;
                let d_cnt = c.interrupt_count.wrapping_sub(p.interrupt_count) as f64;
                let d_tot = d_kern + d_user;
                *slot = if d_tot > 0.0 {
                    let busy = (d_tot - d_idle).max(0.0);
                    (
                        ((busy / d_tot) * 100.0).clamp(0.0, 100.0) as f32,
                        ((d_dpc / d_tot) * 100.0).clamp(0.0, 100.0) as f32,
                        ((d_int / d_tot) * 100.0).clamp(0.0, 100.0) as f32,
                        (d_cnt / dt_secs).clamp(0.0, u32::MAX as f64) as u32,
                    )
                } else {
                    (0.0, 0.0, 0.0, 0)
                };
            }
            self.prev_cores = cur_cores;
        }

        // 2. Per-core clocks via CallNtPowerInformation(ProcessorInformation).
        if self.mhz_buf.len() != n_cores {
            self.mhz_buf.resize(n_cores, PROCESSOR_POWER_INFORMATION::default());
        }
        let mhz_bytes = (self.mhz_buf.len() * std::mem::size_of::<PROCESSOR_POWER_INFORMATION>()) as u32;
        // SAFETY: buffer matches n_cores * size_of::<PROCESSOR_POWER_INFORMATION>().
        let mhz_ok = unsafe {
            CallNtPowerInformation(
                ProcessorInformation,
                None,
                0,
                Some(self.mhz_buf.as_mut_ptr().cast()),
                mhz_bytes,
            )
            .0 >= 0
        };

        let mut cores = Vec::with_capacity(n_cores);
        let (mut sum_cpu, mut sum_dpc) = (0.0f32, 0.0f32);
        for i in 0..n_cores {
            let (usage_pct, dpc_pct, interrupt_pct, interrupts_per_sec) = self.prev_core_rates[i];
            let (current_mhz, max_mhz) = if mhz_ok {
                (self.mhz_buf[i].CurrentMhz, self.mhz_buf[i].MaxMhz)
            } else {
                (0, 0)
            };
            sum_cpu += usage_pct;
            sum_dpc += dpc_pct + interrupt_pct;
            cores.push(CoreTelemetry {
                id: i as u32,
                usage_pct,
                dpc_pct,
                interrupt_pct,
                interrupts_per_sec,
                current_mhz,
                max_mhz,
            });
        }
        let total_cpu_pct = (sum_cpu / n_cores as f32).clamp(0.0, 100.0);
        let total_dpc_pct = (sum_dpc / n_cores as f32).clamp(0.0, 100.0);

        // 3. Single-syscall process enumeration via NtQuerySystemInformation(5).
        let fg_pid = foreground_pid();
        let raw_procs = query_raw_procs(&mut self.proc_buf);
        let attr_gen = ATTR_GENERATION.load(Ordering::Relaxed);
        let total_cap_100ns = dt_secs * 10_000_000.0 * n_cores as f64;

        let mut alive = HashSet::with_capacity(raw_procs.len());
        let mut create_times = HashMap::with_capacity(raw_procs.len());
        let mut processes = Vec::with_capacity(raw_procs.len());
        let (mut total_io_kb_s, mut total_rd_kb_s, mut total_wr_kb_s) = (0.0f64, 0.0f64, 0.0f64);
        let (mut thread_count, mut handle_count) = (0u32, 0u32);
        let self_pid = std::process::id();
        let (mut arbiter_cpu_pct, mut arbiter_ram_mb) = (0.0f32, 0.0f64);
        let mut fg_name = String::new();
        let mut bg_refreshes_left = 48usize; // Bound per-tick OpenProcess refreshes for <0.3% CPU overhead.

        for r in raw_procs {
            alive.insert(r.pid);
            create_times.insert(r.pid, r.create_time);
            thread_count = thread_count.saturating_add(r.threads);
            handle_count = handle_count.saturating_add(r.handles);
            if r.pid == fg_pid {
                fg_name = r.name.clone();
            }

            let (cpu_pct, page_faults_per_sec, io_read_kb_s, io_write_kb_s) =
                match self.prev_procs.get_mut(&r.pid) {
                    Some(prev) if prev.create_time == r.create_time => {
                        if update_deltas && total_cap_100ns > 0.0 {
                            let d_cpu = r.cpu_100ns.saturating_sub(prev.cpu_100ns);
                            let d_faults = r.faults.wrapping_sub(prev.faults) as f64;
                            let d_rd = r.read_bytes.saturating_sub(prev.read_bytes) as f64;
                            let d_wr = r.write_bytes.saturating_sub(prev.write_bytes) as f64;
                            prev.cpu_100ns = r.cpu_100ns;
                            prev.faults = r.faults;
                            prev.read_bytes = r.read_bytes;
                            prev.write_bytes = r.write_bytes;
                            prev.cpu_pct = ((d_cpu as f64 / total_cap_100ns) * 100.0).clamp(0.0, 100.0) as f32;
                            prev.faults_s = d_faults / dt_secs;
                            prev.io_read_kb_s = d_rd / 1024.0 / dt_secs;
                            prev.io_write_kb_s = d_wr / 1024.0 / dt_secs;
                        }
                        (prev.cpu_pct, prev.faults_s, prev.io_read_kb_s, prev.io_write_kb_s)
                    }
                    _ => {
                        self.prev_procs.insert(
                            r.pid,
                            PrevProc {
                                create_time: r.create_time,
                                cpu_100ns: r.cpu_100ns,
                                faults: r.faults,
                                read_bytes: r.read_bytes,
                                write_bytes: r.write_bytes,
                                cpu_pct: 0.0,
                                faults_s: 0.0,
                                io_read_kb_s: 0.0,
                                io_write_kb_s: 0.0,
                            },
                        );
                        (0.0, 0.0, 0.0, 0.0)
                    }
                };
            total_rd_kb_s += io_read_kb_s;
            total_wr_kb_s += io_write_kb_s;
            total_io_kb_s += io_read_kb_s + io_write_kb_s;
            if r.pid == self_pid {
                arbiter_cpu_pct = cpu_pct;
                arbiter_ram_mb = r.working_set_bytes as f64 / MB;
            }

            // Refresh cached per-process attributes on creation, mutation, active/foreground, or TTL.
            let is_fg = r.pid == fg_pid;
            let needs_refresh = match self.attrs.get(&r.pid) {
                None => true,
                Some(c) if c.create_time != r.create_time => true,
                Some(c) if c.attr_gen != attr_gen => true,
                Some(c) if (is_fg || cpu_pct >= 5.0) && now.duration_since(c.refreshed_at) >= Duration::from_secs(3) => true,
                Some(c) if bg_refreshes_left > 0 && now.duration_since(c.refreshed_at) >= Duration::from_secs(10) => {
                    bg_refreshes_left -= 1;
                    true
                }
                _ => false,
            };
            if needs_refresh {
                let fresh = query_process_attrs(r.pid, r.base_priority, r.create_time, now, attr_gen);
                self.attrs.insert(r.pid, fresh);
            }
            let attr = &self.attrs[&r.pid];

            processes.push(ProcessEntry {
                pid: r.pid,
                parent_pid: r.parent_pid,
                is_protected: is_protected_process(r.pid, &r.name),
                name: r.name,
                cpu_pct,
                working_set_mb: r.working_set_bytes as f64 / MB,
                private_mb: r.private_bytes as f64 / MB,
                page_faults_per_sec,
                io_read_kb_s,
                io_write_kb_s,
                threads: r.threads,
                handles: r.handles,
                priority: attr.priority.clone(),
                eco_qos: attr.eco_qos,
                io_priority: attr.io_priority.clone(),
                memory_priority: attr.memory_priority,
                is_foreground: is_fg,
                is_game: false,
                restrained_by_probalance: false,
                cpu_cap_pct: None,
                matched_rule_id: None,
            });
        }

        // Prune exited PIDs from baseline & attribute caches.
        self.prev_procs.retain(|pid, _| alive.contains(pid));
        self.attrs.retain(|pid, _| alive.contains(pid));

        processes.sort_by(|a, b| {
            b.cpu_pct
                .total_cmp(&a.cpu_pct)
                .then_with(|| b.working_set_mb.total_cmp(&a.working_set_mb))
        });

        let timestamp_ms = now_ms();
        let memory = query_memory_telemetry();
        let power = query_power_telemetry(idle_seconds(), keep_awake_active);
        let network = self.network.sample(&processes, probe_enabled);
        let gpu = self.gpu.sample();
        let (active_game_pid, active_game_name) = self.game_detector.detect(
            &mut processes,
            &create_times,
            fg_pid,
            gpu.util_pct,
            timestamp_ms,
        );
        let mut storage = query_storage_live();
        if !live_counters_available() {
            storage.read_mb_s = total_rd_kb_s / 1024.0;
            storage.write_mb_s = total_wr_kb_s / 1024.0;
        }
        let dpc_alert = total_dpc_pct >= 5.0;
        let vitality_score = compute_vitality_score(
            total_cpu_pct,
            total_dpc_pct,
            memory.load_pct,
            &network,
        );

        TelemetrySnapshot {
            timestamp_ms,
            total_cpu_pct,
            total_dpc_pct,
            total_io_kb_s,
            process_count: processes.len() as u32,
            thread_count,
            handle_count,
            foreground_pid: fg_pid,
            foreground_name: fg_name,
            detected_workload: "Interactive".into(),
            active_intent_mode: "adaptive".into(),
            cores,
            memory,
            power,
            network,
            processes,
            storage,
            arbiter_cpu_pct,
            arbiter_ram_mb,
            vitality_score,
            dpc_alert,
            gpu,
            active_game_pid,
            active_game_name,
        }
    }
}

/// Holistic 0..=100 PC pulse score combining CPU headroom, DPC/ISR health, RAM pressure, and network responsiveness.
pub(crate) fn compute_vitality_score(
    total_cpu_pct: f32,
    total_dpc_pct: f32,
    mem_load_pct: u32,
    net: &NetworkTelemetry,
) -> u8 {
    let cpu_health = (100.0 - (total_cpu_pct - 20.0).max(0.0) * 1.15).clamp(10.0, 100.0);
    let dpc_health = (100.0 - (total_dpc_pct - 0.5).max(0.0) * 14.0).clamp(0.0, 100.0);
    let mem_health = (100.0 - (mem_load_pct as f32 - 60.0).max(0.0) * 2.5).clamp(0.0, 100.0);
    let net_health = match net.bufferbloat_grade.as_str() {
        "Crisp" => 100.0,
        "Good" => 82.0,
        "Elevated" => {
            if net.ping_ms.is_some_and(|p| p > 120.0) {
                25.0
            } else {
                42.0
            }
        }
        _ => 85.0,
    };
    (0.35 * cpu_health + 0.25 * dpc_health + 0.25 * mem_health + 0.15 * net_health)
        .round()
        .clamp(0.0, 100.0) as u8
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sys::topology::discover_topology;

    #[test]
    fn collector_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<TelemetryCollector>();
    }

    #[test]
    fn live_telemetry_snapshot() {
        let topo = discover_topology();
        let mut col = TelemetryCollector::new(&topo);
        // Generate ~150 ms of real user-mode CPU work so per-core and process CPU % are non-zero.
        let end = Instant::now() + Duration::from_millis(150);
        let mut acc = 0u64;
        while Instant::now() < end {
            acc = acc.wrapping_add(1).wrapping_mul(6364136223846793005);
            std::hint::black_box(acc);
        }
        let snap = col.sample(&topo, false, false);
        assert!(snap.timestamp_ms > 0);
        assert_eq!(snap.cores.len() as u32, topo.logical_processors);
        assert!(snap.total_cpu_pct > 0.0, "expected non-zero CPU load, got {}", snap.total_cpu_pct);
        assert!(snap.cores.iter().any(|c| c.usage_pct > 0.0));
        assert!(snap.cores.iter().any(|c| c.max_mhz > 0));
        assert!(snap.processes.len() > 5, "expected >5 processes, got {}", snap.processes.len());
        assert!(snap.thread_count > snap.process_count);
        assert!(snap.memory.total_mb > 512);
        // Our own process must appear, be protected, and have non-zero working set, CPU %, and valid priority.
        let me = snap.processes.iter().find(|p| p.pid == std::process::id()).expect("own process in snapshot");
        assert!(me.is_protected);
        assert!(me.working_set_mb > 0.1);
        assert!(me.cpu_pct > 0.0, "expected non-zero own CPU %, got {}", me.cpu_pct);
        assert_ne!(me.priority, "Unknown");
        assert!((1..=5).contains(&me.memory_priority));
        assert!(snap.arbiter_ram_mb > 0.1);
        assert!(snap.arbiter_cpu_pct > 0.0);
        assert!(snap.vitality_score <= 100);
        assert_eq!(snap.dpc_alert, snap.total_dpc_pct >= 5.0);
        assert!(!snap.storage.primary_media_type.is_empty());
        assert!(!snap.gpu.name.is_empty());
        println!(
            "Snapshot: {} procs, {} threads, cpu={:.1}%, dpc={:.2}%, core0={}MHz/{}MHz, self_cpu={:.2}%, self_ram={:.1}MB, vitality={}, storage={} ({}), gpu='{}' {:?}% {:?}C {:?}/{:?}MB, fg={} ({})",
            snap.process_count,
            snap.thread_count,
            snap.total_cpu_pct,
            snap.total_dpc_pct,
            snap.cores[0].current_mhz,
            snap.cores[0].max_mhz,
            snap.arbiter_cpu_pct,
            snap.arbiter_ram_mb,
            snap.vitality_score,
            snap.storage.primary_drive_name,
            snap.storage.primary_media_type,
            snap.gpu.name,
            snap.gpu.util_pct,
            snap.gpu.temp_c,
            snap.gpu.vram_used_mb,
            snap.gpu.vram_total_mb,
            snap.foreground_name,
            snap.foreground_pid
        );
    }

    #[test]
    fn vitality_score_monotonic_and_bounded() {
        let crisp = NetworkTelemetry {
            bufferbloat_grade: "Crisp".into(),
            ping_ms: Some(12.0),
            ..Default::default()
        };
        let elevated = NetworkTelemetry {
            bufferbloat_grade: "Elevated".into(),
            ping_ms: Some(140.0),
            ..Default::default()
        };
        let idle = compute_vitality_score(8.0, 0.2, 40, &crisp);
        let busy = compute_vitality_score(55.0, 1.5, 72, &crisp);
        let stressed = compute_vitality_score(95.0, 6.5, 95, &elevated);
        assert_eq!(idle, 100);
        assert!(idle > busy && busy > stressed);
        assert!(stressed < 35);
    }
}
