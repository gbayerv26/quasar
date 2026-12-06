<div align="center">
  <img src="docs/assets/quasar-icon.png" alt="Quasar Logo" width="112" height="112" />
  <h1>Quasar</h1>
  <p><strong>Adaptive Windows 11 Resource Governor &amp; Relativistic Hardware Cockpit</strong></p>

  <p>
    <img src="https://img.shields.io/badge/Platform-Windows%2011%20x64-0ea5e9?style=flat-square&logo=windows11&logoColor=white" alt="Windows 11 x64" />
    <img src="https://img.shields.io/badge/Engine-Rust%20%2B%20Tauri%20v2-f97316?style=flat-square&logo=rust&logoColor=white" alt="Rust + Tauri v2" />
    <img src="https://img.shields.io/badge/Safety-100%25%20Ring--3%20(No%20Drivers)-22c55e?style=flat-square" alt="100% Ring-3 Safe" />
    <img src="https://img.shields.io/badge/Binary-~6.6%20MB%20Portable-8b5cf6?style=flat-square" alt="~6.6 MB Portable Binary" />
    <img src="https://img.shields.io/badge/License-MIT-94a3b8?style=flat-square" alt="MIT License" />
  </p>

  <p>
    <a href="#why-quasar">Why Quasar</a> ·
    <a href="#the-live-singularity-visualization">Visualization</a> ·
    <a href="#what-quasar-does-to-your-system">System Effects</a> ·
    <a href="#performance--footprint">Performance</a> ·
    <a href="#quick-start">Quick Start</a> ·
    <a href="docs/SYSTEM_EFFECTS.md">Deep Technical Guide</a>
  </p>
</div>

---

<p align="center">
  <img src="docs/assets/quasar-cockpit.png" alt="Quasar Orbital Singularity Cockpit" width="100%" />
</p>

## Why Quasar

Most Windows performance utilities fall into one of two traps: either bloated dashboards full of risky black-box "boost" switches that break Windows updates, or ugly legacy task-manager spreadsheets that hide what is actually slowing your PC down.

**Quasar** takes a different approach:

- **100% Native Ring-3 Rust Governance:** Every process restraint, RAM trim, CPU Energy Performance Preference (EPP) shift, NVMe ReTrim, and Dual-Stack DNS/NIC adjustment runs through documented Windows 11 User-Mode APIs (`Win32`, `DXGI`, `CIM`). **Zero kernel drivers, zero anti-cheat conflicts, zero cloud telemetry.**
- **Cinema-Grade Telemetry You Can Actually Read at a Glance:** Your system is rendered as a live, physically inspired **Gargantua black hole & Event Horizon** driven 100% by real hardware telemetry. Live processes orbit as luminous stars, heavy resource consumers pull closer and glow hotter, and when Quasar trims idle memory or restrains a runaway app, you literally watch it spiral across the **Event Horizon** and get reclaimed.
- **Dual-Layer Design (Standard Cockpit & Pro Workbench):** Launch into a calm, edge-to-edge **Standard Mode** orbital cockpit framed by 6 live sparkline pods and a 1-click **Top Load** strip — or flip to **Pro Mode** for synchronized `uPlot` multi-metric charts, a 3D interactive **Silicon Micro-Die**, full process/affinity/EcoQoS tables, per-NIC adapter controls, and a reversible **Decision Ledger**.
- **Engineered to Stay Out of Your Way:** Ships as a single **~6.6 MB** portable executable. Uses **0% GPU** and **< 0.5% CPU** when minimized to the System Tray, and keeps active rendering whisper-light (~1 ms GPU shader time) via an axisymmetric full-resolution geodesic cache.

---

## The Live Singularity Visualization

Every visual detail in the Quasar viewport is tied directly to live Windows hardware sensors — never canned loops or fake curves.

| Visual Element | Real Telemetry It Represents | How You Interact With It |
| --- | --- | --- |
| **Swirling Accretion Disk** | Live **CPU load & average clock speed** — higher load speeds up Keplerian shear and heats the plasma from molten copper to blazing white-gold with relativistic Doppler beaming. | Drag to orbit, scroll to zoom (`60 FPS` interactive boost while moving; `30 FPS` silky idle). |
| **Einstein Photon Ring** | Live **DPC / ISR interrupt latency** — stays calm golden-white when latency is clean (`< 1%`) and ripples with ionized shimmer during driver/interrupt spikes. | Visual early warning for audio crackle or micro-stutter causes. |
| **Orbiting Process Stars & Wakes** | Your **top active Windows processes** — heavier CPU/RAM apps pull into tighter inner orbits with warmer glow and curved wakes; calm/EcoQoS apps cruise wider out. | **Hover** any star for live CPU/RAM/status tooltip; **Click** to jump straight to that process in the Process Manager. |
| **Event Horizon Reclamation Core** | **Live governance sink** floating dead-center in the pitch-black void. Displays total **Reclaimed RAM** / **Vitality** at rest, and flashes the exact process (`vmmem · -90 MB trimmed`) whenever a star spirals into the black hole upon trim, restraint, or exit. | Watch memory trims, ProBalance restraints, and closed apps visibly cross the horizon in real time. |
| **Top Load Strip** | Bottom-center 1-click bar highlighting the **top 3 heaviest processes** right now. | **Hover** a chip to flare its orbiting star; **Click** to inspect/cap/trim it immediately. |
| **Peripheral 5D Bulk Lattice** | Subtle architectural outer framing that breathes along 5 telemetry axes (CPU, RAM, Disk, Network, GPU). | Switch modes anytime: `Singularity × 5D`, pure `Gargantua`, or `5D Bulk`. |
| **3D Silicon Micro-Die** | Real detected CPU core/CCD/P-core & E-core layout in the **Hardware Lab** with per-core thermal glow and live frequency readouts. | Click individual silicon cores to inspect per-core clocks, load, and DPC contribution. |

