# Changelog

All notable changes to **Quasar** are documented here.

## [3.2.0] — Multi-Signal Game Governance, Single-Instance Wakeup & iOS Liquid Glass Overhaul

### Multi-Signal Game Detection & Game Optimization (`src/sys/game_detect.rs`, `src/governor/`)
- **6-Signal Ring-3 Game Detector:** Automatically classifies games per `(pid, create_time)` without hardcoding game titles by combining Windows `HKCU\System\GameConfigStore\Children`, library/engine paths, sibling SDK/engine files (Unity, Unreal, Godot, SteamAPI, EOS, DirectStorage), launcher parent-tree inheritance (Steam, Epic, GOG, Xbox, EA, Ubisoft, Battle.net, Riot), loaded 3D graphics DLLs (`d3d11`/`d3d12`/`vulkan-1`/`dxgi`), and exclusive/borderless fullscreen detection — with sticky game tagging, child-process tree propagation, and a 120s alt-tab grace window.
- **SmartTrim Game, Alt-Tab & Active-I/O Immunity (`src/governor/smart_trim.rs`):** Permanently exempts detected games and their child trees from automatic and manual `smartTrimCold` sweeps, adds a 60s recent-focus grace period and `≥ 512 KB/s` active disk-I/O guard so loading screens and shader compilers are never trimmed, shields voice apps during Gaming, and raises Stage-2 working-set pressure thresholds to `≥ 88%`.
- **ProBalance Reversible Game Boost & Gaming Energy Profile (`src/governor/probalance.rs`, `src/governor/energy.rs`, `src/governor/autopilot.rs`):** Exempts games across alt-tabs, promotes active games reversibly (`EcoQoS` off, `AboveNormal` CPU priority, `High` I/O, `M5` memory priority, `P-Core`/`CCD0` soft CPU sets), tightens background hog restraint during Gaming, prioritizes the `Gaming` energy profile ahead of `Idle` (1-tick entry / 5-tick calm exit) so gamepad sessions never drop to low power, and suppresses background tray ICMP probes during gameplay.
- **Live Gaming Status UI:** Displays an active `Gaming · <Game>` badge on the Command Deck, `GAME` tags in Processes, and `Game` trim-guard chips in Memory.

### Single-Instance Enforcement & Window Wakeup (`src/sys/single_instance.rs`)
- **One Active Quasar Per Session:** Enforces a single `quasar.exe` process via a session-local Win32 mutex (`Local\QuasarGovernorSingleInstanceMutex`) and auto-reset wake event (`Local\QuasarGovernorWakeEvent`). Re-launching Quasar interactively restores and focuses the running window (including from the System Tray) instead of spawning a duplicate process, while silent `--minimized` launches exit quietly and `--updated-from=` / `--replace` handoffs transition cleanly during auto-updates and UAC elevation.

### Apple iOS Liquid Glass & Layout Consistency Overhaul (`src/gpu/singularity.rs`, `src/ui/`)
- **4-Pass Progressive Kawase Optical Glass:** Upgraded `IOS_GLASS_WGSL` with 4-pass progressive Kawase blur, perceptual sRGB vibrancy and adaptive luminance veil, spherical meniscus edge refraction with subtle lip-only chromatic dispersion, achromatic Fresnel specular highlights, outer-only drop shadows, and FXC-safe `pow` guards.
- **Unified Design Tokens & Symmetrical Layout:** Standardized corner radii (`R_STAGE`, `R_CARD`, `R_WELL`, `R_CONTROL`, `R_BUTTON`, `R_INNER`, `R_TAG`, `R_PILL`) and control heights (`H_BTN`, `H_BTN_SM`, `H_STAGE_INNER`, `H_STAGE_BAR`) across the Command Deck orbital pods, titlebar, Lucent Dock, and all Pro Mode views.

