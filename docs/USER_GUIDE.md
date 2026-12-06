# Quasar — User & Tuning Guide

> Practical guide to configuring Adaptive Intent Modes, ProBalance 2.0, SmartTrim 2.0 anti-thrash memory governance, Soft CPU Sets on Intel Hybrid vs. AMD multi-CCD processors, Job Object CPU Rate Caps, Hardware EPP, and Windows 11 privilege boundaries.

---

## 1. Getting Started & Reading the Shell

When Quasar launches, the top **Fluent Titlebar** and left **Navigation Rail** display your real-time system posture:

- **Active Intent Pill**: Shows which high-level policy (*Adaptive Auto*, *Focus*, *Throughput*, or *Quiet*) and detected live workload (*Interactive*, *HeavyCompute*, *Idle*, *BatterySaving*) are active.
- **Privilege Shield Badge**:
  - **Standard (`asInvoker`)**: Default launch mode. Quasar governs all processes running under your user account, reads full silicon topology and live telemetry, and tunes power overlays/EPP without prompting for UAC.
  - **Elevated (`Administrator`)**: Required only if you want to govern cross-session Windows services, assign `High` CPU/I/O priority, or inspect and purge the 8-priority Windows Standby List. Click the badge (or use **Settings -> Restart Elevated (UAC)**) whenever you need Administrator kernel privileges.
- **System Tray**: Closing or minimizing Quasar to the Windows 11 System Tray pauses WebGL2 3D rendering automatically (`0%` GPU overhead) while the background Rust governor continues operating at `<0.5%` CPU. Right-click the tray icon at any time to switch Intent Modes or quit cleanly.

---

## 2. Adaptive Intent Modes

Select an Intent Mode from the **Overview** dashboard or System Tray menu depending on how you use your workstation:

### Adaptive Auto *(Recommended Default)*
Automatically transitions power and scheduling aggressiveness based on input idle timers, AC/DC state, and active compute trees:
- **Typing, Coding & Browsing (`Interactive`)**: Applies the Windows *Balanced* overlay (`PERFEPP ~40`), keeps ProBalance 2.0 armed against sudden background spikes, and maintains snappy single-core boost clocks.
- **Compiling, Rendering & Encoding (`HeavyCompute`)**: When sustained CPU load exceeds `70%` or an active foreground compute tree is running on AC power, shifts toward *Best Performance* (`PERFEPP ~10–15`) while demoting unrelated background noise to `EcoQoS` + `Low` I/O.
- **Stepping Away (`Idle`)**: Once keyboard/mouse inactivity exceeds **IdleSaver Timeout** (default `180s`) and no compute/Keep-Awake guard is active, drops into *Best Power Efficiency* (`PERFEPP ~80`) to cut idle package power and fan noise.

### Focus & Responsiveness
Designed for low-latency audio/video calls, live streaming, competitive desktop responsiveness, or heavy multitasking. Enforces strict ProBalance thresholds and prioritizes foreground input/UI threads over background I/O and CPU bursts.

### Max Throughput
Built for long unattended builds, local LLM inference, 3D rendering, or scientific workloads on AC power. Pins the Windows *Best Performance* overlay and lowers `PERFEPP` toward `0` while shielding active foreground and child worker processes from demotion.

### Quiet & Efficiency
Ideal for working on battery, quiet libraries/studios, or warm ambient rooms. Activates *Best Power Efficiency* (`PERFEPP ~80–85`) and applies `EcoQoS` aggressively to background helpers so fans stay quiet and battery runtime stretches further.

---

## 3. ProBalance 2.0 (Dynamic CPU & I/O Restraint)

ProBalance 2.0 prevents background CPU spikes from starving your active window without permanently crippling background throughput when cores are free.

### Recommended Settings (`Settings` / `Overview`)
- **System Load Gate (`probalanceSystemLoadPct`, default `55%`)**: ProBalance stays completely hands-off when plenty of idle CPU cores exist. Lower to `40%` on 4–6 core laptops if you notice micro-stutters; raise to `65%–70%` on 16+ core workstations.
- **Per-Process Threshold (`probalanceCpuThresholdPct`, default `25%`)**: Minimum CPU share a single background process must consume for 2 consecutive ticks before restraint fires.
- **Apply EcoQoS (`true`) & Apply Low I/O (`true`)**: Strongly recommended on Windows 11. Pairing `BelowNormal` CPU priority with `EcoQoS` signals Intel Thread Director / AMD CPPC2 not to ramp voltage/heat for background hogs, while `Low` I/O priority prevents disk-heavy indexers from stalling foreground file saves.

> **Instant Focus Recovery**: The moment you `Alt+Tab` into a restrained application, Quasar immediately restores its original priority, EcoQoS, and I/O state.

---

## 4. SmartTrim 2.0: Anti-Thrash Memory Tuning

