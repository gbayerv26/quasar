<div align="center">
  <img src="docs/assets/quasar-icon.png" width="88" height="88" alt="" />
  <h1>Quasar</h1>
  <p><strong>See what’s competing for your PC. Give the app in front of you room to work.</strong></p>
  <p>Windows 11 x64 &nbsp; · &nbsp; Rust + Tauri 2 &nbsp; · &nbsp; SolidJS + WebGL2 &nbsp; · &nbsp; MIT</p>
  <p>
    <a href="https://github.com/gbayerv26/quasar/releases/download/v1.1.0/Quasar_1.1.0_x64-setup.exe"><strong>Download installer</strong></a> &nbsp; · &nbsp;
    <a href="https://github.com/gbayerv26/quasar/releases/download/v1.1.0/quasar-v1.1.0.exe">Portable EXE</a> &nbsp; · &nbsp;
    <a href="https://github.com/gbayerv26/quasar/releases/tag/v1.1.0">v1.1.0 notes &amp; checksums</a>
  </p>
</div>

![Quasar cockpit showing running processes in orbit, live resource readings and the Top Load bar](docs/assets/quasar-cockpit.png)

A build is using every core. Your editor is waiting for input, a call is in progress and yesterday’s browser tabs still occupy gigabytes. **Quasar** watches which processes are busy, which ones have gone quiet and which window you’re using. Its Rust engine can temporarily lower the priority of competing work and help Windows reclaim memory under pressure.

**New in 1.1.0** · Closing to the tray now unloads the entire WebView2 cockpit while the Rust governor keeps running. In a controlled comparison on one Windows 11 PC, median private committed memory for the tray process tree fell from **446 MiB to 10.6 MiB**. [See the tray comparison and test method](docs/V1_1_ENGINEERING.md#tray-measurements).

## Start with the bottleneck

| What you notice | What to look at | What Quasar can do |
| --- | --- | --- |
| Typing feels sluggish during a build or export | **Top Load** shows which processes are using the CPU. | **ProBalance** can lower a sustained background load’s priority and request Efficiency Mode. The background job may take longer. |
| Switching apps gets slower as RAM fills up | **Memory** shows pressure, working sets and page faults. | **SmartTrim** looks for quiet background processes and backs off when recently selected apps start faulting heavily. |
| The fans keep running after you step away | **Energy** shows the current workload and power settings. | The energy governor can change the balance between responsiveness and power use as activity changes. |
| You want to know what changed | Open **Decision Ledger** in Pro mode. | Inspect the reason, target and result of a decision. Use **Undo** where available or define a process rule for future runs. |

**Try it during your next build.** Start in Standard mode, select a star or a process in Top Load, then switch to Pro mode to inspect the numbers. Compare typing responsiveness *and* build duration with ProBalance on and off. If the build itself is the priority, a rule can exclude it from restraint.

## Reading the cockpit

Each orbiting star represents a running process. Heavier consumers move inward. CPU load and clock speed drive the disk, while time spent handling interrupts and deferred procedure calls (DPCs) changes the shimmer around the ring. The **5D Bulk** view maps CPU, RAM, disk, network and GPU activity onto five axes.

An inward streak can mean a process exited, ProBalance restrained it or SmartTrim acted on it. Check the ledger to tell which happened. For a closer look, **Hardware Lab** maps the detected CPU topology, and Pro mode puts synchronized charts next to the process tools.

![Quasar Memory view with RAM composition, process working sets and SmartTrim controls](docs/assets/quasar-memory.png)

## Inside the governor

### CPU scheduling that follows focus

The engine waits for repeated high readings before restraining a background process. It smooths DPC and interrupt activity over time and can lower the intervention threshold by up to **five percentage points** when the CPU is spending more time servicing that work.

On supported hybrid CPUs, persistent contention can trigger a second step. Quasar asks Windows to schedule eligible background work on efficiency cores using CPU Sets. It skips this step for processes with a matching user rule and releases its preference when the process comes to the foreground. [Read the scheduling policy](src-tauri/src/governor/probalance.rs).

### Why a smaller app can be a better memory candidate

In a [SmartTrim test](src-tauri/src/governor/smart_trim.rs), one process swings between 420 and 900 MB, another sits at 500 MB, and a third uses 550 MB with regular page faults. **The quiet 500 MB process ranks first.** The largest one changes too quickly to qualify.

SmartTrim weighs current pressure and how long it has persisted. It can lower memory priority first, then request a working-set trim under greater or sustained pressure. A two-minute cooldown and a separate backoff for rising page faults limit repeated interventions. Windows may need to bring evicted pages back when you return to an app.

### Rendering only what changes

The black hole’s light paths stay the same during a horizontal orbit, so Quasar caches them. When the view is steady, plasma and bloom update at about **15 Hz**. The sharp ring, stars and process markers update separately, targeting **30 FPS** on AC power and **60 FPS** during interaction. On battery the steady view targets **24 FPS**.

| Window state | What stays active |
| --- | --- |
| Minimized to the taskbar | The window stays loaded. Quasar pauses rendering and the live telemetry feed to the UI. |
| **Minimize to Tray** or `--minimized` | The WebView2 window is destroyed. The native governor continues sampling and applying enabled policies. Choose **Open Quasar** from the tray to rebuild the view. |
| **Quit** from the tray | Quasar stops background governance and exits. Persistent Windows settings can remain in effect. |

Explore the [1.1.0 engineering notes](docs/V1_1_ENGINEERING.md), [rendering pipeline](docs/VISUALIZATION_AND_PERFORMANCE.md), [Windows APIs and system effects](docs/SYSTEM_EFFECTS.md) and [original design research](docs/RESEARCH.md).

## Install and configure

1. Choose the **installer** for automatic tray startup at sign-in, or run the **portable EXE** directly. Both use the Microsoft Edge WebView2 Runtime on Windows 11 x64. If you’re upgrading, quit the running copy first.
2. Start as a standard user. Inspect processes and sensors, then review the automatic policies, which are enabled by default. Use **Elevate Now** when a Windows operation requires administrator rights.
3. Check storage health, compare DNS providers or review startup entries in Pro mode. Changes to DNS, adapter settings, power plans and startup can persist after exit. Review each change before applying it.

Quasar runs in Windows user mode and installs no kernel driver. Its [process protection list](src-tauri/src/sys/safety.rs) excludes critical system, audio and security processes from tuning. Sensor availability varies by hardware and driver.

**Network activity.** The live latency probe is enabled by default. It tests TCP connectivity to `1.1.1.1` or `8.8.8.8` on port 443. You can turn off **Network Probe** in Settings. Running a DNS benchmark also contacts the providers being tested.

## Build from source

Use Windows 11 x64, Node.js 22, stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools, the Windows SDK and WebView2. From the repository root, run these commands in PowerShell.

```powershell
$env:RUSTUP_TOOLCHAIN = "stable-x86_64-pc-windows-msvc"
npm ci
npm run tauri -- build --bundles nsis
```

The portable binary is `src-tauri/target/release/quasar.exe`. The installer is under `src-tauri/target/release/bundle/nsis/`.

```powershell
npm run build
cargo clippy --manifest-path src-tauri/Cargo.toml --locked --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml --locked
```

[Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [MIT license](LICENSE)

## Credits

Google Gemini Neon (Antigravity) co-engineered the Rust governor, the WebGL2 renderer and the application architecture.
