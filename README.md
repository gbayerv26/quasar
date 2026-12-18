<div align="center">
  <img src="docs/assets/quasar-icon.png" alt="Quasar Logo" width="112" height="112" />
  <h1>Quasar</h1>
  <p><strong>100% Pure Rust Adaptive Windows 11 Hardware, Storage, Network &amp; Process Governor</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0ea5e9?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11 x64" />
    <img src="https://img.shields.io/badge/Stack-100%25%20Pure%20Rust%20%7C%20egui%20%2B%20wgpu%20DX12-f97316?style=flat-square&logo=rust&logoColor=white" alt="100% Pure Rust" />
    <img src="https://img.shields.io/badge/Safety-100%25%20Ring--3%20(No%20Drivers)-22c55e?style=flat-square" alt="100% Ring-3 Safe" />
    <img src="https://img.shields.io/badge/Zero-WebView2%20%7C%20Tauri%20%7C%20JS-8b5cf6?style=flat-square" alt="Zero WebView2" />
    <img src="https://img.shields.io/badge/License-MIT-94a3b8?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="docs/HOW_QUASAR_WORKS.md">How Quasar Works</a> ·
    <a href="docs/USER_GUIDE.md">User Guide</a> ·
    <a href="docs/ARCHITECTURE.md">Architecture</a> ·
    <a href="#quick-start--build-from-source">Build &amp; Test</a> ·
    <a href="docs/SYSTEM_EFFECTS.md">System Effects</a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/quasar-cockpit.png" alt="Quasar Orbital Singularity Cockpit" width="100%" />
</p>

## Why Quasar

Most Windows performance utilities are either bloated Electron/WebView wrappers full of risky "boost" toggles, or legacy spreadsheet task managers that bury what is actually slowing your PC down.

**Quasar** is built as a **100% pure Rust native Windows 11 application** — **zero WebView2, zero Tauri, zero Chromium, and zero JS/TS/HTML/CSS**:

- **Pure Native Stack:** `eframe 0.38.1` + `egui 0.38.1` + `wgpu 30.0.2` (DirectX 12 only with **FXC** shader compiler), native `tray-icon 0.28`, and a `winresource 0.1` manifest (`requireAdministrator` + `PerMonitorV2` DPI awareness).
- **100% Ring-3 Safe Governance:** Every process restraint, memory trim, Hardware EPP shift, NVMe ReTrim, and DNS/DoH/TCP tweak uses documented Windows 11 user-mode APIs (`Win32`, `NT`, `DXGI`, `NVML`, `ADL2`). **Zero kernel drivers, zero anti-cheat conflicts, zero cloud telemetry.**
- **Real-Time WGSL Hardware Visualizations:** A live 8-pass **Singularity × 5D Tesseract Bulk** cockpit and an interactive **3D Silicon Micro-Die** built from your actual detected CPU core/CCD/P-core & E-core layout.
- **Dual-Mode Interface (`Ctrl+Shift+P`):** Flip instantly between the calm **Standard Mode** cockpit (6 orbital telemetry pods + floating Lucent Dock & Quick Tune) and the **Pro Mode** 10-view engineering workbench (synchronized 4-panel waveform deck, Kernel Process Inspector, Memory, Storage, Network & QoS, Energy, Startup & GPU, Rules & Ledger, and Settings).

---

## What Quasar Governs

| Subsystem | What It Does | Key Safety Guard |
| --- | --- | --- |
| **ProBalance 3.5** | Temporarily lowers priority, I/O priority, and enables **EcoQoS** on background CPU/I/O hogs under load; steers persistent hogs to **E-cores** on hybrid CPUs; includes **Call-Aware** protection (`Zoom`, `Teams`, `Discord`, `OBS`, `Webex`), **Background Browser EcoQoS**, and **Multi-Instance Balancer**. | 2-tick engage / 3-tick release hysteresis; instant release on focus or exit; clean release on quit. |
| **SmartTrim 2.5** | Two-stage memory relief (lowers Memory Priority to `2`, then trims working sets under higher pressure) with **Memory-Fit** churn filtering and a **TMO-inspired PI pressure controller**. | Skips foreground, protected, active (`≥ 2%` CPU), and high-fault apps; 120 s cooldown; automatic refault backoff. |
| **Adaptive Energy & EPP** | Classifies workloads (`Interactive`, `HeavyCompute`, `Idle`, `BatterySaving`) and tunes Windows 11 Power Overlays and Intel/AMD **Hardware EPP (`0–100`)** independently on AC vs. battery. | 3-tick workload hysteresis; manual slider edits pause auto-overrides for 5 minutes. |
| **Storage & SSD Care** | Detects NVMe/SSD/HDD drives, TRIM state, DirectStorage **BypassIO**, and legacy **8dot3** names; provides safe **ReTrim** and a dry-run **Safe Cache Cleaner** (User Temp + optional shader cache). | Never defrags SSDs; skips locked/in-use cache files. |
| **Network & Dual-Stack DoH** | Benchmarks **Cloudflare**, **Quad9**, **Google**, and **AdGuard** DNS; applies encrypted **DNS-over-HTTPS**; tunes TCP congestion control (`BBR2`/`CUBIC`), NIC properties, MMCSS throttling, and per-app DSCP QoS rules. | Reversible via **Decision Ledger** Undo and global **Restore Windows Defaults**. |
| **Persistent Rules & Ledger** | Wildcard per-app rules (priority, EcoQoS, I/O, M1–M5 memory priority, Soft CPU Sets, Job Object CPU caps) and a 500-entry explainable **Decision Ledger** with typed 1-shot **Undo**. | `Realtime` priority is blocked; immutable **Protected Process Shield** guards OS, audio, Defender, and anti-cheat processes. |

