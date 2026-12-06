# Quasar — Visualization Engine & GPU Performance Architecture

Quasar's centerpiece is a real-time **WebGL2 / GLSL3 relativistic black hole** paired with an architectural **3D Silicon Micro-Die** — engineered from the ground up to deliver IMAX-grade visuals at **~1 ms per GPU frame** while dropping to **0.0% GPU** the moment you minimize to the System Tray.

---

## 1. How the Black Hole Looks Cinema-Grade at ~1 ms/Frame

Naive real-time black hole shaders run 100–200 raymarching steps plus procedural 3D noise on every pixel, every frame — easily burning 35–70% of a discrete GPU and causing high-DPI aliasing or muddy FXAA blur.

Quasar solves this with a five-stage graphics pipeline in [`SingularityCanvas.tsx`](../src/components/SingularityCanvas.tsx):

### Stage 1: Full-Resolution Axisymmetric Geodesic Cache (`3× RGBA16F` MRT)
Because a Schwarzschild spacetime metric is rotationally symmetric around the vertical spin axis:
- Horizontal camera orbiting (including Quasar's calm auto-orbit) **never changes gravitational ray bending** — it only shifts the plasma azimuth (`phi - camTheta`).
- Quasar therefore runs its high-precision **84-step symplectic Schwarzschild geodesic integrator** (with bounding-sphere early-out and analytical entry jump) **only when camera tilt (`phi`), zoom (`radius`), or viewport size changes**.
- The exact primary equatorial crossing, gravitationally lensed secondary arch crossing, 3D flared volumetric cloud depth, and escaped starfield deflection vectors are baked once into a 3-attachment `RGBA16F` Multiple Render Target (`geoCache`).
- During normal viewing and horizontal orbiting, **zero raymarching iterations execute per frame**.

### Stage 2: Native High-DPI Analytical Horizon AA + 8-Tap Vogel-Disk SSAA
To eliminate jagged pixels and "sharp corners" both at rest and while actively dragging or zooming:
- The canvas runs at **full physical monitor DPI (`<= 2.0×`)** with zero low-DPI stretching and **zero FXAA blur**.
- The Event Horizon shadow boundary and inner Einstein photon ring use the **exact analytical camera-space impact parameter** $b = R \sqrt{\frac{\tan^2\alpha}{1 + \tan^2\alpha}}$ with `fwidth(b)` sub-pixel feathering directly inside the native-resolution live shader — staying velvety smooth at **60 FPS even while dragging or zooming**.
- The moment camera motion settles, the geodesic cache snaps once to **100% native resolution** with **8-tap Golden-Angle Vogel-Disk supersampling** along the photon-sphere rim.

### Stage 3: Prebaked `256×256` Seamless Turbulence Texture + Dual-Epoch Spiral Flow
- Procedural 3D value noise (`fbm3`) is slow (~100 ALU ops per disk sample) and prone to aliasing, while naive `sin(r)` bands create artificial concentric rings.
- At startup (~3 ms once on CPU), Quasar synthesizes a **4-channel seamless periodic `256×256` `DataTexture`** with hardware mipmaps (`LinearMipmapLinearFilter`):
  - **R:** 4-octave billowing cloud FBM
  - **G:** 4-octave wispy secondary turbulence
  - **B:** 3-octave ridged magnetic plasma filaments
  - **A:** 2-octave coarse MHD domain-warp flow
- In the live shader, **two staggered temporal epochs** cross-fade smoothly (`abs(2 * fract(cycle) - 1)`) along a **logarithmic Keplerian spiral** — creating perpetual fluid plasma motion that never stretches into concentric onion rings and runs ~8× faster than procedural 3D noise.

### Stage 4: Shadow-Preserving 4-Level Dual-Kawase HDR Optical Bloom
- Gargantua, peripheral 5D Bulk filaments, and live orbiting process stars all render into a **linear `RGBA16F` HDR framebuffer** where Doppler-beamed plasma cores naturally exceed `1.0` (up to `4.0–8.0`).
- A lightweight **4-level Dual-Kawase bloom pyramid** starts at **quarter resolution** (`1/4 → 1/8 → 1/16 → 1/32` and additive upsample back) — costing **~0.2 ms** total GPU time — plus a 4-tap whisper-subtle horizontal **IMAX anamorphic lens streak**.
- An analytical **Event Horizon shadow mask** attenuates bloom bleed inside $b < 2.598$, keeping the inner Event Horizon pure velvet pitch-black obsidian so the **Event Horizon Reclamation Core** stays crisp and legible.

### Stage 5: Troy Sobotka's AgX Punchy Cinema Tone Mapping + IGN Dithering
- Raw ACES or clamped linear output turns intense golden-orange plasma into harsh neon yellow or flat clipped `#FFFFFF`.
- Quasar applies a lightweight polynomial **AgX Punchy display transform**, rolling intense HDR plasma smoothly into pearlescent creamy white-gold while preserving deep molten copper shadows, followed by **Interleaved Gradient Noise (IGN) `1/255` dithering** to eliminate 8-bit dark-space banding.

---

## 2. Compositor & Power-State Engineering

WebGL shaders are only half of desktop GPU usage — Chromium/WebView2 DOM compositing is the other half:

- **Zero-Readback Smoked Obsidian HUD:** All 11 floating telemetry pods over the live canvas use translucent smoked obsidian glass without per-frame `backdrop-filter` WebGL texture readbacks, and status indicators use GPU-composited `opacity` instead of non-composited `box-shadow` repaints.
- **Smart Frame Cadence:**
  - **60 FPS:** Automatically boosted during active pointer drag or scroll zoom (plus 450 ms settle tail) for instant responsiveness.
  - **30 FPS:** Smooth cinematic cadence whenever visible — **including unfocused on a second monitor** so animations and shockwaves never stutter while you work in other apps.
  - **24 FPS:** Automatic DC battery cadence.
  - **0 FPS (`0.0%` GPU):** Instant hard halt when minimized to the System Tray, hidden (`document.hidden`), manually paused, or when Windows `prefers-reduced-motion` is enabled.
- **3D Silicon Micro-Die (`HardwareLabView`):** Only mounts when you open the Hardware Lab tab, uses `"low-power"` WebGL2 context with strict `1.25×` DPR cap and `30/20/10/0 FPS` gating, and completely disposes its geometries, materials, and WebGL context (`forceContextLoss()`) on unmount.

---

## 3. Visual Mapping Quick Reference

| Telemetry Sensor | Visual Response |
| --- | --- |
| **Total CPU % + Average MHz** | Accretion disk Keplerian rotation speed, plasma heat intensity, ISCO hot arcs, and subtle polar Quasar axis sheen. |
| **DPC / ISR Latency %** | High-frequency azimuthal shimmer wave along the golden-white Einstein photon ring. |
| **Top Active Processes** | Up to 18 live orbiting process stars with curved wakes (inner + warmer = heavy CPU/RAM; outer + emerald = EcoQoS). |
| **SmartTrim / ProBalance / Process Exit** | Sheds glowing infall streaks that spiral inward across the Event Horizon and trigger a 4.6-second live **Absorbed** readout in the Event Horizon Reclamation Core + an expanding gravitational-lensing shockwave ring. |
| **5D Bulk Axes** | Peripheral wireframe geometry breathes along live CPU, RAM, Disk I/O, Network I/O, and GPU utilization while keeping the Event Horizon and inner disk 100% clear in screen space. |
