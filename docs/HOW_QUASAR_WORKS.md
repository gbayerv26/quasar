# How Quasar Works

> A plain-English and technical end-to-end guide to **Quasar** as it runs today: a **100% pure Rust** Windows 11 Hardware, Storage, Network & Process Governor — with **zero WebView2, zero Tauri, zero Chromium, zero JS/TS/HTML/CSS, and zero kernel drivers**.

If you want to understand *what actually happens* from the moment you double-click `quasar.exe` to the moment Quasar keeps a background compiler from stuttering your game or trims cold RAM, start here.

- New to Quasar? Read the [**User Guide**](USER_GUIDE.md) for everyday controls, views, and tuning.
- Building or modifying the code? Read the [**Architecture Specification**](ARCHITECTURE.md) for deep module and rendering internals.

---

## 1. The Big Picture (In Plain English)

Quasar is a single native Windows 11 desktop app written completely in Rust (`eframe 0.38.1` + `egui 0.38.1` + `wgpu 30.0.2` on DirectX 12). Think of it as an **autopilot copilot for Windows 11**:

1. **It watches, gently.** Every second (or every 2.5 s when idle in the tray), it asks Windows for a snapshot of your CPU cores, interrupt latency (DPC/ISR), RAM buckets, running processes, GPU, storage throughput, and network latency using fast, built-in Windows APIs.
2. **It keeps your active app responsive.** If a background app hogs the CPU or hammers your disk while you are actively working, gaming, or on a video call, **ProBalance 3.5** temporarily lowers its priority, puts it in Windows Efficiency Mode (**EcoQoS**), and on hybrid CPUs can steer persistent background hogs to **E-cores**. The moment load drops or you focus that app, Quasar releases it automatically.
3. **It relieves memory pressure before Windows stutters.** When RAM fills up, **SmartTrim 2.5** looks strictly for *cold, idle, non-foreground* background apps that are not actively paging, demotes their memory priority, and only trims their working set when pressure climbs higher. If recently trimmed apps start refaulting back from disk, it backs off automatically.
4. **It tunes CPU power responsiveness.** The **Energy Governor** watches whether you are on wall power (AC) or battery and what kind of workload you are running (`Interactive`, `HeavyCompute`, `Idle`, or `BatterySaving`), then adjusts the Windows Power Overlay and Intel/AMD **Hardware EPP** (`0–100`).
5. **It optimizes PCIe interrupt routing & link latency (v3.0.0).** The **Interrupts & PCIe (MSI-X)** subsystem queries `pci.sys` hardware capabilities and live `ALLOC_LOG_CONF` IRQ allocations, displays real per-core DPC/ISR load (spotting Core-0 bottlenecks), and offers a dry-run **Smart IRQ Balance** plan to isolate GPU, USB xHCI, NIC, and Audio onto distinct physical P-Cores / CCD 0 cores off Core 0 — backed by an immutable hardware safety shield and atomic factory rollback (`%APPDATA%\Arbiter\interrupt_backup.json`).
6. **It explains and reverses every action.** Every automated or manual change goes into the **Decision Ledger** (ring buffer of up to 500 entries) with the exact Windows API called, the reason, and a 1-click **Undo** (when reversible). Every view also ships a plain-English **`? Guide`** popover and inline **`?`** tooltips.
7. **It stays out of your way — single-instance, game-aware & auto-updating (v3.2.0).** All governance lives in **Ring-3 user mode** (zero custom drivers — safe with anti-cheat and Windows Core Isolation / HVCI). Quasar enforces a single running process per Windows session (re-launching interactively restores and focuses the active window from the tray), protects active games from trimming or restraint, releases offscreen GPU textures when hidden (`0%` GPU), slows polling to `2.5s` when idle, and trims its own working set. Both the pure-Rust **Setup Installer** (`Quasar-v3.2.0-Setup.exe`) and the **Portable** build use an official battery-safe, unlimited-runtime Windows Task Scheduler XML logon task (`QuasarElevatedBoot`) so Quasar starts silently on every boot with zero UAC prompts, and check GitHub Releases automatically on every app open and startup with native WinHTTP + BCrypt SHA-256 verification and atomic `.old` rollback.

---

## 2. Startup Lifecycle: What Happens When You Launch Quasar

