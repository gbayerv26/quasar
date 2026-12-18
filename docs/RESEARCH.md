# Arbiter — Deep Systems Research: Windows 11 Kernel-Interface Resource Optimization

> Research foundation for **Arbiter**, a native Windows 11 adaptive process, memory, energy, and silicon topology governor designed to surpass legacy utilities like Process Lasso for general-purpose workstation performance.

---

## 1. Problem Statement & Design Thesis

Modern desktop and laptop Windows 11 systems run heterogeneous silicon (Intel hybrid P-core / E-core / LPE-core architectures, AMD multi-CCD Zen topologies with asymmetric L3 caches and X3D V-Cache domains), deep power states (C-states, HWP/CPPC2, Energy Performance Preference), and sophisticated kernel memory management (8-priority Standby Lists, in-RAM Memory Compression).

Yet everyday Windows users still suffer from **four real-world general-performance failure modes**:

1. **Foreground Starvation & Micro-Latency Spikes**: Background indexers, updaters, build tools, telemetry, browser background tabs, and Electron apps burst across all cores and saturate scheduler run queues and I/O queues, making the active editor, browser, IDE, or video call stutter.
2. **Scheduler & QoS Amnesia**: Windows 11's Task Manager lets users toggle *Efficiency Mode* (EcoQoS) per process, but **forgets the choice the moment the process exits**—and Windows aggressively forces Efficiency Mode onto background developer tools, local servers, audio engines, or browsers when the user does not want them throttled.
3. **Silent Energy & Thermal Waste**: Static "High Performance" power plans prevent deep C-states and pin EPP near 0 even while reading documents or stepping away, wasting watts, spinning up fans, and **reducing single-core thermal boost headroom**. Conversely, default "Balanced" plans can lag during interactive bursts or fail to cap runaway background processes when idle.
4. **Memory Pressure Without Thrashing**: Modern workspaces routinely run IDEs, Docker/WSL, browsers with 50+ tabs, and creative tools. Legacy "RAM cleaners" blindly call `EmptyWorkingSet` or flush the entire Standby List on fixed timers—destroying warm caches and triggering hard page-fault storms.

**Arbiter's Core Thesis**:
> **Do not fight the Windows NT kernel—give it better intent signals.** Combine low-overhead single-syscall NT telemetry with non-destructive, reversible kernel-interface controls (EcoQoS, Soft CPU Sets, Memory/I/O Priorities, Job Object CPU Rate Caps, Hardware EPP & Power Overlays, and page-fault-aware SmartTrim 2.0), governed by an explainable adaptive state machine.

---

## 2. Competitive Teardown: Process Lasso vs. Windows 11 Reality

