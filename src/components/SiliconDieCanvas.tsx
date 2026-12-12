/**
 * Quasar v1.0.0 — Architectural 3D Silicon Micro-Die Visualizer (SolidJS 1.9 + Three.js WebGL2).
 *
 * Precision hardware-lithography representation of the user's real CPU topology:
 *   1. Multi-layer dark matte fiberglass PCB substrate with procedural copper/accent traces
 *      and gold Pin-1 fiducial marker (1 draw call)
 *   2. Merged recessed brushed-titanium IHS bezel, silicon interposer cavity, CCD pedestals,
 *      and I/O Die metallic heat block (1 draw call)
 *   3. InstancedMesh of gold-capped ceramic micro-SMD decoupling capacitors lining the
 *      package perimeter (1 draw call)
 *   4. Live GLSL Gaussian Thermal & Load Heatmap surface flowing organically across the
 *      silicon wafer from per-core utilization & DPC telemetry (1 draw call)
 *   5. InstancedMesh of low-profile micro-etched silicon core tiles (0.06..0.24 elevation)
 *      with internal ALU/L1 etching, beveled glow borders, and raycast hover/click (1 draw call)
 *   6. Animated L3 Cache Ring & Cross-CCD Fabric data-bus pulse traces (1 draw call)
 *   7. Precision chamfered Selected-Core highlight bracket reticle (1 draw call)
 *
 * Efficiency & Lifecycle:
 *   - 7 lightweight draw calls total, locked 60 FPS AC / 30 FPS battery
 *   - 0% GPU when `document.hidden`, `props.paused`, or `prefers-reduced-motion: reduce`
 *   - Full ResizeObserver + complete GPU disposal + `renderer.forceContextLoss()` on cleanup
 */
import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show, type JSX } from "solid-js";
import * as THREE from "three";
import type { CoreTelemetry, HardwareTopology, LogicalCoreInfo, TelemetrySnapshot } from "../types/arbiter";
import { clamp, cx, fmtMhz, fmtPct } from "../lib/format";
import { windowControls } from "../lib/tauri";

export type DieCameraPreset = "hero" | "top" | "horizon";

export interface SiliconDieCanvasProps {
  topology: HardwareTopology | null;
  snap: TelemetrySnapshot | null;
  cameraPreset: DieCameraPreset;
  autoOrbit: boolean;
  paused: boolean;
  accentHex: string;
  isDark: boolean;
  selectedCoreId: number | null;
  onSelectCore?: (coreId: number) => void;
  resetSignal?: number;
  class?: string;
}

interface HoverHud {
  x: number;
  y: number;
  title: string;
  subtitle: string;
  metrics: Array<{ label: string; value: string; tone?: "ok" | "warn" | "danger" | "accent" }>;
}

interface CoreSlot {
  info: LogicalCoreInfo;
  x: number;
  z: number;
  w: number;
  d: number;
  u: number; // normalized [0..1] on heatmap surface
  v: number; // normalized [0..1] on heatmap surface
  domainId: number;
}

interface DomainZone {
  domainId: number;
  minX: number;
  maxX: number;
  minZ: number;
  maxZ: number;
  centerX: number;
  centerZ: number;
}

interface DieLayout {
  slots: CoreSlot[];
  domains: DomainZone[];
  ioDie: { x: number; z: number; w: number; d: number };
  interposerW: number;
  interposerD: number;
  pkgW: number;
  pkgD: number;
  caps: Array<{ x: number; z: number; rotY: number }>;
}

const MAX_HEAT_CORES = 64;

/* ============================================================================
   GLSL Shaders — Architectural Micro-Die Materials
   ============================================================================ */

const PCB_VERT = /* glsl */ `
  precision highp float;
  varying vec2 vUv;
  varying vec3 vNormalW;
  varying vec3 vViewDir;
  varying vec3 vLocalPos;

  void main() {
    vUv = uv;
    vLocalPos = position;
    vec4 wp = modelMatrix * vec4(position, 1.0);
    vNormalW = normalize(mat3(modelMatrix) * normal);
    vViewDir = normalize(cameraPosition - wp.xyz);
    gl_Position = projectionMatrix * viewMatrix * wp;
  }
`;

const PCB_FRAG = /* glsl */ `
  precision highp float;
  uniform vec3 uAccent;
  uniform float uTime;
  uniform float uIsDark;
  uniform float uLoad;

  varying vec2 vUv;
  varying vec3 vNormalW;
  varying vec3 vViewDir;
  varying vec3 vLocalPos;

  void main() {
    vec3 N = normalize(vNormalW);
    vec3 V = normalize(vViewDir);
    float topFace = smoothstep(0.5, 0.9, N.y);

    // Matte dark fiberglass weave pattern
    vec2 weaveUv = vUv * 95.0;
    float weave = 0.5 + 0.5 * sin(weaveUv.x) * sin(weaveUv.y);
    vec3 pcbBase = mix(vec3(0.105, 0.132, 0.178), vec3(0.048, 0.062, 0.092), uIsDark);
    pcbBase *= (0.93 + 0.07 * weave);

    // Procedural differential copper/accent trace buses radiating from center cavity
    vec2 centered = vUv - 0.5;
    vec2 absC = abs(centered);
    float radialZone = smoothstep(0.24, 0.34, max(absC.x, absC.y)) * smoothstep(0.49, 0.45, max(absC.x, absC.y));

    // Orthogonal micro-traces
    vec2 traceGrid = abs(fract(centered * 36.0) - 0.5);
    float traceX = 1.0 - smoothstep(0.06, 0.12, traceGrid.y);
    float traceY = 1.0 - smoothstep(0.06, 0.12, traceGrid.x);
    float diagTraces = 1.0 - smoothstep(0.07, 0.13, abs(fract((centered.x + centered.y) * 26.0) - 0.5));
    float traces = max(max(traceX, traceY) * 0.7, diagTraces * 0.45) * radialZone * topFace;

    // Gold perimeter silkscreen & Pin-1 fiducial triangle (bottom-left corner)
    vec2 edge = min(vUv, 1.0 - vUv);
    float dEdge = min(edge.x, edge.y);
    float outerSilk = smoothstep(0.022, 0.015, dEdge) * smoothstep(0.009, 0.014, dEdge) * topFace;

    // Pin-1 gold fiducial triangle at UV (0.04, 0.04)
    vec2 pinUv = vUv - vec2(0.024, 0.024);
    float pinTri = step(0.0, pinUv.x) * step(0.0, pinUv.y) * step(pinUv.x + pinUv.y, 0.046) * topFace;

    // Subtle specular lighting + Fresnel rim
    vec3 L = normalize(vec3(0.55, 0.85, 0.45));
    vec3 H = normalize(L + V);
    float ndl = max(dot(N, L), 0.0);
    float spec = pow(max(dot(N, H), 0.0), 36.0) * 0.16;
    float fresnel = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 2.8);

    float pulse = 0.72 + 0.28 * sin(uTime * (1.8 + uLoad * 2.5) - length(centered) * 18.0);
    vec3 copperCol = mix(vec3(0.52, 0.42, 0.26), uAccent * 0.85, 0.52);
    vec3 goldCol = vec3(0.92, 0.76, 0.36);

    vec3 col = pcbBase * (0.72 + 0.38 * ndl);
    col += copperCol * traces * (0.28 + 0.22 * pulse);
    col += goldCol * (outerSilk * 0.32 + pinTri * 0.92);
    col += mix(vec3(0.65, 0.78, 0.95), uAccent, 0.5) * (spec + fresnel * 0.18);

    gl_FragColor = vec4(col, 1.0);
  }
`;

const BEZEL_VERT = /* glsl */ `
  precision highp float;
  attribute float aPartType;
  varying vec3 vNormalW;
  varying vec3 vViewDir;
  varying vec3 vWorldPos;
  varying float vPartType;

  void main() {
    vPartType = aPartType;
    vec4 wp = modelMatrix * vec4(position, 1.0);
    vWorldPos = wp.xyz;
    vNormalW = normalize(mat3(modelMatrix) * normal);
    vViewDir = normalize(cameraPosition - wp.xyz);
    gl_Position = projectionMatrix * viewMatrix * wp;
  }
`;

