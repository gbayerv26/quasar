# Quasar 1.1.0 engineering notes

[Back to Quasar](../README.md) · [Design research](RESEARCH.md) · [Benchmark protocols](BENCHMARKING.md)

How much work should a resource governor do when nobody is looking at it? In 1.0.0, closing to the tray hid the window. That could stop visible animation while keeping the browser processes and their allocations alive. Version 1.1.0 separates the lifetime of the cockpit from the lifetime of the governor.

## Tray measurements

In this run, the entire Quasar process tree used **97.6% less private committed memory** at the median. The biggest visible difference was the disappearance of all six WebView2 processes.

| Portable build | Total processes | WebView2 descendants | Median private commit | Observed range |
| --- | ---: | ---: | ---: | ---: |
| 1.0.0 | 7 | 6 | 445.98 MiB | 424.45–466.28 MiB |
| 1.1.0 | 1 | 0 | 10.56 MiB | 10.14–10.56 MiB |

[Inspect all 15 pairs of samples](tray-v1.1.0.csv) · [Compare the source](https://github.com/gbayerv26/quasar/compare/v1.0.0...v1.1.0)

**How we measured it.** We ran the published 1.0.0 portable build and the 1.1.0 release build side by side on one Windows 11 Pro x64 machine (build 26300). Each started with `--minimized` and its own configuration and WebView2 data directory. Both used a one-second base sampling interval, no process rules, and disabled ProBalance, SmartTrim, browser EcoQoS, instance balancing, energy management and network probing to isolate the cost of keeping the UI resident.

After 15 seconds of warm-up, we took 15 snapshots with a two-second pause between snapshots. For each snapshot, we followed `Win32_Process.ParentProcessId` from each Quasar PID, counted `msedgewebview2.exe` descendants and summed `PrivatePageCount` across the tree. The table reports private committed bytes in MiB (1,048,576 bytes). This measures process-private allocations. Physical RAM residency and GPU memory are separate measurements.

This is one short run with a controlled profile. It establishes how the two builds behaved here. It cannot predict game frame rates, battery life or the memory savings on another PC. For a useful local comparison, keep the same apps open and compare the whole process tree after startup settles.

## Why closing the window matters

[Window lifecycle](../src-tauri/src/lib.rs) · [Sampling loop](../src-tauri/src/governor/autopilot.rs)

- **Taskbar minimize** sends `arbiter://render-active` to pause the canvases. The native loop skips its periodic telemetry and ledger broadcasts while the window is inactive.
- **Close to tray** destroys the WebView2 window. The Rust process keeps the tray menu, rules and running governor. Opening Quasar builds a new window from the Tauri configuration. An explicit quit lets the process exit.
- **Quiet periods** allow a longer sampling interval. With the UI inactive, CPU below 45%, memory load below 78% and no active ProBalance restraint, the next interval is at least 2.5 seconds. Busy samples return the loop to the configured interval. The loop checks for a reopened window in slices of at most 200 ms.

## When to move background work

[ProBalance policy and tests](../src-tauri/src/governor/probalance.rs) · [Topology detection](../src-tauri/src/sys/topology.rs)

A short CPU burst can be useful work. ProBalance tracks consecutive readings, filters out protected processes and the foreground process tree, and uses separate conditions to enter and leave restraint. It also tracks a moving average of CPU time spent on deferred procedure calls and interrupts. Above 1.5%, the policy lowers the per-process threshold by up to five percentage points. This percentage describes CPU activity. Measuring individual driver latency would require a separate trace.

A test models a foreground editor and a background encoder using 45% CPU at 75% total load on a hybrid machine.

| Sample | Decision |
| --- | --- |
| 1 | Wait for another high reading. |
| 2–3 | Request lower priority and the configured I/O and EcoQoS controls. |
| 4 | After three active restraint samples, request efficiency cores through `SetProcessDefaultCpuSets`. |
| Encoder gains focus | Drop the restraint requests, including the CPU Set preference. |

The E-core step requires detected efficiency cores and skips processes with a matching user rule. Releasing it clears the process default CPU Set selection. If you manage CPU Sets with another tool, exclude that process from automatic restraint. Giving an interactive app more scheduling headroom can lengthen a background export.

## How SmartTrim decides when to stop

[SmartTrim controller and tests](../src-tauri/src/governor/smart_trim.rs) · [Memory operations](../src-tauri/src/sys/memory.rs)

SmartTrim asks two separate questions. **How much pressure is there?** A proportional–integral controller combines the current excess above the configured threshold with accumulated pressure. Below the threshold it selects nothing. At or above it the budget ranges from one to four candidates per sample, unless backoff pauses selection.

**Which processes can afford it?** The governor tracks a moving average of resident memory, its absolute deviation and the page-fault rate for each PID. After two samples, a process whose smoothed deviation exceeds 15% of its average working set is skipped. Foreground, protected, excluded and recently selected processes are also filtered out.

Quasar first requests lower memory priority. A working-set trim becomes eligible at five percentage points above the threshold or when sustained pressure builds up. Windows can bring pages back later, which may add delay. A two-minute cooldown limits repeat attempts. High fault rates among recently selected processes reduce accumulated pressure and can pause selection entirely. Page faults include inexpensive soft faults, so this signal alone cannot establish disk activity.

One regression test holds memory load at 88% against an 80% threshold with five eligible processes. The controller reaches its four-process limit. After two simulated samples at 40 faults per second from a recently selected process, it selects **zero**. This tests a policy decision. To evaluate responsiveness, also time switching back into a real application.

## Spending the rendering budget

[WebGL2 implementation](../src/components/SingularityCanvas.tsx) · [Graphics pipeline](VISUALIZATION_AND_PERFORMANCE.md)

The black hole is rotationally symmetric. A horizontal orbit can reuse cached light paths. Tilt, zoom and viewport changes invalidate the cache. The slow-moving plasma and three levels of bloom use a reduced buffer capped at 960 × 580 and update around 15 times per second in a steady view. The final pass draws the horizon, ring and stars at display scale up to 1.5×. Separating them preserves crisp edges without rerunning the entire lighting pass for every frame.

The scheduler combines a timer with a single animation-frame callback. This avoids waking on every refresh of a high-refresh monitor just to skip most frames. The frame rates in the [README](../README.md) are scheduling targets. Actual delivery depends on hardware, display refresh and system load.
