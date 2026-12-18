<div align="center">
  <img src="docs/assets/quasar-icon.png" alt="Quasar Logo" width="116" height="116" />
  <h1>Quasar</h1>
  <p><strong>Real-Time Systems &amp; Interrupt Latency Governance for Windows 11 — 100% Pure Rust</strong></p>
  <p><em>Research-backed CPU, MSI-X interrupt steering, memory, energy, storage, and network governance paired with a live DirectX 12 GPU cockpit — in ~14 MB RAM and 0% GPU in the tray.</em></p>

  <p>
    <a href="https://github.com/gbayerv26/quasar/releases/latest">
      <img src="https://img.shields.io/badge/Download-v3.1.0%20Setup%20%26%20Portable-0ea5e9?style=for-the-badge&logo=windows11&logoColor=white" alt="Download Quasar v3.1.0" />
    </a>
  </p>

  <p>
    <img src="https://img.shields.io/badge/100%25%20Pure%20Rust-Native%20DX12%20%7C%20Zero%20WebView-f97316?style=flat-square&logo=rust&logoColor=white" alt="100% Pure Rust" />
    <img src="https://img.shields.io/badge/New%20in%20v3.1-SHA--256%20Auto--Updater-38bdf8?style=flat-square" alt="SHA-256 Auto-Updater" />
    <img src="https://img.shields.io/badge/PCIe%20MSI--X-Smart%20IRQ%20Steering-06b6d4?style=flat-square" alt="PCIe MSI-X & IRQ Steering" />
    <img src="https://img.shields.io/badge/Safety-100%25%20Ring--3%20(Zero%20Drivers)-22c55e?style=flat-square" alt="100% Ring-3 Safe" />
    <img src="https://img.shields.io/badge/Privacy-Zero%20Telemetry-8b5cf6?style=flat-square" alt="Zero Telemetry" />
    <img src="https://img.shields.io/badge/License-MIT-94a3b8?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="#visual-tour">Screenshots</a> ·
    <a href="#get-quasar-v310">Download</a> ·
    <a href="#the-research-behind-quasar">The Research</a> ·
    <a href="docs/USER_GUIDE.md">User Guide</a> ·
    <a href="docs/HOW_QUASAR_WORKS.md">How It Works</a> ·
    <a href="docs/ARCHITECTURE.md">Architecture</a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/quasar-demo-v31.webp" alt="Quasar v3.1.0 Live Showcase — Standard Mode iOS Liquid Glass Cockpit, Quick Tune, 3D CPU Micro-Die, PCIe MSI-X Interrupts, Energy & Settings" width="100%" />
  <br />
  <sub><strong>Live in Action (20 FPS · 12.4s Loop):</strong> Standard Mode Orbital Singularity with GPU iOS Liquid Glass → Quick Tune Popover → 3D Silicon Micro-Die (live orbit) → Pro Mode PCIe MSI-X &amp; Core-0 DPC/ISR Chart → Energy &amp; Hardware EPP → Settings &amp; Auto-Updater.</sub>
</p>

## Why Quasar Exists

Most Windows "optimizers" fall into one of two traps:
- **Heavy wrappers** burning 200+ MB of RAM just to render a dashboard, pushing placebo registry hacks or blind "RAM cleaners" that actually cause stuttering.
- **Opaque tweaking tools** that flip dangerous PCIe/storage registry keys without checking hardware support or explaining what `MSI-X`, `Core 0 DPC`, `Standby P0–P7`, or `EcoQoS` actually do.

**Quasar takes a different path.** Every subsystem is grounded in real Windows kernel and hardware research, written in **100% pure Rust** (zero Electron, zero WebView2, zero JavaScript, zero kernel drivers), and designed so anyone can see **what** their PC is doing, **why** Quasar recommends a change, and **undo** any action in one click.

---

## Visual Tour

### New in v3.0.0 — PCIe MSI-X, Per-Core DPC/ISR & Smart IRQ Core Steering
Spot **Core 0 interrupt bottlenecks** live (like a `9.5×` Core 0 DPC+ISR skew below), inspect hardware-verified PCIe MSI/MSI-X capabilities, and preview a topology-aware plan that isolates your **GPU, USB xHCI (1–8 kHz mouse/keyboard), NIC, and Audio** onto dedicated physical cores off Core 0 — before touching a single registry key.

<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/quasar-interrupts.png" alt="Interrupts & PCIe MSI-X Dashboard" width="100%" />
      <br />
      <sub><strong>Interrupts &amp; PCIe Dashboard:</strong> Live per-core DPC/ISR stacked bar chart, MSI-X coverage, kernel timer resolution, and AC-safe PCIe ASPM &amp; USB Suspend controls.</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/quasar-irq-plan.png" alt="Smart IRQ Balance Dry-Run Preview Modal" width="100%" />
      <br />
      <sub><strong>Smart IRQ Balance Dry-Run Preview:</strong> Topology-aware GPU, USB, NIC, and Audio assignments with plain-English rationales and automatic factory backup.</sub>
    </td>
  </tr>