const BEZEL_FRAG = /* glsl */ `
  precision highp float;
  uniform vec3 uAccent;
  uniform float uIsDark;

  varying vec3 vNormalW;
  varying vec3 vViewDir;
  varying vec3 vWorldPos;
  varying float vPartType;

  void main() {
    vec3 N = normalize(vNormalW);
    vec3 V = normalize(vViewDir);
    vec3 L1 = normalize(vec3(0.6, 0.9, 0.5));
    vec3 L2 = normalize(vec3(-0.7, 0.5, -0.6));
    vec3 H1 = normalize(L1 + V);

    float diff = max(dot(N, L1), 0.0) * 0.78 + max(dot(N, L2), 0.0) * 0.28;
    float brushed = 0.94 + 0.06 * sin(vWorldPos.x * 85.0 + vWorldPos.z * 12.0);
    float spec = pow(max(dot(N, H1), 0.0), 48.0);
    float fresnel = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 2.5);

    // Part types: 0 = brushed titanium IHS bezel, 1 = dark silicon interposer cavity, 2 = I/O Die metallic block
    vec3 titanium = mix(vec3(0.32, 0.36, 0.43), vec3(0.20, 0.23, 0.29), uIsDark) * brushed;
    vec3 interposer = mix(vec3(0.08, 0.10, 0.14), vec3(0.032, 0.042, 0.065), uIsDark);
    vec3 ioDieCol = mix(vec3(0.24, 0.28, 0.36), vec3(0.14, 0.17, 0.23), uIsDark) * brushed;

    vec3 baseCol = titanium;
    float metalness = 0.55;
    if (vPartType > 0.5 && vPartType < 1.5) {
      baseCol = interposer;
      metalness = 0.20;
    } else if (vPartType >= 1.5) {
      baseCol = ioDieCol;
      metalness = 0.65;
    }

    vec3 col = baseCol * (0.46 + 0.62 * diff);
    col += vec3(0.88, 0.94, 1.0) * spec * metalness * 0.72;
    col += mix(vec3(0.7, 0.8, 0.95), uAccent, 0.45) * fresnel * (0.16 + 0.18 * metalness);

    gl_FragColor = vec4(col, 1.0);
  }
`;

const SMD_CAP_VERT = /* glsl */ `
  precision highp float;
  varying vec3 vLocalPos;
  varying vec3 vNormalW;
  varying vec3 vViewDir;

  void main() {
    vLocalPos = position;
    mat4 instMat = modelMatrix;
    #ifdef USE_INSTANCING
      instMat = modelMatrix * instanceMatrix;
    #endif
    vec4 wp = instMat * vec4(position, 1.0);
    vNormalW = normalize(mat3(instMat) * normal);
    vViewDir = normalize(cameraPosition - wp.xyz);
    gl_Position = projectionMatrix * viewMatrix * wp;
  }
`;

const SMD_CAP_FRAG = /* glsl */ `
  precision highp float;
  varying vec3 vLocalPos;
  varying vec3 vNormalW;
  varying vec3 vViewDir;

  void main() {
    vec3 N = normalize(vNormalW);
    vec3 V = normalize(vViewDir);
    vec3 L = normalize(vec3(0.55, 0.9, 0.45));
    vec3 H = normalize(L + V);

    // Gold metallic end-caps on left/right ends of unit-sized SMD body (width 1.0 -> |x| > 0.27)
    float isGoldCap = smoothstep(0.25, 0.30, abs(vLocalPos.x));
    vec3 ceramic = vec3(0.29, 0.22, 0.16);
    vec3 gold = vec3(0.92, 0.74, 0.32);
    vec3 base = mix(ceramic, gold, isGoldCap);

    float diff = 0.45 + 0.62 * max(dot(N, L), 0.0);
    float spec = pow(max(dot(N, H), 0.0), mix(18.0, 56.0, isGoldCap)) * mix(0.15, 0.85, isGoldCap);
    vec3 col = base * diff + vec3(1.0, 0.94, 0.76) * spec;

    gl_FragColor = vec4(col, 1.0);
  }
`;

const HEATMAP_VERT = /* glsl */ `
  precision highp float;
  varying vec2 vUv;
  void main() {
    vUv = uv;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;

const HEATMAP_FRAG = /* glsl */ `
  precision highp float;
  uniform vec4 uCoreHeat[${MAX_HEAT_CORES}];
  uniform int uCoreCount;
  uniform vec3 uAccent;
  uniform float uTime;
  uniform float uIsDark;

  varying vec2 vUv;

  vec3 thermalRamp(float h, vec3 accent) {
    // Cool obsidian-blue idle -> electric user accent -> molten amber -> incandescent crimson
    vec3 idleObsidian = mix(vec3(0.08, 0.13, 0.22), vec3(0.04, 0.075, 0.145), uIsDark);
    vec3 accentMid    = mix(idleObsidian, accent * 1.15, 0.88);
    vec3 amberHot     = vec3(0.98, 0.62, 0.08);
    vec3 crimsonPeak  = vec3(0.95, 0.18, 0.22);

    vec3 c = mix(idleObsidian, accentMid, smoothstep(0.0, 0.42, h));
    c = mix(c, amberHot, smoothstep(0.36, 0.76, h));
    c = mix(c, crimsonPeak, smoothstep(0.72, 1.0, h));
    return c;
  }

  void main() {
    float heat = 0.04;
    float dpcHeat = 0.0;

    // Smooth Gaussian thermal diffusion across the silicon wafer
    for (int i = 0; i < ${MAX_HEAT_CORES}; i++) {
      if (i >= uCoreCount) break;
      vec4 c = uCoreHeat[i];
      vec2 d = vUv - c.xy;
      float dist2 = dot(d, d);
      float g = exp(-dist2 * 52.0);
      heat += g * (0.14 + c.z * 0.92);
      dpcHeat += g * c.w;
    }

    heat = clamp(heat * 0.88 + dpcHeat * 0.35, 0.0, 1.0);

    // Subtle micro-lithography wafer etching lines beneath thermal glow
    vec2 litho = abs(fract(vUv * 48.0) - 0.5);
    float microGrid = 1.0 - smoothstep(0.43, 0.48, max(litho.x, litho.y));
    float scanWave = 0.92 + 0.08 * sin(uTime * 1.8 + (vUv.x + vUv.y) * 14.0);

    vec3 col = thermalRamp(heat, uAccent) * scanWave;
    col += uAccent * microGrid * (0.08 + heat * 0.16);

    // Soft vignette toward interposer edges
    vec2 edge = min(vUv, 1.0 - vUv);
    float borderFade = smoothstep(0.0, 0.06, min(edge.x, edge.y));
    float alpha = (0.36 + heat * 0.54 + microGrid * 0.08) * borderFade;

    gl_FragColor = vec4(col, clamp(alpha, 0.0, 0.92));
  }
`;

const CORE_TILE_VERT = /* glsl */ `
  precision highp float;
  attribute vec4 aCoreData; // x=loadNorm, y=dpcNorm, z=kindCode(0=P,1=E,2=SMT,3=Parked), w=state(0=norm,1=hov,2=sel)

  varying vec2 vUv;
  varying vec3 vNormalW;
  varying vec3 vViewDir;
  varying vec4 vCoreData;

  void main() {
    vUv = uv;
    vCoreData = aCoreData;
    mat4 instMat = modelMatrix;
    #ifdef USE_INSTANCING
      instMat = modelMatrix * instanceMatrix;
    #endif
    vec4 wp = instMat * vec4(position, 1.0);
    vNormalW = normalize(mat3(instMat) * normal);
    vViewDir = normalize(cameraPosition - wp.xyz);
    gl_Position = projectionMatrix * viewMatrix * wp;
  }
