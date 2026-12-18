# Arbiter — Scientific Benchmarking & Verification Protocol

> Reproducible Windows 11 methodology for measuring interactive responsiveness under heavy CPU/I/O contention, package power & thermal efficiency, SmartTrim 2.0 hard page-fault avoidance, and Arbiter's own runtime overhead.

---

## 1. Experimental Hygiene & Baseline Controls

Scheduler and power benchmarks on modern x86 silicon are noisy unless environmental variables are strictly controlled. Before running any comparison (**Baseline Stock Windows 11** vs. **Arbiter Governed**):

1. **Power & Thermal Equilibration**:
   - Connect AC power (unless specifically testing DC battery runtime) and let the machine idle for **5 minutes** until CPU package temperature stabilizes within `±1.5 °C`.
2. **Pause Background Churn**:
   - Pause Windows Update, Steam/game launchers, and scheduled Defender full scans so runs compare identical workloads.
3. **Sample Size & Reporting**:
   - Run every test scenario **`N = 5` times** (alternating *Baseline* and *Arbiter* runs—`A/B/A/B`—to cancel ambient thermal drift).
   - Report **Median**, **P95**, and **P99** latencies rather than arithmetic averages alone; interactive stutter lives in the P99 tail.
4. **Telemetry Tick Consistency**:
   - Keep Arbiter at its default `sampleIntervalMs = 1000` with the 3D Silicon Topology Lab closed (Overview or minimized to tray) during baseline/governed overhead measurements, then measure 3D WebGL2 cost separately if profiling UI rendering.

---

## 2. Protocol A — Interactive Responsiveness Under Saturated Compile Load

**Hypothesis**: Under `100%` all-core background CPU + storage contention, **ProBalance 2.0** (`BelowNormal` + `EcoQoS` + `IoPriorityLow`) preserves near-idle foreground thread scheduling latency and UI frame pacing while sacrificing `< 3–5%` total background batch throughput.

### Workload Setup
1. **Background Contention Generator**: Clean multi-crate Rust build saturating all logical processors:
   ```powershell
   cargo clean
   Measure-Command { cargo build --release -j $env:NUMBER_OF_PROCESSORS }
   ```
   *(Alternatively, run `7z.exe b -mmt=*` alongside a continuous disk copy for repeatable synthetic CPU+I/O saturation.)*
2. **Foreground Interactive Probe**:
   - **ETW Scheduler Trace (Gold Standard)**: Use Windows Performance Recorder (`wpr.exe`, built into Windows 11) during a 60-second interactive editor/browser typing & scrolling session while the background compile runs:
     ```powershell
     # Run from an Elevated PowerShell prompt
     wpr -start GeneralProfile -start CPU -filemode
     # Perform 60 seconds of active foreground IDE scrolling / typing during background build
     wpr -stop C:\Temp\arbiter-responsiveness.etl
     ```
   - Open the trace in **Windows Performance Analyzer (WPA)** -> *Computation -> CPU Usage (Precise) -> Ready (us) by Process, Thread* for your foreground application (`Code.exe`, `devenv.exe`, or browser UI thread).

### Metrics to Record

| Metric | Measurement Source | Expected Empirical Direction with Arbiter |
| :--- | :--- | :--- |
| **Foreground Thread Ready Delay (Median / P99 $\mu\text{s}$)** | WPA `CPU Usage (Precise)` -> `Ready (us)` max/P99 | Sharp reduction in P99 scheduler queue wait spikes (typically `5–20x` lower tail wait vs. unrestrained `Normal` priority background build) |
| **UI Frame Time P99 (`ms`)** | Browser DevTools Performance / PresentMon on foreground window | Remains near native refresh budget (`~16.7 ms` @ 60 Hz / `~8.3 ms` @ 120 Hz) instead of spiking `>50–120 ms` |
| **Background Compile Wall Time (`s`)** | `Measure-Command` elapsed seconds | Within `1%–5%` of unrestrained baseline whenever foreground interaction is light |

---

## 3. Protocol B — Silicon Power Draw, `PERFEPP` & Thermals

**Hypothesis**: Arbiter's **Adaptive Silicon Energy Governor** achieves peak multi-core throughput comparable to static *Best Performance* during active compute while cutting idle/reading CPU package wattage and temperatures to *Best Power Efficiency* levels.

### Verification Tools
- **OS Readback (`powercfg.exe`)**: Verify live hardware Energy Performance Preference (`PERFEPP`) transitions directly from Windows:
  ```powershell
  # Subgroup: Processor power management (54533251-82be-4824-96c1-47b60b740d00)
  # Setting:  Processor energy performance preference policy (36687f9e-e3a5-4dbf-b1dc-15eb381c6863)
  powercfg /qh SCHEME_CURRENT 54533251-82be-4824-96c1-47b60b740d00 36687f9e-e3a5-4dbf-b1dc-15eb381c6863
  ```