| Step | Where It Happens | What Actually Happens |
| --- | --- | --- |
| **1. Windows UAC Manifest** | `build.rs` (`winresource 0.1`) | The executable embeds an XML manifest requesting `requireAdministrator` and `PerMonitorV2` DPI awareness, so Quasar launches elevated automatically to unlock Ring-3 privileges (`SeDebugPrivilege`, Standby P0–P7, TCP/DoH, cross-session control). |
| **2. Config & Launch Mode** | `src/main.rs` + `src/governor/config.rs` | Loads `%APPDATA%\Arbiter\config.json` (falling back to safe defaults if missing/corrupt). Checks `config.start_minimized`, `--minimized`, or `--tray` to decide whether to start hidden in the System Tray. |
| **3. Lean DX12 Setup** | `src/main.rs` (`build_lean_wgpu_config`) | Locks `wgpu` to **DirectX 12 only** (overrideable via `WGPU_BACKEND`) using the lightweight **FXC** shader compiler (`Dx12Compiler::Fxc`), `PowerPreference::LowPower`, `MemoryHints::MemoryUsage`, `SurfaceConfig::LOW_LATENCY`, and `max_texture_dimension_2d: 4096`. This prevents Windows from loading Vulkan, OpenGL, and DXC compiler DLLs simultaneously alongside DX12. |
| **4. Engine Bootstrap** | `src/governor/autopilot.rs` (`ArbiterEngine::new`) | Enables available token privileges (`SeDebugPrivilege`, `SeIncreaseBasePriorityPrivilege`, `SeIncreaseWorkingSetPrivilege`, `SeProfileSingleProcessPrivilege`), discovers CPU topology (P-cores, E-cores, SMT, CCD/L3 cache domains, NUMA nodes), takes an initial telemetry snapshot, and feeds hybrid E-core CPU Set IDs to `ProBalanceGovernor`. |
| **5. UI & GPU Init** | `src/app.rs` (`QuasarApp::new`) | Initializes `SingularityGpuResources` and `SiliconDieGpuResources` WGSL pipelines, extracts the native Win32 `HWND` to apply Windows 11 DWM Mica/Acrylic & rounded corners, loads crisp system fonts (`Segoe UI` + `Cascadia Mono`, dropping unused bundled fallback fonts to save RAM), creates the native `tray-icon` System Tray icon, and starts the background `arbiter-governor` thread. |
| **6. Non-Blocking Initial Fetches** | `src/app.rs` | Spawns background threads for slower queries (power plans, TCP stack, NIC properties, QoS policies, DirectX graphics flags) so the window opens immediately without blocking. |
| **7. Post-Startup Trim & Auto-Update Check** | `src/app.rs` + `src/sys/updater.rs` | Cleans up any previous `.old` binary left by a self-update, checks GitHub Releases (`releases/latest`) on a background thread via native WinHTTP (verifying `.sha256` with Windows BCrypt and atomically swapping + relaunching if a newer version is published and `autoUpdateEnabled` is on), and 3 seconds after startup runs a one-shot `SetProcessWorkingSetSizeEx(-1, -1)` trim on itself to release startup scratch memory. |

---

## 3. Runtime Loop: Two Separated Locks Keep the UI Snappy

Slow Windows probes (DXGI, SMART/storage queries, ICMP pings, `OpenProcess`) can take tens or hundreds of milliseconds. To make sure they **never** stall UI clicks, sliders, or window drags, `ArbiterEngine` splits its mutable state into two separate mutexes:

```text
┌──────────────────────────────┐        ┌────────────────────────────────────────┐
│  Background Thread           │        │  UI Thread (eframe / egui / wgpu)      │
│  ("arbiter-governor")        │        │                                        │
│                              │        │  • Renders Singularity / Micro-Die     │
│  1. Lock `collector` mutex   │        │  • Reads latest snapshot copy          │
│     -> sample OS telemetry   │        │  • Sends user actions on worker        │
│     (slow probes live here)  │        │    threads via `std::sync::mpsc`       │
│  2. Unlock `collector`       │        │  • Only locks `inner` briefly for      │
│  3. Lock `inner` mutex       │        │    config edits / rule saves / undo    │
│     -> run governor pipeline │        └────────────────────────────────────────┘
│     -> update snapshot       │
│  4. Send EngineEvent via     │
│     mpsc channel (when UI    │
│     is active) + repaint     │
└──────────────────────────────┘
```

### Adaptive Polling Cadence