`;

const CORE_TILE_FRAG = /* glsl */ `
  precision highp float;
  uniform vec3 uAccent;
  uniform float uTime;
  uniform float uIsDark;

  varying vec2 vUv;
  varying vec3 vNormalW;
  varying vec3 vViewDir;
  varying vec4 vCoreData;

  void main() {
    float load = vCoreData.x;
    float dpc = vCoreData.y;
    float kind = vCoreData.z;
    float state = vCoreData.w;

    vec3 N = normalize(vNormalW);
    vec3 V = normalize(vViewDir);
    vec3 L = normalize(vec3(0.55, 0.92, 0.45));
    vec3 H = normalize(L + V);

    float topMask = smoothstep(0.6, 0.95, N.y);
    float diff = 0.45 + 0.58 * max(dot(N, L), 0.0);
    float spec = pow(max(dot(N, H), 0.0), 42.0);
    float fresnel = pow(1.0 - clamp(abs(dot(N, V)), 0.0, 1.0), 2.2);

    // Base color ramp from load & core kind
    vec3 kindAccent = uAccent;
    if (kind > 2.5) {
      kindAccent = vec3(0.35, 0.42, 0.52); // Parked
    } else if (kind > 1.5) {
      kindAccent = mix(uAccent, vec3(0.60, 0.72, 0.88), 0.35); // SMT sibling
    } else if (kind > 0.5) {
      kindAccent = vec3(0.20, 0.83, 0.60); // E-Core emerald
    }

    vec3 amber = vec3(1.0, 0.66, 0.12);
    vec3 crimson = vec3(0.95, 0.22, 0.28);
    vec3 activeCol = mix(kindAccent, amber, smoothstep(0.45, 0.80, load));
    activeCol = mix(activeCol, crimson, smoothstep(0.76, 1.0, load));
    if (dpc > 0.55) activeCol = mix(activeCol, crimson, 0.65);

    // Polished dark silicon substrate body with etched internal L1/L2/ALU micro-blocks
    vec3 siliconDark = mix(vec3(0.11, 0.145, 0.205), vec3(0.055, 0.075, 0.115), uIsDark);

    vec2 edge = min(vUv, 1.0 - vUv);
    float dEdge = min(edge.x, edge.y);
    float bevelGlow = (1.0 - smoothstep(0.035, 0.095, dEdge)) * topMask;

    // Micro-etched internal architecture partitions on top face
    float l1Split = (1.0 - smoothstep(0.012, 0.025, abs(vUv.y - 0.34))) * step(0.1, vUv.x) * step(vUv.x, 0.9);
    float aluGrid = (1.0 - smoothstep(0.012, 0.024, abs(fract(vUv.x * 4.0) - 0.5))) * step(0.38, vUv.y) * step(vUv.y, 0.88);
    float etching = max(l1Split, aluGrid * 0.7) * topMask;

    // Live inner die glow proportional to utilization
    float innerPad = smoothstep(0.11, 0.22, dEdge) * topMask;
    float loadFill = (0.14 + load * 0.78) * (kind > 2.5 ? 0.32 : 1.0);

    vec3 col = mix(siliconDark, activeCol * 0.72, innerPad * loadFill);
    col *= diff;

    // Glowing beveled perimeter + micro-etched transistor lines
    float borderBoost = 0.42 + load * 0.75;
    vec3 borderCol = activeCol;
    if (state > 1.5) {
      borderCol = vec3(1.0, 0.99, 0.97);
      borderBoost = 1.45 + 0.2 * sin(uTime * 5.0);
    } else if (state > 0.5) {
      borderCol = mix(activeCol, vec3(1.0), 0.55);
      borderBoost = 1.15;
    }

    col += borderCol * bevelGlow * borderBoost;
    col += activeCol * etching * (0.24 + load * 0.45);
    col += vec3(0.92, 0.96, 1.0) * spec * 0.38;
    col += borderCol * fresnel * (0.22 + (1.0 - topMask) * (0.35 + load * 0.45));

    gl_FragColor = vec4(col, 1.0);
  }
