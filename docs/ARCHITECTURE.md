# Quasar — Systems Architecture

> Technical specification of Quasar's Ring-3 Windows 11 kernel-interface layer, adaptive governor state machine, Tauri v2 IPC pipeline, and native Fluent 2 / WebGL2 frontend.

---

## 1. Architectural Thesis & Design Constraints

Quasar is designed around three systems engineering constraints on modern Windows 11 (`22H2–25H2+`):

1. **Zero Ring-0 Drivers**: Custom `.sys` kernel drivers break HVCI (Memory Integrity) and trigger kernel anti-cheat blocks unless EV/WHQL attestation-signed, while increasing BSOD risk. Modern Windows NT exposes scheduling classes, EcoQoS (`ProcessPowerThrottling`), Soft CPU Sets (`SetProcessDefaultCpuSets`), I/O & Memory Priorities, Job Object CPU Rate Caps, Standby List purges, Power Overlays, and hardware `PERFEPP` directly to Ring 3 via `kernel32.dll`, `ntdll.dll`, and `powrprof.dll`.
2. **Sub-Millisecond Telemetry Overhead**: Polling WMI (`Win32_Process` / `CIM_Processor`) or spawning PowerShell subprocesses consumes several percent of CPU and allocates megabytes per second. Quasar samples the entire OS process table and per-core performance counters in **two native `NtQuerySystemInformation` syscalls per tick**, keeping resident CPU overhead under `0.5%`.
3. **Reversible, Explainable Governance**: Every automated heuristic uses entry/exit hysteresis, snapshots prior kernel process attributes before mutating state, and writes an auditable `LedgerEntry` with a typed `UndoPayload`.

---

## 2. End-to-End Data & Control Flow

```mermaid
flowchart TD
    subgraph Kernel["Windows 11 NT Kernel & Hardware Interfaces"]
        NT5["NtQuerySystemInformation (Class 5: Processes)"]
        NT8["NtQuerySystemInformation (Class 8: Core & DPC Perf)"]
        NT80["NtQuerySystemInformation / Set (Class 80: Standby List)"]
        PWR["powrprof.dll (Power Overlays, Schemes & PERFEPP)"]
        TOP["GetLogicalProcessorInformationEx & CpuSet Info"]
        CTL["Win32 & NT Process Controls (Priority, EcoQoS, IO, Mem, CpuSets, JobCap)"]
        DWM["user32 / dwmapi / Registry (Foreground Window, Idle, Mica & Accent)"]
    end

    subgraph Sys["Rust Kernel-Interface Layer (src-tauri/src/sys/)"]
        TC["TelemetryCollector (Delta CPU, Faults/s, IO/s)"]
        TD["HardwareTopology Discovery"]
        SH["Protected Process Shield & RAII Handle Guards"]
        JM["JobCapManager (Owned Win32 Job Handles)"]
    end

    subgraph Gov["Adaptive Governor Brain (src-tauri/src/governor/)"]
        AP["Autopilot Coordinator Thread (Configurable Tick Loop)"]
        PB["ProBalance 2.0 (Hysteresis CPU & IO Restraint)"]
        ST["SmartTrim 2.0 (Cold Fault-Guarded Memory Governor)"]
        EN["Adaptive Silicon Energy & EPP Governor"]
        RL["Persistent Rule Engine (Fingerprint Deduplicated)"]
        LG["Decision Ledger Ring Buffer (500 Entries + UndoPayload)"]
        CF["Atomic Config Store (%APPDATA%/Arbiter/config.json)"]
    end

    subgraph UI["Tauri v2 + React 19 + Three.js Frontend (src/)"]
        IPC["Typed Tauri IPC (24 Commands & 3 Event Streams)"]
        CVS["HTML5 Canvas 120s Telemetry Ring Chart"]
        WEBGL["3D Silicon Topology Lab (WebGL2 + 2D Matrix)"]
        DECK["Process Control Deck, Memory, Energy & Ledger Views"]
    end

    TOP --> TD
    NT5 --> TC
    NT8 --> TC
    NT80 --> TC
    PWR --> TC
    DWM --> TC

    TD --> AP
    TC --> AP
    CF <--> AP

    AP --> RL
    AP --> PB
    AP --> ST
    AP --> EN

    RL --> SH
    PB --> SH
    ST --> SH
    EN --> PWR
    SH --> CTL
    SH --> JM
    JM --> CTL
    ST --> NT80

    RL --> LG
    PB --> LG
    ST --> LG
    EN --> LG

    AP -->|"arbiter://telemetry"| IPC
    LG -->|"arbiter://ledger"| IPC
    AP -->|"arbiter://theme"| IPC
    IPC <-->|"invoke (Result<T, String>)"| AP

    IPC --> CVS
    IPC --> WEBGL
    IPC --> DECK
```

