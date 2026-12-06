# Contributing to Quasar

Thank you for contributing to **Quasar**. Because Quasar interacts directly with Windows 11 scheduling, memory priority, Job Object, GPU, storage, network, and power APIs on live workstations, every contribution is held to strict systems-safety, efficiency, and clarity standards.

---

## 1. Development Environment Setup

Quasar targets **Windows 11 (`x86_64-pc-windows-msvc`)**.

### Required Toolchain
1. **Visual Studio 2022 Build Tools** (or Visual Studio Community/Pro):
   - Select **Desktop development with C++** with MSVC v143+ x64 tools and the **Windows 11 SDK** (`10.0.22621.0` or newer).
2. **Rust Toolchain** (`1.88+` stable):
   ```powershell
   winget install Rustlang.Rustup
   rustup default stable-x86_64-pc-windows-msvc
   rustup component add clippy rustfmt
   ```
3. **Node.js (`v20 LTS` or newer)**:
   ```powershell
   winget install OpenJS.NodeJS.LTS
   ```
4. **Microsoft Edge WebView2 Runtime**: Pre-installed on Windows 11.

### Running Locally
```powershell
# Install frontend packages
npm ci

# Run Vite frontend + Rust Tauri v2 backend with hot reload
npm run tauri dev
```

> **Browser Preview Mode**: Running `npm run dev` in a standalone browser (without Tauri) automatically engages an explicitly badged **Browser Preview** (`src/lib/preview.ts`) for fast UI and shader iteration. Inside Tauri (`npm run tauri dev` or the release `.exe`), 100% of telemetry and controls call live Rust Win32/NT/DXGI/CIM APIs.

---

## 2. Repository Structure

```text
quasar/
├── src/                          # SolidJS 1.9 + TypeScript + Tailwind v4 + uPlot + Three.js frontend
│   ├── components/               # Shell, TitleBar, Lucent Dock, SingularityCanvas, SiliconDieCanvas, UPlotDeck, ui.tsx
│   ├── stores/                   # Fine-grained SolidJS signal store (`arbiter.ts`)
│   ├── lib/                      # Typed Tauri IPC client, theme/accent helpers, formatting, browser preview
│   ├── types/                    # TypeScript interfaces mirroring `src-tauri/src/sys/types.rs`
│   └── views/                    # CommandDeck, HardwareLab, Processes, Memory, Storage, Network, Energy, Startup, RulesLedger, Settings, IgnitionWizard
├── src-tauri/                    # Rust native backend & Tauri v2 host
│   ├── src/
│   │   ├── sys/                  # Unsafe-isolated Win32 / NT / DXGI / ADL2 / NVML / CIM / DWM FFI layer
│   │   ├── governor/             # ProBalance 3.5, SmartTrim 2.5, Energy Governor, Rules, Calibration, Ledger, Autopilot
│   │   ├── commands.rs           # Tauri IPC command handlers
│   │   ├── lib.rs                # Tauri builder, DWM Acrylic/Mica setup, System Tray lifecycle
│   │   └── main.rs               # Windows subsystem entry point
│   ├── capabilities/             # Tauri v2 capability permissions
│   └── Cargo.toml                # Rust dependencies & LTO release profile
├── docs/                         # Architecture, User Guide, Benchmarking, Release Notes, IPC Contracts
└── .github/                      # GitHub Actions CI & issue/PR templates
```

---

## 3. Engineering Discipline

1. **Smallest Complete Solution**: Avoid speculative abstractions, unused config knobs, and redundant dependencies. Document any bounded shortcut inline as `// shortcut: <known limit>, <when to upgrade>`.
2. **Real Windows APIs, Zero Vaporware**: Every control and metric must map to a real Ring-3 Win32, NT, DXGI, CIM, or PowerProf operation with readback verification where Windows can silently ignore settings.
3. **Strict `unsafe` & Handle Hygiene**:
   - Isolate `unsafe` FFI inside `src-tauri/src/sys/`.
   - Wrap every opened `HANDLE`, registry key, and loaded DLL in an RAII `Drop` guard.
   - Use minimum required process access masks—never `PROCESS_ALL_ACCESS`.
4. **Non-Negotiable Safety Invariants**:
   - Never bypass `sys::safety::is_protected_process` or allow `REALTIME_PRIORITY_CLASS`.
   - Never defragment SSDs (ReTrim `/L` only).
   - Never panic on `ERROR_ACCESS_DENIED`; return actionable errors and surface elevation cleanly.
5. **UI, Shader & Accessibility Craft**:
   - Maintain `>= 4.5:1` contrast in both **Dark Obsidian** and **Light Frost**.
   - Use Lucide SVG icons exclusively (`aria-hidden="true"` on decorative icons, explicit `aria-label` on icon buttons).
   - Respect `prefers-reduced-motion` and `prefers-reduced-transparency`, pause WebGL loops when hidden (`0%` GPU), and dispose all Three.js GPU resources on unmount.

---

## 4. Verification Before Opening a PR

```powershell
# 1. Frontend typecheck & production bundle
npm run build

# 2. Rust clippy (zero warnings) & test suite
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml

# 3. Standalone release build (embeds dist/ via custom-protocol)
cargo build --manifest-path src-tauri/Cargo.toml --release --features custom-protocol
```
