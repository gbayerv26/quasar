# Archived engineering specification

Historical development notes. For the public release and build instructions, see the [README](../README.md).

> **Rule 1**: Branch `main` (`v1.0.0`) and `releases/v1.0.0/quasar-v1.0.0.exe` MUST remain untouched. All edits happen strictly on `release/v2.0.0`.
> **Rule 2 (Ponytail)**: Smallest complete, clean, bug-free implementation. Real Windows APIs only (no fake telemetry inside Tauri). Preserve all 27+ existing Rust tests and add tests for new v2.0.0 modules. Zero clippy warnings (`cargo +stable-x86_64-pc-windows-msvc clippy --all-targets -- -D warnings`), zero TS errors (`npm run build`).
> **Toolchain**: Always prepend `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"` and use `cargo +stable-x86_64-pc-windows-msvc`. Release exe MUST be built with `--features custom-protocol` AFTER `npm run build`!

---

## 1. Version Bump (`2.0.0`)
- Update version to `2.0.0` in `package.json`, `src-tauri/Cargo.toml`, `src-tauri/tauri.conf.json`, `src/views/SettingsView.tsx` About line, and append a `v2.0.0` entry to `CHANGELOG.md`.

---

## 2. Backend v2.0.0 Upgrades (`src-tauri/src/`)

### 2.1 New Config Fields (`src-tauri/src/sys/types.rs` & `governor/config.rs`)
Add with `#[serde(default = "...")]` so existing v1.0.0 `config.json` loads cleanly without breaking!
- `accent_preset: String` — `"windows" | "cyberCyan" | "cobalt" | "emerald" | "plasmaViolet" | "solarAmber"` (default `"cyberCyan"` or `"windows"` — default `"windows"` so Windows sync stays default, with 1-click palette switching!)
- `probalance_io_threshold_kb_s: f64` — default `25_000.0` (25 MB/s sustained background I/O flood threshold; clamp `2_000.0..=500_000.0`)
- `foreground_boost_enabled: bool` — default `false` (opt-in temporary `AboveNormal` boost for active non-protected foreground process, auto-restoring original priority on focus change)
- `background_browser_eco_enabled: bool` — default `true` (automatically applies EcoQoS + Memory Priority Low to non-foreground browser/Electron workers: `chrome.exe`, `msedge.exe`, `brave.exe`, `firefox.exe`, `opera.exe`, `vivaldi.exe`, `discord.exe`, `slack.exe`, `spotify.exe`, `teams.exe`, `ms-teams.exe`; lifts immediately when focused!)
- `instance_balancer_enabled: bool` — default `true` (detects >=4 non-foreground instances of the same exe collectively exceeding 40% CPU and cooperatively lowers priority to `BelowNormal`)
- `network_probe_enabled: bool` — default `true` (periodic non-blocking TCP RTT/jitter latency probe)