---

## 3. Layer-by-Layer Engineering Breakdown

### 3.1 `src-tauri/src/sys/` — Unsafe-Isolated Kernel Interface

All raw FFI declarations, struct layouts, and `unsafe` blocks are encapsulated in `sys/`:

| Module | Primary Windows APIs | Architectural Responsibility |
| :--- | :--- | :--- |
| `types.rs` | `serde` (`rename_all = "camelCase"`) | Canonical Rust definitions matching `docs/IPC_CONTRACT.md` verbatim. |
| `safety.rs` | Pure Rust classifier & glob matcher | Hardcoded Protected Process Shield (`is_protected_process`) and zero-regex `*`/`?` case-insensitive pattern matching (`matches_pattern`). |
| `nt.rs` | `ntdll.dll` (`NtQuerySystemInformation`, `NtSetSystemInformation`, `NtQueryInformationProcess`, `NtSetInformationProcess`) | Minimal `#[repr(C)]` native NT struct definitions and 8-byte aligned dynamic buffer (`AlignedBuf`) resizing on `STATUS_INFO_LENGTH_MISMATCH`. |
| `privileges.rs` | `OpenProcessToken`, `GetTokenInformation`, `LookupPrivilegeValueW`, `AdjustTokenPrivileges`, `ShellExecuteW` | Detects elevation, enables `SeDebugPrivilege`, `SeIncreaseBasePriorityPrivilege`, `SeIncreaseWorkingSetPrivilege`, `SeProfileSingleProcessPrivilege`, handles `"runas"` relaunch, and manages `HKCU\...\Run\Quasar`. |
| `topology.rs` | `GetLogicalProcessorInformationEx`, `GetSystemCpuSetInformation`, `GlobalMemoryStatusEx`, Registry | Correlates logical processor indices to Windows `CpuSetId` values, SMT sibling pairs, Intel Hybrid `EfficiencyClass`, L2/L3 cache domains (AMD CCDs), and NUMA nodes. |
| `telemetry.rs` | `NtQuerySystemInformation(5, 8)`, `CallNtPowerInformation`, `GetForegroundWindow`, `GetLastInputInfo` | Resizes contiguous byte buffers dynamically on `STATUS_INFO_LENGTH_MISMATCH` (`0xC0000004`), computes time-normalized per-PID CPU %, $\Delta\text{page faults/s}$, $\Delta\text{I/O KB/s}$, per-core CPU/DPC %, and MHz clocks. |
| `process_ctl.rs` | `SetPriorityClass`, `SetProcessInformation`, `NtSetInformationProcess`, `SetProcessDefaultCpuSets` | Captures pre-mutation `SavedProcessState` for Undo, enforces Protected Process Shield, blocks `REALTIME_PRIORITY_CLASS`, and mutates Priority, EcoQoS, I/O Priority (`33`), Memory Priority (`1..=5`), and Soft CPU Sets via RAII `HANDLE` guards. |
| `jobs.rs` | `CreateJobObjectW`, `SetInformationJobObject`, `AssignProcessToJobObject` | Owns anonymous Job Object handles in `JobCapManager`, applying `JOBOBJECT_CPU_RATE_CONTROL_ENABLE \| JOBOBJECT_CPU_RATE_CONTROL_HARD_CAP` (`CpuRate = pct * 100`) and pruning exited PIDs each tick. |
| `memory.rs` | `GlobalMemoryStatusEx`, `K32GetPerformanceInfo`, `NtQuerySystemInformation(80)`, `NtSetSystemInformation(80)`, `SetProcessWorkingSetSizeEx` | Reads physical/commit memory metrics plus the 8-bucket Standby List breakdown (when elevated), performs guarded per-PID working-set trims, and invokes `MemoryPurgeLowPriorityStandbyList` (`5`) or `MemoryPurgeStandbyList` (`4`). |
| `power.rs` | `PowerEnumerate`, `PowerGetActiveScheme`, `PowerSetActiveScheme`, `PowerRead/WriteAC/DCValueIndex`, `GetProcAddress`, `SetThreadExecutionState` | Dynamically resolves undocumented `PowerGetEffectiveOverlayScheme` and `PowerSetActiveOverlayScheme` exports from `powrprof.dll` at runtime (ensuring compatibility across Windows SDK versions), tunes `PERFEPP`, and manages Keep-Awake state. |
| `theme.rs` | `RegGetValueW` (`Personalize`, `DWM`) | Reads `AppsUseLightTheme` and converts Windows' `ABGR` `AccentColor` `DWORD` into `#RRGGBB`. |

---

### 3.2 `src-tauri/src/governor/` — Deterministic Adaptive State Machine

