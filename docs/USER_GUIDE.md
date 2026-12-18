# Quasar — User Guide

> An approachable, zero-jargon guide to **Quasar** on Windows 11. You do **not** need any kernel or systems knowledge to use Quasar safely and get a smoother, quieter, more responsive PC.

Want to know how it works under the hood? Read [**How Quasar Works**](HOW_QUASAR_WORKS.md) or the [**Architecture Specification**](ARCHITECTURE.md).

---

## 1. What Quasar Is (and What It Never Does)

Quasar is a **100% pure Rust** native Windows 11 utility that stops background apps from hogging your CPU, RAM, disk, and power budget while you work, game, browse, or sit on a video call.

- **No kernel drivers:** Everything uses official Windows 11 **user-mode (Ring-3)** APIs — completely safe with Vanguard, Easy Anti-Cheat, BattlEye, FACEIT, and Windows Core Isolation / HVCI.
- **No browser bloat:** Zero WebView2, zero Chromium, zero JS/HTML/CSS. One fast native executable.
- **No telemetry or cloud account:** Quasar never phones home. The only optional outbound traffic is when you run the DNS speed test or enable the lightweight network latency probe.
- **Every change is reversible:** Every action appears in the **Decision Ledger** with **1-click Undo**, plus a global **Restore Windows Defaults** button in Settings.

---

## 2. First Launch: The 4-Step Ignition Wizard

On your first run, Quasar walks you through a quick **Smart Calibration Wizard** (you can re-run it anytime from **Settings → Re-run Smart Calibration Wizard**):

1. **Step 1 — Workload Intent:** Pick the persona that matches how you use your PC (`Balanced`, `Developer`, `Creative`, `Productivity`, or `Quiet`).
2. **Step 2 — Acoustics & Atmosphere:** Slide your acoustics vs. performance bias (`0–100`), preview **Surface Material** live (`iOS Liquid Glass`, `Obsidian Glass`, `Mica`, or `Solid`), and choose one of 6 **Accent Colors**.
3. **Step 3 — Network & Storage Safety:** Opt in or out of checking NTFS TRIM & `DisableLastAccess`, enabling **BBR2** TCP congestion control (with a Windows 11 localhost loopback safety fix), and benchmarking/applying the fastest encrypted **DoH DNS**.
4. **Step 4 — Live Hardware Blueprint:** Review every step before Quasar applies anything. Steps that need Administrator rights are clearly marked.

---

## 3. Standard Mode vs. Pro Mode

Press **`Ctrl+Shift+P`** anywhere inside Quasar (or click the **Standard | Pro** pill in the top bar, or the right-most icon in the bottom dock) to flip instantly between two layouts:

| Mode | Best For | What You See |
| --- | --- | --- |
| **Standard Mode** | Calm, everyday monitoring & 1-click actions | Full-viewport live **Singularity** cockpit, 6 floating telemetry pods, **Top Load** strip, and a floating bottom **Lucent Dock** (`Command Deck`, `CPU Micro-Die`, `Quick Tune`, `Enable Pro Mode`). |
| **Pro Mode** | Power users & fine-grained tuning | A **228 px left navigation rail** with all **11 views** (including **Interrupts & PCIe (MSI-X)**), a **Quasar Overhead** live mini-meter (`CPU %` & `RAM MB`), synchronized 4-panel waveform charts, full process inspector, network/storage/energy controls, plain-English `? Guide` legends on every page, and the Decision Ledger. |

### The Quick Tune Popover (Standard Mode)
Click the **sliders icon** in the bottom dock to open Quick Tune without leaving the cockpit:
- Switch Intent Mode: **Adaptive Auto**, **Focus**, **Throughput**, or **Quiet**.
- **Relieve RAM** (runs safe cold SmartTrim).
- **Trim C: SSD** (runs safe NVMe/SSD ReTrim on `C:`).
- Toggle **Keep Awake** (prevents idle display sleep).

---

## 4. Every View Explained

> **Tip:** Every view in Quasar v3.0.0 includes a **`? Guide`** button in the top-right header and inline **`?`** tooltips beside technical settings — click or hover anytime for instant plain-English explanations.