### 2.2 Real Windows 11 Network Engine (`src-tauri/src/sys/network.rs`)
Add `"Win32_NetworkManagement_IpHelper"` and `"Win32_Networking_WinSock"` to `windows` features in `src-tauri/Cargo.toml` (only what's needed!).
Define types in `sys/types.rs` (`#[serde(rename_all = "camelCase")]`):
- `ProcessNetActivity`: `{ pid: u32, name: String, established: u32, listening: u32, total_sockets: u32 }`
- `TcpStackState`: `{ congestion_provider: String, ecn: String, auto_tuning: String, rss: String, rsc: String, pacing: String, loopback_large_mtu_v4: String, network_throttling_index: Option<u32> }`
- `NetworkTelemetry`: `{ active_adapter: String, link_speed_mbps: u64, rx_kb_s: f64, tx_kb_s: f64, rx_errors: u64, tx_errors: u64, total_tcp_sockets: u32, established_sockets: u32, ping_ms: Option<f32>, jitter_ms: Option<f32>, bufferbloat_grade: String, top_processes: Vec<ProcessNetActivity> }`
- Add `pub network: NetworkTelemetry` to `TelemetrySnapshot`.

Implement in `src-tauri/src/sys/network.rs`:
1. **`NetworkCollector`** (stateful, `Send`-safe):
   - Uses Win32 `GetIfTable2` / `FreeMibTable` to find active non-loopback `IfOperStatusUp` Ethernet/Wi-Fi adapters, compute exact `rx_kb_s` / `tx_kb_s` deltas from `InOctets`/`OutOctets`, link speed, and error counts in <1ms!
   - Uses Win32 `GetExtendedTcpTable(AF_INET, TCP_TABLE_OWNER_PID_ALL)` to count `ESTABLISHED` and `LISTEN` sockets per PID and map to process names from the current tick's process list (top 20 by socket count).
   - Non-blocking latency probe (every 3s on a lightweight helper thread or timed check when `network_probe_enabled`): performs a fast `TcpStream::connect_timeout` (timeout 800ms) to `1.1.1.1:443` (fallback `8.8.8.8:443`), computing smoothed RTT `ping_ms`, rolling `jitter_ms` (mean absolute deviation of last 8 samples), and `bufferbloat_grade` (`"Crisp"` <25ms & jitter <5ms, `"Good"` <60ms & jitter <15ms, `"Elevated"` otherwise, `"Offline"` on failure).
2. **Real Windows 11 TCP Stack Query & Controls** (hidden console window `CREATE_NO_WINDOW = 0x08000000` on any `netsh`/`ipconfig` call so ZERO cmd windows ever flash!):
   - `query_tcp_stack() -> TcpStackState`: parses `netsh int tcp show global`, `netsh int tcp show supplemental`, `netsh int ipv4 show global` (for `loopbacklargemtu`), and reads `HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile\NetworkThrottlingIndex`.
   - `set_congestion_provider(provider: &str) -> Result<String, String>` (`"cubic"` | `"bbr2"` | `"ctcp"` | `"default"`):
     - Applies to `internet` and `internetcustom` templates via `netsh int tcp set supplemental`.
     - **CRITICAL Win11 24H2/25H2/26H2 SAFETY FIX**: When enabling `"bbr2"`, AUTOMATICALLY runs `netsh int ipv4 set global loopbacklargemtu=disable` AND `netsh int ipv6 set global loopbacklargemtu=disable` so localhost/Docker/VS Code/Steam never freeze! When reverting to `"cubic"`/`"default"`, restores `loopbacklargemtu=enable`.
   - `set_tcp_global_option(key: &str, value: &str) -> Result<String, String>` (allowlisted keys ONLY: `"ecn"` -> `enabled|disabled`, `"autotuninglevel"` -> `normal|disabled|highlyrestricted`, `"pacingprofile"` -> `off|initialwindow`, `"rsc"` -> `enabled|disabled`). Validate strictly against allowlist (zero command injection!).
   - `set_network_throttling_disabled(disabled: bool) -> Result<String, String>` (writes `0xFFFFFFFF` vs default `10` to `NetworkThrottlingIndex` if elevated; clean privilege error if not).
   - `flush_dns_cache() -> Result<String, String>` (`ipconfig /flushdns` with `CREATE_NO_WINDOW`).

### 2.3 ProBalance 3.0 & Adaptive Scheduler Upgrades (`src-tauri/src/governor/probalance.rs` & `autopilot.rs`)
Upgrade `ProBalanceGovernor`:
1. **I/O-Flood Restraint**: When `probalance_enabled` and a non-foreground, non-protected, non-excluded process sustains `(io_read_kb_s + io_write_kb_s) >= config.probalance_io_threshold_kb_s` for 2 ticks, demote its I/O priority to `Low` (restoring original I/O priority when it becomes foreground or I/O drops below `threshold * 0.4` for 3 ticks).
2. **Foreground Responsiveness Boost**: When `foreground_boost_enabled`, temporarily raises the active non-protected foreground process to `AboveNormal` (saving original priority and restoring immediately when focus leaves!).
3. **Background Browser/Electron Auto-EcoQoS**: When `background_browser_eco_enabled`, applies EcoQoS + Memory Priority `2` (`Low`) to non-foreground browser/Electron processes once they leave foreground for >=3 ticks, lifting EcoQoS + restoring Memory Priority `5` the instant they return to foreground!
4. **Instance Balancer**: When `instance_balancer_enabled`, if >=4 non-foreground, non-protected instances of the same exe name collectively consume >=40% CPU, cooperatively demote the highest-CPU instances to `BelowNormal` (with Ledger explainability and clean auto-release).

### 2.4 New Tauri IPC Commands (`src-tauri/src/commands.rs`, `lib.rs`, `governor/autopilot.rs`, `governor/ledger.rs`)
Add and wire these 5 new commands (keeping all 24 existing commands 100% intact!):
1. `get_tcp_stack() -> TcpStackState`
2. `set_congestion_provider(provider: String) -> LedgerEntry` (with Undo support!)
3. `set_tcp_option(key: String, value: String) -> LedgerEntry` (with Undo support!)
4. `set_network_throttling(disabled: bool) -> LedgerEntry` (with Undo support!)
5. `flush_dns_cache() -> LedgerEntry`

---

## 3. Frontend v2.0.0 Upgrades (`src/`)

### 3.1 Selectable Color Themes / Accent Presets (`src/lib/theme.ts`, `src/hooks/useWindowsTheme.ts`, `src/components/TitleBar.tsx`, `src/views/SettingsView.tsx`)
- Define 6 curated accent presets (each with crisp dark & light WCAG >=4.5:1 hex + futuristic 3D glow accent):
  1. `windows` — Follow Windows Accent (dynamic from `WindowsThemeInfo.accentHex`)
  2. `cyberCyan` — `#06B6D4` (Electric Cyan / Holographic HUD)
  3. `cobalt` — `#3B82F6` (Fluent Pro Cobalt)
  4. `emerald` — `#10B981` (Telemetry Matrix Emerald)
  5. `plasmaViolet` — `#8B5CF6` (Neural Plasma Violet)
  6. `solarAmber` — `#F59E0B` (Thermal Amber Gold)
- Add a sleek **Accent Palette Popover Button** in `TitleBar.tsx` AND a visual **Color Accent Swatch Grid** in `SettingsView.tsx` (saving directly to `config.accentPreset`). Both the entire UI AND the Three.js 3D Silicon Lab re-tint live!

### 3.2 Futuristic 3D Silicon Lab (`src/components/SiliconCanvas.tsx`, `src/views/Topology3DView.tsx`)
- Upgrade `SiliconCanvas.tsx` into a **futuristic holographic silicon package**:
  - Dark obsidian chamfered silicon interposer substrate with subtle glowing cybernetic coordinate grid (`GridHelper` / custom thin line grid tinted with active accent).
  - Glowing holographic **L3 / CCD ring/frame halos** around each cache domain + animated **inter-core data-bus trace lines** pulsing between cores and the central L3 cache hub (pulse velocity scales with live aggregate CPU load!).
  - Dual-layer 3D core pillars: sleek translucent glass outer shell (`MeshPhysicalMaterial` or crisp `MeshStandardMaterial` translucent casing) + bright inner emissive energy core pillar rising smoothly with CPU load & clock MHz, plus top holographic cap plate and subtle hover halo ring!
  - Subtle floating ambient micro-particle field around the silicon die (automatically disabled when `prefers-reduced-motion` is true!).
  - **Camera View Presets** toolbar in `Topology3DView.tsx`: *Hero Iso*, *Top-Down Die*, *Horizon Low*, plus **Auto-Orbit** toggle, **Reset Camera**, and **Pause 3D**.
  - Maintain strict `ResizeObserver`, `visibilitychange` pause, `prefers-reduced-motion` snap mode, full WebGL `.dispose()` + `forceContextLoss()` on unmount, and accessible 2D Core Matrix!

### 3.3 Unified Process + Memory Experience (`src/views/ProcessesView.tsx`, `src/components/ProcessInspector.tsx`, `src/views/MemoryView.tsx`, `src/App.tsx`)
- Support deep-linking from `MemoryView` / `NetworkView` -> `ProcessesView` with an `initialSelectedPid?: number | null` prop in `App.tsx` so clicking any process in Memory or Network opens it immediately in the Processes Kernel Control Inspector!
- In **`ProcessesView.tsx`**:
  - Add a **Table Lens Segmented Toggle** (*All Metrics* | *Memory Focus*). In *Memory Focus*, show Working Set with proportional RAM bar, Private Commit, Page Faults/s heat badge, **Memory Priority badge (`M1`–`M5`)**, and SmartTrim Cold/Warm status right in the table!
  - In `ProcessInspector.tsx`, add a dedicated **Live Memory & SmartTrim Card** showing Working Set, Private Commit, Page Faults/s, Memory Priority, plus 1-click **Demote Mem Priority (Low)** and **Trim Working Set** buttons!
- In **`MemoryView.tsx`**:
  - Upgrade the process memory section into a full searchable, sortable **Process Memory Explorer** (top 25 memory consumers showing Working Set, Private Commit, Page Faults/s, Memory Priority `M1–M5`, Cold/Active SmartTrim guard status, plus direct per-row **Demote**, **Trim**, and **Inspect** buttons that jump straight into `ProcessesView`!).

### 3.4 New Network Optimizer & Latency Lab (`src/views/NetworkView.tsx` + Shell Nav item + Preview data)
- Add **Network** (`Wifi` / `Network` icon) to `PRIMARY_NAV` in `src/components/Shell.tsx` and `ViewId` in `src/types/arbiter.ts`.
- Build `src/views/NetworkView.tsx`:
  - 4 KPI cards: **Throughput (RX / TX KB/s)**, **Latency & Jitter** (Ping ms, Jitter ms, Bufferbloat grade badge), **Active TCP Sockets** (Established / Total), **TCP Congestion & ECN** (`BBR2` / `CUBIC` + ECN badge).
  - Live **HTML5 Canvas Network Throughput & Ping Chart** (60-sample RX/TX streaming chart with Pause/Resume).
  - **Windows 11 TCP Stack Optimizer Card**:
    - Congestion Provider cards (`CUBIC Default` vs **`BBR2 + Win11 Loopback Safety Fix`** vs `CTCP`) with clear explanation of the `loopbacklargemtu=disable` protection!
    - Interactive controls for **ECN**, **Receive Window Auto-Tuning**, **TCP Pacing**, **MMCSS Network Throttling Index**, **RSS/RSC live status badges**, and one-click **Flush DNS Cache**.
    - Graceful elevation notice when un-elevated.
  - **Active Process Sockets Table**: Lists processes with active TCP sockets (`ESTABLISHED`, `LISTEN`, total) with click-to-inspect jumping straight into `ProcessesView`!
- Also add **ProBalance 3.0 controls** in `SettingsView.tsx` (`probalanceIoThresholdKbS`, `foregroundBoostEnabled`, `backgroundBrowserEcoEnabled`, `instanceBalancerEnabled`, `networkProbeEnabled`) and update `src/lib/preview.ts` so browser preview simulates network telemetry cleanly too.

---

## 4. Mandatory Verification Gate Before Finishing
1. Run `npm run build` (`tsc --noEmit && vite build`) -> **0 errors**.
2. Run `$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH"; Set-Location src-tauri; cargo +stable-x86_64-pc-windows-msvc clippy --all-targets -- -D warnings` -> **0 warnings, 0 errors**.
3. Run `cargo +stable-x86_64-pc-windows-msvc test` -> **all tests pass (30+ tests)**.
4. Run `cargo +stable-x86_64-pc-windows-msvc build --release --features custom-protocol` -> produces standalone `src-tauri/target/release/quasar.exe` with embedded v2.0.0 frontend.
5. Copy built exe to `releases/v2.0.0/quasar-v2.0.0.exe` (keep `releases/v1.0.0/quasar-v1.0.0.exe` untouched!).
6. Do NOT push to GitHub and do NOT touch `main` branch. Commit cleanly on `release/v2.0.0`.