| State | Polling Interval | GPU Rendering |
| --- | --- | --- |
| **Window visible** (or system under load: CPU ≥ 45%, RAM ≥ 78%, or a process is actively restrained) | Configured `sample_interval_ms` (default **1000 ms**, selectable `500 / 1000 / 2000 / 3000 ms`) | Active (`Singularity`: 60 FPS interacting, 30 FPS AC idle, 24 FPS battery idle; `CPU Micro-Die`: 60 FPS dragging, 30 FPS AC idle, 20 FPS battery idle) |
| **Hidden in System Tray & idle** | Stretched to **≥ 2500 ms** (`sleep` in 200 ms slices so shutdown/wakeup is instant) | **Paused (`0%` GPU)** — offscreen render targets released via `release_offscreen()` |

---

## 4. What Happens on Every Governor Tick

Inside `ArbiterEngine::run_single_tick`, after `TelemetryCollector::sample` completes outside `inner`, Quasar runs five steps in a strict order:

1. **Prune Dead Job Objects & Classify Workload**
   - `JobCapManager::prune_dead` drops kernel Job Object handles for exited processes.
   - `EnergyGovernor::classify_workload` classifies the PC into `Interactive`, `HeavyCompute` (CPU ≥ 65%, or CPU ≥ 35% with a known compiler/encoder/renderer such as `rustc.exe`, `cargo.exe`, `cl.exe`, `ffmpeg.exe`, `blender.exe`, etc. at ≥ 15% CPU), `Idle` (idle ≥ `idle_saver_seconds` & CPU < 20% & Keep-Awake off), or `BatterySaving` (on battery with Battery Saver or ≤ 25% charge).
   - Workload transitions require **3 consecutive ticks** (hysteresis) so brief spikes do not flap your power plan.

2. **Persistent Process Rules** (`src/governor/rules.rs`)
   - User-defined wildcard rules (e.g. `node*.exe`, `ffmpeg.exe`) run first.
   - A rule can set CPU priority (`Idle`–`High`, never `Realtime`), EcoQoS, I/O priority, Memory Priority (`1–5`), Soft CPU Set preset (`pCores`, `eCores`, `ccd0`, `ccd1`, `noSmt`, `custom`), CPU rate cap (`1–100%`), and exclusions from ProBalance or SmartTrim.

3. **ProBalance 3.5** (`src/governor/probalance.rs`)
   - **Hysteresis:** Engages after **2 consecutive high ticks** and releases after **3 consecutive low ticks** (or immediately when the process becomes the foreground window or exits).
   - **Thresholds (defaults):** Per-process CPU ≥ **25%**, System Load ≥ **55%**, I/O flood ≥ **25,000 KB/s**.
   - **Intent & Call Awareness:** `Focus` mode tightens CPU threshold × 0.75 (min 10%) and System Load − 10% (min 25%). When **Call-Aware ProBalance** is on (default), active `zoom.exe`, `teams.exe`, `ms-teams.exe`, `discord.exe`, `obs64.exe`, or `webex*.exe` (> 1% CPU) are shielded *and* restraint thresholds tighten by 5% so background hogs cannot ruin your call.
   - **DPC EWMA tightening:** If smoothed kernel DPC latency exceeds `1.5%`, the CPU restraint threshold tightens automatically by up to `5%`.
   - **Actions:** Lowers priority to `BelowNormal`, optionally lowers I/O priority to `Low`, engages EcoQoS (`on`), and on hybrid CPUs steers persistently saturated hogs (3+ active ticks without a user rule) to **E-cores** via `SetProcessDefaultCpuSets`.
   - **Background Browser EcoQoS:** On by default; applies EcoQoS + Memory Priority `2` to unfocused browser/Electron workers (`chrome.exe`, `msedge.exe`, `brave.exe`, `firefox.exe`, `opera.exe`, `vivaldi.exe`, `discord.exe`, `slack.exe`, `spotify.exe`, `teams.exe`, `ms-teams.exe`) after 3 ticks.
   - **Multi-Instance Balancer:** On by default; if **4 or more** instances of the same executable collectively use ≥ **40% CPU**, demotes the heaviest ones to `BelowNormal` until remaining un-demoted CPU drops below 40%.
   - **Foreground Boost:** Off by default; when enabled, boosts the focused foreground window to `AboveNormal` and restores its previous priority when focus leaves.
   - **Manual Deferral:** Manual user edits defer ProBalance on that PID so the governor does not immediately overwrite your choice.

