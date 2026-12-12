# Quasar — System Effects, Windows APIs & Safety Architecture

This guide covers the Windows controls used by Quasar. See the [1.1.0 engineering notes](V1_1_ENGINEERING.md) for tray measurements, scheduling decisions and memory examples.

## 1. Core safety model

Quasar operates strictly in **Windows User Mode (Ring 3)**:

- **User mode.** Quasar installs no kernel driver. Windows permissions and other software can restrict which controls are available.

- **Protected Process Shield (`src-tauri/src/sys/safety.rs`):** Every mutating process command (`set_priority`, `set_affinity`, `set_eco_qos`, `trim_working_set`, `set_cpu_cap`, `probalance_restrain`) passes through a central `guard(pid, name)` check that blocks:
  - PID `0` (System Idle) and PID `4` (NT Kernel)
  - Critical OS processes: `System`, `Registry`, `smss.exe`, `csrss.exe`, `wininit.exe`, `services.exe`, `lsass.exe`, `svchost.exe`, `dwm.exe`, `winlogon.exe`, `fontdrvhost.exe`, `Memory Compression`, `audiodg.exe`
  - Security & Anti-Cheat services: `MsMpEng.exe`, `SecurityHealthService.exe`, `EasyAntiCheat*`, `BEService.exe`, `vgc.exe`, `vgtray.exe`
  - Quasar itself (`std::process::id()`, `quasar*.exe`, `arbiter.exe`)
- **Decision Ledger.** Inspect actions and results locally. Undo is available when Quasar records a corresponding recovery action. A reset cannot reconstruct the exact pages that were in RAM or every previous Windows setting.

## 2. Subsystem-by-subsystem breakdown

### A. ProBalance

[ProBalance](../src-tauri/src/governor/probalance.rs) waits for sustained CPU contention. It can request `BELOW_NORMAL_PRIORITY_CLASS`, low I/O priority and EcoQoS. The CPU threshold responds to a moving average of DPC and interrupt activity. The foreground process tree, protected processes, exclusions and detected call apps are filtered before restraint.

On hybrid processors, a third active restraint sample can trigger `SetProcessDefaultCpuSets` for efficiency cores if no user rule matches. When focus changes to that app, the governor releases its restraint. CPU Set release returns the process to default scheduling. It does not reconstruct an earlier selection made by a different utility.

### B. SmartTrim

[SmartTrim](../src-tauri/src/governor/smart_trim.rs) monitors changes in process working sets and page faults. A proportional–integral controller adjusts the number of candidates with memory pressure. The governor skips busy or unstable candidates, reduces memory priority to 2 and can request `SetProcessWorkingSetSizeEx` under higher or sustained pressure.

The two-minute cooldown limits repeat attempts. Repeated high fault rates after selection can pause further action. Undo can restore memory priority when recorded. Windows controls when pages return to the working set, so resuming a trimmed app may take longer.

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