> For the full graphics architecture — including the axisymmetric `RGBA16F` geodesic cache, analytical native high-DPI anti-aliasing, dual-epoch fluid turbulence texture, shadow-preserving Dual-Kawase HDR bloom, and AgX tone mapping — see [**docs/VISUALIZATION_AND_PERFORMANCE.md**](docs/VISUALIZATION_AND_PERFORMANCE.md).

---

## What Quasar Does to Your System

Quasar focuses on **safe, measurable responsiveness** — preventing background tasks from starving your active game, IDE, browser, or audio DAW without breaking Windows stability.

| Subsystem | What It Does | Real-World Effect | Reversibility |
| --- | --- | --- | --- |
| **ProBalance Governor** | Detects non-foreground processes saturating CPU while you work or game and temporarily lowers their priority / applies EcoQoS. | Eliminates UI freezes, mouse hitching, and 1% low frame drops during background compiles, updates, or indexing. | **Automatic** (restores priority as soon as load drops) + 1-click **Undo** in Ledger. |
| **SmartTrim Memory Relief** | Trims bloated working sets of idle background processes and optionally flushes Windows standby memory under high pressure (never touches foreground apps or system processes). | Reclaims hundreds of MB to several GB of RAM before Windows starts heavy pagefile thrashing. | **In-memory only** — apps page back naturally if needed; zero permanent change. |
| **Adaptive Intent & Energy (EPP)** | Automatically switches power intent (`Adaptive`, `Gaming`, `Work`, `Creator`, `Silent`) and tunes Intel/AMD **Hardware P-State EPP** (`0–100`) cleanly on AC vs DC battery. | Snappier boost responsiveness on AC and gaming; cooler, quieter fans and longer runtime on battery. | **1-click Restore Windows Defaults** or change anytime in Energy view. |
| **GPU Telemetry (Zero Overhead)** | Reads live VRAM, GPU utilization, temperature, power, and clocks via native **DXGI** + dynamic **AMD ADL2 (`atiadlxx.dll`)** & **NVIDIA NVML (`nvml.dll`)**. | Full GPU awareness in ~0.40 ms without installing bloated vendor background suites. | **Read-only** telemetry. |
| **NVMe & Storage Care** | Detects real NVMe/SSD temperatures, health wear, and media type, with 1-click safe Windows **ReTrim (`Optimize-Volume`)**. | Keeps SSD write latency fast and monitors thermal throttling. | **Standard Windows maintenance** command. |
| **Network & Dual-Stack DNS/DoH** | Benchmarks DNS resolvers (Cloudflare, Google, Quad9, AdGuard), applies **IPv4 + IPv6 DNS-over-HTTPS**, tunes allowlisted Wi-Fi/Ethernet NIC properties by interface index, and configures TCP stack settings (`BBR2` / `CUBIC` with automatic Win11 loopback safety rollback). | Lower DNS lookup latency, encrypted DNS privacy, and reduced bufferbloat/jitter. | **Every change logged** with 1-click **Undo** and **Restore Windows Defaults**. |
| **Protected Process Shield** | Hard-coded kernel-safety allowlist blocking any priority/trim/affinity action against `System`, `csrss.exe`, `lsass.exe`, `dwm.exe`, `audiodg.exe`, `MsMpEng.exe`, `EasyAntiCheat`, `BEService`, `vgc.exe`, and `quasar.exe`. | Prevents BSODs, audio dropouts, Windows Defender interference, and anti-cheat false positives. | **Always enforced** in Rust core. |

> For an exhaustive breakdown of every Windows API, Registry key, CIM command, and safety guard, read [**docs/SYSTEM_EFFECTS.md**](docs/SYSTEM_EFFECTS.md).

---

## Performance & Footprint

A resource governor should never become a resource hog itself.