Legacy "RAM booster" utilities call `EmptyWorkingSet` on a timer across every process—forcing active apps out to NVMe swap and causing severe stutter (hard page faults) the second you switch windows.

### How SmartTrim 2.0 Works Safely
Windows 11 organizes cached RAM into an **8-Priority Standby List** (`Priority 0` lowest to `Priority 7` highest, with normal app pages defaulting to `Priority 5`).

1. **Stage 1 — Memory Priority Demotion**: When physical RAM usage exceeds **RAM Pressure Threshold** (default `80%`), SmartTrim scans for background processes larger than **Min Working Set** (default `256 MB`) that have `< 2%` CPU usage and **near-zero page-fault velocity** (`<= 5.0 faults/sec`). It lowers their `ProcessMemoryPriority` to `Low` (`2`), instructing Windows to reclaim their cold pages *first* whenever another app allocates memory—with **zero artificial disk faults**.
2. **Stage 2 — Guarded Working-Set Trim**: Only if physical RAM pressure climbs higher (`>= threshold + 5%`) and the target remains completely cold (respecting a `120s` per-PID cooldown) does Quasar invoke `SetProcessWorkingSetSizeEx`.

### Manual Memory Actions (`Memory` View)
- **Trim Cold Background Processes (`smartTrimCold`)**: Safe on-demand sweep applying the exact coldness and page-fault guards above.
- **Purge Low-Priority Standby (`purgeLowPriorityStandby`)** *(Requires Elevation)*: Safely flushes low-value Standby Priority buckets via `MemoryPurgeLowPriorityStandbyList`, preserving warm application caches (`Priority 5–7`).
- **Emergency Full Standby Purge (`purgeStandbyEmergency`)** *(Requires Elevation)*: Flushes the entire Standby List (`MemoryPurgeStandbyList`). Use **only** before deterministic cold-cache benchmarks or when diagnosing runaway driver/file-cache bloat, as subsequent file reads will temporarily hit disk.

---

## 5. Topology-First Soft CPU Sets: Intel Hybrid vs. AMD Multi-CCD

Open the **Processes** view, select a process to open the **Kernel Control Inspector** (or create a persistent rule in **Rules & Ledger**), and choose a **Soft CPU Set** preset (`SetProcessDefaultCpuSets`).

Unlike legacy **Hard Affinity** bitmasks (`SetProcessAffinityMask`), Soft CPU Sets act as high-priority placement hints that still cooperate with Windows Core Parking and prevent deadlock/starvation under extreme thread contention.

### Intel Hybrid CPUs (12th–15th Gen Core & Core Ultra)
Hybrid Intel chips pair high-clock **P-Cores** (`EfficiencyClass > 0`) with dense, power-efficient **E-Cores** (`EfficiencyClass == 0`):
- **Background Sync, Cloud Backup, Electron Chat Apps & Indexers**: Assign **`E-Cores Only`** (`eCores`) + **`EcoQoS: Always ON`**. This isolates noisy background runtimes onto E-cores so P-cores retain full L2 cache capacity and single-core thermal boost headroom.
- **Latency-Critical DAWs, Compilers & CAD**: Leave on **OS Default** (letting Intel Thread Director schedule dynamically) or pin to **`P-Cores Only`** (`pCores`) if Windows misclassifies a background worker window onto E-cores.

### AMD Multi-CCD Ryzen CPUs (Ryzen 9 `5900X`/`5950X`, `7900X`/`7950X`, `9900X`/`9950X` & `X3D`)
Dual-CCD Ryzen processors split cores across **two separate L3 Cache Chiplets (`CCD 0` and `CCD 1`)**. Threads migrating across CCDs incur inter-chiplet Infinity Fabric latency penalties (`~60–80 ns`):
- **Interactive Apps, Real-Time Audio & Latency-Sensitive Workloads**: Assign **`CCD 0`** (`ccd0`)—especially on asymmetric **3D V-Cache (`X3D`)** Ryzen 9 chips where `CCD 0` typically houses the expanded 3D L3 cache.
- **Parallel Background Encoders, Docker/WSL VMs & Batch Workers**: Isolate onto **`CCD 1`** (`ccd1`) so heavy background cache eviction never pollutes `CCD 0`'s L3 cache!
- **Single-CCD Ryzen CPUs (e.g., Ryzen 7 `5700X`, `7700X`, `9700X`)**: All cores already share a unified L3 cache domain (`cacheDomains == 1`). Prefer **OS Default**, or test **`Physical Cores / No-SMT`** (`noSmt`) only for specific SIMD/AVX-heavy workloads that contend on shared execution ports.

---

## 6. Kernel Job Object CPU Rate Caps

Lowering a runaway process to `Idle` or `BelowNormal` priority prevents foreground lag, **but on an otherwise idle PC that process can still burn 100% CPU, drain your laptop battery, and spin fans to maximum RPM**.