---

## Performance & Footprint Profile

Quasar is engineered to stay lean while running continuously in the background:

| Area | How Quasar Keeps Overhead Low |
| --- | --- |
| **Single Native Backend** | Locked to **DirectX 12 only** via `wgpu` + **FXC** (`Dx12Compiler::Fxc`), preventing Windows from loading Vulkan, OpenGL, and DXC compiler DLLs simultaneously alongside DX12. |
| **GPU Memory & Fonts** | Uses `wgpu::MemoryHints::MemoryUsage`, `max_texture_dimension_2d: 4096`, `SurfaceConfig::LOW_LATENCY`, and loads native Windows fonts (`Segoe UI` + `Cascadia Mono`), dropping unused bundled fallback fonts. |
| **Self-Trimming Working Set** | Trims its own working set 3 seconds after startup and every time you minimize to the System Tray. |
| **0% GPU in System Tray** | Closing to the tray pauses rendering completely and calls `release_offscreen()` on both `Singularity` and `CPU Micro-Die` GPU targets. Leaving `CPU Micro-Die` frees its offscreen textures immediately. |
| **Adaptive Polling Cadence** | Uses your configured interval (`1.0 s` default) while visible or busy; automatically stretches to **≥ 2.5 s** when hidden and idle. |
| **Release Optimization** | `Cargo.toml` release profile uses `opt-level = 3`, `lto = "thin"`, `panic = "abort"`, and `strip = true`. |
| **Frame Pacing** | `Singularity`: `60 FPS` interacting / `30 FPS` AC idle / `~24 FPS` battery idle · `CPU Micro-Die`: `60 FPS` dragging / `30 FPS` AC idle / `20 FPS` battery idle. |

---

## Documentation

| Guide | Who It's For |
| --- | --- |
| [**docs/HOW_QUASAR_WORKS.md**](docs/HOW_QUASAR_WORKS.md) | Best single end-to-end overview — startup lifecycle, mutex separation, governor pipeline order, WGSL GPU stages, safety & glossary. |
| [**docs/USER_GUIDE.md**](docs/USER_GUIDE.md) | Everyday users — assumes zero kernel knowledge. Covers every view, governor, badge/score, `Standard` vs `Pro` mode, Always-Admin UAC & `QuasarElevatedBoot`, Safety Shields, and **Restore Windows Defaults**. |
| [**docs/ARCHITECTURE.md**](docs/ARCHITECTURE.md) | Developers & contributors — crate versions, `ArbiterEngine` internals, Win32/NT API matrix, GPU pipelines, and module map. |
| [**docs/SYSTEM_EFFECTS.md**](docs/SYSTEM_EFFECTS.md) | Reference on Windows APIs, safety guards, and system effects. |
| [**docs/VISUALIZATION_AND_PERFORMANCE.md**](docs/VISUALIZATION_AND_PERFORMANCE.md) | Deep dive into the visual pipeline (note: reflects the earlier WebGL2 design; see `ARCHITECTURE.md` for the current native `wgpu`/WGSL port). |

---

## Quick Start & Build from Source

**Prerequisites:**
- **Windows 11 (64-bit)**
- [Rust](https://rustup.rs/) toolchain: `stable-x86_64-pc-windows-msvc`

No Node.js, npm, Tauri CLI, or WebView2 SDK is required.

```powershell
# 1. Lint strictly (zero warnings)
cargo +stable-x86_64-pc-windows-msvc clippy --all-targets -- -D warnings

# 2. Run unit & Windows interface tests
cargo +stable-x86_64-pc-windows-msvc test

# 3. Build optimized release binary
cargo +stable-x86_64-pc-windows-msvc build --release

# Output executable:
# target\release\quasar.exe
```

### Runtime Flags & Elevation
- **`quasar.exe`** launches elevated automatically via its embedded `winresource` UAC manifest (`requireAdministrator` + `PerMonitorV2`).
- **`quasar.exe --minimized`** (or **`--tray`**) starts silently in the Windows System Tray at `0%` GPU.
- Enable **Settings → Auto-Elevate at Login (Zero UAC Prompts)** to register the Windows Task Scheduler logon task **`QuasarElevatedBoot`** (`/SC ONLOGON /RL HIGHEST`).
- Config is stored atomically at `%APPDATA%\Arbiter\config.json`.

---

## Privacy, Security & Recovery

- **Zero Telemetry / Zero Analytics:** Everything stays local on your PC.
- **Immutable Protected-Process Shield:** Blocks modifications to OS, audio, compositor, Defender, VM, anti-cheat, and Quasar processes.
- **Full Auditability & One-Click Recovery:** Undo individual actions in **Rules & Ledger**, or revert everything with **Settings → Global Safety Recovery → Restore Windows Defaults**.

See [SECURITY.md](SECURITY.md) for responsible disclosure and [CONTRIBUTING.md](CONTRIBUTING.md) to contribute.

## License

Licensed under the [MIT License](LICENSE). Copyright © Quasar Contributors.