4. **SmartTrim 2.5** (`src/governor/smart_trim.rs`)
   - **Trigger (defaults):** RAM load ≥ **80%**, working set ≥ **256 MB**, page faults ≤ **5.0 /s**, CPU < **2.0%**, never foreground, never protected, **120 s cooldown** per PID.
   - **Memory-Fit Stability Tracking:** Tracks an EWMA working set, churn MAD, and fault EMA per PID. Actively oscillating apps (churn ratio > 15% after ≥ 2 ticks) are skipped so Quasar trims genuinely stagnant bloat instead of busy heaps.
   - **TMO-Inspired PI Pressure Controller & Refault Backoff:** Scales the trim budget from **1 to 4 processes per tick** as pressure persists. If a recently trimmed app starts refaulting heavily (≥ `max(max_faults * 2, 8)` faults/s), `refault_backoff` pauses trimming automatically.
   - **Two Stages:**
     - *Stage 1* (≥ pressure threshold): Demotes Memory Priority to `2` (Low) via `SetProcessInformation(ProcessMemoryPriority)`.
     - *Stage 2* (≥ pressure threshold + 5%, or PI integral ≥ 10): Also calls `SetProcessWorkingSetSizeEx(-1, -1)` to trim cold pages out of the working set.

5. **Adaptive Energy Governor** (`src/governor/energy.rs`)
   - Synchronizes `Keep-Awake` (`PowerSetRequest` / `SetThreadExecutionState`).
   - Computes target Windows 11 Power Overlay (`efficiency` / `balanced` / `performance`) and Hardware **EPP** (`0–100`) from your **Intent Mode** (`adaptive`, `focus`, `throughput`, `quiet`), detected workload, and AC/battery state.
   - Manual overlay or EPP changes pause automatic Energy overrides for **5 minutes** (`300_000 ms`) so Quasar never fights your slider.

6. **Vitality Score & Theme Watch**
   - Computes the 0–100 **Vitality Score**:
     - `35%` CPU headroom (`100 − max(0, cpu − 20) × 1.15`, clamped `10..=100`)
     - `25%` DPC/ISR health (`100 − max(0, dpc − 0.5) × 14`, clamped `0..=100`)
     - `25%` RAM pressure (`100 − max(0, ram − 60) × 2.5`, clamped `0..=100`)
     - `15%` Network bufferbloat grade (`Crisp` = 100, `Good` = 82, `Elevated` = 42 or 25 if ping > 120 ms, unknown = 85)
   - Sets `dpc_alert = total_dpc_pct >= 5.0`.
   - Checks Windows Light/Dark mode and accent color changes; emits `EngineEvent::Theme` if they changed.

---

## 5. How the Native GPU Visualizations Work

Both live 3D views run directly inside `eframe::egui_wgpu` using custom **WGSL** shaders compiled via DirectX 12 **FXC**:

### Singularity × 5D Tesseract Bulk (`src/gpu/singularity.rs`)
- **Pass 1:** 84-step Schwarzschild geodesic integrator baked into 3 MRT `Rgba16Float` targets with 8-tap Golden-Angle Vogel-Disk supersampling across the Event Horizon and Photon Ring band.
- **Pass 2:** Dual-epoch logarithmic-spiral Keplerian accretion plasma with linear-HDR blackbody radiation, relativistic Doppler beaming, and 3D flared volumetric corona (driven by live CPU load & clocks).
- **Passes 3–6:** 3-level Dual-Kawase HDR bloom pyramid (`1/2 → 1/4 → 1/8`).
- **Pass 7:** High-DPI composite with analytical Event Horizon, Einstein Photon Ring (shimmers with live **DPC/ISR latency**), gravitationally lensed starfield/nebula, shockwave caustic ring on interventions, anamorphic streak, vignette, and **Cinema AgX** tone mapping.
- **Pass 8:** 3D additive overlay: 5D Penteract (80 edges), inner 4D Tesseract (32 edges), 48 bulk light-strings, up to 28 orbiting process satellites, and up to 16 Event Horizon infall spirals with curved wakes whenever processes exit, get trimmed, or get restrained.

### 3D Silicon Micro-Die (`src/gpu/silicon_die.rs`)
- Renders a depth-buffered offscreen 3D hardware package derived from your **actual detected CPU topology** (`GetLogicalProcessorInformationEx`).
- Includes fiberglass PCB substrate with copper/accent traces, brushed titanium IHS bezel, CCD pedestals & metallic I/O die, instanced decoupling capacitors, live Gaussian thermal/load heatmap shader (up to 64 cores), elevated micro-etched core tiles, animated L3 cache ring / cross-CCD pulses, and a pulsing selected-core reticle.
- Offscreen GPU textures are automatically released when you leave the `CPU Micro-Die` view or minimize to the tray.

---

## 6. How Safety, Undo, and Persistence Work