### Security Hardening
- **Absolute System32 Resolution & Env-Safe Shortcut Creation (`src/bin/quasar_setup.rs`, `src/sys/updater.rs`):** Switched remaining `reg.exe`, `taskkill.exe`, `powershell.exe`, and `cmd.exe` calls to explicit `%SystemRoot%\System32` paths and passed shortcut paths to PowerShell via environment variables instead of string interpolation.

## [3.1.0] — Automatic GitHub Self-Updater & Responsive CPU Micro-Die Layout

### Automatic GitHub Self-Updater (`src/sys/updater.rs`)
- **Zero-Dependency Native WinHTTP + BCrypt SHA-256 Engine:** Checks `https://api.github.com/repos/gbayerv26/quasar/releases/latest` automatically on **every app open and Windows startup** (and on tray wake after 1 hour) using native Windows WinHTTP (`WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY`) and Windows CNG BCrypt SHA-256 — zero external HTTP/TLS/crypto crates added.
- **Strict Security & Atomic Rollback:** Enforces an HTTPS host/path allowlist (`api.github.com/repos/gbayerv26/quasar/`, `github.com/gbayerv26/quasar/`, `objects.githubusercontent.com`, `release-assets.githubusercontent.com`), verifies the matching `.sha256` digest and PE `MZ` header before touching disk, performs an atomic same-volume swap (`quasar.exe` → `quasar.exe.old` → new `quasar.exe`) with instant rollback on any I/O failure, updates `HKLM\...\Uninstall\Quasar\DisplayVersion` for installed builds, and relaunches seamlessly (preserving `--minimized` on silent boot) before cleaning up `.old` on next launch.
- **Works Identically on Installed & Portable Builds:** Added an **Automatic GitHub Updates (On Open & Startup)** toggle, live update status readout, and **Check Now / Install** button in **Settings**, plus a live **Update vX.Y.Z** pill in the frameless titlebar.

### CPU Micro-Die Standard Mode Layout Fix
- **Overflow-Proof 2-Column Topology & Detail Split (`src/ui/views/hardware_lab.rs`):** Replaced width-inflating `egui::Grid` core tiles with exact-size custom-painted tiles and strictly width-clamped `Logical Core Matrix` (57%) and `Selected Processor Telemetry` (43%) cards that stack cleanly below `900px` so the right-hand detail card never clips off-screen.
- **Responsive 3D Stage Framing & Lucent Dock Clearance (`src/ui/shell.rs`, `src/gpu/silicon_die.rs`):** Dynamically scales the 3D Micro-Die stage height to fit cleanly above Standard Mode's floating bottom Lucent Dock, backs camera presets slightly so the full silicon package + gold SMD capacitors never clip at the bottom edge, and bounds Standard Mode's scroll viewport above the dock so scrolled cards never clash behind the dock glass.

## [3.0.0] — PCIe MSI-X Direct Interrupts, Smart IRQ Core Steering & Per-Core DPC/ISR Telemetry

### New Pro Mode Section: Interrupts & PCIe (MSI-X)
- **Authoritative Ring-3 Hardware Probing (`src/sys/interrupts.rs`):** Enumerates active PCIe devices via Windows SetupAPI (`DEVPKEY_PciDevice_InterruptSupport` & `DEVPKEY_PciDevice_InterruptMessageMaximum`) and reads *live* allocated IRQ vectors and CPU affinity masks via `CM_Get_First_Log_Conf(ALLOC_LOG_CONF)` (`IRQ_DES_64`), detecting **Pending Reboot** state accurately across restarts.
- **Zero-Overhead Per-Core DPC & ISR Telemetry:** Split existing `NtQuerySystemInformation(8)` (`SystemProcessorPerformanceInformation`) samples into dedicated per-core `dpc_pct`, `interrupt_pct`, and `interrupts_per_sec` with a live stacked bar chart highlighting **Core 0 skew** and total `IRQ/s`.
- **Topology-Aware Smart IRQ Balance:** Deterministic planner (`compute_optimal_irq_plan`) with a **Dry-Run Preview Modal** that isolates GPU, USB xHCI (1–8 kHz mouse/keyboard), NIC/RSS, and Audio onto distinct unparked physical cores off Core 0 (preferring upper P-Cores on Intel Hybrid and CCD 0 on AMD X3D) while leaving multi-queue `stornvme` spread intact and never auto-forcing MSI on `HDAudBus`.
- **Immutable Interrupt Safety Shield & Atomic Factory Backup:** Locks SATA/RAID boot controllers (`storahci`, `iaStor*`, `HDC`), chipset bridges, legacy USB, and non-MSI devices read-only; snapshots exact present-vs-absent pre-change keys to `%APPDATA%\Arbiter\interrupt_backup.json`; integrates with **Decision Ledger 1-click Undo** and **Settings → Restore Windows Defaults**; never force-restarts live GPUs or boot drives.
- **Companion Latency Controls:** Added AC-power **PCIe ASPM** (`Off`/`Moderate`/`Max`), AC-power **USB Selective Suspend**, live **Kernel Timer Resolution** (`NtQueryTimerResolution`), and read-only **QPC Timer Hygiene** status (refusing harmful `bcdedit` timer hacks).