### 1. Command Deck
- **In Standard Mode:** Shows the live **Gargantua × 5D Bulk** singularity driven by your real hardware sensors:
  - **Accretion disk speed & heat** = live CPU load & clock speed.
  - **Einstein Photon Ring shimmer** = live **DPC / ISR** driver interrupt latency (early warning for audio crackles or stutters).
  - **Orbiting stars** = up to 28 heaviest active processes. Hover any star for CPU/RAM/status; click it to jump straight into the Process Inspector (auto-opens Pro Mode).
  - **Event Horizon core** (center) = flashes whenever a process exits, gets trimmed, or gets restrained.
  - **6 Orbital Telemetry Pods:** **Compute**, **Memory**, **GPU**, **NVMe Storage**, **Network**, and **Governor Pulse**.
  - **Top Load strip** = quick chips for the heaviest apps right now.
- **In Pro Mode:** A **61/39 Engineering Bento** pairing the Singularity stage with 5 detailed subsystem cards, followed by **Live Subsystem Waveforms** (4 synchronized crosshair charts: *Compute & Kernel DPC*, *Memory & Standby Cache*, *Storage I/O & GPU*, and *Network & Latency* with Pause/Resume), plus the recent **Decision Ledger**.

### 2. CPU Micro-Die
- Interactive **3D hardware layout** of your actual detected CPU cores, P-cores/E-cores, cache domains (CCDs), and I/O die.
- Shows a live Gaussian thermal/load heatmap and animated L3 / cross-CCD fabric pulses.
- Drag to orbit, use the **Camera** presets (`Hero`, `Top`, `Horizon`), and click any core tile to inspect its load, clock speed, and DPC share.

### 3. Processes *(Pro Mode)*
- Full live process table with search, sorting, and lens filters (`All` / `Memory`, plus chips for high CPU, restrained, EcoQoS, rule active, and hide protected).
- Clicking a row opens the **Kernel Process Inspector**, where you can safely adjust:
  - **CPU Priority Class** (`Idle`, `BelowNormal`, `Normal`, `AboveNormal`, `High` — `Realtime` is intentionally blocked).
  - **Efficiency Mode (EcoQoS)** (`on`, `off`, `backgroundOnly`).
  - **I/O Priority** (`VeryLow`, `Low`, `Normal`, `High`).
  - **Memory Page Priority (`M1–M5`)** — lower numbers let Windows reclaim cold pages from that app first.
  - **Soft CPU Sets** — steer an app gently to `P-Cores`, `E-Cores`, `CCD0`, `CCD1`, `No SMT`, or custom cores without breaking Windows Thread Director.
  - **Job Object CPU Rate Cap (`1–100%`)** — hard ceiling on how much CPU a noisy app can use.
  - **Per-App GPU Routing (DirectX)** — ask Windows to run an app on Power Saving or High Performance GPU.
- Manual changes automatically tell ProBalance to **defer** so it won't fight your settings.

### 3b. Interrupts & PCIe (MSI-X) *(Pro Mode — New in v3.0.0)*
- **Live Per-Core DPC & ISR Chart:** Shows real per-core Deferred Procedure Call (amber) and Hardware Interrupt (cyan) load right beside a **Core 0 Skew** indicator and total `IRQ/s`, making Core-0 bottlenecks immediately visible.
- **Smart IRQ Balance (Topology-Aware):** Click **Preview & Apply Smart Plan** to inspect a dry-run diff isolating your **GPU**, **USB xHCI (mouse/keyboard)**, **NIC**, and **Audio** onto distinct unparked physical cores off Core 0 (preferring upper P-Cores on Intel Hybrid and CCD 0 on AMD X3D) — without touching NVMe multi-queue spread or forcing unsafe audio MSI.
- **PCIe Device Inspector:** Filter by GPU, USB, Network, Audio, Storage, or Legacy INTx; verify true hardware MSI/MSI-X support; pin specific cores visually; and see clear **Safety Shield** badges (`Recommended`, `Safe`, `Caution`, `Locked`). Changes activate cleanly on your next reboot (**Reboot Pending** banner clears automatically after reboot) and revert anytime via **Revert All to OS Default**, **Decision Ledger Undo**, or **Restore Windows Defaults**.
- **Companion Latency Controls:** AC-power **PCIe ASPM** (`Off`/`Moderate`/`Max`), AC-power **USB Selective Suspend**, live **System Timer Resolution**, and **QPC Timer Hygiene** status.