| Capability | Process Lasso | Empirical Reality on Windows 11 (24H2/25H2+) | Arbiter's Upgrade |
| :--- | :--- | :--- | :--- |
| **Dynamic CPU Restraint** | *ProBalance*: lowers priority class of background CPU hogs during contention. | **Works well.** Lowering priority class (`BELOW_NORMAL_PRIORITY_CLASS`) prevents interactive starvation without starving background work when cores are free. | **ProBalance 2.0**: Hysteresis-stabilized restraint with foreground/audio/DWM immunity, DPC-pressure awareness, optional **EcoQoS + I/O Low** pairing, and an explainable Decision Ledger showing *why* each restraint fired and auto-released. |
| **Core Placement** | CPU Affinity (hard bitmasks) + CPU Sets. | **Hard affinity breaks Thread Director & Core Parking.** Soft **CPU Sets** (`SetProcessDefaultCpuSets`) are far superior on modern hybrid/CCD CPUs because the kernel can still borrow cores under oversubscription. | **Topology-First Soft CPU Sets**: Automatically discovers Physical Cores, SMT siblings, L2/L3 Cache Domains (CCDs), NUMA nodes, and Hybrid `EfficiencyClass` (P-cores vs E-cores) and exposes one-click presets (*P-Cores Only*, *E-Cores Only*, *CCD 0*, *Physical Cores / No-SMT*, *Reset to OS*). Hard affinity is strictly opt-in. |
| **Efficiency Mode (EcoQoS)** | Persistent Always ON / Always OFF rules. | **High value.** Directly controls `ProcessPowerThrottling` (`EXECUTION_SPEED`) and signals Intel Thread Director / AMD CPPC2 + lowers hardware EPP for that process. | **Persistent EcoQoS + Timer Resolution Control**: Supports Always ON, Always OFF, and *Auto-Background* (applies EcoQoS only while the process is not foreground, lifting it instantly on focus!). |
| **RAM Optimization** | *SmartTrim*: periodic working-set trimming & standby purge options. | **Double-edged sword.** Blind `EmptyWorkingSet` causes hard page-fault storms and NVMe wear. Windows' 8-bucket Priority Standby List already evicts Priority 0–2 pages cleanly. | **SmartTrim 2.0 (Anti-Thrash Memory Governor)**: Primary lever is **Memory Priority demotion** (`MEMORY_PRIORITY_VERY_LOW`/`LOW`) on cold background hogs so Windows evicts them cleanly *only when needed*. Working-set trimming only fires when physical RAM pressure exceeds threshold AND target process is non-foreground, non-protected, idle, and has near-zero page-fault velocity ($\Delta\text{faults/s}$). Low-priority Standby List purge (`MemoryPurgeLowPriorityStandbyList`) is preferred over full Standby flush. |
| **Power & Energy** | *Bitsum Highest Performance*, IdleSaver, Dynamic Boost, Keep Awake. | **Static "Highest Performance" is obsolete on modern CPUs.** Modern Intel HWP and AMD CPPC2 respond best to Windows 11 **Power Overlays** + hardware **EPP (`PERFEPP`)** tuning. | **Adaptive Silicon Energy Governor**: Dynamically shifts Windows 11 Power Overlay (`PowerSetActiveOverlayScheme`) and hardware `PERFEPP` (0–100) across *Interactive*, *Heavy Compute*, *Quiet*, and *IdleSaver* states—plus AC/Battery adaptation and non-destructive Keep-Awake (`SetThreadExecutionState`). |
| **Runaway Process Capping** | Priority lowering or hard termination (*Watchdog*). | Lowering priority still allows a runaway background task (indexer, build watcher, rogue browser tab) to burn **100% CPU & fan noise** whenever the user pauses typing! | **Kernel Job Object CPU Rate Caps** (`JOBOBJECT_CPU_RATE_CONTROL_INFORMATION`): Caps unruly background processes to an exact CPU budget (e.g., 15%–50%) natively inside the NT scheduler without killing them! |
| **UX & Observability** | Legacy Win32 MFC table; cryptic logs; gaming-heavy branding. | Power users & developers need immediate clarity, live silicon visibility, Windows 11 native theming, and verifiable cause-and-effect. | **Fluent 2 / Mica Native App + 3D Silicon Topology Lab**: Tracks Windows Dark/Light theme + Accent Color, streams live charts, renders real CPU core/cache topology in Three.js, and logs every kernel call in a reversible **Decision Ledger**. |

---

## 3. What Works vs. Snake Oil (Empirical Systems Boundary)

### Proven Effective on Windows 11
1. **`SetPriorityClass` + `ProcessIoPriority` (`NtSetInformationProcess`)**: Eliminates interactive lag during heavy compiles, archive extraction, indexing, and background downloads.
2. **`SetProcessInformation(ProcessPowerThrottling)` (EcoQoS)**: Measurably cuts background CPU package power (especially on hybrid Intel CPUs and mobile Ryzen/Core Ultra) and prevents background processes from stealing boost clocks.
3. **`SetProcessDefaultCpuSets`**: Keeps latency-sensitive apps inside a single L3 cache domain / CCD (reducing cross-CCD Infinity Fabric latency on multi-CCD Ryzen 9 CPUs) or cleanly isolates background tasks onto E-cores on Intel hybrid chips without breaking Windows Core Parking.
4. **`SetProcessInformation(ProcessMemoryPriority)`**: Tells the Windows Memory Manager which pages belong in Standby Priority 1–2 instead of Priority 5, letting the OS reclaim cold bloat organically with zero artificial page faults.
5. **Job Object `JOBOBJECT_CPU_RATE_CONTROL_INFORMATION`**: True kernel-enforced CPU utilization ceiling for chronic background CPU burners.
6. **Hardware `PERFEPP` + Windows 11 Power Overlay (`PowerSetActiveOverlayScheme`)**: Directly tunes silicon frequency ramp aggressiveness (0 = instant turbo ramp, 70–90 = whisper-quiet efficiency).
7. **Single-syscall `NtQuerySystemInformation`**: Captures all processes, working sets, page faults, I/O transfer bytes, and per-core CPU/DPC times in **<1 ms** with **<0.3% CPU overhead**.

