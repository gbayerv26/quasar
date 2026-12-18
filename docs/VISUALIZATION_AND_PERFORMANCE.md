# Quasar — Visualization Engine & GPU Performance Architecture

Quasar's centerpiece is a real-time **WebGL2 / GLSL3 relativistic black hole** paired with an architectural **3D Silicon Micro-Die** — engineered from the ground up to deliver IMAX-grade visuals at **~1 ms per GPU frame** while dropping to **0.0% GPU** the moment you minimize to the System Tray.

---

## 1. How the Black Hole Looks Cinema-Grade at ~1 ms/Frame

Naive real-time black hole shaders run 100–200 raymarching steps plus procedural 3D noise on every pixel, every frame — easily burning 35–70% of a discrete GPU and causing high-DPI aliasing or muddy FXAA blur.

Quasar solves this with a five-stage graphics pipeline in [`SingularityCanvas.tsx`](../src/components/SingularityCanvas.tsx):

### Stage 1: Decoupled Axisymmetric Geodesic Cache (`3× RGBA16F` MRT @ `0.68×`, `<= 960×580`)
Because a Schwarzschild spacetime metric is rotationally symmetric around the vertical spin axis:
- Horizontal camera orbiting (including Quasar's calm auto-orbit) **never changes gravitational ray bending** — it only shifts the plasma azimuth (`phi - camTheta`).
- Quasar runs its **84-step symplectic Schwarzschild geodesic integrator** (with bounding-sphere early-out and analytical entry jump) **only when camera tilt (`phi`), zoom (`radius`), or viewport size changes**, caching the results in a `0.68×` (capped at `960×580`) 3-attachment `RGBA16F` Multiple Render Target (`geoCache`).
- During normal viewing and horizontal orbiting, **zero raymarching iterations execute per frame**.

### Stage 2: Decoupled Dual-Rate Shading (`15 Hz` Plasma/Bloom + `30/60 Hz` Native-DPI Composite)
Drawing on temporal decoupling for low-power displays (e.g., Amulet) and perceptual resolution allocation:
- Smooth swirling accretion plasma and 3-level Dual-Kawase HDR optical bloom render into a decoupled `0.68×` `HalfFloat` target at **15 Hz while idle** (and immediately on drag, zoom, or mode cross-fade) — cutting offscreen VRAM bandwidth by roughly an order of magnitude compared to full-DPI HDR buffers.
- The final `COMPOSITE_AGX_FRAG` pass renders **directly to the native screen framebuffer (`<= 1.5×` DPR)** at **30 Hz idle / 60 Hz active drag** with **zero FXAA blur**, evaluating the **exact analytical Event Horizon** $b = R \sqrt{\frac{\tan^2\alpha}{1 + \tan^2\alpha}}$ with `fwidth(b)` sub-pixel feathering, the golden-white Einstein photon ring, gravitationally-lensed pinpoint stars, and expanding shockwaves at full physical sharpness — followed in the same pass by the 5D Bulk filaments and orbiting process stars.

### Stage 3: Prebaked `256×256` Seamless Turbulence Texture + Dual-Epoch Spiral Flow
- Procedural 3D value noise (`fbm3`) is slow (~100 ALU ops per disk sample) and prone to aliasing, while naive `sin(r)` bands create artificial concentric rings.
- At startup (~3 ms once on CPU), Quasar synthesizes a **4-channel seamless periodic `256×256` `DataTexture`** with hardware mipmaps (`LinearMipmapLinearFilter`):
  - **R:** 4-octave billowing cloud FBM
  - **G:** 4-octave wispy secondary turbulence
  - **B:** 3-octave ridged magnetic plasma filaments
  - **A:** 2-octave coarse MHD domain-warp flow
- In the live shader, **two staggered temporal epochs** cross-fade smoothly (`abs(2 * fract(cycle) - 1)`) along a **logarithmic Keplerian spiral** — creating perpetual fluid plasma motion that never stretches into concentric onion rings and runs ~8× faster than procedural 3D noise.

### Stage 4: Shadow-Preserving 3-Level Dual-Kawase HDR Optical Bloom
- Doppler-beamed plasma cores naturally exceed `1.0` (up to `4.0–8.0`) inside the decoupled `0.68×` linear `RGBA16F` plasma buffer.
- A lightweight **3-level Dual-Kawase bloom pyramid** (`1/2 → 1/4 → 1/8` of the plasma buffer, additive upsample back) plus a 4-tap whisper-subtle horizontal **IMAX anamorphic lens streak** runs at **15 Hz idle** alongside plasma updates.
- An analytical **Event Horizon shadow mask** attenuates bloom bleed inside $b < 2.598$, keeping the inner Event Horizon pure velvet pitch-black obsidian so the **Event Horizon Reclamation Core** stays crisp and legible.

### Stage 5: Troy Sobotka's AgX Punchy Cinema Tone Mapping + IGN Dithering
- Raw ACES or clamped linear output turns intense golden-orange plasma into harsh neon yellow or flat clipped `#FFFFFF`.
- Quasar applies a lightweight polynomial **AgX Punchy display transform**, rolling intense HDR plasma smoothly into pearlescent creamy white-gold while preserving deep molten copper shadows, followed by **Interleaved Gradient Noise (IGN) `1/255` dithering** to eliminate 8-bit dark-space banding.

---

## 2. Compositor, Tray Teardown & Power-State Engineering

WebGL shaders are only half of desktop GPU and RAM usage — Chromium/WebView2 process retention and Windows DWM composition are the other half:

- **True WebView2 Teardown in the System Tray (0% GPU, 1 Rust Process):** Closing Quasar to the tray (or launching with `--minimized`) **destroys the WebView2 window entirely** instead of keeping hidden Chromium renderer/GPU processes alive via `SW_HIDE`. Only the lightweight native Rust governor daemon stays resident until you click the tray icon to recreate the cockpit on demand.
- **Explicit Taskbar Minimize Gate & DirectFlip Opaque Swapchain:** Setting `"transparent": false` with a native `#05060a` window surface lets Windows 11 DWM promote the WebView2 swapchain onto the DirectFlip path without per-frame alpha compositing. Taskbar minimize immediately emits an explicit Rust `arbiter://render-active` suspend signal so WebGL halts even if WebView2 delays `document.hidden`, and backend IPC serialization pauses while the UI is inactive with adaptive `2.5s` calm-idle polling.
- **Zero-Readback Smoked Obsidian HUD & Coalesced Frame Scheduling:** Floating telemetry pods avoid per-frame `backdrop-filter` WebGL readbacks, and both canvases sleep via coalesced `setTimeout` + single `requestAnimationFrame` instead of spinning empty 144–240 Hz VSync callbacks:
  - **60 FPS:** Automatically boosted during active pointer drag or scroll zoom (plus 450 ms settle tail).
  - **30 FPS (15 Hz plasma):** Smooth cinematic cadence whenever visible — including unfocused on a second monitor.
  - **24 FPS:** Automatic DC battery cadence.
  - **0 FPS (`0.0%` GPU):** Instant hard halt when minimized to the taskbar, destroyed into the System Tray, manually paused, or when Windows `prefers-reduced-motion` is enabled.
- **3D Silicon Micro-Die (`HardwareLabView`):** Only mounts when you open the Hardware Lab tab, uses `"low-power"` WebGL2 context with strict `1.25×` DPR cap, shares `arbiter://render-active` + coalesced timer scheduling, and completely disposes its geometries, materials, and WebGL context (`forceContextLoss()`) on unmount.

---

## 3. Visual Mapping Quick Reference

| Telemetry Sensor | Visual Response |
| --- | --- |
| **Total CPU % + Average MHz** | Accretion disk Keplerian rotation speed, plasma heat intensity, ISCO hot arcs, and subtle polar Quasar axis sheen. |
| **DPC / ISR Latency %** | High-frequency azimuthal shimmer wave along the golden-white Einstein photon ring. |
| **Top Active Processes** | Up to 18 live orbiting process stars with curved wakes (inner + warmer = heavy CPU/RAM; outer + emerald = EcoQoS). |
| **SmartTrim / ProBalance / Process Exit** | Sheds glowing infall streaks that spiral inward across the Event Horizon and trigger a 4.6-second live **Absorbed** readout in the Event Horizon Reclamation Core + an expanding gravitational-lensing shockwave ring. |
| **5D Bulk Axes** | Peripheral wireframe geometry breathes along live CPU, RAM, Disk I/O, Network I/O, and GPU utilization while keeping the Event Horizon and inner disk 100% clear in screen space. |