### 4. Memory *(Pro Mode)*
- **Physical RAM & Commit Composition:** Clear visual breakdown of in-use RAM, cached Standby memory, modified pages, kernel paged/non-paged pools, and commit charge.
- **Windows 8-Priority Standby List (`P0–P7`):** Shows cached file memory split across Windows' 8 priority buckets.
  - **Safe Purge (Low-Priority P0–P2)** drops only low-priority cached pages.
  - **Emergency Full Standby Purge** asks for confirmation before clearing the full Standby List.
- **SmartTrim 2.5 Policy:** Toggle automatic trimming and tune its pressure trigger, minimum working set, and max page-fault threshold.
- **Process Memory Explorer (Top 25):** Searchable list of the biggest RAM consumers with quick trim actions.

### 5. Storage & SSD *(Pro Mode)*
- **Volumes, DirectStorage BypassIO & 8dot3:** Per-volume free space, NVMe/SSD/HDD media type, DirectStorage **BypassIO** status, and toggle for legacy **8dot3** short filenames.
- **NTFS & TRIM Kernel Hygiene:** Verify `DisableDeleteNotify = 0` (TRIM enabled), toggle `DisableLastAccess`, and run safe **ReTrim** (never defrags SSDs).
- **Dry-Run Safe Cache Hygiene:** Previews reclaimable space before cleaning **only** your User Temp folder and (optionally) Windows shader cache. Locked/in-use files are skipped cleanly.

### 6. Network & QoS *(Pro Mode)*
- **Live Throughput, Latency & Bufferbloat:** Shows download/upload KB/s, ping/jitter, and bufferbloat grade.
- **Live Multi-Provider DNS Speed Benchmark & Dual-Stack DoH:** Races **Cloudflare (`1.1.1.1`)**, **Quad9 (`9.9.9.9`)**, **Google Public DNS (`8.8.8.8`)**, and **AdGuard DNS (`94.140.14.14`)**, recommends the fastest, and applies encrypted **DNS-over-HTTPS**.
- **Windows 11 TCP Stack Controls:** Switch congestion provider (`BBR2` / `CUBIC`), adjust TCP global options, toggle MMCSS `NetworkThrottlingIndex`, flush DNS cache, or reset TCP defaults.
- **Dynamic NIC Hardware Properties:** Safely tweak supported Wi-Fi/Ethernet adapter properties by interface index.
- **Per-App QoS DSCP Prioritizer:** Create or remove Windows QoS DSCP tagging rules (e.g. DSCP `46` for real-time voice/gaming) for specific executables.
- **Active Process TCP Sockets:** Live view of which processes hold open TCP connections.

### 7. Energy *(Pro Mode)*
- **Windows 11 Effective Power Overlay:** Switch between `Efficiency`, `Balanced`, and `Performance`.
- **Hardware Energy Performance Preference (`PERFEPP`):** Separate **AC (Plugged In)** and **DC (Battery)** sliders from `0` (maximum boost/responsiveness) to `100` (maximum battery life/coolness). Manual changes pause automatic Energy overrides for **5 minutes**.
- **Adaptive Energy & IdleSaver Governor:** Configure idle timer (`idle_saver_seconds`, default **180 s**) and **Keep-Awake** (prevent display/system sleep).
- **Windows Power Plans:** View and switch installed Windows power schemes.

### 8. Startup & GPU *(Pro Mode)*
- **Startup Apps Governor:** Enable or disable Windows logon apps using Windows' official `StartupApproved\Run` binary flags — nothing is deleted, so every toggle is reversible. Filter by `All`, `Enabled`, or `High` impact.
- **Per-App GPU Routing & System Graphics:** Shows HAGS / VBS / HVCI status and lets you add or change per-app DirectX GPU preferences.