- **Hardware Telemetry (`HWiNFO64` CSV Logging)**: Enable `1000 ms` sensor logging for:
  - `CPU Package Power [W]` (RAPL / SMU telemetry)
  - `Core Effective Clocks [MHz]` (critical on modern Zen / Intel HWP—captures true C-state sleep residency unlike nominalVID multipliers)
  - `CPU (Tctl/Tdie) [°C]` or `CPU Package [°C]`

### 30-Minute Mixed Workstation Profile
Compare **(1) Static Best Performance (`EPP = 0`)**, **(2) Stock Windows Balanced**, and **(3) Arbiter `Adaptive Auto` (`idleSaverSeconds = 180`)**:
1. **Minutes `0–10` (Light Interactive)**: Reading documentation and editing text at ~30 WPM.
2. **Minutes `10–15` (Heavy Compute Burst)**: Full multi-core `cargo build --release` or video transcode.
3. **Minutes `15–30` (Away / Idle)**: Hands off keyboard and mouse (`idleSeconds > 180`).

Evaluate **Average Watts (`W`)**, **Total Energy (`Wh`)**, and **Peak vs. Idle Package Temperature (`°C`)** across each phase.

---

## 4. Protocol C — Hard Page-Fault Delta Verification (SmartTrim 2.0 Anti-Thrash Proof)

**Hypothesis**: Under `>80%` physical memory load, **SmartTrim 2.0** reclaims available physical memory without causing a hard page-fault storm (`\Memory\Page Reads/sec`) when returning to active applications—whereas naive working-set wipers cause severe disk read spikes.

### Counter Capture Script (PowerShell)
Run the following counter sampler in a background PowerShell window (`1s` interval for `120s`) to distinguish **Hard Page Faults** (`Page Reads/sec`, requiring physical NVMe/SSD I/O) from benign **Soft/Transition Faults** (`Transition Faults/sec`, resolved in-RAM):

```powershell
Get-Counter -Counter @(
    "\Memory\Available MBytes",
    "\Memory\Page Reads/sec",
    "\Memory\Pages Input/sec",
    "\Memory\Transition Faults/sec"
) -SampleInterval 1 -MaxSamples 120 |
    Export-Counter -Path C:\Temp\smarttrim-faults.csv -FileFormat CSV -Force
```

### Comparative Procedure
1. Open a realistic workstation memory footprint (`82%–88%` physical RAM used): an active IDE + local dev server in the foreground, plus 2–3 large idle background applications (`>400 MB` working set each, untouched for `5+` minutes).
2. **Run 1 — Naive Blind Trim Baseline**: Trigger an indiscriminate working-set empty across user processes (or emergency full Standby flush), wait `10s`, then cycle focus across your active IDE and tabs while recording `\Memory\Page Reads/sec`.
3. **Run 2 — Arbiter SmartTrim 2.0**: Restore identical workload footprint, run Arbiter's **Trim Cold Background Processes (`smartTrimCold`)** + **Purge Low-Priority Standby (`purgeLowPriorityStandby`)**, wait `10s`, and repeat the exact foreground window/tab switch sequence.

### Pass Criteria
- Foremost **Active / Foreground App `Page Reads/sec` Delta**: SmartTrim 2.0 leaves foreground and actively faulting (`> 5 faults/sec`) processes untouched, yielding near-zero additional `Page Reads/sec` during active IDE/tab interaction while cold background bloat drops into reclaimable Standby/Free memory.

---

## 5. Protocol D — Arbiter Self-Overhead & Handle Leak Soak Test

A resource governor must never consume meaningful resources itself or leak kernel handles over multi-day uptime.

```powershell
# Sample arbiter.exe CPU %, Private Working Set, and Handle Count every 5s for 30 minutes
Get-Counter -Counter @(
    "\Process(arbiter)\% Processor Time",
    "\Process(arbiter)\Working Set - Private",
    "\Process(arbiter)\Handle Count"
) -SampleInterval 5 -MaxSamples 360 |
    ForEach-Object {
        $vals = $_.CounterSamples | ForEach-Object { "{0}={1:N2}" -f $_.Path.Split('\')[-1], $_.CookedValue }
        "{0:HH:mm:ss}  {1}" -f $_.Timestamp, ($vals -join " | ")
    }
```

### Target Engineering Budgets
- **Normalized CPU Overhead** (`% Processor Time / LogicalProcessorCount`): **`< 0.5%`** average at `1000 ms` tick interval (`< 0.2%` when minimized to tray).
- **Native Rust Backend Private Memory**: Stable plateau with zero unbounded growth (Decision Ledger ring buffer strictly bounded at `500` entries; exited PID maps pruned every tick).
- **Kernel Handle Count**: Flat steady-state plateau (`Δ handles == 0` over steady process count), proving every `OpenProcess`, `OpenProcessToken`, and `CreateJobObjectW` handle is closed deterministically by RAII guards.
