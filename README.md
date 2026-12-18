<div align="center">
  <img src="docs/assets/quasar-icon.png" alt="Quasar Logo" width="116" height="116" />
  <h1>Quasar</h1>
  <p><strong>Real-Time Systems Governance for Windows 11 — Engineered in 100% Pure Rust</strong></p>
  <p><em>Research-backed CPU, memory, energy, storage, and latency governance paired with a live GPU hardware cockpit — in ~14 MB of RAM and 0% GPU in the tray.</em></p>

  <p>
    <a href="https://github.com/gbayerv26/quasar/releases/latest">
      <img src="https://img.shields.io/badge/Download-v2.1.0%20Setup%20%26%20Portable-0ea5e9?style=for-the-badge&logo=windows11&logoColor=white" alt="Download Quasar v2.1.0" />
    </a>
  </p>

  <p>
    <img src="https://img.shields.io/badge/100%25%20Pure%20Rust-Native%20DX12%20%7C%20Zero%20WebView-f97316?style=flat-square&logo=rust&logoColor=white" alt="100% Pure Rust" />
    <img src="https://img.shields.io/badge/Footprint-~14%20MB%20RAM%20%7C%200%25%20Tray%20GPU-06b6d4?style=flat-square" alt="Ultra-low footprint" />
    <img src="https://img.shields.io/badge/Safety-100%25%20Ring--3%20(Zero%20Drivers)-22c55e?style=flat-square" alt="100% Ring-3 Safe" />
    <img src="https://img.shields.io/badge/Privacy-Zero%20Telemetry-8b5cf6?style=flat-square" alt="Zero Telemetry" />
    <img src="https://img.shields.io/badge/License-MIT-94a3b8?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="#get-quasar-v210">Download</a> ·
    <a href="#the-research-behind-quasar">The Research</a> ·
    <a href="#built-for-clarity-not-jargon">Experience</a> ·
    <a href="docs/USER_GUIDE.md">User Guide</a> ·
    <a href="docs/HOW_QUASAR_WORKS.md">How It Works</a> ·
    <a href="docs/ARCHITECTURE.md">Architecture</a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/quasar-cockpit.png" alt="Quasar Orbital Singularity Cockpit" width="100%" />
</p>

## Why Quasar Exists

Most Windows "optimizers" fall into one of two traps:
- **Heavy wrappers** burning 200+ MB of RAM just to render a dashboard, pushing placebo registry tweaks or blind "RAM cleaners" that actually cause stuttering.
- **Opaque power-user tables** that assume every user already knows what `DPC latency`, `Standby P0–P7`, `Hardware EPP`, or `EcoQoS` means.

**Quasar takes a different path.** Every subsystem is grounded in real operating-system and performance research, built from the ground up in **100% pure Rust** (no Electron, no WebView2, no Chromium, no JavaScript, and no risky kernel drivers), and designed so anyone can see **what** their PC is doing, **why** Quasar intervened, and **undo** any action with a single click.

---

## Get Quasar v2.1.0

Choose whichever fits your workflow — **both** editions include silent, zero-UAC automatic startup on every Windows login (on AC power and battery):