- **Protected Process Shield (`src/sys/safety.rs`):** Every mutating API calls `safety::guard(pid, name)` before touching a process. Hard-coded protection blocks PID `0`, PID `4`, Quasar's own PID, unnamed kernel processes, and patterns including `System`, `Registry`, `Secure System`, `Memory Compression`, `vmmem`, `vmmemwsl`, `smss.exe`, `csrss.exe`, `wininit.exe`, `winlogon.exe`, `services.exe`, `lsass.exe`, `lsaiso.exe`, `fontdrvhost.exe`, `dwm.exe`, `audiodg.exe`, `msmpeng.exe`, `mssense.exe`, `nissrv.exe`, `securityhealthservice.exe`, `vgtray.exe`, `vgc.exe`, `vgk.sys`, `easyanticheat*`, `eaanticheat*`, `beservice*`, `battleye*`, `faceit*`, `arbiter.exe`, `quasar.exe`, and `quasar-*.exe`.
- **No `Realtime` Priority:** `config::validate_rule` strips `"Realtime"` if ever supplied; only `Idle`, `BelowNormal`, `Normal`, `AboveNormal`, and `High` are allowed.
- **Atomic Config Persistence (`src/governor/config.rs`):** Config writes serialize to `%APPDATA%\Arbiter\config.json.tmp` and atomically rename to `config.json`. All numeric thresholds and enum strings are validated and clamped on load and save.
- **One-Shot Undo Actions (`src/governor/ledger.rs`):** Reversible actions store typed `UndoAction` payloads (up to 500 entries in the ring buffer; UI displays up to 300). Clicking **Undo** consumes the action once so you cannot double-revert stale state.
- **Restore Windows Defaults (`ArbiterEngine::restore_windows_defaults`):** Releases all ProBalance restraints, prunes Job Object caps, disables Keep-Awake, sets Power Overlay back to `balanced`, resets Quasar config to defaults (preserving `onboarding_completed`), and when elevated also resets the TCP stack (`netsh int tcp reset` + `cubic`), restores DNS to DHCP, and restores `NetworkThrottlingIndex = 10`.
- **Clean Shutdown:** Closing the app completely runs `ProBalanceGovernor::release_all` so temporary priority/EcoQoS/I/O restraints are never left stranded.

---

## 7. Quick Glossary

| Term | Plain-English Meaning |
| --- | --- |
| **Ring-3 (User Mode)** | Normal app safety level on Windows. Cannot blue-screen Windows or conflict with kernel anti-cheat like a Ring-0 driver can. |
| **DPC / ISR** | Deferred Procedure Call / Interrupt Service Routine — short high-priority driver tasks inside Windows. High DPC % (> 5%) causes audio crackles and micro-stutters. |
| **EcoQoS (Efficiency Mode)** | A Windows 11 scheduling hint asking the CPU to run a background app more efficiently (favoring lower clocks or E-cores). |
| **Hardware EPP (`PERFEPP`)** | Energy Performance Preference (`0–100`) sent directly to Intel/AMD CPUs. `0` = maximum responsiveness/boost; `100` = maximum power efficiency/coolness. |
| **Standby List (P0–P7)** | RAM holding cached files Windows already finished using, grouped into 8 priorities (`P0` lowest, `P7` highest). Windows drops it automatically if needed, or Quasar can purge low-priority buckets. |
| **Working Set / Page Faults** | The RAM an app is actively holding right now (`Working Set`) and how often it has to fetch missing memory pages (`Page Faults/s`). High page faults mean the app is actively using its memory. |
| **Soft CPU Sets** | A gentle hint (`SetProcessDefaultCpuSets`) that steers a process toward P-cores, E-cores, or a CCD without breaking Windows Thread Director like rigid hard affinity masks can. |
| **Job Object CPU Cap** | A hard OS-enforced ceiling on the maximum share of CPU time a process can consume (`1–100%`). |
| **Bufferbloat** | Lag spikes that happen when your network connection is busy uploading or downloading. |
| **DoH (DNS-over-HTTPS)** | Encrypts website name lookups so ISPs or local networks cannot see or tamper with them. |
| **BBR2 / CUBIC** | TCP congestion-control algorithms that decide how fast your PC sends data over the internet. |
| **BypassIO (DirectStorage)** | A Windows 11 fast path letting NVMe SSDs feed game assets straight toward the GPU with minimal CPU overhead. |
| **8dot3 Names** | Legacy DOS-style short filenames (`PROGRA~1`) on NTFS volumes. Disabling them reduces extra disk metadata work. |