`;

const BUS_TRACE_VERT = /* glsl */ `
  precision highp float;
  attribute float aPhase;
  attribute float aKind;
  varying float vPhase;
  varying float vKind;

  void main() {
    vPhase = aPhase;
    vKind = aKind;
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;

const BUS_TRACE_FRAG = /* glsl */ `
  precision highp float;
  uniform vec3 uAccent;
  uniform float uTime;
  uniform float uLoad;
  uniform float uIsDark;

  varying float vPhase;
  varying float vKind;

  void main() {
    float speed = 1.6 + uLoad * 4.2;
    float pulse = pow(0.5 + 0.5 * sin(vPhase * 12.566 - uTime * speed), 6.0);
    vec3 baseCol = mix(uAccent, vec3(0.96, 0.78, 0.34), step(0.5, vKind) * 0.45);
    vec3 col = baseCol * (0.48 + pulse * (0.95 + uLoad * 0.65));
    float alpha = (0.28 + pulse * (0.56 + uLoad * 0.22)) * mix(0.88, 1.0, uIsDark);
    gl_FragColor = vec4(col, clamp(alpha, 0.2, 0.95));
  }
`;

/* ============================================================================
   Static Geometry Merge Helper (Zero External Addon Imports)
   ============================================================================ */

interface StaticBoxSpec {
  x: number;
  y: number;
  z: number;
  w: number;
  h: number;
  d: number;
  partType: number;
}

function buildMergedBoxesGeometry(specs: StaticBoxSpec[]): THREE.BufferGeometry {
  const unit = new THREE.BoxGeometry(1, 1, 1);
  const srcPos = unit.getAttribute("position") as THREE.BufferAttribute;
  const srcNorm = unit.getAttribute("normal") as THREE.BufferAttribute;
  const srcIdx = unit.getIndex();
  const vCount = srcPos.count;
  const iCount = srcIdx ? srcIdx.count : vCount;

  const positions = new Float32Array(specs.length * vCount * 3);
  const normals = new Float32Array(specs.length * vCount * 3);
  const partTypes = new Float32Array(specs.length * vCount);
  const indices: number[] = [];

  for (let b = 0; b < specs.length; b++) {
    const s = specs[b];
    const vOff = b * vCount;
    for (let i = 0; i < vCount; i++) {
      positions[(vOff + i) * 3 + 0] = srcPos.getX(i) * s.w + s.x;
      positions[(vOff + i) * 3 + 1] = srcPos.getY(i) * s.h + s.y;
      positions[(vOff + i) * 3 + 2] = srcPos.getZ(i) * s.d + s.z;
      normals[(vOff + i) * 3 + 0] = srcNorm.getX(i);
      normals[(vOff + i) * 3 + 1] = srcNorm.getY(i);
      normals[(vOff + i) * 3 + 2] = srcNorm.getZ(i);
      partTypes[vOff + i] = s.partType;
    }
    if (srcIdx) {
      for (let j = 0; j < iCount; j++) {
        indices.push(vOff + srcIdx.getX(j));
      }
    }
  }

  unit.dispose();
  const geo = new THREE.BufferGeometry();
  geo.setAttribute("position", new THREE.BufferAttribute(positions, 3));
  geo.setAttribute("normal", new THREE.BufferAttribute(normals, 3));
  geo.setAttribute("aPartType", new THREE.BufferAttribute(partTypes, 1));
  if (indices.length > 0) geo.setIndex(indices);
  geo.computeBoundingSphere();
  return geo;
}

/* ============================================================================
   Real Hardware Topology -> Architectural Silicon Micro-Die Layout
   ============================================================================ */

function buildDieLayout(topology: HardwareTopology | null): DieLayout {
  const cores: LogicalCoreInfo[] =
    topology && topology.cores.length > 0
      ? topology.cores
      : Array.from({ length: 16 }, (_, i) => ({
          id: i,
          cpuSetId: 256 + i,
          physicalCoreIndex: Math.floor(i / 2),
          smtSibling: i % 2 === 1,
          efficiencyClass: 1,
          coreKind: "Core",
          cacheDomainId: 0,
          numaNode: 0,
          parked: false,
        }));

  // Group cores by L3 / CCD cacheDomainId
  const byDomain = new Map<number, LogicalCoreInfo[]>();
  for (const c of cores) {
    const arr = byDomain.get(c.cacheDomainId) ?? [];
    arr.push(c);
    byDomain.set(c.cacheDomainId, arr);
  }
  const domainIds = [...byDomain.keys()].sort((a, b) => a - b);
  const numDomains = domainIds.length;

  const domCols = numDomains <= 1 ? 1 : numDomains <= 2 ? 2 : Math.ceil(Math.sqrt(numDomains));
  const domRows = Math.ceil(numDomains / domCols);
  const domainGap = 0.72;
  const pitchX = 0.86;
  const pitchZ = 0.86;

  // Measure each CCD / Cache Domain block
  const domainBlocks: Array<{
    id: number;
    cores: LogicalCoreInfo[];
    cols: number;
    rows: number;
    w: number;
    d: number;
  }> = [];

  for (const domId of domainIds) {
    // Keep P-cores grouped before E-cores, then by physicalCoreIndex & SMT order
    const list = (byDomain.get(domId) ?? []).slice().sort((a, b) => {
      const aE = a.coreKind === "E-Core" ? 1 : 0;
      const bE = b.coreKind === "E-Core" ? 1 : 0;
      if (aE !== bE) return aE - bE;
      if (a.physicalCoreIndex !== b.physicalCoreIndex) return a.physicalCoreIndex - b.physicalCoreIndex;
      return a.id - b.id;
    });

    const cols = Math.min(8, Math.max(2, Math.ceil(Math.sqrt(list.length * 1.4))));
    const rows = Math.ceil(list.length / cols);
    domainBlocks.push({
      id: domId,
      cores: list,
      cols,
      rows,
      w: cols * pitchX,
      d: rows * pitchZ,
    });
  }

  const maxDomW = Math.max(...domainBlocks.map((d) => d.w), 2.6);
  const maxDomD = Math.max(...domainBlocks.map((d) => d.d), 1.9);
  const totalComputeW = domCols * maxDomW + (domCols - 1) * domainGap;
  const totalComputeD = domRows * maxDomD + (domRows - 1) * domainGap;

  // Normalize scale so everything from 4C to 64T fits gracefully inside an ~6.4-unit interposer
  const fitScale = Math.min(1.0, 6.2 / Math.max(totalComputeW, totalComputeD, 3.6));

  const computeW = totalComputeW * fitScale;
  const computeD = totalComputeD * fitScale;

  // Reserve a sleek I/O Die / IMC silicon strip along the +Z edge of the interposer
  const ioDieD = clamp(computeD * 0.28, 0.72, 1.05);
  const ioDieGap = 0.44;
  const shiftComputeZ = -(ioDieD + ioDieGap) * 0.48;
  const ioDieZ = computeD * 0.5 + shiftComputeZ + ioDieGap + ioDieD * 0.5;
  const ioDieW = Math.max(2.6, computeW * 0.86);

  const interposerW = Math.max(4.4, computeW + 1.15);
  const interposerD = Math.max(3.8, computeD + ioDieD + ioDieGap + 1.15);
  const pkgW = interposerW + 1.95;
  const pkgD = interposerD + 1.95;

  const slots: CoreSlot[] = [];
  const domains: DomainZone[] = [];

  domainBlocks.forEach((dom, dIdx) => {
    const dc = dIdx % domCols;
    const dr = Math.floor(dIdx / domCols);
    const blockCenterX = (-totalComputeW * 0.5 + maxDomW * 0.5 + dc * (maxDomW + domainGap)) * fitScale;
    const blockCenterZ =
      (-totalComputeD * 0.5 + maxDomD * 0.5 + dr * (maxDomD + domainGap)) * fitScale + shiftComputeZ;

    let minX = Infinity;
    let maxX = -Infinity;
    let minZ = Infinity;
    let maxZ = -Infinity;

    dom.cores.forEach((c, idx) => {
      const col = idx % dom.cols;
      const row = Math.floor(idx / dom.cols);
      const localX = (col - (dom.cols - 1) * 0.5) * pitchX * fitScale;
      const localZ = (row - (dom.rows - 1) * 0.5) * pitchZ * fitScale;
      const x = blockCenterX + localX;
      const z = blockCenterZ + localZ;

      const isE = c.coreKind === "E-Core";
      const isSmt = c.smtSibling;
      const w = (isE ? 0.62 : isSmt ? 0.66 : 0.72) * fitScale;
      const d = (isE ? 0.62 : 0.72) * fitScale;

      minX = Math.min(minX, x - w * 0.5);
      maxX = Math.max(maxX, x + w * 0.5);
      minZ = Math.min(minZ, z - d * 0.5);
      maxZ = Math.max(maxZ, z + d * 0.5);

      // UV on PlaneGeometry rotated -PI/2 around X:
      // Plane local X maps to world X; Plane local Y maps to world -Z (so v = 0.5 - z / interposerD)
      const u = clamp(x / interposerW + 0.5, 0.04, 0.96);
      const v = clamp(0.5 - z / interposerD, 0.04, 0.96);

      slots.push({ info: c, x, z, w, d, u, v, domainId: dom.id });
    });

    const pad = 0.22 * fitScale;
    domains.push({
      domainId: dom.id,
      minX: minX - pad,
      maxX: maxX + pad,
      minZ: minZ - pad,
      maxZ: maxZ + pad,
      centerX: (minX + maxX) * 0.5,
      centerZ: (minZ + maxZ) * 0.5,
    });
  });

  // Perimeter array of gold-capped micro-SMD decoupling capacitors along all 4 PCB margins
  const caps: Array<{ x: number; z: number; rotY: number }> = [];
  const marginX = interposerW * 0.5 + 0.52;
  const marginZ = interposerD * 0.5 + 0.52;
  const topBotCount = Math.max(10, Math.floor(interposerW * 2.5));
  const leftRightCount = Math.max(8, Math.floor(interposerD * 2.5));

  for (let i = 0; i < topBotCount; i++) {
    const t = topBotCount > 1 ? i / (topBotCount - 1) : 0.5;
    const x = (t - 0.5) * (interposerW + 0.25);
    // Skip tiny Pin-1 corner gap on front-left
    if (i > 0) caps.push({ x, z: marginZ, rotY: 0 });
    caps.push({ x, z: -marginZ, rotY: 0 });
  }
  for (let i = 0; i < leftRightCount; i++) {
    const t = leftRightCount > 1 ? i / (leftRightCount - 1) : 0.5;
    const z = (t - 0.5) * (interposerD + 0.1);
    caps.push({ x: -marginX, z, rotY: Math.PI / 2 });
    caps.push({ x: marginX, z, rotY: Math.PI / 2 });
  }

  return {
    slots,
    domains,
    ioDie: { x: 0, z: ioDieZ, w: ioDieW, d: ioDieD },
    interposerW,
    interposerD,
    pkgW,
    pkgD,
    caps,
  };
}

function cameraPresetTarget(preset: DieCameraPreset): {
  theta: number;
  phi: number;
  radius: number;
  targetY: number;
} {
  switch (preset) {
    case "top":
      return { theta: 0.0, phi: 0.14, radius: 9.8, targetY: 0.05 };
    case "horizon":
      return { theta: 0.44, phi: 1.24, radius: 8.6, targetY: 0.18 };
    case "hero":
    default:
      return { theta: 0.56, phi: 0.88, radius: 9.1, targetY: 0.12 };
  }
}

/* ============================================================================
   Main SolidJS Component
   ============================================================================ */

export default function SiliconDieCanvas(props: SiliconDieCanvasProps): JSX.Element {
  let containerRef: HTMLDivElement | undefined;
  let canvasRef: HTMLCanvasElement | undefined;

  const [webglError, setWebglError] = createSignal<string | null>(null);
  const [hoverHud, setHoverHud] = createSignal<HoverHud | null>(null);

  const ariaSummary = createMemo(() => {
    const topo = props.topology;
    const s = props.snap;
    const cpu = topo?.cpuName ?? "CPU";
    if (!s) return `3D Silicon Micro-Die for ${cpu} awaiting live hardware telemetry.`;
    return `3D Silicon Micro-Die for ${cpu}: ${fmtPct(s.totalCpuPct, 0)} CPU load, ${fmtPct(s.totalDpcPct, 1)} DPC latency.`;
  });

  // Imperative bridges (zero WebGL context recreation across reactive updates)
  let dirtyFrame = true;
  let rebuildDieFn: (() => void) | null = null;
  let syncThemeFn: (() => void) | null = null;
  let applyPresetFn: (() => void) | null = null;
  let requestOneFrameFn: (() => void) | null = null;
  let updateLoopStateFn: (() => void) | null = null;

  onMount(() => {
    const container = containerRef;
    const canvas = canvasRef;
    if (!container || !canvas) return;

    let renderer: THREE.WebGLRenderer;
    try {
      renderer = new THREE.WebGLRenderer({
        canvas,
        antialias: true,
        alpha: true,
        powerPreference: "low-power",
        stencil: false,
      });
    } catch (err) {
      setWebglError(err instanceof Error ? err.message : "WebGL2 context could not be initialized.");
      return;
    }

    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.25));
    renderer.setClearColor(0x000000, 0);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.06;

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(40, 16 / 9, 0.1, 80);

    const dieRoot = new THREE.Group();
    scene.add(dieRoot);

    /* ---------------- Camera Orbit & Pointer Raycasting ---------------- */
    const initCam = cameraPresetTarget(props.cameraPreset);
    const camCur = { ...initCam };
    const camTgt = { ...initCam };

    let isDragging = false;
    let dragStartX = 0;
    let dragStartY = 0;
    let dragDist = 0;
    let lastPtrX = 0;
    let lastPtrY = 0;
    let pointerInside = false;
    const pointerNdc = new THREE.Vector2(-99, -99);
    const pointerClient = { x: 0, y: 0 };
    const raycaster = new THREE.Raycaster();

    const applyCameraTransform = () => {
      const sinPhi = Math.sin(camCur.phi);
      camera.position.set(
        camCur.radius * sinPhi * Math.sin(camCur.theta),
        camCur.targetY + camCur.radius * Math.cos(camCur.phi),
        camCur.radius * sinPhi * Math.cos(camCur.theta),
      );
      camera.lookAt(0, camCur.targetY, 0);
    };
    applyCameraTransform();

    /* ---------------- Shared Shaders & Uniform Buffers ---------------- */
    const heatArray: THREE.Vector4[] = Array.from({ length: MAX_HEAT_CORES }, () => new THREE.Vector4(0.5, 0.5, 0, 0));

    const pcbMat = new THREE.ShaderMaterial({
      vertexShader: PCB_VERT,
      fragmentShader: PCB_FRAG,
      uniforms: {
        uAccent: { value: new THREE.Color(props.accentHex) },
        uTime: { value: 0 },
        uIsDark: { value: props.isDark ? 1.0 : 0.0 },
        uLoad: { value: 0.15 },
      },
    });

    const bezelMat = new THREE.ShaderMaterial({
      vertexShader: BEZEL_VERT,
      fragmentShader: BEZEL_FRAG,
      uniforms: {
        uAccent: { value: new THREE.Color(props.accentHex) },
        uIsDark: { value: props.isDark ? 1.0 : 0.0 },
      },
    });

    const smdMat = new THREE.ShaderMaterial({
      vertexShader: SMD_CAP_VERT,
      fragmentShader: SMD_CAP_FRAG,
    });

    const heatmapMat = new THREE.ShaderMaterial({
      vertexShader: HEATMAP_VERT,
      fragmentShader: HEATMAP_FRAG,
      transparent: true,
      depthWrite: false,
      uniforms: {
        uCoreHeat: { value: heatArray },
        uCoreCount: { value: 0 },
        uAccent: { value: new THREE.Color(props.accentHex) },
        uTime: { value: 0 },
        uIsDark: { value: props.isDark ? 1.0 : 0.0 },
      },
    });

    const coreTileMat = new THREE.ShaderMaterial({
      vertexShader: CORE_TILE_VERT,
      fragmentShader: CORE_TILE_FRAG,
      uniforms: {
        uAccent: { value: new THREE.Color(props.accentHex) },
        uTime: { value: 0 },
        uIsDark: { value: props.isDark ? 1.0 : 0.0 },
      },
    });

    const busTraceMat = new THREE.ShaderMaterial({
      vertexShader: BUS_TRACE_VERT,
      fragmentShader: BUS_TRACE_FRAG,
      transparent: true,
      depthWrite: false,
      blending: THREE.AdditiveBlending,
      uniforms: {
        uAccent: { value: new THREE.Color(props.accentHex) },
        uTime: { value: 0 },
        uLoad: { value: 0.15 },
        uIsDark: { value: props.isDark ? 1.0 : 0.0 },
      },
    });

    const selBracketMat = new THREE.LineBasicMaterial({
      color: new THREE.Color("#FFFFFF"),
      transparent: true,
      opacity: 0.95,
    });

    /* ---------------- Dynamic Die Scene Handles ---------------- */
    let activeLayout: DieLayout | null = null;
    let coreTileInst: THREE.InstancedMesh | null = null;
    let coreDataAttr: THREE.InstancedBufferAttribute | null = null;
    let coreUsageSmooth = new Float32Array(0);
    let selBracket: THREE.LineSegments | null = null;
    let hoveredCoreIdx = -1;

    const tmpDummy = new THREE.Object3D();

    const clearDieChildren = () => {
      while (dieRoot.children.length > 0) {
        const child = dieRoot.children[0];
        dieRoot.remove(child);
        if (child instanceof THREE.Mesh || child instanceof THREE.LineSegments) {
          child.geometry.dispose();
        }
      }
      coreTileInst = null;
      coreDataAttr = null;
      selBracket = null;
      hoveredCoreIdx = -1;
      setHoverHud(null);
    };

    const rebuildDie = () => {
      clearDieChildren();
      const layout = buildDieLayout(props.topology);
      activeLayout = layout;

      // 1. Multi-layer Fiberglass PCB Substrate (Draw Call 1)
      const pcbGeo = new THREE.BoxGeometry(layout.pkgW, 0.22, layout.pkgD);
      const pcbMesh = new THREE.Mesh(pcbGeo, pcbMat);
      pcbMesh.position.y = -0.14;
      dieRoot.add(pcbMesh);

      // 2. Merged Recessed Metallic Bezel + Interposer + CCD Pedestals + I/O Die (Draw Call 2)
      const railW = 0.24;
      const railH = 0.13;
      const halfIW = layout.interposerW * 0.5;
      const halfID = layout.interposerD * 0.5;
      const bezelSpecs: StaticBoxSpec[] = [
        // Recessed obsidian silicon interposer floor
        { x: 0, y: -0.015, z: 0, w: layout.interposerW, h: 0.03, d: layout.interposerD, partType: 1 },
        // 4 brushed titanium IHS perimeter bezel rails
        { x: 0, y: railH * 0.5 - 0.03, z: -halfID - railW * 0.5, w: layout.interposerW + railW * 2, h: railH, d: railW, partType: 0 },
        { x: 0, y: railH * 0.5 - 0.03, z: halfID + railW * 0.5, w: layout.interposerW + railW * 2, h: railH, d: railW, partType: 0 },
        { x: -halfIW - railW * 0.5, y: railH * 0.5 - 0.03, z: 0, w: railW, h: railH, d: layout.interposerD, partType: 0 },
        { x: halfIW + railW * 0.5, y: railH * 0.5 - 0.03, z: 0, w: railW, h: railH, d: layout.interposerD, partType: 0 },
        // Metallic I/O Die / IMC Silicon Block
        {
          x: layout.ioDie.x,
          y: 0.045,
          z: layout.ioDie.z,
          w: layout.ioDie.w,
          h: 0.09,
          d: layout.ioDie.d,
          partType: 2,
        },
      ];
      // Subtle recessed CCD chiplet pedestals beneath each cache domain
      for (const dom of layout.domains) {
        bezelSpecs.push({
          x: dom.centerX,
          y: 0.008,
          z: dom.centerZ,
          w: dom.maxX - dom.minX + 0.08,
          h: 0.022,
          d: dom.maxZ - dom.minZ + 0.08,
          partType: 1,
        });
      }
      const bezelGeo = buildMergedBoxesGeometry(bezelSpecs);
      const bezelMesh = new THREE.Mesh(bezelGeo, bezelMat);
      dieRoot.add(bezelMesh);

      // 3. InstancedMesh of Gold-Capped Micro-SMD Decoupling Capacitors (Draw Call 3)
      const capGeo = new THREE.BoxGeometry(1, 1, 1);
      const capInst = new THREE.InstancedMesh(capGeo, smdMat, layout.caps.length);
      for (let i = 0; i < layout.caps.length; i++) {
        const cap = layout.caps[i];
        tmpDummy.position.set(cap.x, 0.005, cap.z);
        tmpDummy.rotation.set(0, cap.rotY, 0);
        tmpDummy.scale.set(0.22, 0.075, 0.11);
        tmpDummy.updateMatrix();
        capInst.setMatrixAt(i, tmpDummy.matrix);
      }
      capInst.instanceMatrix.needsUpdate = true;
      dieRoot.add(capInst);

      // 4. Live GLSL Gaussian Thermal & Load Heatmap Silicon Wafer Surface (Draw Call 4)
      const heatGeo = new THREE.PlaneGeometry(layout.interposerW - 0.04, layout.interposerD - 0.04);
      const heatMesh = new THREE.Mesh(heatGeo, heatmapMat);
      heatMesh.rotation.x = -Math.PI / 2;
      heatMesh.position.y = 0.024;
      heatMesh.renderOrder = 1;
      dieRoot.add(heatMesh);

      // 5. InstancedMesh of Low-Profile Micro-Etched Silicon Core Tiles (Draw Call 5)
      const tileGeo = new THREE.BoxGeometry(1, 1, 1);
      // Anchor box bottom at y = 0 so subtle vertical elevation scales cleanly upward from wafer
      tileGeo.translate(0, 0.5, 0);
      const count = layout.slots.length;
      const coreData = new Float32Array(count * 4);
      coreDataAttr = new THREE.InstancedBufferAttribute(coreData, 4);
      coreDataAttr.setUsage(THREE.DynamicDrawUsage);
      tileGeo.setAttribute("aCoreData", coreDataAttr);

      coreTileInst = new THREE.InstancedMesh(tileGeo, coreTileMat, count);
      coreTileInst.renderOrder = 2;
      coreUsageSmooth = new Float32Array(count);

      for (let i = 0; i < count; i++) {
        const slot = layout.slots[i];
        tmpDummy.position.set(slot.x, 0.024, slot.z);
        tmpDummy.rotation.set(0, 0, 0);
        tmpDummy.scale.set(slot.w, 0.08, slot.d);
        tmpDummy.updateMatrix();
        coreTileInst.setMatrixAt(i, tmpDummy.matrix);
      }
      coreTileInst.instanceMatrix.needsUpdate = true;
      dieRoot.add(coreTileInst);

      // 6. Animated L3 Cache Bus & Cross-CCD Interconnect Data Pulses (Draw Call 6)
      const segPos: number[] = [];
      const segPhase: number[] = [];
      const segKind: number[] = [];

      const pushSeg = (ax: number, ay: number, az: number, bx: number, by: number, bz: number, pa: number, pb: number, kind: number) => {
        segPos.push(ax, ay, az, bx, by, bz);
        segPhase.push(pa, pb);
        segKind.push(kind, kind);
      };

      const yBus = 0.032;
      // L3 cache domain glowing perimeter rings + central spine bus
      for (const dom of layout.domains) {
        pushSeg(dom.minX, yBus, dom.minZ, dom.maxX, yBus, dom.minZ, 0.0, 0.25, 0);
        pushSeg(dom.maxX, yBus, dom.minZ, dom.maxX, yBus, dom.maxZ, 0.25, 0.50, 0);
        pushSeg(dom.maxX, yBus, dom.maxZ, dom.minX, yBus, dom.maxZ, 0.50, 0.75, 0);
        pushSeg(dom.minX, yBus, dom.maxZ, dom.minX, yBus, dom.minZ, 0.75, 1.00, 0);

        // Link each CCD to the I/O Die via twin Infinity Fabric / Ring Bus lanes
        const dx = dom.centerX;
        const zStart = dom.maxZ;
        const zEnd = layout.ioDie.z - layout.ioDie.d * 0.5;
        pushSeg(dx - 0.14, yBus, zStart, dx - 0.14, yBus, zEnd, 0.0, 1.0, 1);
        pushSeg(dx + 0.14, yBus, zStart, dx + 0.14, yBus, zEnd, 0.2, 1.2, 1);
      }

      // Cross-CCD interconnect bridge when multiple cache domains exist
      for (let i = 0; i < layout.domains.length - 1; i++) {
        const a = layout.domains[i];
        const b = layout.domains[i + 1];
        pushSeg(a.centerX, yBus, a.centerZ, b.centerX, yBus, b.centerZ, 0.0, 1.0, 1);
      }

      // Per-core bus taps to their domain center spine
      for (const slot of layout.slots) {
        const dom = layout.domains.find((d) => d.domainId === slot.domainId);
        if (!dom) continue;
        pushSeg(slot.x, yBus, slot.z, slot.x, yBus, dom.centerZ, 0.0, 0.5, 0);
      }

      const busGeo = new THREE.BufferGeometry();
      busGeo.setAttribute("position", new THREE.Float32BufferAttribute(segPos, 3));
      busGeo.setAttribute("aPhase", new THREE.Float32BufferAttribute(segPhase, 1));
      busGeo.setAttribute("aKind", new THREE.Float32BufferAttribute(segKind, 1));
      const busLines = new THREE.LineSegments(busGeo, busTraceMat);
      busLines.renderOrder = 3;
      dieRoot.add(busLines);

      // 7. Selected-Core Precision Corner Bracket Reticle (Draw Call 7)
      const b = 0.58;
      const c = 0.22;
      const bracketVerts = new Float32Array([
        // Top-left corner
        -b, 0, -b, -b + c, 0, -b,
        -b, 0, -b, -b, 0, -b + c,
        // Top-right corner
        b, 0, -b, b - c, 0, -b,
        b, 0, -b, b, 0, -b + c,
        // Bottom-right corner
        b, 0, b, b - c, 0, b,
        b, 0, b, b, 0, b - c,
        // Bottom-left corner
        -b, 0, b, -b + c, 0, b,
        -b, 0, b, -b, 0, b - c,
      ]);
      const selGeo = new THREE.BufferGeometry();
      selGeo.setAttribute("position", new THREE.BufferAttribute(bracketVerts, 3));
      selBracket = new THREE.LineSegments(selGeo, selBracketMat);
      selBracket.visible = false;
      selBracket.renderOrder = 4;
      dieRoot.add(selBracket);

      dirtyFrame = true;
    };

    rebuildDieFn = rebuildDie;
    rebuildDie();

    syncThemeFn = () => {
      const col = new THREE.Color(props.accentHex);
      pcbMat.uniforms.uAccent.value.copy(col);
      pcbMat.uniforms.uIsDark.value = props.isDark ? 1.0 : 0.0;
      bezelMat.uniforms.uAccent.value.copy(col);
      bezelMat.uniforms.uIsDark.value = props.isDark ? 1.0 : 0.0;
      heatmapMat.uniforms.uAccent.value.copy(col);
      heatmapMat.uniforms.uIsDark.value = props.isDark ? 1.0 : 0.0;
      coreTileMat.uniforms.uAccent.value.copy(col);
      coreTileMat.uniforms.uIsDark.value = props.isDark ? 1.0 : 0.0;
      busTraceMat.uniforms.uAccent.value.copy(col);
      busTraceMat.uniforms.uIsDark.value = props.isDark ? 1.0 : 0.0;
      dirtyFrame = true;
    };

    applyPresetFn = () => {
      const t = cameraPresetTarget(props.cameraPreset);
      camTgt.theta = t.theta;
      camTgt.phi = t.phi;
      camTgt.radius = t.radius;
      camTgt.targetY = t.targetY;
      dirtyFrame = true;
    };

    /* ---------------- Hover Raycasting ---------------- */
    const updateHoverRaycast = () => {
      if (!pointerInside || isDragging || !coreTileInst || !activeLayout) {
        if (hoveredCoreIdx !== -1) {
          hoveredCoreIdx = -1;
          setHoverHud(null);
        }
        return;
      }

      raycaster.setFromCamera(pointerNdc, camera);
      const hits = raycaster.intersectObject(coreTileInst, false);
      if (hits.length > 0 && hits[0].instanceId !== undefined) {
        const idx = hits[0].instanceId;
        const slot = activeLayout.slots[idx];
        if (slot) {
          hoveredCoreIdx = idx;
          const ct = props.snap?.cores?.find((c) => c.id === slot.info.id);
          const usage = ct?.usagePct ?? 0;
          const dpc = ct?.dpcPct ?? 0;
          const mhz = ct?.currentMhz ?? 0;
          setHoverHud({
            x: pointerClient.x,
            y: pointerClient.y,
            title: `Logical Core #${slot.info.id} · ${slot.info.coreKind}`,
            subtitle: `Cache Domain ${slot.domainId}${slot.info.smtSibling ? " · SMT" : ""}${slot.info.parked ? " · Parked" : ""}`,
            metrics: [
              {
                label: "Load",
                value: fmtPct(usage, 0),
                tone: usage >= 85 ? "danger" : usage >= 65 ? "warn" : "accent",
              },
              {
                label: "Clock",
                value: mhz > 0 ? fmtMhz(mhz) : "—",
                tone: "ok",
              },
              {
                label: "DPC",
                value: fmtPct(dpc, 1),
                tone: dpc >= 4 ? "danger" : dpc >= 2 ? "warn" : "ok",
              },
            ],
          });
          return;
        }
      }
      hoveredCoreIdx = -1;
      setHoverHud(null);
    };

    /* ---------------- Per-Frame Silicon & Thermal Shader Update ---------------- */
    const updateDieFrame = (elapsed: number, dt: number) => {
      const s = props.snap;
      const totalLoad = clamp((s?.totalCpuPct ?? 14) / 100, 0, 1);

      pcbMat.uniforms.uTime.value = elapsed;
      pcbMat.uniforms.uLoad.value = totalLoad;
      heatmapMat.uniforms.uTime.value = elapsed;
      coreTileMat.uniforms.uTime.value = elapsed;
      busTraceMat.uniforms.uTime.value = elapsed;
      busTraceMat.uniforms.uLoad.value = totalLoad;

      if (!activeLayout || !coreTileInst || !coreDataAttr) return;

      const coreMap = new Map<number, CoreTelemetry>();
      if (s?.cores) {
        for (let i = 0; i < s.cores.length; i++) {
          coreMap.set(s.cores[i].id, s.cores[i]);
        }
      }

      const damp = 1 - Math.exp(-dt * 8.0);
      const selectedId = props.selectedCoreId;
      const slots = activeLayout.slots;
      const dataArr = coreDataAttr.array as Float32Array;
      let selSlot: CoreSlot | null = null;
      let selTileH = 0.1;

      const heatStride = Math.max(1, Math.ceil(slots.length / MAX_HEAT_CORES));
      let heatCount = 0;

      for (let i = 0; i < slots.length; i++) {
        const slot = slots[i];
        const ct = coreMap.get(slot.info.id);
        const tgtUsage = slot.info.parked ? 2 : ct?.usagePct ?? 8;
        coreUsageSmooth[i] += (tgtUsage - coreUsageSmooth[i]) * damp;

        const loadNorm = clamp(coreUsageSmooth[i] / 100, 0, 1);
        const dpcNorm = clamp((ct?.dpcPct ?? 0) / 6.0, 0, 1);
        const isSel = selectedId === slot.info.id;
        const isHov = hoveredCoreIdx === i;

        // Low-profile architectural wafer tile elevation: 0.06 (idle) .. 0.24 (full load)
        const tileH = (slot.info.parked ? 0.055 : 0.065 + loadNorm * 0.175) + (isSel ? 0.025 : isHov ? 0.015 : 0);
        if (isSel) {
          selSlot = slot;
          selTileH = tileH;
        }

        tmpDummy.position.set(slot.x, 0.026, slot.z);
        tmpDummy.rotation.set(0, 0, 0);
        tmpDummy.scale.set(slot.w, tileH, slot.d);
        tmpDummy.updateMatrix();
        coreTileInst.setMatrixAt(i, tmpDummy.matrix);

        const kindCode = slot.info.parked
          ? 3
          : slot.info.coreKind === "E-Core"
            ? 1
            : slot.info.smtSibling
              ? 2
              : 0;
        const stateCode = isSel ? 2 : isHov ? 1 : 0;

        dataArr[i * 4 + 0] = loadNorm;
        dataArr[i * 4 + 1] = dpcNorm;
        dataArr[i * 4 + 2] = kindCode;
        dataArr[i * 4 + 3] = stateCode;

        if (i % heatStride === 0 && heatCount < MAX_HEAT_CORES) {
          heatArray[heatCount].set(slot.u, slot.v, loadNorm, dpcNorm);
          heatCount++;
        }
      }

      heatmapMat.uniforms.uCoreCount.value = heatCount;
      coreTileInst.instanceMatrix.needsUpdate = true;
      coreDataAttr.needsUpdate = true;

      if (selBracket) {
        if (selSlot) {
          selBracket.visible = true;
          const pulse = 1.0 + 0.035 * Math.sin(elapsed * 4.5);
          selBracket.position.set(selSlot.x, 0.032 + selTileH + 0.018, selSlot.z);
          selBracket.scale.set(selSlot.w * pulse, 1, selSlot.d * pulse);
        } else {
          selBracket.visible = false;
        }
      }
    };

    /* ---------------- Render Loop & Efficiency Gate ---------------- */
    const motionMq = window.matchMedia("(prefers-reduced-motion: reduce)");
    let reducedMotion = motionMq.matches;
    let rafId = 0;
    let timerId = 0;
    let lastTs = 0;
    let elapsed = 0;
    let isRunning = false;
    let hostRenderActive = true;

    const renderFrame = (dt: number) => {
      const camDamp = reducedMotion ? 1.0 : 1 - Math.exp(-dt * 7.2);
      if (props.autoOrbit && !isDragging && !reducedMotion && !props.paused) {
        camTgt.theta += dt * 0.14;
      }
      camCur.theta += (camTgt.theta - camCur.theta) * camDamp;
      camCur.phi += (camTgt.phi - camCur.phi) * camDamp;
      camCur.radius += (camTgt.radius - camCur.radius) * camDamp;
      camCur.targetY += (camTgt.targetY - camCur.targetY) * camDamp;
      applyCameraTransform();

      updateDieFrame(elapsed, dt);
      updateHoverRaycast();
      renderer.render(scene, camera);
    };

    const stopLoop = () => {
      if (timerId) {
        window.clearTimeout(timerId);
        timerId = 0;
      }
      if (rafId) {
        cancelAnimationFrame(rafId);
        rafId = 0;
      }
      isRunning = false;
      lastTs = 0;
    };

    const scheduleNext = (delayMs: number) => {
      if (!isRunning || document.hidden || !hostRenderActive || props.paused || reducedMotion) return;
      if (delayMs <= 4) {
        rafId = requestAnimationFrame(tick);
      } else {
        timerId = window.setTimeout(() => {
          timerId = 0;
          if (isRunning && !document.hidden && hostRenderActive && !props.paused && !reducedMotion) {
            rafId = requestAnimationFrame(tick);
          }
        }, Math.round(delayMs));
      }
    };

    const tick = (ts: number) => {
      rafId = 0;
      if (document.hidden || !hostRenderActive || props.paused || reducedMotion) {
        isRunning = false;
        return;
      }
      const onBattery = props.snap?.power?.onAcPower === false;
      const unfocused = !document.hasFocus();
      const minIntervalMs = isDragging ? 16.0 : unfocused ? 100.0 : onBattery ? 50.0 : 33.0;
      const dt = lastTs ? Math.min(0.08, (ts - lastTs) / 1000) : 0.033;
      lastTs = ts;
      elapsed += dt;
      const t0 = performance.now();
      renderFrame(dt);
      const spentMs = performance.now() - t0;
      scheduleNext(Math.max(0, minIntervalMs - spentMs - 2));
    };

    const requestOneFrame = () => {
      if (document.hidden || !hostRenderActive) return;
      if (!isRunning && !rafId) {
        rafId = requestAnimationFrame(() => {
          rafId = 0;
          if (!document.hidden && hostRenderActive) renderFrame(0.033);
        });
      }
    };
    requestOneFrameFn = requestOneFrame;

    const updateLoopState = () => {
      const shouldRun = !document.hidden && hostRenderActive && !props.paused && !reducedMotion;
      if (shouldRun && !isRunning) {
        isRunning = true;
        lastTs = 0;
        rafId = requestAnimationFrame(tick);
      } else if (!shouldRun) {
        stopLoop();
        if (dirtyFrame && !document.hidden && hostRenderActive) {
          dirtyFrame = false;
          requestOneFrame();
        }
      }
    };
    updateLoopStateFn = updateLoopState;

    /* ---------------- ResizeObserver ---------------- */
    const updateSize = () => {
      const w = Math.max(1, Math.floor(canvas.clientWidth));
      const h = Math.max(1, Math.floor(canvas.clientHeight));
      renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 1.25));
      renderer.setSize(w, h, false);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      dirtyFrame = true;
      if (!isRunning) requestOneFrame();
    };
    updateSize();

    const ro = new ResizeObserver(() => updateSize());
    ro.observe(container);

    /* ---------------- Pointer & Wheel Interaction ---------------- */
    const onPointerDown = (e: PointerEvent) => {
      if (e.button !== 0) return;
      isDragging = true;
      dragStartX = e.clientX;
      dragStartY = e.clientY;
      lastPtrX = e.clientX;
      lastPtrY = e.clientY;
      dragDist = 0;
      canvas.setPointerCapture(e.pointerId);
      setHoverHud(null);
    };

    const onPointerMove = (e: PointerEvent) => {
      const rect = canvas.getBoundingClientRect();
      pointerInside = true;
      pointerClient.x = e.clientX - rect.left;
      pointerClient.y = e.clientY - rect.top;
      pointerNdc.x = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
      pointerNdc.y = -((e.clientY - rect.top) / Math.max(1, rect.height)) * 2 + 1;

      if (isDragging) {
        const dx = e.clientX - lastPtrX;
        const dy = e.clientY - lastPtrY;
        lastPtrX = e.clientX;
        lastPtrY = e.clientY;
        dragDist += Math.hypot(dx, dy);
        camTgt.theta -= dx * 0.0075;
        camTgt.phi = clamp(camTgt.phi - dy * 0.0065, 0.14, 1.38);
        if (!isRunning) requestOneFrame();
      } else if (!isRunning) {
        requestOneFrame();
      }
    };

    const onPointerUp = (e: PointerEvent) => {
      if (!isDragging) return;
      isDragging = false;
      if (canvas.hasPointerCapture(e.pointerId)) canvas.releasePointerCapture(e.pointerId);

      // Click-to-select core tile on the silicon die
      const moved = Math.hypot(e.clientX - dragStartX, e.clientY - dragStartY);
      if (dragDist < 8 && moved < 8 && coreTileInst && activeLayout) {
        const rect = canvas.getBoundingClientRect();
        pointerNdc.x = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
        pointerNdc.y = -((e.clientY - rect.top) / Math.max(1, rect.height)) * 2 + 1;
        raycaster.setFromCamera(pointerNdc, camera);
        const hits = raycaster.intersectObject(coreTileInst, false);
        if (hits.length > 0 && hits[0].instanceId !== undefined) {
          const slot = activeLayout.slots[hits[0].instanceId];
          if (slot) {
            props.onSelectCore?.(slot.info.id);
            if (!isRunning) requestOneFrame();
          }
        }
      }
    };

    const onPointerLeave = () => {
      pointerInside = false;
      hoveredCoreIdx = -1;
      setHoverHud(null);
    };

    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      camTgt.radius = clamp(camTgt.radius + e.deltaY * 0.0055, 4.4, 15.5);
      if (!isRunning) requestOneFrame();
    };

    const onVisibility = () => updateLoopState();
    const onMotionChange = (ev: MediaQueryListEvent) => {
      reducedMotion = ev.matches;
      updateLoopState();
    };
    const unlistenRenderActive = windowControls.onRenderActive((active) => {
      hostRenderActive = active;
      updateLoopState();
    });

    canvas.addEventListener("pointerdown", onPointerDown);
    canvas.addEventListener("pointermove", onPointerMove);
    canvas.addEventListener("pointerup", onPointerUp);
    canvas.addEventListener("pointercancel", onPointerUp);
    canvas.addEventListener("pointerleave", onPointerLeave);
    canvas.addEventListener("wheel", onWheel, { passive: false });
    document.addEventListener("visibilitychange", onVisibility);
    motionMq.addEventListener("change", onMotionChange);

    renderFrame(0.016);
    updateLoopState();

    onCleanup(() => {
      unlistenRenderActive();
      stopLoop();
      ro.disconnect();
      canvas.removeEventListener("pointerdown", onPointerDown);
      canvas.removeEventListener("pointermove", onPointerMove);
      canvas.removeEventListener("pointerup", onPointerUp);
      canvas.removeEventListener("pointercancel", onPointerUp);
      canvas.removeEventListener("pointerleave", onPointerLeave);
      canvas.removeEventListener("wheel", onWheel);
      document.removeEventListener("visibilitychange", onVisibility);
      motionMq.removeEventListener("change", onMotionChange);

      clearDieChildren();
      pcbMat.dispose();
      bezelMat.dispose();
      smdMat.dispose();
      heatmapMat.dispose();
      coreTileMat.dispose();
      busTraceMat.dispose();
      selBracketMat.dispose();

      renderer.dispose();
      renderer.forceContextLoss();

      rebuildDieFn = null;
      syncThemeFn = null;
      applyPresetFn = null;
      requestOneFrameFn = null;
      updateLoopStateFn = null;
    });
  });

  /* ---------------- Reactive Prop Bridges ---------------- */
  createEffect(() => {
    void props.topology;
    rebuildDieFn?.();
    requestOneFrameFn?.();
  });

  createEffect(() => {
    void props.accentHex;
    void props.isDark;
    syncThemeFn?.();
    requestOneFrameFn?.();
  });

  createEffect(() => {
    void props.cameraPreset;
    void props.resetSignal;
    applyPresetFn?.();
    requestOneFrameFn?.();
  });

  createEffect(() => {
    void props.paused;
    void props.autoOrbit;
    updateLoopStateFn?.();
  });

  createEffect(() => {
    void props.snap?.timestampMs;
    dirtyFrame = true;
    if (!props.paused) requestOneFrameFn?.();
  });

  createEffect(() => {
    void props.selectedCoreId;
    dirtyFrame = true;
    requestOneFrameFn?.();
  });

  const hudStyle = createMemo(() => {
    const hud = hoverHud();
    if (!hud || !containerRef) return undefined;
    const w = containerRef.clientWidth || 400;
    const h = containerRef.clientHeight || 300;
    const left = clamp(hud.x + 14, 10, Math.max(10, w - 216));
    const top = clamp(hud.y - 12, 10, Math.max(10, h - 104));
    return { left: `${left}px`, top: `${top}px` };
  });

  return (
    <div
      ref={containerRef}
      role="img"
      aria-label={ariaSummary()}
      class={cx("relative h-full w-full overflow-hidden rounded-[inherit] select-none", props.class)}
    >
      <Show
        when={!webglError()}
        fallback={
          <div class="flex h-full w-full flex-col items-center justify-center p-6 text-center">
            <div class="text-[13px] font-semibold text-[var(--fg)]">3D Silicon Micro-Die Unavailable</div>
            <p class="mt-1 max-w-sm text-[12px] text-[var(--fg-muted)]">
              Hardware WebGL2 context could not be initialized ({webglError()}). The 2D Logical Core Matrix below
              remains fully operational.
            </p>
          </div>
        }
      >
        <canvas
          ref={canvasRef}
          class="block h-full w-full cursor-grab active:cursor-grabbing"
          style={{ "touch-action": "none" }}
        />

        {/* Subtle bottom-left lithography legend */}
        <div class="pointer-events-none absolute bottom-3 left-3 flex flex-wrap items-center gap-1.5">
          <span class="pill text-[11px]">
            <i class="h-1.5 w-1.5 rounded-full" style={{ background: props.accentHex }} />
            P-Core / Primary
          </span>
          <span class="pill text-[11px]">
            <i class="h-1.5 w-1.5 rounded-full bg-[#34D399]" />
            E-Core
          </span>
          <span class="pill text-[11px]">
            <i class="h-1.5 w-1.5 rounded-full bg-[#F59E0B]" />
            Thermal / Fabric
          </span>
          <span class="pill text-[11px]">
            <i class="h-1.5 w-1.5 rounded-full bg-[#94A3B8]" />
            SMT / Parked
          </span>
        </div>

        {/* Paused pill indicator */}
        <Show when={props.paused}>
          <div class="pointer-events-none absolute bottom-3 right-3">
            <span class="pill pill-warn text-[11px]">Micro-Die Paused · 0% GPU</span>
          </div>
        </Show>

        {/* Floating hover HUD tooltip for hovered silicon core tile */}
        <Show when={hoverHud()}>
          {(hud) => (
            <div
              class="pointer-events-none absolute z-20 w-[206px] rounded-xl border border-[var(--border)] px-3 py-2 shadow-lg"
              style={{
                ...hudStyle(),
                background: "var(--chrome)",
                "box-shadow": "var(--rim), var(--shadow)",
              }}
            >
              <div class="truncate text-[12px] font-semibold text-[var(--fg)]">{hud().title}</div>
              <div class="truncate text-[11px] text-[var(--fg-muted)]">{hud().subtitle}</div>
              <div class="mt-1.5 grid grid-cols-3 gap-1.5 border-t border-[var(--border)] pt-1.5">
                <For each={hud().metrics}>
                  {(m) => (
                    <div>
                      <div class="text-[10px] uppercase tracking-wider text-[var(--fg-subtle)]">{m.label}</div>
                      <div
                        class="num text-[11.5px] font-semibold"
                        style={{
                          color:
                            m.tone === "danger"
                              ? "var(--danger)"
                              : m.tone === "warn"
                                ? "var(--warn)"
                                : m.tone === "ok"
                                  ? "var(--ok)"
                                  : "var(--accent-text)",
                        }}
                      >
                        {m.value}
                      </div>
                    </div>
                  )}
                </For>
              </div>
            </div>
          )}
        </Show>
      </Show>
    </div>
  );
}