| Edition | Best For | Start with Windows |
| --- | --- | --- |
| [**Windows Setup Installer**](https://github.com/gbayerv26/quasar/releases/latest) (`Quasar-v2.1.0-Setup.exe`) | Most users — 1-click install to `Program Files`, Start Menu & Desktop shortcuts, clean Windows Uninstall | Enabled automatically during setup (silent tray boot, zero UAC prompts) |
| [**Standalone Portable**](https://github.com/gbayerv26/quasar/releases/latest) (`Quasar-v2.1.0-Portable.exe`) | USB drives, clean setups, zero installation footprint | Toggle **Settings → Start with Windows** for the exact same silent boot |

> **System Requirements:** Windows 11 (64-bit). Quasar launches with Administrator privileges automatically to unlock full Ring-3 Windows controls without installing any kernel driver.

---

## The Research Behind Quasar

Quasar doesn't guess or blindly kill tasks. Four core governance engines work together in strict order on every tick:

### 1. Anti-Stutter CPU & Hybrid Silicon Governance (`ProBalance 3.5`)
Background updaters, indexers, and build swarms ruin desktop responsiveness long before total CPU hits 100%.
- **Hysteresis-Gated Restraint:** Waits for sustained contention before lowering a background hog's CPU priority, I/O priority, and engaging Windows **EcoQoS** — then releases it the instant you focus the window or load subsides.
- **Online Kernel DPC Awareness:** Tracks a live EWMA of kernel DPC latency and tightens restraint thresholds automatically when driver/interrupt spikes threaten audio or frame pacing.
- **Hybrid P-Core / E-Core Steering:** Detects Intel/AMD hybrid and multi-CCD silicon topology and softly steers persistently saturated background processes onto **E-cores**, keeping high-clock **P-cores** clear for your active work.
- **Call & Stream Shield:** Automatically protects active **Zoom, Teams, Discord, OBS, and Webex** sessions from restraint while tightening background limits around them.

### 2. Anti-Thrash Memory Governance (`SmartTrim 2.5`)
Traditional "RAM boosters" blindly flush working sets, forcing active apps right back into disk page faults.
- **TMO-Inspired PI Pressure Control:** Modeled on Meta's *Transparent Memory Offloading* feedback control, SmartTrim scales reclamation gently with real memory pressure and backs off immediately if refault velocity rises.
- **Memory-Fit Coldness Ranking:** Scores every candidate by working-set stability and page-fault velocity — demoting truly stagnant background bloat to low page priority (`M2`) first, and only trimming processes proven to be **Cold** (never foreground, active, or protected apps).
- **8-Priority Standby Visibility:** Inspects and selectively purges low-priority Windows Standby buckets (`P0–P4`) without wiping warm caches (`P5–P7`).

### 3. Hardware-Aware Energy, SSD & Network Governance
- **Adaptive Silicon Energy & Hardware EPP:** Classifies live workloads (*Interactive*, *Heavy Compute*, *Idle*, *Battery Saving*) with 3-tick hysteresis and tunes Windows 11 Power Overlays and processor **Hardware EPP (`0–100`)** independently for plugged-in vs. battery use — while respecting manual overrides.
- **SSD-Safe Storage Care:** Automatically distinguishes NVMe/SSD from HDD drives (**never defrags SSDs**), exposes DirectStorage **BypassIO** & SMART wear telemetry, triggers safe TRIM/ReTrim, and cleans temporary/shader caches safely while skipping locked files.
- **Bufferbloat & Latency Intelligence:** Measures live latency and jitter with real bufferbloat grading, benchmarks major encrypted **DNS-over-HTTPS** resolvers (Cloudflare, Quad9, Google, AdGuard), tunes TCP congestion control (**BBR2** with automatic loopback rollback safety), and manages per-app **DSCP QoS** priority rules.

### 4. Real-Time GPU Cockpit in ~14 MB of RAM
Your live hardware isn't buried in a static spreadsheet:
- **Orbital Singularity & 5D Telemetry Bulk:** A real-time multi-pass GPU simulation whose spin, turbulence, photon ring, and orbiting process satellites mirror live CPU, RAM, GPU, NVMe, and network behavior.
- **3D Silicon Micro-Die:** Dynamically renders your exact detected physical/logical cores, P-core / E-core layout, and cache domains (`CCD`) with live per-core load and heat.
- **iOS Liquid Glass & Native Windows 11 Materials:** Switch live between real-time GPU **iOS Liquid Glass** refraction, **Obsidian Glass**, **Windows 11 Mica**, and **Solid** contrast — all using a lean single-backend DirectX 12 pipeline that sips **~12–18 MB RAM** and drops to **0% GPU** in the System Tray.

---

## Built for Clarity, Not Jargon

- **Two Modes, One Shortcut (`Ctrl+Shift+P`):** Stay in the calm **Standard Mode** cockpit with Quick Tune, or open the full **Pro Mode** 10-view workbench (Command Deck, CPU Micro-Die, Processes, Memory, Storage, Network, Energy, Startup & GPU, Rules & Ledger, Settings).
- **Built-In Plain-English `? Guide` Legends Everywhere:** Every single screen includes a clickable **`? Guide`** popover and inline **`?`** tooltips explaining technical terms in plain English — zero guesswork required.
- **Immutable Safety Shield & Full Reversibility:** Critical Windows, audio, security, VM, anti-cheat, and Quasar processes can never be modified. Every governor decision is logged in plain English inside the **Decision Ledger** with **1-click Undo**, backed by a global **Restore Windows Defaults** button.

---

## Documentation

| Guide | What You'll Find |
| --- | --- |
| [**How Quasar Works**](docs/HOW_QUASAR_WORKS.md) | Complete end-to-end walkthrough of the runtime, governor pipeline, shaders, and safety architecture. |
| [**User Guide**](docs/USER_GUIDE.md) | Friendly guide to every view, control, badge, startup option, and recovery tool — assumes zero kernel knowledge. |
| [**Architecture**](docs/ARCHITECTURE.md) | Developer reference covering the 100% pure Rust stack, concurrency model, Win32/NT APIs, and module map. |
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

- **100% Offline & Local:** Zero telemetry, zero analytics, zero background cloud calls. Config is saved atomically to `%APPDATA%\Arbiter\config.json`.
- **100% Ring-3 User-Mode:** Zero kernel drivers (`.sys`), zero DLL injection, fully compatible with Windows 11 HVCI and anti-cheat systems.
- See [SECURITY.md](SECURITY.md) and [CONTRIBUTING.md](CONTRIBUTING.md). Licensed under the [MIT License](LICENSE).
