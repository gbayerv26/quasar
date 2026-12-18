# Quasar — System Effects, Windows APIs & Safety Architecture

This guide documents **everything Quasar reads or changes on Windows 11**, the exact Ring-3 APIs it uses, what effects you can expect in daily use, and how every modification can be reversed cleanly.

---

## 1. Core Safety Model (100% Ring-3)

Quasar operates strictly in **Windows User Mode (Ring 3)**:

- **Zero kernel drivers (`.sys`):** No unsigned drivers, no vulnerable Bring-Your-Own-Vulnerable-Driver (BYOVD) blobs, no interference with Windows Memory Integrity (HVCI) or game anti-cheats.
- **Protected Process Shield (`src-tauri/src/sys/safety.rs`):** Every mutating process command (`set_priority`, `set_affinity`, `set_eco_qos`, `trim_working_set`, `set_cpu_cap`, `probalance_restrain`) passes through a central `guard(pid, name)` check that blocks:
  - PID `0` (System Idle) and PID `4` (NT Kernel)
  - Critical OS processes: `System`, `Registry`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`, `lsass.exe`, `svchost.exe`, `dwm.exe`, `winlogon.exe`, `fontdrvhost.exe`, `Memory Compression`, `audiodg.exe`
  - Security & Anti-Cheat services: `MsMpEng.exe`, `SecurityHealthService.exe`, `EasyAntiCheat*`, `BEService.exe`, `vgc.exe`, `vgtray.exe`
  - Quasar itself (`std::process::id()`, `quasar*.exe`, `arbiter.exe`)
- **Decision Ledger & Reversibility:** Every action records its before/after state in the local Decision Ledger (`%APPDATA%\dev.quasar.governor\`) with 1-click **Undo** and a global **Restore Windows Defaults** reset.

---

## 2. Subsystem-by-Subsystem Breakdown

### A. ProBalance (Multi-Primitive Dynamic CPU Restraint)
- **How it works:** Continuously monitors per-process CPU saturation, kernel DPC latency EWMA, active voice/video calls, and the active foreground window (`GetForegroundWindow` + `GetWindowThreadProcessId`). When a background process sustains heavy CPU above the adaptive threshold while the system is busy, Quasar lowers its scheduling class (`SetPriorityClass` → `BELOW_NORMAL_PRIORITY_CLASS`), applies Low I/O priority (`ProcessIoPriority`) and Windows 11 Efficiency Mode (`ProcessPowerThrottling` / EcoQoS), and—on hybrid P/E-core CPUs when saturation persists across multiple ticks without a conflicting user rule—soft-steers it onto Efficiency Cores (`SetProcessDefaultCpuSets`). An online DPC-latency EWMA automatically tightens thresholds by up to 5% during kernel interrupt spikes.
- **Effect on your PC:** Background tasks (compilers, browser tabs, updaters, archive extractors, cloud sync) still finish their work, but stop causing mouse stutter, audio crackle, or 1% low FPS drops in your active window.
- **Persistence:** **Temporary / in-memory only.** Original priorities, I/O priority, EcoQoS, and default CPU sets restore automatically as soon as load subsides, the process gains focus, or Quasar exits.

### B. SmartTrim (PI Pressure-Controlled & Memory-Fit Working-Set Relief)
- **How it works:** Tracks a rolling **Memory-Fit** working-set stability profile (EWMA working set, working-set churn MAD, and page-fault EMA) per PID alongside a **TMO-inspired Proportional-Integral (PI) memory-pressure controller**. Actively churning or refaulting apps are automatically skipped or deprioritized; if a recently trimmed process starts refaulting, refault-stall backoff immediately pauses further trimming. Eligible stagnant cold background processes receive Stage 1 memory priority demotion (`ProcessMemoryPriority = 2`) and, under sustained or elevated pressure, Stage 2 working-set trimming (`SetProcessWorkingSetSizeEx`). With elevation, users can also trigger safe Priority 0–2 Standby List relief on demand.
- **Effect on your PC:** Reclaims genuinely cold bloated pages without thrashing active workloads — visible immediately in the **Event Horizon Reclamation Core** (`-XXX MB trimmed`). Especially helpful on 16 GB systems running heavy browsers, Electron apps, WSL (`vmmem`), and games side-by-side.
- **Persistence:** **In-memory only.** Active pages remain resident; trimmed idle pages fault back transparently if an app needs them again.

### C. CPU Affinity, Job Object CPU Caps & EcoQoS
- **How it works:**
  - **Affinity / Hybrid Core Pinning:** Uses `SetProcessAffinityMask` with real detected P-Core / E-Core / CCD topology (`GetLogicalProcessorInformationEx`).
  - **CPU Percentage Cap:** Uses Windows Job Objects (`CreateJobObjectW` + `SetInformationJobObject` with `JobObjectCpuRateControlInformation`) to hard-cap runaway background apps to a chosen CPU percentage.
  - **EcoQoS:** Applies Windows 11 Efficiency Mode (`PROCESS_POWER_THROTTLING_EXECUTION_SPEED`), steering background work onto E-cores on hybrid CPUs and reducing power draw/heat.
- **Effect on your PC:** Keeps noisy background tasks pinned off your primary gaming/creator P-cores and prevents thermal fan spikes.
- **Persistence:** Active while running (or automatically reapplied on launch for processes you explicitly save in **Rules**).

### D. Adaptive Intent & Hardware Energy Control (EPP)
- **How it works:** Reads AC/DC power state (`GetSystemPowerStatus`) and tunes Windows Power Schemes & Intel/AMD **Energy Performance Preference (`PROCEPP` / `PowerWriteACValueIndex` & `PowerWriteDCValueIndex` + `PowerSetActiveScheme`)**.
- **Intent Modes:**
  - **Adaptive Auto:** Automatically shifts between balanced desktop, high-responsiveness Gaming (when a fullscreen/tagged game is focused), and low-noise efficiency.
  - **Gaming / Work / Creator / Silent:** Dedicated presets balancing boost clocks, ProBalance aggressiveness, and fan acoustics.
- **Effect on your PC:** Faster clock ramp-up and lower scheduling jitter on AC/Gaming; quieter thermals and measurably better battery life on laptops running on DC.
- **Reversibility:** Switching back to **Balanced** or clicking **Restore Windows Defaults** resets EPP and power plan indexes cleanly.

### E. Ring-3 GPU & CPU Topology Telemetry
- **How it works:**
  - **GPU:** Queries `IDXGIFactory4` / `IDXGIAdapter3` for exact dedicated VRAM budget/usage, then dynamically probes `atiadlxx.dll` (AMD ADL2) or `nvml.dll` (NVIDIA NVML) via `LoadLibraryW` for live GPU utilization, temperature, power draw, fan RPM, and core/memory clocks. Runs in **~0.40 ms** with zero external subprocesses.
  - **CPU & DPC:** Samples `NtQuerySystemInformation` (`SystemProcessorPerformanceInformation`) and `CallNtPowerInformation` (`ProcessorInformation`) for real per-core load, DPC/ISR percentage, and live MHz.
- **Effect on your PC:** **Strictly read-only.**

### F. NVMe / SSD Storage Health & Safe ReTrim
- **How it works:** Queries Windows Storage CIM classes (`MSFT_PhysicalDisk`, `MSFT_StorageReliabilityCounter`) for real NVMe/SSD temperatures, media type, and wear level. Clicking **ReTrim** invokes Windows' native `Optimize-Volume -DriveLetter <X> -ReTrim`.
- **Effect on your PC:** Reclaims invalidated NAND flash blocks so SSD write speeds stay crisp without unnecessary full defragmentation (HDD defrag is never run on SSDs).

### G. Network Stack, Dual-Stack DNS/DoH & NIC Tuning
- **How it works (Elevated):**
  - **DNS Benchmark:** Measures real UDP DNS query round-trip medians across Cloudflare (`1.1.1.1`), Google (`8.8.8.8`), Quad9 (`9.9.9.9`), and AdGuard (`94.140.14.14`).
  - **Dual-Stack DNS + DoH:** Applies both IPv4 and IPv6 resolvers via `Set-DnsClientServerAddress` by numeric `InterfaceIndex` and registers encrypted DNS-over-HTTPS templates via `Set-DnsClientDohServerAddress` / `Add-DnsClientDohServerAddress`.
  - **NIC Advanced Properties:** Dynamically queries the active adapter's real supported keywords (`Get-NetAdapterAdvancedProperty`), exposing only allowlisted, adapter-appropriate Wi-Fi vs Ethernet controls (e.g., Interrupt Moderation, Energy Efficient Ethernet, Roaming Aggressiveness, MIMO Power Save).
  - **TCP Stack & Congestion Provider:** Uses locale-independent Windows CIM (`Get-NetTCPSetting`, `Set-NetTCPSetting`, `Get-NetOffloadGlobalSetting`, `Set-NetOffloadGlobalSetting`). If enabling `BBR2` on Windows 11, Quasar performs an atomic loopback MTU safety verification and automatically rolls back to `CUBIC` if the OS build exhibits the known Windows 11 BBR2 loopback quirk.
  - **QoS DSCP Policies:** Creates persistent policies in `-PolicyStore PersistentStore` so gaming/voice traffic receives clean priority markings.
- **Reversibility:** Every network change logs an undo snapshot and can be reverted individually in the Ledger or globally via **Restore Windows Defaults**.

### H. Startup Manager & Silent Elevated Autostart
- **Startup Manager:** Inspects standard Windows Run keys (`HKCU`/`HKLM` `Run` & `StartupApproved`) so you can safely toggle noisy login apps without deleting registry entries permanently.
- **Silent Elevated Autostart (Opt-in):** Creates a single Task Scheduler logon entry (`ONLOGON`, `RL HIGHEST`) pointing to the current Quasar executable so Quasar can launch straight into the System Tray without showing a UAC prompt at every sign-in. Disabling the toggle deletes the scheduled task cleanly.

---

## 3. Standard Mode vs Elevated (Administrator) Mode

| Capability | Standard User | Administrator (Elevated) |
| --- | :---: | :---: |
| Live Singularity & 3D Silicon Micro-Die Telemetry | ✅ | ✅ |
| GPU Telemetry (DXGI + AMD ADL2 / NVIDIA NVML) | ✅ | ✅ |
| Process Explorer & Top Load Inspection | ✅ | ✅ |
| SmartTrim & EcoQoS on User Processes | ✅ | ✅ |
| ProBalance on All Non-Protected Processes | Partial (own session) | ✅ Full |
| Hardware EPP & Power Scheme Tuning | Read-only | ✅ Full |
| NVMe ReTrim & Storage Health Details | Read-only | ✅ Full |
| NIC Properties, Dual-Stack DNS/DoH & TCP Stack | Read-only | ✅ Full |
| Silent Elevated Autostart Task | — | ✅ Full |