### Visual Polish & Documentation
- **UI Polish:** Replaced missing `U+2715` close glyphs with crisp `×` across all popovers/inspectors, aligned `Processes` sortable headers pixel-for-pixel with data columns, and constrained `CPU Micro-Die` split panel width to prevent clipping on right-side cards.
- **Multi-View Visual Showcase & v3.0.0 Docs:** Added real release-mode screenshots of Standard Cockpit, Interrupts & PCIe, Smart IRQ Balance Preview, Processes, 3D Silicon Micro-Die, and `? Guide` Legends to `README.md`, and updated `docs/HOW_QUASAR_WORKS.md`, `docs/USER_GUIDE.md`, and `docs/ARCHITECTURE.md` for v3.0.0.

## [2.1.0] — Native Pure-Rust Windows Installer, Bulletproof Windows Startup (Portable & Installed) & Landing Refresh

### Reliable Start with Windows (Portable & Installed)
- **Battery-Safe, Zero-UAC Task Scheduler Startup:** Replaced legacy `HKCU\Run` (which Windows silently skips for elevated apps) and basic `schtasks` flags (which blocked laptop battery boot and enforced a 72-hour kill timeout) with an official Windows Task Scheduler 1.2 XML registration (`QuasarElevatedBoot`: `HighestAvailable`, `DisallowStartIfOnBatteries=false`, `StopIfGoingOnBatteries=false`, `ExecutionTimeLimit=PT0S`, `--minimized`).
- **Works Identically on Portable & Installed Builds:** Both `Quasar-v2.1.0-Portable.exe` (via **Settings → Start with Windows**) and `Quasar-v2.1.0-Setup.exe` share the exact same tested startup engine, automatically cleaning up legacy `HKCU\Run` keys so Quasar starts silently in the tray on every Windows boot.

### 100% Pure Rust Windows Setup Installer (`Quasar-v2.1.0-Setup.exe`)
- **Self-Contained Liquid Glass Setup Wizard:** Built natively in Rust with zlib-compressed embedded payload — installs to `C:\Program Files\Quasar`, creates Start Menu & Desktop shortcuts, enables silent Start with Windows out of the box, registers Windows Add/Remove Programs (`uninstall.exe --uninstall`), and supports `--silent` unattended install.

### Product Landing Page Refresh
- **Redesigned `README.md`:** Showcases the real OS & performance research behind Quasar (ProBalance 3.5, TMO-inspired SmartTrim 2.5, Hardware EPP, SSD-safe care, Bufferbloat/BBR2, and the ~14 MB native DX12 GPU cockpit) in clear human language alongside direct v2.1.0 Setup & Portable downloads.

## [2.0.0] — 100% Pure Rust Native Runtime, iOS Liquid Glass & Plain-English Guides

