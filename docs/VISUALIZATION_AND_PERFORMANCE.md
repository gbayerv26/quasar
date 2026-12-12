# Quasar — Visualization Engine & GPU Performance Architecture

The cockpit separates slow-changing lighting from sharp foreground detail. [Tray measurements](V1_1_ENGINEERING.md#tray-measurements) cover the memory retained by the WebView2 process tree after the window closes.

## 1. How the renderer reuses work

Recomputing every light path on every frame would waste GPU time during a horizontal orbit. The five stages below run in [SingularityCanvas.tsx](../src/components/SingularityCanvas.tsx).

### Stage 1: Decoupled Axisymmetric Geodesic Cache (`3× RGBA16F` MRT @ `0.68×`, `<= 960×580`)
Because a Schwarzschild spacetime metric is rotationally symmetric around the vertical spin axis:
- Horizontal camera orbiting (including Quasar's calm auto-orbit) **never changes gravitational ray bending** — it only shifts the plasma azimuth (`phi - camTheta`).
- Quasar runs its **84-step symplectic Schwarzschild geodesic integrator** (with bounding-sphere early-out and analytical entry jump) **only when camera tilt (`phi`), zoom (`radius`), or viewport size changes**, caching the results in a `0.68×` (capped at `960×580`) 3-attachment `RGBA16F` Multiple Render Target (`geoCache`).
- During normal viewing and horizontal orbiting, **zero raymarching iterations execute per frame**.

### Stage 2: Decoupled Dual-Rate Shading (`15 Hz` Plasma/Bloom + `30/60 Hz` Native-DPI Composite)
The reduced-resolution plasma buffer and three levels of bloom update at roughly 15 Hz in a steady view. Interaction and mode transitions can request earlier updates.

The final `COMPOSITE_AGX_FRAG` pass calculates the event horizon and photon ring at up to 1.5× device pixel ratio. It uses `fwidth` for edge smoothing and draws the sharp star field separately from the lower-resolution plasma. Process markers and the 5D lattice follow at display scale.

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

The opaque window avoids relying on transparency for the backdrop. Actual presentation behavior depends on the compositor. Both canvases use a timer and a single animation-frame callback so a high-refresh monitor can run faster than the requested animation rate.

| State | Target behavior |
| --- | --- |
| Drag or zoom | About 60 FPS through the 450 ms interaction tail |
| Steady view | About 30 FPS on AC or 24 FPS on battery |
| Minimized to taskbar | Pause the render loop and periodic UI broadcasts |
| Closed to tray | Destroy the WebView2 window and retain native sampling |

The [Silicon Micro-Die](../src/components/SiliconDieCanvas.tsx) uses a low-power WebGL context with a 1.25× pixel ratio cap and disposes of its scene resources on unmount.

## 3. Visual Mapping Quick Reference

| Telemetry Sensor | Visual Response |
| --- | --- |
| **Total CPU % + Average MHz** | Accretion disk Keplerian rotation speed, plasma heat intensity, ISCO hot arcs, and subtle polar Quasar axis sheen. |
| **DPC / ISR CPU time (%)** | High-frequency azimuthal shimmer wave along the golden-white Einstein photon ring. |
| **Top Active Processes** | Up to 18 live orbiting process stars with curved wakes (inner + warmer = heavy CPU/RAM; outer + emerald = EcoQoS). |
| **SmartTrim / ProBalance / Process Exit** | Sheds glowing infall streaks that spiral inward across the Event Horizon and trigger a 4.6-second live **Absorbed** readout in the Event Horizon Reclamation Core + an expanding gravitational-lensing shockwave ring. |
| **5D Bulk Axes** | Peripheral wireframe geometry breathes along live CPU, RAM, Disk I/O, Network I/O, and GPU utilization while keeping the Event Horizon and inner disk 100% clear in screen space. |
