/**
 * Quasar v1.0.0 Flagship Command Deck.
 *
 * Dual-mode architecture (shares one persistent WebGL2 SingularityCanvas):
 *  - Standard Mode: Full-viewport Orbital Singularity Cockpit — Gargantua × 5D Bulk
 *    at center, framed by synchronized live orbital sparkline pods (Compute, Memory,
 *    GPU, NVMe, Network, Governor Pulse) and a compact collapsible `?` Legend pill.
 *  - Pro Mode: Full Engineering Bento — Singularity stage + 5 detailed Subsystem
 *    Pulse Cards, synchronized 4-panel uPlot Canvas2D waveforms (`UPlotDeck`), and
 *    the plain-English Governor Activity Ledger with 1-click Undo.
 */
import { For, Show, Suspense, createMemo, createSignal, lazy, onCleanup, onMount } from "solid-js";
import {
  ArrowUpRight,
  Camera,
  Cpu,
  HardDrive,
  HelpCircle,
  MemoryStick,
  Monitor,
  Network,
  Orbit,
  Pause,
  Play,
  RotateCcw,
  ScrollText,
  Sparkles,
  Thermometer,
  Undo2,
  X,
  Zap,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { ViewId } from "../types/arbiter";
import type { SingularityCameraPreset, SingularityMode } from "../components/SingularityCanvas";
import {
  INTENT_LABEL,
  PERSONA_LABEL,
  WORKLOAD_LABEL,
  clamp,
  cx,
  fmtAgo,
  fmtKbS,
  fmtMb,
  fmtMbS,
  fmtMhz,
  fmtPct,
} from "../lib/format";
import { Badge, Button, Card, CardHeader, EmptyState, loadTone } from "../components/ui";
import UPlotDeck from "../components/UPlotDeck";

const SingularityCanvas = lazy(() => import("../components/SingularityCanvas"));

export interface CommandDeckViewProps {
  arb: ArbiterApi;
  onNavigate: (v: ViewId) => void;
  onInspectCore: (coreId: number) => void;
  onInspectProcess: (pid: number) => void;
}

const STAGE_MODES: ReadonlyArray<{ value: SingularityMode; label: string }> = [
  { value: "fusion", label: "Singularity × 5D" },
  { value: "gargantua", label: "Gargantua" },
  { value: "bulk", label: "5D Bulk" },
];

const CAMERA_CYCLE: ReadonlyArray<{ value: SingularityCameraPreset; label: string }> = [
  { value: "horizon", label: "Horizon" },
  { value: "vortex", label: "Vortex" },
  { value: "inside", label: "5D Inside" },
];

const LEGEND_ITEMS: ReadonlyArray<{ dot: string; title: string; detail: string }> = [
  {
    dot: "#f5c26b",
    title: "Accretion Disk",
    detail: "Spin speed, turbulence & heat mirror live CPU load and boost clocks.",
  },
  {
    dot: "var(--accent)",
    title: "Photon Ring",
    detail: "Calm thin rim = low kernel DPC; rapid shimmer = DPC latency spike.",
  },
  {
    dot: "var(--info)",
    title: "Shockwave Ripple",
    detail: "Expands from the core whenever Quasar applies a governor action.",
  },
  {
    dot: "#b79cff",
    title: "5D Bulk Lattice",
    detail: "5 synchronized telemetry axes: CPU · RAM · GPU · NVMe · Network.",
  },
  {
    dot: "#7dd3fc",
    title: "Orbiting Processes",
    detail: "Apps orbit the Singularity (heaviest glow brightest & closest). Exited, trimmed, or restrained apps spiral into the Event Horizon — hover or click any star or Top Orbiter to inspect.",
  },
];

function shortCpuName(raw?: string | null): string {
  if (!raw) return "Detecting CPU";
  return raw
    .replace(/\(R\)|\(TM\)|®|™/gi, "")
    .replace(/\b\d+-Core Processor\b/gi, "")
    .replace(/\bProcessor\b/gi, "")
    .replace(/\bCPU\b/g, "")
    .replace(/\s+/g, " ")
    .trim();
}

function shortGpuName(raw?: string | null): string {
  if (!raw) return "";
  return raw
    .replace(/\(R\)|\(TM\)|®|™/gi, "")
    .replace(/^NVIDIA\s+GeForce\s+/i, "")
    .replace(/^AMD\s+Radeon\s+/i, "")
    .replace(/^Intel\s+/i, "")
    .replace(/\s+/g, " ")
    .trim();
}

function tempColor(tempC: number | null | undefined, warnAt: number, dangerAt: number): string {
  if (tempC == null) return "var(--fg-muted)";
  if (tempC >= dangerAt) return "var(--danger)";
  if (tempC >= warnAt) return "var(--warn)";
  return "var(--ok)";
}

/** Lightweight synchronized SVG sparkline for the Standard Mode orbital telemetry pods. */
function MiniSparkline(props: { values: number[]; max?: number; color: string; id: string }) {
  const geom = createMemo(() => {
    const vals = props.values;
    const w = 188;
    const h = 24;
    if (vals.length < 2) {
      return { line: `M 0 ${h - 2} L ${w} ${h - 2}`, area: `M 0 ${h} L ${w} ${h} Z` };
    }
    let ceil = props.max ?? 0;
    if (ceil <= 0) {
      for (let i = 0; i < vals.length; i++) if (vals[i] > ceil) ceil = vals[i];
      ceil = Math.max(ceil * 1.15, 1);
    }
    const step = w / (vals.length - 1);
    let line = "";
    for (let i = 0; i < vals.length; i++) {
      const x = (i * step).toFixed(1);
      const y = (h - 2 - clamp(vals[i] / ceil, 0, 1) * (h - 4)).toFixed(1);
      line += i === 0 ? `M ${x} ${y}` : ` L ${x} ${y}`;
    }
    return { line, area: `${line} L ${w} ${h} L 0 ${h} Z` };
  });

  return (
    <svg viewBox="0 0 188 24" preserveAspectRatio="none" class="h-6 w-full overflow-visible" aria-hidden="true">
      <defs>
        <linearGradient id={props.id} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0%" stop-color={props.color} stop-opacity="0.34" />
          <stop offset="100%" stop-color={props.color} stop-opacity="0.0" />
        </linearGradient>
      </defs>
      <path d={geom().area} fill={`url(#${props.id})`} />
      <path d={geom().line} fill="none" stroke={props.color} stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round" />
    </svg>
  );
}

export default function CommandDeckView(props: CommandDeckViewProps) {
  const [stageMode, setStageMode] = createSignal<SingularityMode>("fusion");
  const [cameraPreset, setCameraPreset] = createSignal<SingularityCameraPreset>("horizon");
  const [autoOrbit, setAutoOrbit] = createSignal<boolean>(true);
  const [stagePaused, setStagePaused] = createSignal<boolean>(false);
  const [resetSignal, setResetSignal] = createSignal<number>(0);
  const [legendOpen, setLegendOpen] = createSignal<boolean>(false);
  const [highlightedPid, setHighlightedPid] = createSignal<number | null>(null);

  const [relieveBusy, setRelieveBusy] = createSignal(false);
  const [optimizeBusy, setOptimizeBusy] = createSignal(false);
  const [undoBusyId, setUndoBusyId] = createSignal<number | null>(null);

  let legendBtnRef: HTMLButtonElement | undefined;
  let legendPopRef: HTMLDivElement | undefined;

  onMount(() => {
    if (!props.arb.nicAdvanced()) {
      void props.arb.refreshNetwork();
    }
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && legendOpen()) setLegendOpen(false);
    };
    const onDown = (e: PointerEvent) => {
      if (!legendOpen()) return;
      const target = e.target as Node | null;
      if (legendPopRef?.contains(target) || legendBtnRef?.contains(target)) return;
      setLegendOpen(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onDown);
    onCleanup(() => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onDown);
    });
  });

  const isPro = () => props.arb.proMode();
  const snap = () => props.arb.snap();
  const topo = () => props.arb.topology();
  const gpu = () => snap()?.gpu;

  const avgMhz = createMemo(() => {
    const cores = snap()?.cores;
    if (!cores || cores.length === 0) return 0;
    let sum = 0;
    for (let i = 0; i < cores.length; i++) sum += cores[i].currentMhz;
    return Math.round(sum / cores.length);
  });

  const vitality = createMemo(() => snap()?.vitalityScore ?? 100);
  const vitalityColor = createMemo(() => {
    const v = vitality();
    if (v >= 75) return "var(--ok)";
    if (v >= 45) return "var(--warn)";
    return "var(--danger)";
  });

  /* Vitality ring SVG math */
  const vRadius = 15;
  const vCirc = 2 * Math.PI * vRadius;
  const vOffset = createMemo(() => vCirc - (clamp(vitality(), 0, 100) / 100) * vCirc);

  /* Compute radial arc SVG math */
  const cpuPct = createMemo(() => snap()?.totalCpuPct ?? 0);
  const cRadius = 18;
  const cCirc = 2 * Math.PI * cRadius;
  const cOffset = createMemo(() => cCirc - (clamp(cpuPct(), 0, 100) / 100) * cCirc);
  const cpuToneColor = createMemo(() => {
    const t = loadTone(cpuPct());
    return t === "danger" ? "var(--danger)" : t === "warn" ? "var(--warn)" : "var(--accent)";
  });

  /* Memory proportional stacked segments */
  const memSegments = createMemo(() => {
    const m = snap()?.memory;
    if (!m || m.totalMb <= 0) return { activePct: 0, standbyPct: 0, freePct: 100 };
    const activePct = clamp((m.usedMb / m.totalMb) * 100, 0, 100);
    const standbyPct = clamp((m.cachedStandbyMb / m.totalMb) * 100, 0, Math.max(0, 100 - activePct));
    const freePct = Math.max(0, 100 - activePct - standbyPct);
    return { activePct, standbyPct, freePct };
  });

  /* Synchronized 45-sample sparkline series for Standard Orbital Pods */
  const sparkSeries = createMemo(() => {
    const h = props.arb.history();
    const slice = h.length > 45 ? h.slice(h.length - 45) : h;
    return {
      cpu: slice.map((p) => p.cpu),
      gpu: slice.map((p) => p.gpuUtil),
      disk: slice.map((p) => p.diskReadMb + p.diskWriteMb),
      net: slice.map((p) => p.netRxKb + p.netTxKb),
    };
  });

  /* Hardware signature pill string */
  const hardwareSignature = createMemo(() => {
    const parts: string[] = [];
    const cpu = shortCpuName(topo()?.cpuName);
    if (cpu) parts.push(cpu);
    const g = shortGpuName(gpu()?.name);
    if (g) parts.push(g);
    const st = snap()?.storage;
    if (st) {
      const media = st.primaryMediaType?.includes("NVMe")
        ? "NVMe"
        : st.primaryMediaType?.includes("SSD")
          ? "SSD"
          : st.primaryMediaType || "Disk";
      parts.push(st.primaryTempC != null ? `${media} ${st.primaryTempC}°C` : media);
    }
    return parts.join(" · ") || "Discovering Hardware...";
  });

  const activeCameraLabel = createMemo(
    () => CAMERA_CYCLE.find((c) => c.value === cameraPreset())?.label ?? "Horizon",
  );

  const cycleCameraPreset = () => {
    const idx = CAMERA_CYCLE.findIndex((c) => c.value === cameraPreset());
    const next = CAMERA_CYCLE[(idx + 1) % CAMERA_CYCLE.length];
    setCameraPreset(next.value);
  };

  /* Bufferbloat / latency dot color */
  const netGradeColor = createMemo(() => {
    const g = (snap()?.network.bufferbloatGrade ?? "").toUpperCase();
    if (g.startsWith("A") || g === "CRISP") return "var(--ok)";
    if (g === "B" || g === "GOOD") return "var(--info)";
    if (g === "C" || g === "ELEVATED") return "var(--warn)";
    if (g === "D" || g === "F") return "var(--danger)";
    return "var(--fg-subtle)";
  });

  /* Active TCP & DoH summary badges */
  const tcpAlgoLabel = createMemo(() => {
    const p = (props.arb.tcpStack()?.congestionProvider ?? "").toLowerCase();
    if (p.includes("bbr")) return "BBR2";
    if (p.includes("ctcp")) return "CTCP";
    if (p.includes("cubic")) return "CUBIC";
    return null;
  });

  const dohActive = createMemo(() => !!(props.arb.nicAdvanced()?.dohEnabled || props.arb.nicAdvanced()?.dohIpv6Enabled));
  const recentLedger = createMemo(() => props.arb.ledger().slice(0, 6));
  const latestLedger = createMemo(() => props.arb.ledger()[0] ?? null);

  /* Top 3 heaviest live resource consumers (excluding PID 0/4) for instant 1-click inspection */
  const topConsumers = createMemo(() => {
    const procs = snap()?.processes;
    if (!procs || procs.length === 0) return [];
    return procs
      .filter((p) => p.pid > 4 && p.name !== "System Idle Process")
      .slice()
      .sort((a, b) => b.cpuPct * 9 + b.workingSetMb * 0.012 - (a.cpuPct * 9 + a.workingSetMb * 0.012))
      .slice(0, 3);
  });

  const handleRelieveMemory = async () => {
    setRelieveBusy(true);
    try {
      await props.arb.runMemoryReclaim("smartTrimCold");
    } finally {
      setRelieveBusy(false);
    }
  };

  const handleOptimizeStorage = async () => {
    setOptimizeBusy(true);
    try {
      await props.arb.optimizeVolume("C:");
    } finally {
      setOptimizeBusy(false);
    }
  };

  const handleDnsRace = async () => {
    const res = await props.arb.benchmarkDns();
    const best = res.find((r) => r.recommended) ?? res[0];
    if (best) {
      props.arb.pushToast(
        "info",
        `Fastest DNS: ${best.name}`,
        best.medianMs != null
          ? `${best.medianMs.toFixed(1)} ms median (${best.primaryIp}) — open Pro Mode → Network to apply DoH.`
          : `${best.primaryIp}`,
      );
    }
  };

  const handleUndo = async (id: number) => {
    setUndoBusyId(id);
    try {
      await props.arb.undoLedgerEntry(id);
    } finally {
      setUndoBusyId(null);
    }
  };

  const openProView = (v: ViewId) => {
    if (!props.arb.proMode()) props.arb.setProMode(true);
    props.onNavigate(v);
  };

  const gpuVramPct = createMemo(() => {
    const g = gpu();
    if (!g || !g.vramTotalMb || g.vramTotalMb <= 0 || g.vramUsedMb == null) return 0;
    return clamp((g.vramUsedMb / g.vramTotalMb) * 100, 0, 100);
  });

  const nvmeTempPct = createMemo(() => {
    const t = snap()?.storage.primaryTempC;
    if (t == null) return 0;
    return clamp(((t - 20) / 60) * 100, 6, 100);
  });

  return (
    <div class={cx(isPro() ? "space-y-5" : "space-y-3")}>
      {/* Hero Container: Full-Viewport Orbital Cockpit in Standard Mode | 62%/38% Asymmetric Bento in Pro Mode */}
      <section
        class={cx(
          isPro()
            ? "grid grid-cols-1 lg:grid-cols-[minmax(0,1.62fr)_minmax(340px,1fr)] gap-4 items-stretch"
            : "w-full",
        )}
      >
        {/* Persistent Edge-to-Edge Interstellar Singularity × 5D Bulk Stage */}
        <div
          class={cx(
            "obsidian-stage relative overflow-hidden flex flex-col",
            isPro() ? "min-h-[480px] lg:min-h-[540px]" : "h-[calc(100vh-140px)] min-h-[540px]",
          )}
        >
          {/* Full-bleed WebGL2 / GLSL Canvas */}
          <div class="absolute inset-0 h-full w-full">
            <Suspense
              fallback={
                <div class="flex h-full w-full flex-col items-center justify-center gap-3 text-[var(--fg-muted)]">
                  <div class="skeleton h-28 w-28 rounded-full" />
                  <span class="text-[12.5px]">Igniting Quasar Singularity × 5D Bulk Engine...</span>
                </div>
              }
            >
              <SingularityCanvas
                snap={snap()}
                history={props.arb.history()}
                mode={stageMode()}
                cameraPreset={cameraPreset()}
                autoOrbit={autoOrbit()}
                paused={stagePaused()}
                accentHex={props.arb.accentHex()}
                isDark={props.arb.isDark()}
                shockwaveSignal={props.arb.ledger()[0]?.id ?? 0}
                latestLedger={latestLedger()}
                ledger={props.arb.ledger()}
                highlightedPid={highlightedPid()}
                onSelectProcess={props.onInspectProcess}
                resetSignal={resetSignal()}
                class="h-full w-full"
              />
            </Suspense>
          </div>

          {/* HUD Overlay Layer (pointer-events-none preserves center Singularity drag/zoom) */}
          <div class="pointer-events-none relative z-10 flex flex-1 flex-col justify-between p-3.5 sm:p-4">
            {/* Top HUD Row */}
            <div class="flex flex-wrap items-start justify-between gap-2.5">
              {/* Top-Left: System Vitality Pulse Ring + Persona/Intent + Live Mini Ticker */}
              <div class="pointer-events-auto glass-pill-refract flex items-center gap-2.5 pl-1.5 pr-3.5 py-1.5">
                <div class="relative flex h-9 w-9 shrink-0 items-center justify-center" title={`System Vitality ${vitality()}/100`}>
                  <svg width="36" height="36" viewBox="0 0 36 36" aria-hidden="true" class="-rotate-90">
                    <circle
                      cx="18"
                      cy="18"
                      r={vRadius}
                      fill="none"
                      stroke="var(--surface-strong)"
                      stroke-width="3"
                    />
                    <circle
                      cx="18"
                      cy="18"
                      r={vRadius}
                      fill="none"
                      stroke={vitalityColor()}
                      stroke-width="3"
                      stroke-linecap="round"
                      stroke-dasharray={`${vCirc} ${vCirc}`}
                      stroke-dashoffset={vOffset()}
                      style={{ transition: "stroke-dashoffset 0.45s ease-out" }}
                    />
                  </svg>
                  <span class="num absolute text-[11px] font-bold leading-none" style={{ color: vitalityColor() }}>
                    {vitality()}
                  </span>
                </div>

                <div class="min-w-0">
                  <div class="flex items-center gap-1.5">
                    <span class="text-[11.5px] font-semibold text-[var(--fg)] leading-tight">
                      {INTENT_LABEL[snap()?.activeIntentMode ?? "adaptive"] ?? snap()?.activeIntentMode ?? "Adaptive"}
                    </span>
                    <span class="text-[10.5px] text-[var(--fg-subtle)]">
                      · {PERSONA_LABEL[props.arb.config()?.persona ?? "balanced"] ?? "Balanced"}
                    </span>
                  </div>
                  <div class="num flex items-center gap-2 text-[10.5px] text-[var(--fg-muted)] mt-0.5">
                    <span>
                      CPU <strong class="text-[var(--fg)]">{cpuPct().toFixed(0)}%</strong>
                    </span>
                    <span>
                      RAM <strong class="text-[var(--fg)]">{snap()?.memory.loadPct ?? 0}%</strong>
                    </span>
                    <Show when={gpu()?.utilPct != null}>
                      <span>
                        GPU <strong class="text-[var(--fg)]">{gpu()!.utilPct!.toFixed(0)}%</strong>
                      </span>
                    </Show>
                  </div>
                </div>
              </div>

              {/* Top-Right: Stage Mode Pill + Camera / Orbit / Reset / Pause + Collapsible ? Legend Pill */}
              <div class="pointer-events-auto relative flex flex-wrap items-center gap-1.5">
                <div
                  role="radiogroup"
                  aria-label="Singularity stage mode"
                  class="glass-pill-refract inline-flex items-center p-1 gap-0.5"
                >
                  <For each={STAGE_MODES}>
                    {(m) => {
                      const active = () => stageMode() === m.value;
                      return (
                        <button
                          type="button"
                          role="radio"
                          aria-checked={active()}
                          onClick={() => setStageMode(m.value)}
                          class={cx(
                            "rounded-full px-2.5 py-1 text-[11px] font-semibold transition-colors cursor-pointer whitespace-nowrap",
                            active()
                              ? "bg-[var(--accent-soft-strong)] text-[var(--accent-text)] shadow-[inset_0_0_0_1px_rgb(var(--accent-rgb)/0.4)]"
                              : "text-[var(--fg-muted)] hover:text-[var(--fg)] hover:bg-[var(--surface-2-hover)]",
                          )}
                        >
                          {m.label}
                        </button>
                      );
                    }}
                  </For>
                </div>

                <div class="glass-pill-refract inline-flex items-center p-1 gap-0.5">
                  <button
                    type="button"
                    onClick={cycleCameraPreset}
                    title={`Camera angle: ${activeCameraLabel()} — click to cycle (Horizon / Vortex / 5D Inside)`}
                    class="inline-flex items-center gap-1 rounded-full px-2 py-1 text-[11px] font-medium text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)] transition-colors cursor-pointer"
                  >
                    <Camera size={12} />
                    <span class="hidden xl:inline">{activeCameraLabel()}</span>
                  </button>

                  <button
                    type="button"
                    aria-pressed={autoOrbit()}
                    aria-label="Toggle auto-orbit"
                    title={autoOrbit() ? "Auto-Orbit On — click to pause orbit" : "Auto-Orbit Off — click to orbit"}
                    onClick={() => setAutoOrbit((v) => !v)}
                    class={cx(
                      "inline-flex h-6 w-6 items-center justify-center rounded-full transition-colors cursor-pointer",
                      autoOrbit()
                        ? "bg-[var(--accent-soft-strong)] text-[var(--accent-text)]"
                        : "text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)]",
                    )}
                  >
                    <Orbit size={12} />
                  </button>

                  <button
                    type="button"
                    aria-label="Reset camera"
                    title="Reset camera angle"
                    onClick={() => setResetSignal((n) => n + 1)}
                    class="inline-flex h-6 w-6 items-center justify-center rounded-full text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)] transition-colors cursor-pointer"
                  >
                    <RotateCcw size={12} />
                  </button>

                  <button
                    type="button"
                    aria-pressed={stagePaused()}
                    aria-label={stagePaused() ? "Resume animation" : "Pause animation"}
                    title={stagePaused() ? "Resume WebGL stage" : "Pause WebGL stage (0% GPU)"}
                    onClick={() => setStagePaused((v) => !v)}
                    class={cx(
                      "inline-flex h-6 w-6 items-center justify-center rounded-full transition-colors cursor-pointer",
                      stagePaused()
                        ? "bg-[var(--warn-soft)] text-[var(--warn)]"
                        : "text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)]",
                    )}
                  >
                    <Show when={stagePaused()} fallback={<Pause size={12} />}>
                      <Play size={12} />
                    </Show>
                  </button>
                </div>

                {/* Standalone High-Visibility Collapsible Legend Pill */}
                <button
                  ref={legendBtnRef}
                  type="button"
                  aria-expanded={legendOpen()}
                  aria-label="How to read the Singularity visualizer"
                  title="How to read Singularity × 5D Bulk"
                  onClick={() => setLegendOpen((v) => !v)}
                  class={cx(
                    "glass-pill-refract inline-flex items-center gap-1.5 px-3.5 py-1.5 text-[12px] font-semibold transition-colors cursor-pointer whitespace-nowrap",
                    legendOpen()
                      ? "!border-[var(--accent)] !bg-[var(--accent-soft-strong)] text-[var(--accent-text)]"
                      : "!border-[rgb(var(--accent-rgb)/0.38)] text-[var(--fg)] hover:!border-[var(--accent)]",
                  )}
                >
                  <HelpCircle size={14} class="text-[var(--accent-text)]" />
                  <span>Legend</span>
                </button>

                {/* Collapsible Singularity Legend Popover */}
                <Show when={legendOpen()}>
                  <div
                    ref={legendPopRef}
                    role="dialog"
                    aria-label="How to read Singularity × 5D Bulk"
                    class="popover right-0 top-11 z-50 w-[340px] max-w-[90vw] p-4 space-y-3"
                  >
                    <div class="flex items-center justify-between gap-2">
                      <span class="text-[11.5px] font-bold uppercase tracking-wider text-[var(--accent-text)]">
                        Reading the Singularity
                      </span>
                      <button
                        type="button"
                        aria-label="Close legend"
                        onClick={() => setLegendOpen(false)}
                        class="inline-flex h-6 w-6 items-center justify-center rounded-full text-[var(--fg-subtle)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)] cursor-pointer"
                      >
                        <X size={13} />
                      </button>
                    </div>
                    <ul class="space-y-2.5 m-0 p-0 list-none">
                      <For each={LEGEND_ITEMS}>
                        {(item) => (
                          <li class="flex items-start gap-2.5 text-[12.5px] leading-snug">
                            <span
                              class="mt-1.5 h-2.5 w-2.5 shrink-0 rounded-full"
                              style={{ background: item.dot, "box-shadow": `0 0 8px ${item.dot}` }}
                              aria-hidden="true"
                            />
                            <div>
                              <span class="font-semibold text-[var(--fg)]">{item.title}: </span>
                              <span class="text-[var(--fg-muted)]">{item.detail}</span>
                            </div>
                          </li>
                        )}
                      </For>
                    </ul>
                  </div>
                </Show>
              </div>
            </div>

            {/* Standard Mode Middle Layer: Synchronized Orbital Telemetry Pods Framing Left & Right */}
            <Show when={!isPro()}>
              <div class="my-auto hidden md:flex items-center justify-between gap-4 py-2">
                {/* Left Orbital Wing: Compute · Memory · GPU */}
                <div class="pointer-events-auto flex w-[236px] flex-col gap-2.5">
                  {/* Orbital Pod 1: Compute */}
                  <button
                    type="button"
                    onClick={() => props.onNavigate("lab")}
                    title="Inspect architectural CPU Micro-Die"
                    class="glass-pill-refract !rounded-2xl w-full p-3 text-left transition-transform hover:-translate-y-0.5 hover:border-[var(--accent)] cursor-pointer space-y-1.5"
                  >
                    <div class="flex items-center justify-between gap-2">
                      <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)]">
                        <Cpu size={12} class="text-[var(--accent-text)]" />
                        Compute
                      </span>
                      <span class="num text-[10.5px] text-[var(--accent-text)]">{fmtMhz(avgMhz())}</span>
                    </div>
                    <div class="flex items-baseline justify-between gap-2">
                      <span class="num text-[18px] font-bold leading-none text-[var(--fg)]">{fmtPct(cpuPct(), 1)}</span>
                      <span class="inline-flex items-center gap-1 num text-[10.5px] text-[var(--fg-muted)]">
                        <i
                          class="inline-block h-1.5 w-1.5 rounded-full"
                          style={{
                            background: snap()?.dpcAlert
                              ? "var(--danger)"
                              : (snap()?.totalDpcPct ?? 0) >= 2
                                ? "var(--warn)"
                                : "var(--ok)",
                          }}
                        />
                        DPC {fmtPct(snap()?.totalDpcPct ?? 0, 1)}
                      </span>
                    </div>
                    <MiniSparkline id="orb-cpu" values={sparkSeries().cpu} max={100} color={cpuToneColor()} />
                  </button>

                  {/* Orbital Pod 2: Memory */}
                  <div class="glass-pill-refract !rounded-2xl p-3 space-y-2">
                    <div class="flex items-center justify-between gap-2">
                      <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)]">
                        <MemoryStick size={12} style={{ color: props.arb.isDark() ? "#b79cff" : "#6d28d9" }} />
                        Memory
                      </span>
                      <button
                        type="button"
                        disabled={relieveBusy()}
                        onClick={() => void handleRelieveMemory()}
                        class="inline-flex items-center gap-1 rounded-full bg-[var(--accent-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--accent-text)] hover:bg-[var(--accent-soft-strong)] transition-colors cursor-pointer disabled:opacity-50"
                        title="Safely relieve cold background memory"
                      >
                        <Sparkles size={10} />
                        <span>{relieveBusy() ? "…" : "Relieve"}</span>
                      </button>
                    </div>
                    <div class="flex items-baseline justify-between gap-2">
                      <span class="num text-[18px] font-bold leading-none text-[var(--fg)]">
                        {snap()?.memory.loadPct ?? 0}%
                      </span>
                      <span class="num text-[10.5px] text-[var(--fg-muted)]">
                        {snap() ? `${fmtMb(snap()!.memory.availableMb)} free` : "--"}
                      </span>
                    </div>
                    <div class="flex h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-2-hover)] gap-[2px]">
                      <div
                        class="h-full rounded-l-full transition-all duration-500"
                        style={{
                          width: `${memSegments().activePct}%`,
                          background: props.arb.isDark() ? "#b79cff" : "#6d28d9",
                        }}
                      />
                      <div
                        class="h-full transition-all duration-500"
                        style={{ width: `${memSegments().standbyPct}%`, background: "var(--info)" }}
                      />
                    </div>
                  </div>

                  {/* Orbital Pod 3: GPU & Thermals */}
                  <div class="glass-pill-refract !rounded-2xl p-3 space-y-1.5">
                    <div class="flex items-center justify-between gap-2 min-w-0">
                      <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)] truncate">
                        <Monitor size={12} style={{ color: props.arb.isDark() ? "#f472b6" : "#be185d" }} />
                        <span class="truncate">{shortGpuName(gpu()?.name) || "GPU"}</span>
                      </span>
                      <Show when={gpu()?.tempC != null}>
                        <span
                          class="num text-[10.5px] font-semibold shrink-0"
                          style={{ color: tempColor(gpu()?.tempC, 68, 82) }}
                        >
                          {gpu()!.tempC}°C
                        </span>
                      </Show>
                    </div>
                    <div class="flex items-baseline justify-between gap-2">
                      <span class="num text-[18px] font-bold leading-none text-[var(--fg)]">
                        {gpu()?.utilPct != null ? fmtPct(gpu()!.utilPct!, 0) : "DXGI"}
                      </span>
                      <span class="num text-[10.5px] text-[var(--fg-muted)]">
                        {gpu()?.vramUsedMb != null && gpu()?.vramTotalMb != null
                          ? `${fmtMb(gpu()!.vramUsedMb!)} / ${fmtMb(gpu()!.vramTotalMb!)}`
                          : gpu()?.powerW != null
                            ? `${gpu()!.powerW!.toFixed(0)}W`
                            : "--"}
                      </span>
                    </div>
                    <MiniSparkline
                      id="orb-gpu"
                      values={sparkSeries().gpu}
                      max={100}
                      color={props.arb.isDark() ? "#f472b6" : "#be185d"}
                    />
                  </div>
                </div>

                {/* Right Orbital Wing: Storage · Network · Governor Pulse */}
                <div class="pointer-events-auto flex w-[236px] flex-col gap-2.5">
                  {/* Orbital Pod 4: Storage & NVMe */}
                  <div class="glass-pill-refract !rounded-2xl p-3 space-y-1.5">
                    <div class="flex items-center justify-between gap-2">
                      <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)]">
                        <HardDrive size={12} class="text-[var(--ok)]" />
                        NVMe Storage
                      </span>
                      <button
                        type="button"
                        disabled={optimizeBusy()}
                        onClick={() => void handleOptimizeStorage()}
                        class="inline-flex items-center gap-1 rounded-full bg-[var(--ok-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--ok)] hover:opacity-90 transition-opacity cursor-pointer disabled:opacity-50"
                        title="Run safe TRIM optimization on C:"
                      >
                        <span>{optimizeBusy() ? "…" : snap()?.storage.primaryMediaType === "HDD" ? "Optimize" : "ReTrim"}</span>
                      </button>
                    </div>
                    <div class="flex items-baseline justify-between gap-2">
                      <span
                        class="num text-[18px] font-bold leading-none"
                        style={{ color: tempColor(snap()?.storage.primaryTempC, 52, 68) }}
                      >
                        {snap()?.storage.primaryTempC != null ? `${snap()!.storage.primaryTempC}°C` : "SMART"}
                      </span>
                      <span class="num text-[10.5px] text-[var(--fg-muted)]">
                        {fmtMbS((snap()?.storage.readMbS ?? 0) + (snap()?.storage.writeMbS ?? 0))}
                      </span>
                    </div>
                    <MiniSparkline id="orb-disk" values={sparkSeries().disk} color="var(--ok)" />
                  </div>

                  {/* Orbital Pod 5: Network & Latency */}
                  <div class="glass-pill-refract !rounded-2xl p-3 space-y-1.5">
                    <div class="flex items-center justify-between gap-2">
                      <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)]">
                        <Network size={12} class="text-[var(--info)]" />
                        Network
                        <Show when={dohActive()}>
                          <span class="rounded-full bg-[var(--ok-soft)] px-1.5 py-0.2 text-[9.5px] font-semibold text-[var(--ok)]">
                            DoH
                          </span>
                        </Show>
                      </span>
                      <button
                        type="button"
                        disabled={props.arb.dnsBusy()}
                        onClick={() => void handleDnsRace()}
                        class="inline-flex items-center gap-1 rounded-full bg-[var(--info-soft)] px-2 py-0.5 text-[10.5px] font-semibold text-[var(--info)] hover:opacity-90 transition-opacity cursor-pointer disabled:opacity-50"
                        title="Benchmark fastest encrypted DNS resolver"
                      >
                        <Zap size={10} />
                        <span>{props.arb.dnsBusy() ? "…" : "Race"}</span>
                      </button>
                    </div>
                    <div class="flex items-baseline justify-between gap-2">
                      <span class="num text-[18px] font-bold leading-none text-[var(--fg)]">
                        {snap()?.network.pingMs != null ? `${snap()!.network.pingMs!.toFixed(0)} ms` : "-- ms"}
                      </span>
                      <span class="inline-flex items-center gap-1 num text-[10.5px]" style={{ color: netGradeColor() }}>
                        <i class="inline-block h-1.5 w-1.5 rounded-full" style={{ background: netGradeColor() }} />
                        {tcpAlgoLabel() ?? snap()?.network.bufferbloatGrade ?? "Live"}
                      </span>
                    </div>
                    <MiniSparkline id="orb-net" values={sparkSeries().net} color="var(--info)" />
                  </div>

                  {/* Orbital Pod 6: Live Governor Pulse (synced to Shockwave) */}
                  <div class="glass-pill-refract !rounded-2xl p-3 space-y-1.5">
                    <div class="flex items-center justify-between gap-2">
                      <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)]">
                        <ScrollText size={12} class="text-[var(--accent-text)]" />
                        Governor Pulse
                      </span>
                      <button
                        type="button"
                        onClick={() => openProView("deck")}
                        class="inline-flex items-center gap-0.5 text-[10.5px] font-semibold text-[var(--accent-text)] hover:underline cursor-pointer"
                        title="Switch to Pro Mode for full waveforms & Decision Ledger"
                      >
                        <span>Pro Details</span>
                        <ArrowUpRight size={10} />
                      </button>
                    </div>
                    <Show
                      when={latestLedger()}
                      fallback={
                        <div class="text-[11px] text-[var(--fg-muted)] leading-snug">
                          Cruising smoothly — shockwaves pulse here on intervention.
                        </div>
                      }
                    >
                      {(entry) => (
                        <div class="flex items-center justify-between gap-2">
                          <div class="min-w-0">
                            <div class="text-[11.5px] font-semibold text-[var(--fg)] truncate">{entry().action}</div>
                            <div class="num text-[10px] text-[var(--fg-subtle)] truncate">
                              {entry().targetName} · {fmtAgo(entry().timestampMs)}
                            </div>
                          </div>
                          <Show when={entry().undoable}>
                            <button
                              type="button"
                              disabled={undoBusyId() === entry().id}
                              onClick={() => void handleUndo(entry().id)}
                              class="inline-flex shrink-0 items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface-2)] px-2 py-0.5 text-[10px] font-medium text-[var(--fg)] hover:border-[var(--accent)] cursor-pointer"
                            >
                              <Undo2 size={10} />
                              <span>Undo</span>
                            </button>
                          </Show>
                        </div>
                      )}
                    </Show>
                  </div>
                </div>
              </div>
            </Show>

            {/* Bottom HUD Row: Hardware Signature · Top Resource Orbiters (1-Click Inspect) · Foreground & Status */}
            <div class="flex flex-wrap items-end justify-between gap-2">
              {/* Bottom-Left: Live Hardware Signature Pill */}
              <div
                class="pointer-events-auto glass-pill-refract flex items-center gap-2 px-3 py-1.5 max-w-full sm:max-w-[36%]"
                title={hardwareSignature()}
              >
                <Cpu size={12} class="text-[var(--accent-text)] shrink-0" />
                <span class="num text-[11px] font-medium text-[var(--fg)] truncate">{hardwareSignature()}</span>
              </div>

              {/* Bottom-Center: Top 3 Heaviest Resource Consumers — hover flares orbit star, click inspects directly */}
              <Show when={topConsumers().length > 0}>
                <div
                  class="pointer-events-auto glass-pill-refract hidden lg:inline-flex items-center gap-1 p-1"
                  aria-label="Top resource consumers"
                >
                  <span class="px-2 text-[10px] font-semibold uppercase tracking-wider text-[var(--fg-subtle)]">
                    Top Load
                  </span>
                  <For each={topConsumers()}>
                    {(proc) => {
                      const dotColor = () =>
                        proc.restrainedByProbalance || proc.cpuCapPct != null
                          ? "#ff9f43"
                          : proc.isForeground
                            ? "#fff3d6"
                            : proc.ecoQos
                              ? "#34d399"
                              : "var(--accent)";
                      return (
                        <button
                          type="button"
                          onPointerEnter={() => setHighlightedPid(proc.pid)}
                          onPointerLeave={() => setHighlightedPid(null)}
                          onClick={() => props.onInspectProcess(proc.pid)}
                          title={`${proc.name} (PID ${proc.pid}) — CPU ${fmtPct(proc.cpuPct, 1)}, RAM ${fmtMb(proc.workingSetMb)} — click to control`}
                          class={cx(
                            "inline-flex items-center gap-1.5 rounded-full px-2.5 py-1 text-[11px] transition-colors cursor-pointer whitespace-nowrap",
                            highlightedPid() === proc.pid
                              ? "bg-[var(--accent-soft-strong)] text-[var(--fg)]"
                              : "text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)]",
                          )}
                        >
                          <span
                            class="h-1.5 w-1.5 rounded-full shrink-0"
                            style={{ background: dotColor(), "box-shadow": `0 0 6px ${dotColor()}` }}
                            aria-hidden="true"
                          />
                          <span class="font-medium text-[var(--fg)] max-w-[92px] truncate">{proc.name}</span>
                          <span class="num text-[10.5px] text-[var(--accent-text)]">{proc.cpuPct.toFixed(0)}%</span>
                          <span class="num text-[10px] text-[var(--fg-subtle)]">{fmtMb(proc.workingSetMb, 0)}</span>
                        </button>
                      );
                    }}
                  </For>
                </div>
              </Show>

              {/* Bottom-Right: Active Foreground App Pill (Click to Inspect) + Live Governor Status Dot */}
              <div class="pointer-events-auto flex items-center gap-1.5">
                <Show when={snap()?.foregroundName && (snap()?.foregroundPid ?? 0) > 0}>
                  <button
                    type="button"
                    onClick={() => props.onInspectProcess(snap()!.foregroundPid)}
                    title={`Inspect active foreground process (${snap()!.foregroundName}, PID ${snap()!.foregroundPid})`}
                    class="glass-pill-refract inline-flex items-center gap-1.5 px-3 py-1.5 text-[11px] font-medium text-[var(--fg)] hover:border-[var(--accent)] transition-colors cursor-pointer"
                  >
                    <span class="truncate max-w-[132px]">{snap()!.foregroundName}</span>
                    <ArrowUpRight size={11} class="text-[var(--accent-text)] shrink-0" />
                  </button>
                </Show>

                <div
                  class="glass-pill-refract inline-flex items-center gap-2 px-3 py-1.5 text-[11px] font-medium text-[var(--fg-muted)]"
                  title="Live Governor status"
                >
                  <span class="live-dot shrink-0" />
                  <span>
                    {WORKLOAD_LABEL[snap()?.detectedWorkload ?? "Interactive"] ??
                      snap()?.detectedWorkload ??
                      "Interactive"}
                  </span>
                </div>
              </div>
            </div>
          </div>
        </div>

        {/* Pro Mode Only — Right (~38%): Sculpted Obsidian Subsystem Stack (5 Detailed Cards) */}
        <Show when={isPro()}>
          <div class="flex flex-col justify-between gap-2.5">
            {/* 1. Compute Card — Radial SVG Load Arc + CPU % + Avg GHz + DPC Dot */}
            <Card padding="none" lift class="px-3.5 py-3">
              <div class="flex items-center justify-between gap-3">
                <div class="flex items-center gap-3 min-w-0">
                  <div class="relative flex h-11 w-11 shrink-0 items-center justify-center">
                    <svg width="44" height="44" viewBox="0 0 44 44" aria-hidden="true" class="-rotate-90">
                      <circle
                        cx="22"
                        cy="22"
                        r={cRadius}
                        fill="none"
                        stroke="var(--surface-2-hover)"
                        stroke-width="3.5"
                      />
                      <circle
                        cx="22"
                        cy="22"
                        r={cRadius}
                        fill="none"
                        stroke={cpuToneColor()}
                        stroke-width="3.5"
                        stroke-linecap="round"
                        stroke-dasharray={`${cCirc} ${cCirc}`}
                        stroke-dashoffset={cOffset()}
                        style={{ transition: "stroke-dashoffset 0.45s cubic-bezier(0.2, 0.8, 0.2, 1)" }}
                      />
                    </svg>
                    <Cpu size={14} class="absolute text-[var(--accent-text)]" />
                  </div>

                  <div class="min-w-0">
                    <div class="flex items-center gap-2">
                      <span class="text-[12px] font-semibold text-[var(--fg-muted)]">Compute</span>
                      <span class="num text-[11px] text-[var(--accent-text)] font-medium">{fmtMhz(avgMhz())}</span>
                    </div>
                    <div class="mt-0.5 flex items-baseline gap-2.5">
                      <span class="num text-[21px] font-bold tracking-tight leading-none text-[var(--fg)]">
                        {fmtPct(cpuPct(), 1)}
                      </span>
                      <span class="inline-flex items-center gap-1.5 num text-[11px] text-[var(--fg-muted)]">
                        <span
                          class="inline-block h-1.5 w-1.5 rounded-full"
                          style={{
                            background: snap()?.dpcAlert
                              ? "var(--danger)"
                              : (snap()?.totalDpcPct ?? 0) >= 2
                                ? "var(--warn)"
                                : "var(--ok)",
                          }}
                        />
                        DPC {fmtPct(snap()?.totalDpcPct ?? 0, 1)}
                      </span>
                    </div>
                  </div>
                </div>

                <Button
                  size="sm"
                  onClick={() => props.onNavigate("lab")}
                  title="Open Architectural CPU Micro-Die View"
                  class="shrink-0"
                >
                  <span>Micro-Die</span>
                  <ArrowUpRight size={12} />
                </Button>
              </div>
            </Card>

            {/* 2. Memory Card — Proportional Stacked Segment Bar + 1-click Relieve */}
            <Card padding="none" lift class="px-3.5 py-3 space-y-2">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2 min-w-0">
                  <span
                    class="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg"
                    style={{
                      background: props.arb.isDark() ? "rgba(183, 156, 255, 0.16)" : "rgba(109, 40, 217, 0.12)",
                      color: props.arb.isDark() ? "#b79cff" : "#6d28d9",
                    }}
                  >
                    <MemoryStick size={13} />
                  </span>
                  <span class="text-[12px] font-semibold text-[var(--fg-muted)]">Memory</span>
                  <span class="num text-[18px] font-bold leading-none text-[var(--fg)]">
                    {snap()?.memory.loadPct ?? 0}%
                  </span>
                  <span class="num text-[11px] text-[var(--fg-subtle)] truncate">
                    {snap() ? `${fmtMb(snap()!.memory.availableMb)} free` : "--"}
                  </span>
                </div>

                <Button
                  size="sm"
                  variant="primary"
                  loading={relieveBusy()}
                  onClick={() => void handleRelieveMemory()}
                  title="Safely trim cold background working sets"
                  class="shrink-0 h-7 px-2.5 text-[11.5px]"
                >
                  <Sparkles size={12} />
                  <span>Relieve</span>
                </Button>
              </div>

              <div
                class="flex h-2 w-full overflow-hidden rounded-full bg-[var(--surface-2-hover)] gap-[2px]"
                role="img"
                aria-label={`Memory composition: ${memSegments().activePct.toFixed(0)}% Active, ${memSegments().standbyPct.toFixed(0)}% Standby, ${memSegments().freePct.toFixed(0)}% Free`}
              >
                <div
                  class="h-full rounded-l-full transition-all duration-500"
                  style={{
                    width: `${memSegments().activePct}%`,
                    background: props.arb.isDark() ? "#b79cff" : "#6d28d9",
                  }}
                />
                <div
                  class="h-full transition-all duration-500"
                  style={{
                    width: `${memSegments().standbyPct}%`,
                    background: "var(--info)",
                  }}
                />
              </div>

              <div class="flex items-center justify-between gap-2 text-[10.5px] text-[var(--fg-muted)] num">
                <span class="inline-flex items-center gap-1">
                  <i
                    class="inline-block h-1.5 w-1.5 rounded-full"
                    style={{ background: props.arb.isDark() ? "#b79cff" : "#6d28d9" }}
                  />
                  Active {snap() ? fmtMb(snap()!.memory.usedMb) : "--"}
                </span>
                <span class="inline-flex items-center gap-1">
                  <i class="inline-block h-1.5 w-1.5 rounded-full bg-[var(--info)]" />
                  Standby {snap() ? fmtMb(snap()!.memory.cachedStandbyMb) : "--"}
                </span>
                <span class="inline-flex items-center gap-1">
                  <i class="inline-block h-1.5 w-1.5 rounded-full bg-[var(--surface-strong)]" />
                  Free {snap() ? fmtMb(snap()!.memory.freeZeroMb) : "--"}
                </span>
              </div>
            </Card>

            {/* 3. GPU & Thermals Card */}
            <Card padding="none" lift class="px-3.5 py-3 space-y-2">
              <div class="flex items-center justify-between gap-2 min-w-0">
                <div class="flex items-center gap-2 min-w-0">
                  <span
                    class="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg"
                    style={{
                      background: props.arb.isDark() ? "rgba(244, 114, 182, 0.15)" : "rgba(190, 24, 93, 0.11)",
                      color: props.arb.isDark() ? "#f472b6" : "#be185d",
                    }}
                  >
                    <Monitor size={13} />
                  </span>
                  <span
                    class="text-[12px] font-semibold text-[var(--fg)] truncate"
                    title={gpu()?.name ?? "Graphics Adapter"}
                  >
                    {shortGpuName(gpu()?.name) || "GPU & Thermals"}
                  </span>
                </div>

                <div class="flex items-center gap-1.5 shrink-0">
                  <Show
                    when={gpu()?.tempC != null}
                    fallback={
                      <Badge tone="neutral" class="text-[10.5px] py-0.5 px-2">
                        DXGI
                      </Badge>
                    }
                  >
                    <span
                      class="num inline-flex items-center gap-1 text-[11.5px] font-semibold"
                      style={{ color: tempColor(gpu()?.tempC, 68, 82) }}
                    >
                      <Thermometer size={12} />
                      {gpu()!.tempC}°C
                    </span>
                  </Show>
                </div>
              </div>

              <div class="flex items-center justify-between gap-3">
                <div class="flex items-baseline gap-2 shrink-0">
                  <span class="num text-[19px] font-bold leading-none text-[var(--fg)]">
                    {gpu()?.utilPct != null ? fmtPct(gpu()!.utilPct!, 0) : "DXGI"}
                  </span>
                  <Show when={gpu()?.powerW != null}>
                    <span class="num text-[11px] text-[var(--fg-muted)]">{gpu()!.powerW!.toFixed(0)}W</span>
                  </Show>
                  <Show when={gpu()?.clockMhz != null}>
                    <span class="num text-[11px] text-[var(--fg-subtle)]">{fmtMhz(gpu()!.clockMhz!)}</span>
                  </Show>
                </div>

                <div class="flex-1 max-w-[155px] space-y-1">
                  <div class="flex items-center justify-between text-[10px] num text-[var(--fg-subtle)]">
                    <span>VRAM</span>
                    <span>
                      {gpu()?.vramUsedMb != null && gpu()?.vramTotalMb != null
                        ? `${fmtMb(gpu()!.vramUsedMb!)} / ${fmtMb(gpu()!.vramTotalMb!)}`
                        : gpu()?.vramTotalMb != null
                          ? fmtMb(gpu()!.vramTotalMb!)
                          : "--"}
                    </span>
                  </div>
                  <div class="h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-2-hover)]">
                    <div
                      class="h-full rounded-full transition-all duration-500"
                      style={{
                        width: `${gpuVramPct()}%`,
                        background: props.arb.isDark() ? "#f472b6" : "#be185d",
                      }}
                    />
                  </div>
                </div>
              </div>
            </Card>

            {/* 4. Storage & NVMe Card */}
            <Card padding="none" lift class="px-3.5 py-3 space-y-2">
              <div class="flex items-center justify-between gap-2 min-w-0">
                <div class="flex items-center gap-2 min-w-0">
                  <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg bg-[var(--ok-soft)] text-[var(--ok)]">
                    <HardDrive size={13} />
                  </span>
                  <span
                    class="text-[12px] font-semibold text-[var(--fg)] truncate"
                    title={snap()?.storage.primaryDriveName || "Primary System Drive"}
                  >
                    {snap()?.storage.primaryDriveName || "Primary System Drive"}
                  </span>
                </div>

                <Button
                  size="sm"
                  loading={optimizeBusy()}
                  onClick={() => void handleOptimizeStorage()}
                  class="shrink-0 h-7 px-2.5 text-[11.5px]"
                >
                  <span>{snap()?.storage.primaryMediaType === "HDD" ? "Optimize" : "ReTrim"}</span>
                </Button>
              </div>

              <div class="flex items-center gap-2.5">
                <span
                  class="num inline-flex items-center gap-1 text-[11.5px] font-semibold shrink-0"
                  style={{ color: tempColor(snap()?.storage.primaryTempC, 52, 68) }}
                >
                  <Thermometer size={12} />
                  {snap()?.storage.primaryTempC != null ? `${snap()!.storage.primaryTempC}°C` : "--°C"}
                </span>
                <div class="h-1.5 flex-1 overflow-hidden rounded-full bg-[var(--surface-2-hover)]">
                  <div
                    class="h-full rounded-full transition-all duration-500"
                    style={{
                      width: `${nvmeTempPct()}%`,
                      background: tempColor(snap()?.storage.primaryTempC, 52, 68),
                    }}
                  />
                </div>
                <span class="num text-[11px] text-[var(--fg-muted)] shrink-0">
                  {snap()?.storage.primaryWearPct != null ? `Wear ${snap()!.storage.primaryWearPct}%` : "SMART OK"}
                </span>
              </div>

              <div class="flex items-center justify-between text-[11px] num">
                <span class="text-[var(--fg-muted)]">
                  R <strong class="text-[var(--ok)]">{fmtMbS(snap()?.storage.readMbS ?? 0)}</strong>
                </span>
                <span class="text-[var(--fg-muted)]">
                  W <strong class="text-[var(--warn)]">{fmtMbS(snap()?.storage.writeMbS ?? 0)}</strong>
                </span>
                <span class={snap()?.storage.trimEnabled ? "text-[var(--ok)]" : "text-[var(--warn)]"}>
                  TRIM {snap()?.storage.trimEnabled ? "Active" : "Off"}
                </span>
              </div>
            </Card>

            {/* 5. Network & Latency Card */}
            <Card padding="none" lift class="px-3.5 py-3 space-y-2">
              <div class="flex items-center justify-between gap-2">
                <div class="flex items-center gap-2 min-w-0">
                  <span class="flex h-6 w-6 shrink-0 items-center justify-center rounded-lg bg-[var(--info-soft)] text-[var(--info)]">
                    <Network size={13} />
                  </span>
                  <span class="text-[12px] font-semibold text-[var(--fg-muted)]">Network</span>
                  <Show when={tcpAlgoLabel()}>
                    {(algo) => (
                      <Badge tone={algo() === "BBR2" ? "accent" : "neutral"} class="text-[10px] px-1.5 py-0.5">
                        {algo()}
                      </Badge>
                    )}
                  </Show>
                  <Show when={dohActive()}>
                    <Badge tone="ok" class="text-[10px] px-1.5 py-0.5">
                      DoH
                    </Badge>
                  </Show>
                </div>

                <Button
                  size="sm"
                  loading={props.arb.dnsBusy()}
                  onClick={() => void handleDnsRace()}
                  class="shrink-0 h-7 px-2.5 text-[11.5px]"
                >
                  <Zap size={12} />
                  <span>DNS Race</span>
                </Button>
              </div>

              <div class="flex items-baseline justify-between gap-2">
                <div class="flex items-center gap-2">
                  <span class="num text-[18px] font-bold leading-none text-[var(--fg)]">
                    {snap()?.network.pingMs != null ? `${snap()!.network.pingMs!.toFixed(0)} ms` : "-- ms"}
                  </span>
                  <span class="num text-[11px] text-[var(--fg-muted)]">
                    ±{snap()?.network.jitterMs != null ? `${snap()!.network.jitterMs!.toFixed(1)}ms` : "--"}
                  </span>
                  <span class="inline-flex items-center gap-1 text-[11px] font-semibold" style={{ color: netGradeColor() }}>
                    <i class="inline-block h-1.5 w-1.5 rounded-full" style={{ background: netGradeColor() }} />
                    {snap()?.network.bufferbloatGrade || "--"}
                  </span>
                </div>

                <div class="num flex items-center gap-2 text-[11px] text-[var(--fg-muted)]">
                  <span class="text-[var(--info)]">↓{fmtKbS(snap()?.network.rxKbS ?? 0)}</span>
                  <span>↑{fmtKbS(snap()?.network.txKbS ?? 0)}</span>
                </div>
              </div>
            </Card>
          </div>
        </Show>
      </section>

      {/* Pro Mode Only — Full Synchronized uPlot Telemetry Waveforms & Plain-English Decision Ledger */}
      <Show when={isPro()}>
        <UPlotDeck arb={props.arb} />

        <Card padding="md">
          <CardHeader
            eyebrow="Explainable Decision Ledger"
            title="Recent Governor Activity"
            subtitle="Every adjustment Quasar makes is recorded in plain English with exact Windows API transparency and 1-click rollback."
            icon={<ScrollText size={16} />}
            action={
              <Button size="sm" variant="ghost" onClick={() => openProView("rules")}>
                <span>Open Full Ledger</span>
                <ArrowUpRight size={13} />
              </Button>
            }
          />

          <Show
            when={recentLedger().length > 0}
            fallback={
              <EmptyState
                icon={<ScrollText size={18} />}
                title="All systems cruising smoothly"
                description="Quasar is monitoring in the background. When ProBalance, SmartTrim, or your quick actions engage, they appear here with 1-click Undo."
              />
            }
          >
            <div class="divide-y divide-[var(--border)]">
              <For each={recentLedger()}>
                {(entry) => (
                  <div class="flex flex-wrap sm:flex-nowrap items-center justify-between gap-3 py-2.5 first:pt-0 last:pb-0">
                    <div class="flex items-start gap-3 min-w-0">
                      <Badge
                        tone={
                          !entry.success
                            ? "danger"
                            : entry.subsystem === "ProBalance"
                              ? "warn"
                              : entry.subsystem === "SmartTrim"
                                ? "info"
                                : entry.subsystem === "Energy"
                                  ? "ok"
                                  : "accent"
                        }
                        class="mt-0.5 shrink-0"
                      >
                        {entry.subsystem}
                      </Badge>
                      <div class="min-w-0">
                        <div class="flex flex-wrap items-center gap-2 text-[13px]">
                          <span class="font-semibold text-[var(--fg)]">{entry.action}</span>
                          <span class="text-[var(--fg-subtle)]">on</span>
                          <span class="num text-[12px] text-[var(--accent-text)] font-medium">{entry.targetName}</span>
                        </div>
                        <p class="text-[12px] text-[var(--fg-muted)] leading-snug truncate max-w-[720px]">
                          {entry.reason}
                        </p>
                      </div>
                    </div>

                    <div class="flex items-center gap-2.5 shrink-0 ml-auto">
                      <span class="num text-[11.5px] text-[var(--fg-subtle)]">{fmtAgo(entry.timestampMs)}</span>
                      <Show when={entry.undoable}>
                        <Button
                          size="sm"
                          loading={undoBusyId() === entry.id}
                          onClick={() => void handleUndo(entry.id)}
                        >
                          <Undo2 size={12} />
                          <span>Undo</span>
                        </Button>
                      </Show>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </Card>
      </Show>
    </div>
  );
}