### 9. Rules & Ledger *(Pro Mode)*
- **Rule Editor:** Create persistent wildcard rules (e.g. `node*.exe`, `blender.exe`) so Quasar automatically applies your preferred priority, EcoQoS, I/O priority, Memory Priority, Soft CPU Sets, CPU rate cap, or ProBalance/SmartTrim exclusions every time that app starts.
- **Explainable Decision Ledger:** Filterable, searchable audit log of up to 300 recent entries showing *Subsystem*, *Action*, *Target*, *Reason*, *Exact Windows API*, and a **1-click Undo** button for reversible changes.

### 10. Settings *(Pro Mode)*
- **Ring-3 Privilege Matrix & Silent Auto-Elevate:** Shows which privileges are granted and lets you toggle **Auto-Elevate at Login (Zero UAC Prompts)**.
- **Appearance & Dark Obsidian Liquid Glass:** Choose surface material (`iOS Liquid Glass`, `Obsidian Glass`, `Mica`, `Solid`), theme mode (`Follow Windows`, `Dark Obsidian`, `Light Frost`), 6 accent swatches (`Windows`, `Cyber Cyan`, `Cobalt`, `Emerald`, `Plasma Violet`, `Solar Amber`), and toggle Pro Mode.
- **ProBalance 3.5 & Governor Tuning:** Sliders and toggles for every governor default, telemetry sample interval (`500 ms`, `1.0 s`, `2.0 s`, `3.0 s`), **Start with Windows**, **Start Minimized to System Tray**, and **Automatic GitHub Updates (On Open & Startup)** with manual **Check Now** / **Install** controls (SHA-256 verified, works identically on both Installed and Portable builds).
- **Quasar Self-Efficiency Monitor:** Live CPU %, RAM MB, and PC Vitality score, plus **Copy Diagnostics JSON** and **Export Diagnostics JSON**.
- **Global Safety Recovery:** Two-step **Restore Windows Defaults** button.

---

## 5. How the Governors Work (Plain English + Defaults)

### ProBalance 3.5 (Stops Background Stutter)
When your PC is busy (**System Load ≥ 55%** by default) and a **background** app uses **≥ 25% CPU** for 2 ticks in a row (or floods disk I/O ≥ **25 MB/s**), Quasar temporarily lowers its priority to `BelowNormal`, sets I/O to `Low`, and enables **EcoQoS**.
- If it stays saturated on a hybrid CPU (3+ ticks, no user rule), Quasar steers it onto **E-cores**.
- **Automatic release:** Restores original settings after 3 calm ticks or **immediately** when you click into that window.
- **Call-Aware ProBalance** (on by default): Never slows `zoom.exe`, `teams.exe`, `ms-teams.exe`, `discord.exe`, `obs64.exe`, or `webex*.exe` during active calls/streams, and tightens background restraint thresholds by 5% while a call is active.
- **Background Browser EcoQoS** (on by default): Quietly places unfocused browsers/Electron apps into EcoQoS + Memory Priority `2`.
- **Multi-Instance Balancer** (on by default): If **4+ copies** of the same app together burn **≥ 40% CPU**, gently demotes the busiest ones until the group eases back below 40%.
- **Foreground Boost** (off by default): Optionally bumps your active foreground window to `AboveNormal`.

### SmartTrim 2.5 (Prevents RAM Thrashing)
Triggers automatically when RAM reaches **80%** (default):
- **Safety rules:** Only targets *background, non-protected, idle* apps using **≥ 256 MB** RAM, **< 2% CPU**, and **≤ 5.0 page faults/s**, with a **120-second cooldown** per app.
- Skips apps whose memory size is actively churning up and down (**Memory-Fit** guard).
- **Stage 1** (`≥ 80%`): Lowers Memory Priority to `2` (Low) so Windows trims gently if needed.
- **Stage 2** (`≥ 85%`, or sustained pressure): Also trims cold pages from the working set.
- **Refault Backoff:** If a recently trimmed app suddenly starts reading pages back heavily, SmartTrim automatically pauses.