A single dedicated background thread in `autopilot.rs` drives all closed-loop governance on each `sample_interval_ms` tick (`500–5000 ms`, default `1000 ms`):

1. **Rule Engine (`rules.rs`)**:
   - Evaluates enabled `ProcessRule` patterns against live processes.
   - Supports `ecoQos: "backgroundOnly"`, dynamically enabling `EXECUTION_SPEED` throttling when a matching app leaves foreground focus and lifting it immediately when focused.
   - Deduplicates kernel syscalls by caching applied state fingerprints keyed by `(pid, is_foreground, rule_revision)`.
2. **ProBalance 2.0 (`probalance.rs`)**:
   - **Restraint Gate**: Requires `total_cpu_pct >= probalance_system_load_pct` (default `55%`) AND target process `cpu_pct >= probalance_cpu_threshold_pct` (default `25%`) for **2 consecutive ticks**, while excluding foreground, protected, and rule-exempt (`excludeProbalance`) processes.
   - **Action**: Captures `SavedProcessState`, applies `BelowNormal` priority (plus `EcoQoS` and `IoPriorityLow` if configured), and logs to the Decision Ledger.
   - **Release Hysteresis**: Restores exact saved attributes **immediately** if the process becomes foreground, or after **3 consecutive ticks** below `threshold * 0.5`, or when system-wide CPU drops below `system_load_pct - 15%`.
3. **SmartTrim 2.0 (`smart_trim.rs`)**:
   - **Anti-Thrash Coldness Guard**: Never touches foreground, protected, or `excludeSmartTrim` processes. Requires `memory.load_pct >= smart_trim_pressure_pct` (default `80%`), `working_set_mb >= smart_trim_min_working_set_mb` (default `256 MB`), `cpu_pct < 2.0%`, `page_faults_per_sec <= smart_trim_max_faults_per_sec` (default `5.0/s`), and a `120s` per-PID cooldown.
   - **Two-Stage Escalation**: First demotes `ProcessMemoryPriority` to `2` (`MEMORY_PRIORITY_LOW`) so the NT Memory Manager reclaims cold pages organically; only invokes `SetProcessWorkingSetSizeEx` if memory pressure reaches `>= threshold + 5%` while the process remains cold.
4. **Config Persistence (`config.rs`)**:
   - Writes serialized JSON to `%APPDATA%\Arbiter\config.json.tmp` and atomically renames over `config.json` to prevent partial/corrupted files on power loss.

---

## 4. Adaptive Workload & Silicon Energy State Machine

`governor::energy` classifies workstation activity from live telemetry (`total_cpu_pct`, foreground/child build tree CPU usage, `power.idle_seconds`, `power.on_ac_power`, and `power.battery_saver`) with multi-tick transition hysteresis so Windows Power Overlays and CPU `PERFEPP` registers never oscillate rapidly.

```mermaid
stateDiagram-v2
    [*] --> Interactive

    state "Interactive Desktop (Balanced Overlay, EPP ~35-45)" as Interactive
    state "Heavy Compute / Build (Best Performance Overlay, EPP ~10-15 on AC)" as HeavyCompute
    state "Idle / Away (Best Power Efficiency Overlay, EPP ~80)" as Idle
    state "Battery Saving (Best Power Efficiency Overlay, EPP ~80-85)" as BatterySaving

    Interactive --> HeavyCompute : Sustained CPU >= 70% or active foreground compute tree
    HeavyCompute --> Interactive : Aggregate CPU < 45% for hysteresis window & user active

    Interactive --> Idle : idleSeconds >= idleSaverSeconds & low CPU load
    HeavyCompute --> Idle : Build finishes & idleSeconds >= idleSaverSeconds
    Idle --> Interactive : Keyboard / mouse input (idleSeconds resets)

    Interactive --> BatterySaving : Switched to DC with Battery Saver or Quiet intent
    HeavyCompute --> BatterySaving : Unplugged into Battery Saver / Quiet intent
    Idle --> BatterySaving : DC power transition under Battery Saver
    BatterySaving --> Interactive : AC power restored or Battery Saver cleared
```

### Intent Mode Policy Matrix

| User Intent Mode | Primary Optimization Target | Windows Power Overlay (AC) | Target `PERFEPP` (AC / DC) | ProBalance & Background Policy |
| :--- | :--- | :--- | :--- | :--- |
| **`adaptive`** *(Default)* | Dynamic transitions across `Interactive`, `HeavyCompute`, `Idle`, and `BatterySaving` | Tracks detected state (`balanced` / `performance` / `efficiency`) | `10–80` dynamic | Standard hysteresis + IdleSaver memory priority demotion |
| **`focus`** | Zero UI, audio, or input micro-stutter during multitasking & calls | `balanced` | `30` / `50` | Strict foreground protection + background EcoQoS & Low I/O |
| **`throughput`** | Sustained compilation, rendering, encoding, and local AI inference | `performance` | `0–10` / `35` | Protects foreground + active build/compute trees from demotion |
| **`quiet`** | Minimal fan acoustics, cool silicon thermals, and battery longevity | `efficiency` | `80` / `85` | Broad background restraint + conservative boost ramp |