### 100% Pure Rust Migration (Zero WebView2 / Zero Tauri / Zero JS)
- **Native Rust UI & GPU Engine:** Replaced the entire Tauri/React/TypeScript/WebView2 stack with a single native executable built on `eframe 0.38.1`, `egui 0.38.1`, `wgpu 30.0.2` (DX12 + FXC), and `tray-icon 0.28`.
- **Lean Memory Footprint:** Drops Task Manager private working set to **~12–18 MB** via single-backend DX12+FXC initialization, `MemoryHints::MemoryUsage`, pruned font sets, lazy GPU offscreen target release, and post-startup working-set trimming.
- **Native WGSL Shaders & iOS Liquid Glass:** Ported both the **Orbital Singularity** (8-pass HDR accretion disk, photon ring, 5D bulk lattice, orbiting process satellites) and **3D Silicon Micro-Die** to native WGSL, and added real-time GPU **iOS Liquid Glass** optical refraction alongside Obsidian Glass, Windows 11 Mica, and Solid materials.

### Always-Elevated Admin Mode & Governor Reliability
- **Embedded Administrator Manifest:** `quasar.exe` embeds a Windows UAC `requireAdministrator` + `PerMonitorV2` DPI manifest via `winresource`, unlocking full Ring-3 kernel privileges (`SeDebugPrivilege`, `SeProfileSingleProcessPrivilege`, Standby P0–P7, TCP/DoH, and cross-session process controls) out of the box without any Ring-0 driver.
- **Lock-Free Telemetry Sampling & Manual Override Respect:** Separated `TelemetryCollector` from `EngineInner` so slow OS probes never stall UI actions; added 120 s `ProBalance` deferral (`defer_pid`) and live snapshot refresh after manual process changes, plus a 5-minute manual hold in `EnergyGovernor` so manual overlay/EPP adjustments are not overwritten on the next tick.

### Process Control, Settings & In-App Legends
- **Processes & Inspector Overhaul:** Fixed virtualized process rows collapsing to zero height, added exact-height rows with inline CPU bars and 1-click **Eco** / **Trim** pills, docked the Process Inspector on wide screens, and added 1-click **Reset Normal**.
- **Settings & Popover Polish:** Fixed RTL segmented controls and clipping inside `setting_row`, replaced the Privilege Matrix layout with equal columns, debounced governor sliders to save on release, and upgraded floating menus/modals to high-frost `popover_card` with click-outside / `Escape` dismissal and proper dropdown Z-order.
- **Plain-English Guides & Documentation:** Added contextual `? Guide` popovers and `?` hover tooltips across all 10 views plus refreshed pure-Rust documentation (`docs/HOW_QUASAR_WORKS.md`, `docs/USER_GUIDE.md`, `docs/ARCHITECTURE.md`).

## [1.1.0] — True-Zero Tray Efficiency & Adaptive Governor Upgrade

### System Tray Teardown & Compositor Efficiency
- **WebView2 Teardown in System Tray (`0.00%` GPU / `~0.04%` CPU / `~13.3 MiB` private RAM):** Closing Quasar to the tray or starting with `--minimized` now destroys the WebView2 window instead of hiding it with `SW_HIDE`, leaving a single native Rust governor process until you reopen the cockpit from the tray icon.
- **Explicit Taskbar Minimize Gate & DirectFlip Surface:** Switched the main window to an opaque `#05060a` DirectFlip surface (`transparent: false`), added explicit Rust `arbiter://render-active` suspend/resume signaling on taskbar minimize, gated IPC telemetry serialization while inactive, and introduced `2.5s` adaptive calm-idle polling.

### Decoupled Dual-Rate WebGL2 Pipeline
- **15 Hz Plasma / 30–60 Hz Native-DPI Analytical Composite:** Decoupled smooth accretion plasma and 3-level Dual-Kawase HDR bloom to a `0.68×` (`<= 960×580`) buffer updated at 15 Hz idle while compositing the analytical Event Horizon, Einstein photon ring, pinpoint stars, 5D Bulk, and process satellites straight to screen at native DPI (`<= 1.5×`) at 30 Hz idle / 60 Hz active drag.
- **Coalesced Frame Scheduling:** Replaced high-refresh empty `requestAnimationFrame` busy-skipping with coalesced `setTimeout` + single `rAF` across both `SingularityCanvas` and `SiliconDieCanvas`.