### Intent Modes (How Aggressive Should Energy & Governance Be?)

| Intent Mode | On AC (Plugged In) | On Battery | Best For |
| --- | --- | --- | --- |
| **Adaptive Auto** *(default)* | Balanced (`EPP 40`) normally; Performance (`EPP 10`) under heavy compute; Efficiency (`EPP 80`) when idle | Efficiency (`EPP 65–85`), Balanced (`EPP 35`) under heavy compute | Everyday automatic balance |
| **Focus** | Balanced (`EPP 25`), tighter ProBalance thresholds (CPU × 0.75, System − 10%) | Balanced (`EPP 45`); Efficiency (`EPP 75`) when idle | Deep work, coding, writing, audio/video calls |
| **Throughput** | Performance (`EPP 0`), protects foreground process tree | Balanced (`EPP 30`) | Gaming, compiling, rendering, benchmarks |
| **Quiet** | Efficiency (`EPP 80`) | Efficiency (`EPP 90`) | Cool temperatures, silent fans, max battery |

---

## 6. Badges, Scores & Metrics Explained

| Badge / Metric | What It Means |
| --- | --- |
| **Vitality (`0–100`)** | Overall PC health snapshot combining **CPU headroom (35%)**, **DPC/ISR latency health (25%)**, **RAM pressure (25%)**, and **Network bufferbloat grade (15%)**. Green ≥ 75, Amber 45–74, Red < 45. |
| **DPC Alert** | Appears in the titlebar when kernel **DPC % ≥ 5.0%**. Click it to open **CPU Micro-Die** and see which cores are taking the hit. |
| **Admin / Standard Pill** | Shows whether Quasar holds Administrator privileges. **Admin** unlocks Standby P0–P7, TCP/DoH, NIC tweaks, TRIM, and cross-session process control. |
| **Bufferbloat Grade** | Network responsiveness under load: `Crisp` (best), `Good`, or `Elevated` (noticeable latency spikes). |
| **EcoQoS** | Windows 11 Efficiency Mode — runs background tasks cooler and quieter. |
| **M1–M5** | Windows Memory Priority (`1` = evict first when RAM gets tight, `5` = protect normally). |
| **PERFEPP (`0–100`)** | CPU Energy Performance Preference (`0` = fastest boost, `100` = most efficient). |
| **Standby P0–P7** | Cached file memory waiting in RAM, split from lowest priority (`P0`) to highest (`P7`). |
| **BypassIO** | Windows DirectStorage fast-path support for loading game assets straight from NVMe SSDs. |
| **8dot3** | Legacy short DOS filenames (`PROGRA~1`). Turning them off avoids extra filesystem metadata writes. |

---

## 7. Always-Admin UAC & Auto-Elevate at Login

Quasar embeds an official Windows `requireAdministrator` manifest (`build.rs`), so whenever you launch `quasar.exe` manually, Windows shows the standard UAC prompt and unlocks every Ring-3 capability automatically.

To skip the UAC prompt on reboot:
1. Open **Pro Mode → Settings**.
2. Under **Ring-3 Privilege Matrix & Silent Auto-Elevate**, toggle **Auto-Elevate at Login (Zero UAC Prompts)** ON.
3. Quasar registers a clean Windows Task Scheduler logon task named **`QuasarElevatedBoot`** (`/SC ONLOGON /RL HIGHEST`) that launches `quasar.exe --minimized` silently into your System Tray.
4. Toggle it OFF anytime to delete the task cleanly.

*(For non-elevated logon autostart, **Start with Windows** adds a standard `HKCU\...\Run\Quasar` entry instead.)*

---

## 8. Safety Shields

