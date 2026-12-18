# Quasar — Systems Architecture

> Technical specification of Quasar's **100% pure Rust** Windows 11 desktop architecture: `eframe 0.38.1` + `egui 0.38.1` + `wgpu 30.0.2` (DirectX 12 / FXC), separated `TelemetryCollector` & `EngineInner` mutexes, Ring-3 Win32/NT kernel-interface layer, native WGSL GPU pipelines, `tray-icon 0.28`, and `winresource 0.1` UAC manifest.

There is **no Tauri, no WebView2, no Chromium, no IPC JSON bridge, and no JS/TS/HTML/CSS** in the current codebase. Every UI widget, chart, 3D shader, system tray menu, and Windows API call compiles into one native Rust binary (`quasar`).

---

## 1. High-Level Runtime Architecture

```text
┌────────────────────────────────────────────────────────────────────────────┐
│                             quasar.exe (Ring-3)                            │
│  winresource manifest: requireAdministrator + PerMonitorV2 DPI awareness   │
├────────────────────────────────────────────────────────────────────────────┤
│  UI Thread (eframe 0.38.1 / egui 0.38.1 / wgpu 30.0.2 on DX12 + FXC)       │
│  • QuasarApp (`src/app.rs`) — root state, async worker spawner, tray hook  │
│  • Custom frameless TitleBar + Dual-Mode Shell (Standard Dock / Pro Rail)  │
│  • 11 Views + 4-Step Ignition Wizard (`src/ui/views/*.rs`)                 │
│    (including `interrupts.rs` — PCIe MSI-X, IRQ Steering & Per-Core DPC)   │
│  • WGSL GPU Pass Pipelines (`src/gpu/singularity.rs`, `silicon_die.rs`)    │
│  • Native System Tray (`src/tray.rs` via `tray-icon 0.28`)                 │
├───────────────────────▲───────────────────────────┬────────────────────────┤
│  std::sync::mpsc      │ EngineEvent / AppMsg      │ std::thread::spawn     │
│  (request_repaint)    │                           │ (non-blocking actions) │
├───────────────────────┴───────────────────────────▼────────────────────────┤
│                        ArbiterEngine (`src/governor/autopilot.rs`)         │
│  • topology: HardwareTopology (immutable after startup)                    │
│  • privileges: PrivilegeStatus                                             │
│  • collector: Mutex<TelemetryCollector>   <── slow OS probes stay here     │
│  • inner: Mutex<EngineInner>              <── fast state, rules, ledger    │
│      ├─ config: ArbiterConfig (`%APPDATA%\Arbiter\config.json`)            │
│      ├─ latest_snapshot: TelemetrySnapshot                                 │
│      ├─ ledger: DecisionLedger (500-entry ring buffer + typed UndoAction)  │
│      ├─ probalance: ProBalanceGovernor                                     │
│      ├─ smart_trim: SmartTrimGovernor                                      │
│      ├─ energy: EnergyGovernor                                             │
│      ├─ rules: RuleEngine                                                  │
│      ├─ jobs: JobCapManager                                                │
│      └─ last_theme: WindowsThemeInfo                                       │
├────────────────────────────────────────────────────────────────────────────┤
│                Windows 11 Ring-3 Interface (`src/sys/*.rs`)                │
│  All `unsafe` Win32 / NT FFI isolated here; guarded by `safety::guard()`   │
│  NtQuery/SetSystemInformation · SetupAPI/CM · DXGI · NVML/ADL2 · PowerProf │
└────────────────────────────────────────────────────────────────────────────┘
```

---

## 2. Technology Stack & Key Crates (`Cargo.toml`)

| Crate | Version | Role |
| --- | --- | --- |
| `eframe` | `0.38.1` | Native windowing, event loop, and `egui_wgpu` integration (`wgpu`, `default_fonts`, `accesskit`, `clipboard`) |
| `egui` | `0.38.1` | Immediate-mode UI, custom HUD cards, tables, popovers, synchronized waveform charts |
| `wgpu` *(via `eframe`)* | `30.0.2` | Custom WGSL compute/render passes on DirectX 12 (`Dx12Compiler::Fxc`) |
| `bytemuck` | `1` | Zero-copy GPU uniform & vertex buffer casting (`Pod`, `Zeroable`) |
| `glam` | `0.29` | 3D camera, matrix, and vector math for Singularity & Silicon Micro-Die |
| `image` | `0.25` | Embedded PNG decoding for window & tray icons (`png` feature only) |
| `serde` / `serde_json` | `1` | Config persistence and Diagnostics JSON export |
| `rfd` | `0.15` | Native Windows Save/Open dialogs (Diagnostics JSON export) |
| `flate2` | `1` *(optional `installer-embed`)* | Zlib compression/decompression for the pure-Rust Windows Setup Installer (`src/bin/quasar_setup.rs`) |
| `windows` (`SetupAPI` & `Properties`) | `0.58` | Ring-3 PCIe MSI/MSI-X capability probing (`DEVPKEY_PciDevice_InterruptSupport`, `ALLOC_LOG_CONF`) and `Interrupt Management` registry persistence (`src/sys/interrupts.rs`) |
| `windows` (`WinHttp` & `Cryptography`) | `0.58` | Native HTTPS GitHub Releases auto-updater + BCrypt SHA-256 digest verification + atomic NTFS binary swap (`src/sys/updater.rs`) |
| `raw-window-handle` | `0.6` | Extracts raw Win32 `HWND` for DWM Mica/Acrylic & rounded corners |
| `tray-icon` | `0.28` | Native Windows System Tray icon and context menu (Windows only) |
| `windows` | `0.58` | Typed Win32 bindings (DWM, DXGI, IP Helper, JobObjects, Memory, Power, Registry, Security, Storage, Threading, Shell, UI) |
| `winresource` | `0.1` | Build-time icon + XML manifest (`requireAdministrator` + `PerMonitorV2`) |

Release profile (`Cargo.toml`): `opt-level = 3`, `lto = "thin"`, `panic = "abort"`, `strip = true`.

---

## 3. Lean GPU, Font & Memory Configuration

### DX12-Only `wgpu` Setup (`src/main.rs`)
To avoid loading Vulkan, OpenGL, and DXC compiler DLLs alongside DX12:
- `instance_descriptor.backends`: `wgpu::Backends::DX12` (overrideable via `WGPU_BACKEND` env var).
- `instance_descriptor.backend_options.dx12.shader_compiler`: `wgpu::Dx12Compiler::Fxc`.
- `power_preference`: `wgpu::PowerPreference::LowPower` (overrideable via env).
- `device_descriptor`: `max_texture_dimension_2d: 4096`, `memory_hints: wgpu::MemoryHints::MemoryUsage`.
- `surface`: `SurfaceConfig::LOW_LATENCY`.
- `instance_descriptor.flags`: `wgpu::InstanceFlags::empty()` in release builds.

### Fonts & Working-Set Hygiene (`src/app.rs`)
- Loads native Windows fonts (`Segoe UI` / `SegUIVar.ttf` + `CascadiaMono.ttf` / `consola.ttf`) via `egui::FontDefinitions::empty()`, dropping unused bundled fallback fonts (`Ubuntu-Light`, `Hack`, `NotoEmoji`, `emoji-icon-font`) to cut resident RAM.
- Runs a one-shot `SetProcessWorkingSetSizeEx(GetCurrentProcess(), usize::MAX, usize::MAX, 0)` trim **3 seconds** after startup once shader compilation and font upload settle, and again every time the window minimizes to the System Tray.

### Offscreen GPU Target Lifecycle
- When leaving the `CPU Micro-Die` view, `SiliconDieGpuResources::release_offscreen(&device)` frees its offscreen depth/color textures.
- When hiding to the System Tray, **both** `SingularityGpuResources` and `SiliconDieGpuResources` release their offscreen textures and `ui_active` flips to `false`, dropping GPU work to `0%`.

---

## 4. Concurrency & Mutex Separation (`ArbiterEngine`)

A key architectural invariant in `src/governor/autopilot.rs`:

- `collector: Mutex<TelemetryCollector>` holds OS sampling state (previous CPU/DPC/process counters, DXGI/NVML/ADL2 GPU handles, cached storage/network probes).
- `inner: Mutex<EngineInner>` holds governor state, `ArbiterConfig`, `latest_snapshot`, `DecisionLedger`, `JobCapManager`, and `last_theme`.

In `run_single_tick()`:
1. Briefly lock `inner` only to copy `(keep_awake, network_probe_enabled)`.
2. Lock `collector` and call `collector.sample(...)` **outside** `inner`. Slow OS probes never block the UI thread or action worker threads.
3. Release `collector`, lock `inner`, run the ordered governor pipeline (`jobs.prune_dead` → `energy.classify_workload` → `rules` → `probalance` → `smart_trim` → `energy.apply_if_needed`), enrich process metadata, and store `latest_snapshot`.
4. Send `EngineEvent::Telemetry`, `EngineEvent::Ledger`, and (if changed) `EngineEvent::Theme` over `std::sync::mpsc` and call `egui::Context::request_repaint()` only when `ui_active` is `true`.

Background thread `"arbiter-governor"` sleeps in **200 ms slices** for prompt shutdown or wakeup on restore from tray. When hidden and idle (`CPU < 45%`, `RAM < 78%`, zero restrained processes), polling backs off to `sample_interval_ms.max(2500)`.

All user-initiated slow operations (DNS benchmark, storage health query, startup scan, power plan enumeration, NIC/TCP edits, process actions, calibration apply, restore defaults) run on spawned worker threads and report back via `AppMsg` variants in `QuasarApp::drain_messages`.

---

## 5. WGSL GPU Render Pipelines (`src/gpu/`)

### `src/gpu/singularity.rs` — Singularity × 5D Tesseract Bulk
8-stage custom `egui_wgpu::CallbackTrait` pipeline rendered inside the Command Deck stage:
1. **Pass 1 (Geodesic Cache):** 84-step Schwarzschild geodesic integrator baked into 3 MRT `Rgba16Float` targets with 8-tap Golden-Angle Vogel-Disk SSAA across the Event Horizon & Photon Ring band.
2. **Pass 2 (Accretion Plasma):** Dual-epoch logarithmic-spiral Keplerian plasma using a prebaked `256×256` 4-channel seamless periodic turbulence texture, physical linear-HDR blackbody radiation, relativistic Doppler beaming, and 3D flared volumetric corona.
3. **Passes 3–6 (HDR Bloom):** 3-level Dual-Kawase bloom pyramid (`1/2 → 1/4 → 1/8`).
4. **Pass 7 (Composite & Tone Map):** Native high-DPI composite with analytical Event Horizon, Einstein Photon Ring (DPC shimmer), gravitationally lensed starfield/nebula, intervention shockwave caustic ring, anamorphic streak, vignette, and Cinema AgX tone mapping. Supports up to `16` liquid-glass lens regions when `SurfaceMaterial::IosGlass` is active.
5. **Pass 8 (3D Additive Overlay):** 5D Penteract (32 vertices, 80 edges) + inner 4D Tesseract (16 vertices, 32 edges) + 48 bulk light-strings + up to 28 orbiting process satellites + up to 16 Event Horizon infall spirals with curved wake trails.

Frame pacing: `16 ms` (`60 FPS`) interacting, `33 ms` (`30 FPS`) AC idle, `41 ms` (`~24 FPS`) battery idle, paused when hidden/stopped.

### `src/gpu/silicon_die.rs` — 3D Silicon Micro-Die
Depth-buffered offscreen 3D lithography renderer derived directly from `HardwareTopology`:
- PCB substrate with differential traces & Pin-1 fiducial, titanium IHS bezel, CCD pedestals & metallic I/O die, instanced decoupling caps (`MAX_CAPS = 256`).
- Live Gaussian thermal & load heatmap shader (`MAX_HEAT_CORES = 64`).
- Instanced micro-etched core tiles (`MAX_CORES = 256`) with elevation, L1/ALU etching, animated L3 ring & cross-CCD fabric pulses, and selected-core reticle.

Frame pacing: `16 ms` (`60 FPS`) dragging, `33 ms` (`30 FPS`) AC idle, `50 ms` (`20 FPS`) battery idle.

---

## 6. Windows 11 Ring-3 Interface Layer (`src/sys/`)

Every `unsafe` Win32/NT call lives inside `src/sys/`. All mutators pass `safety::guard(pid, name)` before acting.

| Module | Verified Windows APIs / Mechanisms | Responsibility |
| --- | --- | --- |
| `telemetry.rs` | `NtQuerySystemInformation` | Single-syscall process, per-core CPU/DPC/ISR, and system telemetry; `compute_vitality_score` & `dpc_alert` (`>= 5.0%`) |
| `topology.rs` | `GetLogicalProcessorInformationEx` | Physical cores, SMT siblings, hybrid P/E efficiency classes, L3/CCD cache domains, NUMA nodes, Soft CPU Set preset resolution |
| `memory.rs` | `NtSetSystemInformation`, `SetProcessWorkingSetSizeEx` | 8-priority Standby List (P0–P7) breakdown, safe low-priority (P0–P2) or emergency full Standby purge, guarded working-set trim |
| `process_ctl.rs` | `SetPriorityClass`, `SetProcessInformation`, `NtSetInformationProcess`, `SetProcessDefaultCpuSets` | Priority class (blocks `Realtime`), EcoQoS (`ProcessPowerThrottling`), I/O priority, Memory Priority (`1–5`), Soft CPU Sets |
| `jobs.rs` | `SetInformationJobObject` | Kernel Job Object CPU rate caps (`1–100%`) with automatic dead-PID pruning |
| `power.rs` | `PowerSetActiveOverlayScheme`, `PowerWriteACValueIndex`, `PowerWriteDCValueIndex` | Windows 11 Power Overlay (`efficiency`/`balanced`/`performance`), power schemes, Intel/AMD Hardware `PERFEPP`, Keep-Awake |
| `gpu.rs` | `CreateDXGIFactory`, dynamic `nvml.dll` & `atiadlxx.dll` | Read-only VRAM/util/temp/power/clock telemetry, DirectX HAGS/VBS/HVCI flags, per-app GPU preference routing |
| `storage.rs` | `IOCTL_STORAGE_QUERY_PROPERTY`, `GetDiskFreeSpaceExW`, `fsutil.exe` | Physical drive discovery, NVMe/SSD/HDD type, TRIM state, DirectStorage BypassIO & 8dot3 queries, dry-run & safe cache cleaner (User Temp + optional shader cache) |
| `network.rs` | `GetAdaptersAddresses`, `RegSetKeyValueW`, `netsh` | TCP stack controls (`BBR2`/`CUBIC`), MMCSS `NetworkThrottlingIndex`, dual-stack DNS/DoH benchmark & apply (Cloudflare, Quad9, Google, AdGuard), NIC properties, DSCP QoS policies, active sockets |
| `startup.rs` | Windows `StartupApproved\Run` registry flags | Non-destructive startup app enable/disable using official 12-byte binary flags |
| `privileges.rs` | `AdjustTokenPrivileges`, `GetTokenInformation`, `ShellExecuteW("runas")`, `schtasks.exe` | Token elevation check, 4 Ring-3 privileges, HKCU Run (`Quasar`) & Task Scheduler silent elevated logon task (`QuasarElevatedBoot`) |
| `theme.rs` | `DwmSetWindowAttribute` | Light/Dark mode & accent color read, `DWMWA_SYSTEMBACKDROP_TYPE` (Acrylic for `liquidGlass`/`iosGlass`, Mica for `mica`, None for `solid`), `DWMWA_WINDOW_CORNER_PREFERENCE` (`DWMWCP_ROUND`) |
| `safety.rs` | Pure Rust glob matcher | Immutable protected-process shield (OS, audio, compositor, Defender, anti-cheat, `arbiter.exe`, `quasar.exe`, `quasar-*.exe`) |

---

## 7. Repository Module Map

```text
build.rs                        # winresource icon + requireAdministrator + PerMonitorV2 manifest
Cargo.toml                      # Pure Rust crate (`quasar` bin, `quasar_lib` lib, v2.0.0)
assets/icons/                   # Embedded 32x32, 128x128 PNGs and icon.ico
src/
  main.rs                       # Entry point, lean DX12/FXC wgpu config, --minimized/--tray flags
  lib.rs                        # Library crate exports
  app.rs                        # QuasarApp state, async workers, fonts, frameless resize, shortcuts
  tray.rs                       # Native Windows System Tray (`tray-icon 0.28`)
  gpu/
    mod.rs
    singularity.rs              # 8-pass WGSL Gargantua × 5D Tesseract Bulk renderer
    silicon_die.rs              # Offscreen 3D CPU Silicon Micro-Die renderer
  governor/
    mod.rs
    autopilot.rs                # ArbiterEngine (split mutexes), tick loop, undo, restore defaults
    config.rs                   # Validation, clamping, migration, atomic save (%APPDATA%\Arbiter\config.json)
    probalance.rs               # ProBalance 3.5 (CPU/IO/Browser/Instance Balancer/Call-Aware/E-core steer)
    smart_trim.rs               # SmartTrim 2.5 (Memory-Fit EWMA/MAD + PI pressure + refault backoff)
    energy.rs                   # Workload classifier + Power Overlay / Hardware EPP governor
    rules.rs                    # Persistent wildcard process rules engine
    ledger.rs                   # 500-entry DecisionLedger ring buffer + typed UndoAction
    calibration.rs              # 4-step Smart Calibration preview & apply pipeline
  sys/                          # All Ring-3 Win32 / NT FFI (isolated unsafe boundary)
  ui/
    shell.rs                    # Dual-mode shell (Standard floating dock / Pro 228px rail) & toasts
    titlebar.rs                 # 44px frameless titlebar, Vitality pill, Mode switch, close-to-tray dialog
    theme.rs                    # Dark Obsidian / Light Frost tokens, 4 surface materials, 6 accent presets
    charts.rs                   # Synchronized 4-panel live telemetry waveform deck
    widgets.rs, icons.rs, format.rs
    views/                      # 10 views + ignition_wizard.rs
      command_deck.rs           # Standard orbital cockpit / Pro 61/39 bento
      hardware_lab.rs           # CPU Micro-Die interactive view
      processes.rs              # Full process table + Kernel Process Inspector
      memory.rs                 # Standby P0–P7, SmartTrim 2.5 controls, Memory Explorer
      storage.rs                # Drives, BypassIO, 8dot3, TRIM, safe cache cleaner
      network.rs                # DNS/DoH benchmark, TCP stack, NIC properties, QoS, sockets
      energy.rs                 # Overlays, PERFEPP sliders, IdleSaver, Power Plans
      startup.rs                # Startup Apps + Per-App DirectX GPU routing
      rules_ledger.rs           # Rule Editor + Explainable Decision Ledger
      settings.rs               # Privilege matrix, Auto-Elevate, appearance, tuning, diagnostics, recovery
      ignition_wizard.rs        # 4-step first-run Smart Calibration Wizard
```

---

## 8. Verification Commands

```powershell
# Type-check & strict lint (zero warnings)
cargo +stable-x86_64-pc-windows-msvc clippy --all-targets -- -D warnings

# Run Rust unit & Windows interface tests
cargo +stable-x86_64-pc-windows-msvc test

# Build optimized release binary (outputs target/release/quasar.exe)
cargo +stable-x86_64-pc-windows-msvc build --release
```