### Myths & Anti-Patterns Explicitly Rejected by Arbiter
- **No blind periodic `EmptyWorkingSet` on active apps** (causes hard page faults and stutter).
- **No automatic full Standby List flushing on timers** (destroys SuperFetch/OS file cache; offered only as a guarded manual action, defaulting to safe *Low-Priority Standby Purge*).
- **No `REALTIME_PRIORITY_CLASS` assignment** (starves keyboard/mouse/storage kernel threads and hangs Windows).
- **No disabling Memory Compression or Pagefile** (degrades commit stability and increases OOM crashes).
- **No global timer resolution hammering (`NtSetTimerResolution` to 0.5 ms globally)** (since Windows 10 2004 / Windows 11, timer resolution is per-process and aggressive global forcing destroys idle battery life).
- **No modifying protected OS / Anti-Cheat processes**: Strict immutable safety denylist (`System`, `Registry`, `smss.exe`, `csrss.exe`, `wininit.exe`, `winlogon.exe`, `services.exe`, `lsass.exe`, `dwm.exe`, `audiodg.exe`, `Memory Compression`, `MsMpEng.exe`, `vgtray.exe`, `vgc.exe`, `EasyAntiCheat*`, `BEService.exe`, and `arbiter.exe` itself).

---

## 4. Kernel-Level Constraints & Architectural Solutions

### Constraint 1: Ring-0 Kernel Drivers (`.sys`) on Modern Windows 11
- **Constraint**: Loading a custom kernel driver requires an **EV Code Signing Certificate + Microsoft WHQL Attestation Signing** (~$400+/yr + verified corporate entity). Unsigned or test-signed drivers are blocked by **Driver Signature Enforcement (DSE)**, **Secure Boot**, **HVCI / Core Isolation (Memory Integrity)**, and virtually every modern **Anti-Cheat** (Riot Vanguard, Easy Anti-Cheat, BattlEye).
- **Solution**: **100% HVCI-Safe, Anti-Cheat-Safe Kernel-Interface Engine** in Ring 3. Nearly every scheduling, memory-priority, CPU-set, EcoQoS, Job-rate-control, and power-EPP knob in the NT kernel is already exposed through official Win32 and native `ntdll.dll` / `powrprof.dll` syscalls! When elevated (Administrator token), Arbiter acquires:
  - `SeDebugPrivilege` (manage system/other-user process scheduling attributes)
  - `SeIncreaseBasePriorityPrivilege` (assign AboveNormal/High CPU & High I/O priority)
  - `SeIncWorkingSetPrivilege` (working-set management)
  - `SeProfileSingleProcessPrivilege` (query/purge Standby List telemetry)
  When running un-elevated (standard user), Arbiter **still works fully** on all user-owned processes, reads full hardware topology and telemetry, clearly displays privilege status, and provides a one-click **Restart Elevated (UAC)** action.

### Constraint 2: UAC Elevation vs. Desktop UX (UIPI)
- Running a GUI permanently elevated breaks Explorer drag-and-drop (UIPI) and can complicate tray icon survival across `explorer.exe` restarts.
- **Solution**: Default launch runs as `asInvoker` (clean, zero UAC prompt friction, full user-process governance + full telemetry + tray + Mica), with an explicit **Elevate to Administrator** action (spawning an elevated instance via `ShellExecuteW("runas")`) whenever the user wants cross-session / service / Standby-List kernel controls. (A future v2 split Windows Service architecture is documented in `docs/ARCHITECTURE.md` without prematurely over-engineering v1, per Ponytail principles.)

### Constraint 3: Telemetry Overhead
- A "system optimizer" that eats 5% CPU and 400 MB RAM (Electron!) defeats its own purpose.
- **Solution**:
  - Backend: **Rust** with single-syscall `NtQuerySystemInformation` (zero WMI polling loops, zero PowerShell spawning!). Target: **<0.5% CPU, ~20 MB native memory**.
  - Shell: **Tauri v2** using Windows 11's built-in **WebView2** (no bundled Chromium binary, ~8–12 MB installer footprint vs 150 MB Electron).
  - UI Throttling: Backend pushes compact telemetry deltas on a configurable tick (default `1000 ms`), pauses 3D WebGL rendering automatically when window is minimized/hidden to tray, and respects `prefers-reduced-motion`.

---

## 5. Systems Language Evaluation: Rust vs. Zig vs. Google Carbon