To enforce an absolute ceiling:
1. Select the process in **Processes** (or add a **Process Rule** matching e.g. `SearchIndexer.exe`, `OneDrive.exe`, or a background helper).
2. Drag the **Job CPU Rate Cap** slider (`5%–95%`, e.g. `20%`).
3. Quasar attaches a Win32 Job Object with `JOBOBJECT_CPU_RATE_CONTROL_HARD_CAP`. The NT kernel scheduler strictly caps that process at `20%` of total logical CPU capacity regardless of how many cores are idle.
4. Set the slider to **Off (`0%`)** (or click **Undo** in the Ledger) to lift the cap immediately.

> **Windows Job Hierarchy Note**: Windows 11 supports nested Job Objects. However, if an external supervisor (such as certain sandboxed browser child containers or container runtimes) already placed a process inside a restrictive Job Object whose security descriptor denies modification under standard user privileges, elevating Quasar or targeting the parent launcher rule resolves `Access Denied`.

---

## 7. Hardware EPP (`PERFEPP`) & Windows 11 Power Overlays

Modern Intel (Speed Shift / HWP) and AMD (CPPC2) processors shift core frequencies in ~1 millisecond inside silicon hardware, guided by an **Energy Performance Preference (`PERFEPP`)** value from `0` to `100`:

| `PERFEPP` Range | Hardware Behavior | Ideal Scenario |
| :---: | :--- | :--- |
| **`0 – 15`** | Instant turbo ramp to peak boost frequencies on minimal load | Heavy compilation, rendering, AC benchmarking |
| **`30 – 50`** | Crisp interactive boost on bursts while allowing C-state residency between keystrokes | Everyday desktop coding, browsing, and office work |
| **`75 – 90`** | Strongly favors voltage/frequency sweet-spot efficiency over max turbo | Battery operation, video playback, reading, or IdleSaver |

In **Energy & Power**:
- Toggle **Adaptive Energy Governor** on to let Quasar coordinate Windows 11 Power Overlays and `PERFEPP` automatically, or pause it to lock a manual `PERFEPP` slider value for AC and Battery independently.
- Toggle **Keep-Awake** whenever running a long download, render, or presentation where Windows display/system sleep must be temporarily inhibited (`SetThreadExecutionState`) without permanently editing Control Panel sleep timers.

---

## 8. Persistent Rules, Decision Ledger & Config Backup

- **Wildcard Process Rules (`Rules & Ledger`)**: Match exact executable names (`code.exe`) or case-insensitive wildcards (`*helper*.exe`, `python3?.exe`).
- **Auto-Background EcoQoS (`backgroundOnly`)**: Ideal for web browsers (`msedge.exe`, `chrome.exe`, `firefox.exe`) or chat clients—keeps full performance while focused, then applies Efficiency Mode automatically when you switch back to your IDE.
- **One-Click Undo**: Every entry in the **Decision Ledger** displays the exact Win32/NT API executed and why. Click **Undo** on any reversible entry to restore the prior priority, EcoQoS, I/O priority, Memory priority, CPU cap, or Power state.
- **Backup & Portability**: Configuration is stored cleanly at `%APPDATA%\Arbiter\config.json` and can be exported/imported directly from **Rules & Ledger** or **Settings**.

---

## 9. Troubleshooting UAC, Protected Processes & Anti-Cheat

| Symptom | Root Cause | Resolution |
| :--- | :--- | :--- |
| **Shield icon next to process; controls disabled** | Process is on Quasar's **Protected Process Shield** (`System`, `dwm.exe`, `audiodg.exe`, `lsass.exe`, `MsMpEng.exe`, anti-cheat services, or `quasar.exe`). | Intentional safety invariant. Modifying DWM, audio engine, security, or anti-cheat scheduling causes system hangs, audio crackle, or anti-cheat kicks. |
| **Ledger shows `Access Denied` on a background service** | Quasar is running in default `asInvoker` (Standard User) mode and cannot open handles to `SYSTEM` / `LOCAL SERVICE` processes. | Click **Restart Elevated (UAC)** in the Titlebar or **Settings** view. |
| **8-Priority Standby List bars all show `0 MB` / Unavailable** | `NtQuerySystemInformation(SystemMemoryListInformation)` requires `SeProfileSingleProcessPrivilege`. | Relaunch Quasar Elevated (`Administrator`) to inspect and purge Standby List priority buckets. |
| **Elevated mode still reports `Access Denied` on a specific process** | Target runs as **Windows PPL (`Protected Process Light`)** (e.g., `csrss.exe`, `services.exe`, DRM hosts, or kernel anti-cheat protected games). | Enforced by the Windows NT kernel against all Ring-3 processes (including Administrators). Add an exclusion rule (`excludeProbalance` / `excludeSmartTrim`) if desired. |