- **Immutable Protected-Process Shield:** Quasar refuses to touch OS-critical, audio, security, compositor, VM, or anti-cheat processes (`System`, `Idle`, `Registry`, `Secure System`, `Memory Compression`, `vmmem`, `vmmemwsl`, `smss.exe`, `csrss.exe`, `wininit.exe`, `winlogon.exe`, `services.exe`, `lsass.exe`, `lsaiso.exe`, `fontdrvhost.exe`, `dwm.exe`, `audiodg.exe`, `MsMpEng.exe`, `MsSense.exe`, `NisSrv.exe`, `SecurityHealthService.exe`, `vgtray.exe`, `vgc.exe`, `vgk.sys`, `EasyAntiCheat*`, `EAAntiCheat*`, `BEService*`, `BattlEye*`, `FACEIT*`, `arbiter.exe`, `quasar.exe`, `quasar-*.exe`), plus PID `0`, PID `4`, and its own PID.
- **No `Realtime` Priority:** Even manual rules cannot accidentally assign `Realtime` priority and lock up mouse/keyboard input.
- **Anti-Thrash Guards:** SmartTrim ignores foreground apps, busy apps (`CPU ≥ 2%`), high page-fault apps, oscillating heaps, and respects a 120-second cooldown + automatic refault backoff.
- **Always Reversible:** Closing Quasar completely releases all active ProBalance restraints. Every change in the Decision Ledger offers 1-click Undo where reversible.

---

## 9. System Tray & Restore Windows Defaults

### Closing to Tray
Clicking **`×`** opens a prompt with **Minimize to System Tray** (keeps governors running at **0% GPU**) or **Quit Completely** (releases ProBalance restraints and exits). Right-click the tray icon anytime to switch Intent Modes (`Adaptive Auto`, `Focus`, `Throughput`, `Quiet`), reopen Quasar, or quit.

### Restore Windows Defaults
Need a clean slate? Go to **Pro Mode → Settings → Global Safety Recovery**, click **Restore Windows Defaults**, and confirm **Restore Now**. Quasar immediately:
1. Releases all active ProBalance restraints and prunes Job Object caps.
2. Disables Keep-Awake and resets Power Overlay to `balanced`.
3. Resets Quasar config (`%APPDATA%\Arbiter\config.json`) to factory defaults (clears custom rules; keeps onboarding completed).
4. When elevated, resets the Windows TCP stack (`cubic` / defaults), restores DNS to **DHCP**, and restores MMCSS `NetworkThrottlingIndex = 10`.

---

## 10. Plain-English Glossary

- **Ring-3 / User Mode:** Standard safe permission level for Windows apps. Zero kernel drivers means zero BSOD risk and full anti-cheat compatibility.
- **DPC / ISR:** Short, urgent driver routines in Windows. High values (`≥ 5%`) can cause audio pops or frame hitches.
- **EcoQoS:** Windows 11 Efficiency Mode for keeping background apps cool and quiet.
- **Working Set:** Memory an app currently has actively loaded in RAM.
- **Page Faults/s:** How often an app has to pull memory pages back in. High values mean the app is actively using that memory right now.
- **Soft CPU Sets:** Gentle OS scheduling hints (`P-cores`, `E-cores`, `CCD0`, `CCD1`) that cooperate with Windows Thread Director.
- **Job Object CPU Cap:** A Windows-enforced ceiling limiting how much CPU time an app can use (`1–100%`).
- **Standby List:** Cached files Windows keeps in spare RAM to reopen apps faster.
- **Bufferbloat:** Ping spikes caused by network queues filling up during uploads/downloads.
- **DoH (DNS-over-HTTPS):** Encrypted website address lookups for privacy and tampering protection.
- **BBR2 / CUBIC:** TCP algorithms that manage how smoothly your PC sends data across the internet.
- **TRIM / ReTrim:** A safe SSD maintenance signal telling the drive which deleted blocks it can clean up internally (never defragmentation).
- **DirectStorage BypassIO:** A fast Windows 11 disk-to-GPU path that cuts CPU overhead while loading games.
- **8dot3 Names:** Old DOS-style short filenames (`PROGRA~1`) that add tiny NTFS overhead on modern PCs.
- **PERFEPP:** Hardware Energy Performance Preference (`0` = max speed, `100` = max efficiency).