| Criterion | **Rust** (Selected) | **Zig** | **Google Carbon** |
| :--- | :--- | :--- | :--- |
| **Production Readiness (2026)** | Mature, stable (`rustc 1.99.0` installed locally). | Pre-1.0 (`0.14/0.15`), frequent stdlib breaking changes. | Experimental pre-0.1 (v1.0 >2028); requires WSL on Windows. |
| **Windows Kernel/Win32 API Bindings** | **Official Microsoft `windows-rs` crate** — complete, strongly-typed, zero-overhead Win32, NT, DWM, PowerProf, Security, Registry bindings. | Community `zigwin32` / raw `@cImport`; weaker COM/WinRT ergonomics. | None natively on Windows. |
| **Memory Safety around Raw FFI** | Compile-time borrow checker isolates `unsafe` Win32/NT FFI blocks cleanly inside `src/sys/`. | Manual memory management + debug safety checks; easier to leak/UAF in long-running daemons. | Memory safety design still in progress. |
| **Native Windows Desktop Shell** | First-class **Tauri v2** (WebView2 + native Mica + Tray + MSI/NSIS) with zero IPC serialization friction. | Would require custom C ABI bridge + separate WebView2/UI host process. | Not viable. |
| **Binary Size & Runtime Overhead** | Zero GC, ~10–15 MB release executable, sub-millisecond syscall ticks. | Tiny binaries (~1–3 MB), zero GC. | N/A. |

**Verdict**: **Rust + `windows-rs` + Tauri v2** is unequivocally the strongest systems engineering choice for a native, production-grade Windows 11 optimizer—delivering C-level kernel-interface speed, memory safety for a 24/7 resident governor, native Windows 11 Mica/Fluent presentation, and zero Electron bloat.

---

## 6. Adaptive Workload Intent Engine (General Performance, Not Just Gaming)

Arbiter introduces **Four Adaptive Intent Profiles** driven by live signals (foreground app class, idle duration, aggregate CPU saturation, memory pressure, and AC/Battery state):

1. **Adaptive Auto (Default)**:
   - Detects **Interactive Desktop** (typing/mousing, moderate load) -> Balanced overlay, EPP ~40, ProBalance active on background hogs, auto-EcoQoS for registered noisy background apps.
   - Detects **Heavy Compute / Build / Render** (sustained multi-core load >70% by foreground or active build tree like `rustc`/`cl`/`node`/`ffmpeg`/`blender`) -> Raises EPP performance ramp (EPP ~10–15), Best Performance overlay on AC, protects the active compute tree from ProBalance demotion while pushing unrelated background noise to EcoQoS + Low I/O priority.
   - Detects **Idle / Away** (no input for configurable threshold, default 3 min, and no active media/compute guard) -> Shifts to Best Power Efficiency overlay, raises EPP to ~80, allows SmartTrim 2.0 to demote memory priority of cold bloated background apps.
2. **Focus & Responsiveness**: Prioritizes zero UI/input/audio latency during calls, writing, coding, and multitasking. Strict ProBalance + aggressive background I/O throttling.
3. **Max Throughput (Workstation)**: Optimized for compilation, video encoding, local AI, and data crunching; uncapped AC performance overlay (EPP 0), protects foreground + child build processes.
4. **Quiet & Efficiency (Battery / Cool)**: Favors low fan noise, cooler thermals, and battery longevity; Best Power Efficiency overlay (EPP 80), broad background EcoQoS, lower CPU caps for background sync tools.

---

## 7. Frontend Architecture & Windows 11 Native Aesthetics

Guided by the `ui-ux-pro-max` design system (`design-system/arbiter/MASTER.md`) and WinUI 3 Fluent guidelines:
- **True Windows 11 Material**: Root window uses native Windows 11 **Mica** (`DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_MAINWINDOW`) with transparent WebView composition and synchronized `DWMWA_USE_IMMERSIVE_DARK_MODE`.
- **Automatic Windows Theme & Accent Sync**: Reads `HKCU\...\Themes\Personalize\AppsUseLightTheme` and `HKCU\...\DWM\AccentColor` from Rust and injects semantic CSS custom properties (`--accent`, `--surface`, `--card`, `--border`) so Arbiter feels like a flagship built-in Windows 11 Pro tool in both **Dark** and **Light** modes.
- **Stack**: **React 19 + TypeScript + Tailwind CSS v4 + Lucide Icons + Three.js** (direct WebGL2 renderer with `ResizeObserver`, `alpha: true`, full geometry/material/renderer disposal, pause-when-hidden, and accessible 2D telemetry fallback). Following **Ponytail**, we avoid stacking MUI + Tailwind simultaneously (which bloats bundle size and introduces competing Material vs Fluent design languages) and instead build ultra-crisp, accessible Windows 11 Fluent 2 components directly in Tailwind CSS v4.