</table>

### Pro Mode Engineering Workbench (`Ctrl+Shift+P`)
Flip from the calm Standard cockpit into an 11-view Pro Mode workbench with virtualized process controls, a live 3D Silicon Micro-Die of your exact CPU cores, and built-in plain-English **`? Guide`** popovers on every page.

<table>
  <tr>
    <td width="50%">
      <img src="docs/assets/quasar-processes.png" alt="Processes & Kernel Control with Docked Process Inspector" width="100%" />
      <br />
      <sub><strong>Processes &amp; Kernel Control:</strong> Inline CPU bars, 1-click Eco &amp; Trim pills, and docked Inspector (Priority, EcoQoS, I/O, M1–M5, Soft CPU Sets, Job Cap, GPU routing).</sub>
    </td>
    <td width="50%">
      <img src="docs/assets/quasar-microdie.png" alt="3D Silicon Micro-Die Hardware Lab" width="100%" />
      <br />
      <sub><strong>3D Silicon Micro-Die:</strong> Interactive real-time WGSL model of your actual physical/logical cores, P-Core/E-Core/CCD layout, live clocks, and thermal load.</sub>
    </td>
  </tr>
</table>

<p align="center">
  <img src="docs/assets/quasar-guides.png" alt="Built-in Plain-English Guide Popover" width="82%" />
  <br />
  <sub><strong>Built-In Plain-English <code>? Guide</code> Legends:</strong> Every view explains Windows kernel &amp; hardware concepts clearly — zero assumed expertise.</sub>
</p>

---

## Get Quasar v3.1.0

Choose whichever fits your workflow — **both** editions include silent, zero-UAC Windows startup (AC & battery) and **automatic SHA-256 verified self-updates** from GitHub Releases every time Quasar opens or boots:

| Edition | Best For | Startup &amp; Auto-Updates |
| --- | --- | --- |
| [**Windows Setup Installer**](https://github.com/gbayerv26/quasar/releases/latest) (`Quasar-v3.1.0-Setup.exe`) | Most users — 1-click install to `Program Files`, Start Menu &amp; Desktop shortcuts, clean Windows Uninstall | Silent tray boot + automatic SHA-256 GitHub self-updates enabled out of the box |
| [**Standalone Portable**](https://github.com/gbayerv26/quasar/releases/latest) (`Quasar-v3.1.0-Portable.exe`) | USB drives, clean setups, zero installation footprint | Automatic SHA-256 self-updates built in; toggle **Settings → Start with Windows** for silent boot |

> **System Requirements:** Windows 11 (64-bit). Quasar launches with Administrator privileges automatically to unlock full Ring-3 Windows controls without installing any kernel driver. Automatic updates use native Windows WinHTTP + BCrypt SHA-256 verification with an atomic `.old` rollback (toggleable anytime in **Settings**).

---

## The Research Behind Quasar

Five core governance engines work together in strict safety order:

### 1. PCIe MSI-X Direct Interrupts & Core-0 Offloading *(New in v3.0.0)*
Shared legacy `INTx` lines and crowded **Core 0** interrupt queues cause micro-stutters and muddy mouse feel under load — hurting **1% and 0.1% frame lows** even when average FPS looks high.
- **Hardware-Verified Probing (`pci.sys` + `ALLOC_LOG_CONF`):** Queries true PCIe MSI/MSI-X silicon support and live active interrupt vectors directly from Ring 3 — never forcing MSI on unsupported hardware.
- **Silicon-Aware Core Steering:** Uses your real CPU topology to isolate **GPU**, **USB xHCI (1–8 kHz mouse/keyboard)**, **NIC/RSS**, and **Audio** onto distinct unparked physical cores off Core 0 — staying on upper **P-Cores** (Intel Hybrid) or **CCD 0** (AMD X3D) to avoid cross-CCD Infinity Fabric latency.
- **Immutable Safety Shield & Atomic Rollback:** Locks boot SATA/RAID (`storahci`, `iaStor*`) and chipset bridges read-only, never auto-forces MSI on `HDAudBus` (prevents audio crackle), preserves multi-queue `stornvme` spread, tracks exact **Pending Reboot** state across restarts, and backs up factory keys for 1-click Undo & **Restore Windows Defaults**.
- **Proven Companion Controls (Zero BCD Myths):** Includes AC-guardrailed **PCIe ASPM** (eliminates 100–130+ µs L1.2 wake spikes), **USB Selective Suspend** (AC), live **System Timer Resolution** readout, and **QPC Hygiene** verification — while refusing harmful `bcdedit` hacks that break Windows 11 Invariant TSC.

### 2. Anti-Stutter CPU & Hybrid Silicon Governance (`ProBalance 3.5`)
- **Hysteresis-Gated Restraint:** Waits for sustained contention before lowering runaway background hogs' CPU/I/O priority and engaging **EcoQoS**, then releases immediately on focus or exit.
- **Online Kernel DPC Awareness:** Tracks live DPC latency EWMA and tightens thresholds automatically during interrupt spikes.
- **Hybrid P-Core / E-Core Steering & Call Shield:** Steers persistent background hogs onto **E-cores** and automatically shields active **Zoom, Teams, Discord, OBS, and Webex** calls/streams.

### 3. Anti-Thrash Memory Governance (`SmartTrim 2.5`)
- **TMO-Inspired PI Pressure Control:** Modeled on Meta's *Transparent Memory Offloading* feedback control — scales gently with real pressure and backs off immediately if refault velocity rises.
- **Memory-Fit Coldness Ranking:** Demotes truly stagnant background bloat to low page priority (`M2`) first and only trims proven **Cold** processes (never foreground, active, or protected apps).
- **8-Priority Standby Visibility:** Inspects and selectively purges low-priority Standby buckets (`P0–P4`) without wiping warm caches (`P5–P7`).

### 4. Hardware-Aware Energy, SSD & Network Governance
- **Adaptive Silicon Energy & Hardware EPP:** Classifies workloads (*Interactive*, *Heavy Compute*, *Idle*, *Battery Saving*) with 3-tick hysteresis and tunes Windows 11 Power Overlays and **Hardware EPP (`0–100`)** independently on AC vs. battery (with a 5-minute hold on manual overrides).
- **SSD-Safe Storage Care:** Distinguishes NVMe/SSD from HDD (**never defrags SSDs**), exposes DirectStorage **BypassIO** & SMART health, triggers safe ReTrim, and skips locked cache files.
- **Bufferbloat & Latency Intelligence:** Measures live latency/jitter grades, benchmarks encrypted **DNS-over-HTTPS** resolvers (Cloudflare, Quad9, Google, AdGuard), tunes TCP **BBR2** with automatic loopback rollback, and manages per-app **DSCP QoS** policies.

### 5. Real-Time DirectX 12 GPU Cockpit in ~14 MB RAM
- Native **WGSL** shaders power both the **Orbital Singularity × 5D Bulk** and the **3D Silicon Micro-Die**, framed by real-time GPU **iOS Liquid Glass** refraction, **Obsidian Glass**, **Windows 11 Mica**, or **Solid** contrast — dropping to **0% GPU** in the System Tray.

---

## Documentation

| Guide | What You'll Find |
| --- | --- |
| [**How Quasar Works**](docs/HOW_QUASAR_WORKS.md) | Complete end-to-end walkthrough of the runtime, MSI-X interrupt engine, governor pipeline, WGSL shaders, and safety architecture. |
| [**User Guide**](docs/USER_GUIDE.md) | Friendly guide to all 11 views, badges, Smart IRQ Balance, startup options, and recovery tools — assumes zero kernel knowledge. |
| [**Architecture**](docs/ARCHITECTURE.md) | Developer reference covering the 100% pure Rust stack, Win32/SetupAPI/NT APIs, concurrency model, and module map. |
| [**System Effects**](docs/SYSTEM_EFFECTS.md) | Exact registry, scheduler, and power interfaces touched by each optional tweak. |

---

<details>
<summary><strong>Build From Source (Windows 11 · Pure Rust)</strong></summary>

**Prerequisites:** Windows 11 (64-bit) and [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`). No Node.js, npm, WebView2, or external installer tools required.

```powershell
# 1. Run unit & Windows Ring-3 interface tests
cargo +stable-x86_64-pc-windows-msvc test --lib

# 2. Build Portable binary (target\release\quasar.exe)
cargo +stable-x86_64-pc-windows-msvc build --release --bin quasar

# 3. Build self-contained Windows Setup Installer (target\release\quasar-setup.exe)
cargo +stable-x86_64-pc-windows-msvc build --release --bin quasar-setup --features installer-embed
```

**Installer CLI Flags:** `quasar-setup.exe --silent` (unattended install) · `quasar-setup.exe --uninstall` (clean removal).

</details>

---

## Privacy, Security & License

- **100% Offline & Local:** Zero telemetry, zero analytics, zero cloud calls. Config is saved atomically to `%APPDATA%\Arbiter\config.json` and factory IRQ baselines to `%APPDATA%\Arbiter\interrupt_backup.json`.
- **100% Ring-3 User-Mode:** Zero kernel drivers (`.sys`), zero DLL injection, fully compatible with Windows 11 HVCI and anti-cheat systems.
- See [SECURITY.md](SECURITY.md) and [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under the [MIT License](LICENSE).
