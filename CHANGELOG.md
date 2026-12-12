# Changelog

All notable changes to **Quasar** are documented here.

## [1.1.0] — A lighter tray and adaptive CPU and memory controls

- **Tray mode** now destroys the WebView2 window and recreates it on demand. In a [controlled tray comparison](docs/V1_1_ENGINEERING.md#tray-measurements), median private commit for the process tree fell from 445.98 MiB to 10.56 MiB on one Windows 11 PC.
- **Taskbar minimize** suspends rendering and routine UI broadcasts. When activity subsides, the native governor can extend its sampling interval to at least 2.5 seconds.
- **WebGL2** updates plasma and three levels of bloom at about 15 Hz in a steady view. A separate pass keeps the ring and process markers sharp at a target of 30 FPS on AC power or 60 FPS during interaction.
- **SmartTrim** ranks candidates using working-set stability and fault history. A proportional–integral controller adjusts the budget up to four candidates per sample and can suspend selection after repeated fault spikes.
- **ProBalance** adapts the CPU threshold to DPC and interrupt activity. On supported hybrid CPUs it can steer persistent background loads toward efficiency cores and release that preference on focus.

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