---

## 5. UAC Elevation & Decision Ledger Undo Sequence

Every state-changing command returns a `LedgerEntry` while storing a private `UndoPayload` inside `governor::ledger` (ring buffer capped at 500 entries) so users can inspect *why* an action occurred and revert it cleanly.

```mermaid
sequenceDiagram
    actor User
    participant UI as React 19 UI (Tauri WebView2)
    participant Cmd as Tauri IPC (commands.rs)
    participant Gov as Governor & Ledger
    participant Sys as sys (Win32 / ntdll / powrprof)

    Note over User,Sys: Flow A — Reversible Action & One-Click Undo
    User->>UI: Set Process Priority / ProBalance Restraint Fires
    UI->>Cmd: invoke("apply_process_action", req)
    Cmd->>Sys: capture_process_state(pid)
    Sys-->>Cmd: SavedProcessState (prior Priority, EcoQoS, IO, MemPrio)
    Cmd->>Sys: set_priority / set_eco_qos (RAII Handle + Shield Check)
    Sys-->>Cmd: Ok("SetPriorityClass(BELOW_NORMAL_PRIORITY_CLASS)")
    Cmd->>Gov: record(LedgerEntry + UndoPayload)
    Gov-->>UI: emit("arbiter://ledger", entry)
    User->>UI: Click "Undo" on LedgerEntry #42
    UI->>Cmd: invoke("undo_ledger_entry", { entryId: 42 })
    Cmd->>Gov: take_undo_payload(42)
    Cmd->>Sys: Restore SavedProcessState (Priority, EcoQoS, IO, MemPrio)
    Sys-->>Cmd: Ok("Restored prior process state")
    Cmd->>Gov: record(Undo LedgerEntry)
    Gov-->>UI: LedgerEntry confirmation

    Note over User,Sys: Flow B — Explicit UAC Administrator Relaunch
    User->>UI: Click "Restart Elevated (UAC)"
    UI->>Cmd: invoke("request_elevation")
    Cmd->>Sys: relaunch_elevated() via ShellExecuteW("runas", current_exe)
    Sys-->>User: Windows UAC Consent Prompt
    Cmd->>Cmd: Cleanly exit un-elevated process on spawn success
    Sys->>Sys: New Elevated Instance runs init_privileges() (SeDebug, SeProfileSingleProcess...)
```

---

## 6. Native Windows 11 Windowing & WebGL2 Lifecycle

1. **DWM Mica Integration (`src-tauri/src/lib.rs`)**:
   - Configures the root `HWND` with frameless transparent composition, applying `DWMWA_SYSTEMBACKDROP_TYPE = DWMSBT_MAINWINDOW` (`2`) and synchronizing `DWMWA_USE_IMMERSIVE_DARK_MODE` (`20`) whenever the OS theme or user `themePreference` changes.
2. **3D Silicon Topology Lab (`src/components/SiliconCanvas.tsx`)**:
   - Builds a hardware-proportional 3D die layout directly from `HardwareTopology`: logical cores are clustered by `cacheDomainId` (CCDs) and styled by `coreKind` (`P-Core` vs. `E-Core` vs. `SMT sibling`).
   - Uses `ResizeObserver` on the host container, pauses the `requestAnimationFrame` loop whenever `document.hidden` is true (e.g., minimized to the System Tray) or `prefers-reduced-motion: reduce` is active, and explicitly calls `.dispose()` on every Three.js `BufferGeometry`, `Material`, and `WebGLRenderer` on unmount to guarantee zero GPU memory leaks.

---

## 7. Future Architectural Evolution (v2 Split-Service Option)

Following Ponytail discipline, Quasar `v1.0` ships as a unified single-binary Tauri desktop application (`asInvoker` by default, one-click UAC elevation when cross-session/Standby-List privileges are desired). For enterprise multi-user deployments requiring permanent background governance without an elevated GUI process:
- `src-tauri/src/sys/` and `src-tauri/src/governor/` are already cleanly decoupled from Tauri windowing types and can be hosted inside a `LocalSystem` Windows Service (`arbiter-svc.exe`), exposing the exact `docs/IPC_CONTRACT.md` JSON protocol over an ACL-restricted Named Pipe (`\\.\pipe\ArbiterGovernor`) to an unprivileged `asInvoker` UI client.