### Governor Algorithm Upgrades
- **SmartTrim PI Pressure Controller & Memory-Fit Ranking:** Added per-PID rolling working-set EWMA/churn MAD and fault-EMA coldness ranking alongside a TMO-inspired Proportional-Integral memory-pressure budget (`1..=4` candidates/tick) with automatic refault-stall backoff.
- **ProBalance Online DPC EWMA & Hybrid E-Core Isolation:** Added online kernel DPC-latency EWMA threshold tightening (up to `-5%`) and multi-primitive hybrid E-core soft CPU Set escalation (`SetProcessDefaultCpuSets`) for persistently saturated background hogs, with clean automatic release on focus, undo, or shutdown.

## [1.0.0] — Initial Public Release

### Orbital Singularity Cockpit & Visualization Engine
- **Relativistic Gargantua WebGL2 / GLSL3 Centerpiece:** Full-resolution axisymmetric `3× RGBA16F` geodesic cache (zero per-frame raymarching during normal viewing & horizontal orbit), native high-DPI (`<= 2.0×`) analytical Event Horizon anti-aliasing, 8-tap Golden-Angle Vogel-Disk SSAA, prebaked `256×256` seamless multi-channel turbulence texture with dual-epoch logarithmic-spiral Keplerian flow, shadow-preserving 4-level Dual-Kawase HDR bloom with subtle IMAX anamorphic flare, and AgX Punchy cinema tone mapping.
- **Live Orbiting Process Satellites & Event Horizon Reclamation Core:** Real active Windows processes orbit Gargantua with curved wakes, hover tooltips, 1-click inspect, and incandescent infall spirals whenever a process is trimmed, restrained, or exits — paired with a centered live **Event Horizon Reclamation Core** and bottom **Top Load** quick-jump bar.
- **3D Silicon Micro-Die (Hardware Lab):** Interactive 3D visualization of your real detected CPU cores, P-core / E-core / CCD topology, per-core thermal glow, and live clocks.
- **Dual-Layer Dark Obsidian Liquid Glass UI:** Edge-to-edge **Standard Mode** cockpit + full **Pro Mode** engineering workbench (synchronized 4-panel `uPlot` telemetry charts, Process Manager, Memory, Energy, Storage, Network, Startup, Rules & Decision Ledger).

### Ring-3 Windows 11 Resource Governor (Rust + Tauri v2)
- **ProBalance & SmartTrim:** Dynamic background CPU priority/EcoQoS restraint and working-set memory relief protected by a strict **Protected Process Shield** (kernel, audio, Defender, anti-cheats, and Quasar itself).
- **Native Ring-3 GPU Telemetry:** Sub-millisecond (~0.40 ms) DXGI VRAM + dynamic AMD ADL2 (`atiadlxx.dll`) & NVIDIA NVML (`nvml.dll`) live utilization, thermals, power, and clock sensors.
- **Network Stack & Dual-Stack DNS/DoH:** Real DNS resolver benchmarking, dual-stack IPv4 + IPv6 DNS-over-HTTPS, dynamic Wi-Fi vs Ethernet NIC property controls by numeric `InterfaceIndex`, locale-independent Windows CIM TCP stack tuning with automatic BBR2 loopback safety rollback, and persistent QoS DSCP policies.
- **Windows Setup Installer & Silent Startup:** Native NSIS Windows installer (`Quasar_1.0.0_x64-setup.exe`) with Start Menu/Desktop shortcuts, automatic silent System Tray login startup (`--minimized`), clean uninstaller hook, and opt-in Task Scheduler `ONLOGON` elevated autostart.
- **System Tray Governance:** Explicit Close Confirmation Dialog (*Minimize to Tray* with `0%` GPU vs *Quit Completely*).
- **Full Auditability & Rollback:** Local Decision Ledger with 1-click Undo and global **Restore Windows Defaults**.