| Metric | Project reference measurements | Notes |
| --- | --- | --- |
| **Portable Binary Size** | **~6.6 MB** (`quasar-v1.0.0.exe`) | Single self-contained Rust + Tauri v2 executable (uses Windows 11 built-in WebView2). |
| **Background Tray GPU Usage** | **0.0%** | WebGL2 render loop halts completely (`0 FPS`) when minimized to tray or hidden. |
| **Background Tray CPU Usage** | **< 0.5%** | Lightweight native Rust telemetry & governor loop. |
| **Active Window GPU Cost** | **~1 ms / frame** (~2–5% GPU on mid-range dGPU) | Zero per-frame raymarching via axisymmetric geodesic cache + prebaked turbulence texture + quarter-res Dual-Kawase bloom. |
| **Active Framerate Cadence** | **30 FPS** visible (including 2nd monitor) · **60 FPS** while dragging/zooming · **24 FPS** battery · **0 FPS** hidden | Smooth even while working in other windows; zero stutter. |
| **GPU Sensor Poll Latency** | **~0.40 ms** | Native DXGI + dynamically loaded ADL2/NVML (no WMI/PowerShell polling). |
| **Rust Core Unit Tests** | **65 tests passed** | Zero Clippy warnings (`cargo clippy --all-targets -- -D warnings`). |

---

![Quasar Memory view with live RAM composition and SmartTrim controls](docs/assets/quasar-memory.png)

## System Tray & Background Governance

When you click the window **Close (`×`)** button, Quasar prompts you clearly with two choices:

- **Minimize to Tray *(Recommended)*:** Hides the UI (`0%` GPU) while keeping **ProBalance**, **SmartTrim**, and **Energy governance** active in the background. Right-click the Quasar icon in the Windows System Tray (bottom-right near the clock) anytime to reopen or exit.
- **Quit Completely:** Shuts down Quasar and stops all background governance immediately.

Optional **Silent Elevated Autostart** (in *Settings*) registers a clean Windows Task Scheduler logon task (`ONLOGON`, highest privilege) so Quasar starts silently in the tray with zero UAC prompt on reboot.

---

## Quick Start

### Option 1: Windows Installer *(Recommended — Includes Run on Startup)*
1. Download **`Quasar_1.0.0_x64-setup.exe`** from the [Releases](../../releases) page.
2. Run the setup wizard (install for *Current User* or *All Users*).
3. Quasar installs cleanly with Start Menu & Desktop shortcuts, a standard Windows **Apps & Features** uninstaller, and **automatically launches silently in the System Tray on Windows startup (`0%` GPU)** — with full cleanup on uninstall.

### Option 2: Portable Binary
1. Download **`quasar-v1.0.0.exe`** from the [Releases](../../releases) page.
2. Run it anywhere on **Windows 11 (64-bit)** — no installer required. You can toggle **Launch on Windows Startup** or **Silent Elevated Autostart** anytime inside *Settings*.
   - Standard user mode unlocks live telemetry, Process Explorer, SmartTrim (user processes), and GPU/Storage readouts.
   - Click **Elevate Now** in the top bar (or Run as Administrator) to unlock full ProBalance, EPP power tuning, NIC/DNS/DoH configuration, and NVMe ReTrim.

### Option 3: Build from Source

**Prerequisites:**
- Windows 11 (64-bit) with built-in Microsoft Edge WebView2
- [Rust](https://rustup.rs/) (`stable-x86_64-pc-windows-msvc`)
- [Node.js](https://nodejs.org/) 20+

```powershell
# 1. Install frontend dependencies
npm ci

# 2. Build both the portable binary and Windows NSIS installer
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
$env:RUSTFLAGS = "--remap-path-prefix=$env:USERPROFILE=/build -C strip=symbols -C link-arg=/PDBALTPATH:%_PDB%"
npx tauri build --bundles nsis

# Outputs:
# - Portable binary: src-tauri/target/release/quasar.exe
# - Windows setup:   src-tauri/target/release/bundle/nsis/Quasar_1.0.0_x64-setup.exe
```

To run the full test & lint suite:

```powershell
npm run typecheck
cargo test --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
```

---

## Privacy, Security & Safety

- **Zero Telemetry / Zero Analytics:** Quasar never phones home, never collects hardware fingerprints, and never transmits system data. The only optional outbound network activity is when *you* explicitly trigger the DNS Latency Benchmark (`1.1.1.1`, `8.8.8.8`, `9.9.9.9`, `94.140.14.14`).
- **No Kernel Drivers:** 100% Ring-3 user-mode code — completely compatible with Vanguard, Easy Anti-Cheat, BattlEye, and Windows Core Isolation / HVCI.
- **Full Auditability & Rollback:** Every governance action writes to the local **Decision Ledger** with **1-click Undo** and a global **Restore Windows Defaults** button.

See [SECURITY.md](SECURITY.md) for responsible disclosure and [CONTRIBUTING.md](CONTRIBUTING.md) to get involved.

## Credits & Built With

Google Gemini Neon (Antigravity) co-engineered the Rust Ring-3 governor, the WebGL2/GLSL3 relativistic Gargantua HDR renderer, and the application architecture.

## License

Licensed under the [MIT License](LICENSE). Copyright © Quasar Contributors.
