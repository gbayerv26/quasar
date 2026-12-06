/**
 * Real uPlot synchronized Canvas2D telemetry chart deck for Quasar v1.0.0.
 *
 * Four charts share a `uPlot.sync("arbiter")` crosshair:
 *  1. Compute: CPU % + Kernel DPC %
 *  2. Memory: RAM Load % + Standby Cache %
 *  3. Storage & GPU: Disk Read/Write MB/s + GPU Utilization % (secondary axis)
 *  4. Network: RX/TX KB/s + Ping ms (secondary axis)
 *
 * Uses pre-allocated Float64Arrays, ResizeObserver, Pause/Resume, theme-reactive
 * obsidian colors, accessible numeric readouts, and full `.destroy()` cleanup.
 */
import { createEffect, createMemo, createSignal, onCleanup, onMount, Show } from "solid-js";
import uPlot from "uplot";
import { Activity, Cpu, HardDrive, MemoryStick, Network, Pause, Play } from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import { HISTORY_CAPACITY } from "../stores/arbiter";
import { fmtKbS, fmtMbS, fmtPct } from "../lib/format";
import { hexToRgb, rgbCss } from "../lib/theme";
import { Badge, Button, Card, CardHeader } from "./ui";

export interface UPlotDeckProps {
  arb: ArbiterApi;
  compact?: boolean;
}

const CHART_HEIGHT = 136;

export default function UPlotDeck(props: UPlotDeckProps) {
  const [paused, setPaused] = createSignal(false);
  const [hoverIdx, setHoverIdx] = createSignal<number | null>(null);

  let cpuHost: HTMLDivElement | undefined;
  let ramHost: HTMLDivElement | undefined;
  let diskHost: HTMLDivElement | undefined;
  let netHost: HTMLDivElement | undefined;

  let cpuPlot: uPlot | null = null;
  let ramPlot: uPlot | null = null;
  let diskPlot: uPlot | null = null;
  let netPlot: uPlot | null = null;

  /* Pre-allocated typed buffers (max HISTORY_CAPACITY) */
  const bufT = new Float64Array(HISTORY_CAPACITY);
  const bufCpu = new Float64Array(HISTORY_CAPACITY);
  const bufDpc = new Float64Array(HISTORY_CAPACITY);
  const bufRam = new Float64Array(HISTORY_CAPACITY);
  const bufStandby = new Float64Array(HISTORY_CAPACITY);
  const bufDiskR = new Float64Array(HISTORY_CAPACITY);
  const bufDiskW = new Float64Array(HISTORY_CAPACITY);
  const bufGpu = new Float64Array(HISTORY_CAPACITY);
  const bufNetRx = new Float64Array(HISTORY_CAPACITY);
  const bufNetTx = new Float64Array(HISTORY_CAPACITY);
  const bufPing = new Float64Array(HISTORY_CAPACITY);

  let validLen = 0;

  const syncKey = uPlot.sync("arbiter");

  function fillBuffers() {
    const pts = props.arb.history();
    const n = Math.min(pts.length, HISTORY_CAPACITY);
    const snap = props.arb.snap();
    const standbyPct =
      snap && snap.memory.totalMb > 0 ? Math.min(100, (snap.memory.cachedStandbyMb / snap.memory.totalMb) * 100) : 0;

    if (n === 0) {
      const now = Date.now() / 1000;
      bufT[0] = now - 1;
      bufT[1] = now;
      bufCpu[0] = bufCpu[1] = 0;
      bufDpc[0] = bufDpc[1] = 0;
      bufRam[0] = bufRam[1] = 0;
      bufStandby[0] = bufStandby[1] = 0;
      bufDiskR[0] = bufDiskR[1] = 0;
      bufDiskW[0] = bufDiskW[1] = 0;
      bufGpu[0] = bufGpu[1] = 0;
      bufNetRx[0] = bufNetRx[1] = 0;
      bufNetTx[0] = bufNetTx[1] = 0;
      bufPing[0] = bufPing[1] = 0;
      validLen = 2;
      return;
    }

    for (let i = 0; i < n; i++) {
      const p = pts[i];
      bufT[i] = p.timestampSec;
      bufCpu[i] = p.cpu;
      bufDpc[i] = p.dpc;
      bufRam[i] = p.ram;
      bufStandby[i] = Math.min(100, Math.max(0, standbyPct));
      bufDiskR[i] = p.diskReadMb;
      bufDiskW[i] = p.diskWriteMb;
      bufGpu[i] = p.gpuUtil ?? 0;
      bufNetRx[i] = p.netRxKb;
      bufNetTx[i] = p.netTxKb;
      bufPing[i] = p.pingMs;
    }
    validLen = n;
  }

  function pushDataToPlots() {
    if (validLen === 0) return;
    const t = bufT.subarray(0, validLen);
    cpuPlot?.setData([t, bufCpu.subarray(0, validLen), bufDpc.subarray(0, validLen)] as unknown as uPlot.AlignedData);
    ramPlot?.setData([t, bufRam.subarray(0, validLen), bufStandby.subarray(0, validLen)] as unknown as uPlot.AlignedData);
    diskPlot?.setData([
      t,
      bufDiskR.subarray(0, validLen),
      bufDiskW.subarray(0, validLen),
      bufGpu.subarray(0, validLen),
    ] as unknown as uPlot.AlignedData);
    netPlot?.setData([
      t,
      bufNetRx.subarray(0, validLen),
      bufNetTx.subarray(0, validLen),
      bufPing.subarray(0, validLen),
    ] as unknown as uPlot.AlignedData);
  }

  function destroyPlots() {
    cpuPlot?.destroy();
    ramPlot?.destroy();
    diskPlot?.destroy();
    netPlot?.destroy();
    cpuPlot = ramPlot = diskPlot = netPlot = null;
  }

  function buildPlots() {
    if (!cpuHost || !ramHost || !diskHost || !netHost) return;
    destroyPlots();

    const dark = props.arb.isDark();
    const accent = hexToRgb(props.arb.accentHex());
    const gridColor = dark ? "rgba(255,255,255,0.055)" : "rgba(15,23,42,0.08)";
    const axisStroke = dark ? "#909eb7" : "#4e5b72";
    const h = props.compact ? 118 : CHART_HEIGHT;

    const accentStroke = rgbCss(accent, 1);
    const accentFill = rgbCss(accent, dark ? 0.2 : 0.15);
    const warnStroke = dark ? "#fbbf24" : "#b45309";
    const warnFill = dark ? "rgba(251,191,36,0.14)" : "rgba(180,83,9,0.12)";
    const okStroke = dark ? "#4ade80" : "#0f6e3a";
    const okFill = dark ? "rgba(74,222,128,0.16)" : "rgba(15,110,58,0.12)";
    const violetStroke = dark ? "#b79cff" : "#6d28d9";
    const violetFill = dark ? "rgba(183,156,255,0.16)" : "rgba(109,40,217,0.12)";
    const cyanStroke = dark ? "#38bdf8" : "#0284c7";
    const cyanFill = dark ? "rgba(56,189,248,0.16)" : "rgba(2,132,199,0.12)";
    const gpuStroke = dark ? "#f472b6" : "#be185d";
    const gpuFill = dark ? "rgba(244,114,182,0.11)" : "rgba(190,24,93,0.09)";

    const sharedCursor: uPlot.Cursor = {
      drag: { x: false, y: false },
      sync: {
        key: syncKey.key,
        setSeries: true,
      },
      points: {
        size: 6,
        width: 2,
      },
    };

    const sharedHooks: uPlot.Hooks.Arrays = {
      setCursor: [
        (u) => {
          const idx = u.cursor.idx;
          setHoverIdx(typeof idx === "number" ? idx : null);
        },
      ],
    };

    const baseAxes = (unit: string): uPlot.Axis[] => [
      {
        show: true,
        stroke: axisStroke,
        grid: { stroke: gridColor, width: 1 },
        ticks: { show: false },
        font: '10px "Fira Code", monospace',
        size: 22,
        values: (_u, vals) =>
          vals.map((v) => {
            const d = new Date(v * 1000);
            return `${String(d.getMinutes()).padStart(2, "0")}:${String(d.getSeconds()).padStart(2, "0")}`;
          }),
      },
      {
        show: true,
        stroke: axisStroke,
        grid: { stroke: gridColor, width: 1 },
        ticks: { show: false },
        font: '10px "Fira Code", monospace',
        size: 42,
        values: (_u, vals) => vals.map((v) => `${Math.round(v)}${unit}`),
      },
    ];

    fillBuffers();
    const t = bufT.subarray(0, validLen);

    /* 1. CPU + DPC */
    cpuPlot = new uPlot(
      {
        width: Math.max(200, cpuHost.clientWidth),
        height: h,
        legend: { show: false },
        cursor: sharedCursor,
        hooks: sharedHooks,
        scales: { x: { time: false }, y: { range: [0, 100] } },
        axes: baseAxes("%"),
        series: [
          {},
          { label: "CPU", stroke: accentStroke, fill: accentFill, width: 2 },
          { label: "DPC", stroke: warnStroke, fill: warnFill, width: 1.5, dash: [4, 3] },
        ],
      },
      [t, bufCpu.subarray(0, validLen), bufDpc.subarray(0, validLen)] as unknown as uPlot.AlignedData,
      cpuHost,
    );

    /* 2. RAM + Standby */
    ramPlot = new uPlot(
      {
        width: Math.max(200, ramHost.clientWidth),
        height: h,
        legend: { show: false },
        cursor: sharedCursor,
        hooks: sharedHooks,
        scales: { x: { time: false }, y: { range: [0, 100] } },
        axes: baseAxes("%"),
        series: [
          {},
          { label: "RAM", stroke: violetStroke, fill: violetFill, width: 2 },
          { label: "Standby", stroke: cyanStroke, fill: cyanFill, width: 1.5, dash: [4, 3] },
        ],
      },
      [t, bufRam.subarray(0, validLen), bufStandby.subarray(0, validLen)] as unknown as uPlot.AlignedData,
      ramHost,
    );

    /* 3. Disk Read / Write MB/s + GPU Utilization % (secondary axis) */
    diskPlot = new uPlot(
      {
        width: Math.max(200, diskHost.clientWidth),
        height: h,
        legend: { show: false },
        cursor: sharedCursor,
        hooks: sharedHooks,
        scales: {
          x: { time: false },
          y: {
            range: (_u, _min, max) => [0, Math.max(10, Math.ceil(max * 1.15))],
          },
          gpu: {
            range: [0, 100],
          },
        },
        axes: [
          ...baseAxes(""),
          {
            scale: "gpu",
            side: 1,
            stroke: gpuStroke,
            grid: { show: false },
            ticks: { show: false },
            font: '10px "Fira Code", monospace',
            size: 36,
            values: (_u, vals) => vals.map((v) => `${Math.round(v)}%`),
          },
        ],
        series: [
          {},
          { label: "Read", stroke: okStroke, fill: okFill, width: 2, scale: "y" },
          { label: "Write", stroke: warnStroke, fill: warnFill, width: 1.7, scale: "y" },
          { label: "GPU", stroke: gpuStroke, fill: gpuFill, width: 1.8, dash: [4, 2], scale: "gpu" },
        ],
      },
      [
        t,
        bufDiskR.subarray(0, validLen),
        bufDiskW.subarray(0, validLen),
        bufGpu.subarray(0, validLen),
      ] as unknown as uPlot.AlignedData,
      diskHost,
    );

    /* 4. Network RX / TX KB/s + Ping ms */
    netPlot = new uPlot(
      {
        width: Math.max(200, netHost.clientWidth),
        height: h,
        legend: { show: false },
        cursor: sharedCursor,
        hooks: sharedHooks,
        scales: {
          x: { time: false },
          y: {
            range: (_u, _min, max) => [0, Math.max(100, Math.ceil(max * 1.2))],
          },
          ping: {
            range: (_u, _min, max) => [0, Math.max(40, Math.ceil(max * 1.25))],
          },
        },
        axes: [
          ...baseAxes(""),
          {
            scale: "ping",
            side: 1,
            stroke: warnStroke,
            grid: { show: false },
            ticks: { show: false },
            font: '10px "Fira Code", monospace',
            size: 38,
            values: (_u, vals) => vals.map((v) => `${Math.round(v)}ms`),
          },
        ],
        series: [
          {},
          { label: "RX", stroke: cyanStroke, fill: cyanFill, width: 2, scale: "y" },
          { label: "TX", stroke: violetStroke, fill: violetFill, width: 1.6, scale: "y" },
          { label: "Ping", stroke: warnStroke, width: 1.6, dash: [3, 3], scale: "ping" },
        ],
      },
      [
        t,
        bufNetRx.subarray(0, validLen),
        bufNetTx.subarray(0, validLen),
        bufPing.subarray(0, validLen),
      ] as unknown as uPlot.AlignedData,
      netHost,
    );
  }

  onMount(() => {
    buildPlots();

    let resizeRaf = 0;
    const ro = new ResizeObserver(() => {
      if (resizeRaf) cancelAnimationFrame(resizeRaf);
      resizeRaf = requestAnimationFrame(() => {
        resizeRaf = 0;
        const h = props.compact ? 118 : CHART_HEIGHT;
        if (cpuPlot && cpuHost && cpuHost.clientWidth > 0) cpuPlot.setSize({ width: cpuHost.clientWidth, height: h });
        if (ramPlot && ramHost && ramHost.clientWidth > 0) ramPlot.setSize({ width: ramHost.clientWidth, height: h });
        if (diskPlot && diskHost && diskHost.clientWidth > 0)
          diskPlot.setSize({ width: diskHost.clientWidth, height: h });
        if (netPlot && netHost && netHost.clientWidth > 0) netPlot.setSize({ width: netHost.clientWidth, height: h });
      });
    });
    if (cpuHost) ro.observe(cpuHost);
    if (ramHost) ro.observe(ramHost);
    if (diskHost) ro.observe(diskHost);
    if (netHost) ro.observe(netHost);

    onCleanup(() => {
      if (resizeRaf) cancelAnimationFrame(resizeRaf);
      ro.disconnect();
      destroyPlots();
    });
  });

  /* Rebuild plot styling when theme or accent changes */
  let initializedTheme = false;
  createEffect(() => {
    const _dark = props.arb.isDark();
    const _accent = props.arb.accentHex();
    void _dark;
    void _accent;
    if (!initializedTheme) {
      initializedTheme = true;
      return;
    }
    buildPlots();
  });

  /* Push incoming telemetry points to uPlot unless paused */
  createEffect(() => {
    const _hist = props.arb.history();
    void _hist;
    if (paused() || !cpuPlot) return;
    fillBuffers();
    pushDataToPlots();
  });

  /* Accessible numeric readout: tracks hovered cursor sample or latest live sample */
  const activePoint = createMemo(() => {
    const pts = props.arb.history();
    if (pts.length === 0) return null;
    const idx = hoverIdx();
    if (idx !== null && idx >= 0 && idx < pts.length) return pts[idx];
    return pts[pts.length - 1];
  });

  const standbyPctNow = createMemo(() => {
    const s = props.arb.snap();
    if (!s || s.memory.totalMb <= 0) return 0;
    return (s.memory.cachedStandbyMb / s.memory.totalMb) * 100;
  });

  const gpuAccentCss = () => (props.arb.isDark() ? "#f472b6" : "#be185d");
  const hasGpuSensor = () => props.arb.snap()?.gpu?.utilPct != null || (activePoint()?.gpuUtil ?? 0) > 0;

  return (
    <Card padding="md">
      <CardHeader
        eyebrow="Synchronized Canvas2D Telemetry"
        title="Live Subsystem Waveforms"
        subtitle="Hover any waveform to lock the synchronized crosshair across Compute, Memory, Storage + GPU, and Network."
        icon={<Activity size={16} />}
        action={
          <div class="flex items-center gap-2">
            <Show when={hoverIdx() !== null}>
              <Badge tone="accent" class="num">
                Cursor Sync
              </Badge>
            </Show>
            <Badge tone={paused() ? "warn" : "ok"} dot>
              {paused() ? "Paused" : `${props.arb.history().length}s Window`}
            </Badge>
            <Button
              size="sm"
              onClick={() => {
                const next = !paused();
                setPaused(next);
                if (!next) {
                  fillBuffers();
                  pushDataToPlots();
                }
              }}
            >
              <Show when={paused()} fallback={<Pause size={13} />}>
                <Play size={13} />
              </Show>
              <span>{paused() ? "Resume" : "Pause"}</span>
            </Button>
          </div>
        }
      />

      <div class="grid grid-cols-1 md:grid-cols-2 gap-3.5">
        {/* 1. Compute */}
        <figure
          class="glass-well p-3 m-0"
          role="figure"
          aria-label={`Compute waveform: CPU ${fmtPct(activePoint()?.cpu ?? 0)}, DPC ${fmtPct(activePoint()?.dpc ?? 0)}`}
        >
          <div class="flex items-center justify-between gap-2 mb-2 text-[12px]">
            <span class="flex items-center gap-1.5 font-semibold text-[var(--fg)]">
              <Cpu size={13} class="text-[var(--accent-text)]" />
              Compute & Kernel DPC
            </span>
            <span class="num flex items-center gap-2.5 text-[11.5px]">
              <span class="text-[var(--accent-text)] font-semibold">CPU {fmtPct(activePoint()?.cpu ?? 0)}</span>
              <span class="text-[var(--warn)]">DPC {fmtPct(activePoint()?.dpc ?? 0)}</span>
            </span>
          </div>
          <div ref={cpuHost} class="w-full overflow-hidden" />
        </figure>

        {/* 2. Memory */}
        <figure
          class="glass-well p-3 m-0"
          role="figure"
          aria-label={`Memory waveform: RAM load ${fmtPct(activePoint()?.ram ?? 0)}, Standby cache ${fmtPct(standbyPctNow())}`}
        >
          <div class="flex items-center justify-between gap-2 mb-2 text-[12px]">
            <span class="flex items-center gap-1.5 font-semibold text-[var(--fg)]">
              <MemoryStick size={13} style={{ color: props.arb.isDark() ? "#b79cff" : "#6d28d9" }} />
              Memory & Standby Cache
            </span>
            <span class="num flex items-center gap-2.5 text-[11.5px]">
              <span class="font-semibold text-[var(--fg)]">RAM {fmtPct(activePoint()?.ram ?? 0, 0)}</span>
              <span class="text-[var(--info)]">Standby {fmtPct(standbyPctNow(), 0)}</span>
            </span>
          </div>
          <div ref={ramHost} class="w-full overflow-hidden" />
        </figure>

        {/* 3. Storage I/O + GPU Utilization % */}
        <figure
          class="glass-well p-3 m-0"
          role="figure"
          aria-label={`Storage and GPU waveform: Read ${fmtMbS(activePoint()?.diskReadMb ?? 0)}, Write ${fmtMbS(activePoint()?.diskWriteMb ?? 0)}, GPU ${fmtPct(activePoint()?.gpuUtil ?? 0, 0)}`}
        >
          <div class="flex items-center justify-between gap-2 mb-2 text-[12px]">
            <span class="flex items-center gap-1.5 font-semibold text-[var(--fg)]">
              <HardDrive size={13} class="text-[var(--ok)]" />
              Storage I/O & GPU Load
            </span>
            <span class="num flex items-center gap-2 text-[11.5px]">
              <span class="text-[var(--ok)] font-semibold">R {fmtMbS(activePoint()?.diskReadMb ?? 0)}</span>
              <span class="text-[var(--warn)]">W {fmtMbS(activePoint()?.diskWriteMb ?? 0)}</span>
              <span class="font-semibold" style={{ color: gpuAccentCss() }}>
                GPU {hasGpuSensor() ? fmtPct(activePoint()?.gpuUtil ?? 0, 0) : "--"}
              </span>
            </span>
          </div>
          <div ref={diskHost} class="w-full overflow-hidden" />
        </figure>

        {/* 4. Network */}
        <figure
          class="glass-well p-3 m-0"
          role="figure"
          aria-label={`Network waveform: RX ${fmtKbS(activePoint()?.netRxKb ?? 0)}, TX ${fmtKbS(activePoint()?.netTxKb ?? 0)}, Ping ${(activePoint()?.pingMs ?? 0).toFixed(0)} ms`}
        >
          <div class="flex items-center justify-between gap-2 mb-2 text-[12px]">
            <span class="flex items-center gap-1.5 font-semibold text-[var(--fg)]">
              <Network size={13} class="text-[var(--info)]" />
              Network & Latency
            </span>
            <span class="num flex items-center gap-2 text-[11.5px]">
              <span class="text-[var(--info)] font-semibold">RX {fmtKbS(activePoint()?.netRxKb ?? 0)}</span>
              <span class="text-[var(--fg-muted)]">TX {fmtKbS(activePoint()?.netTxKb ?? 0)}</span>
              <span class="text-[var(--warn)]">
                {(activePoint()?.pingMs ?? 0) > 0 ? `${(activePoint()?.pingMs ?? 0).toFixed(0)}ms` : "--"}
              </span>
            </span>
          </div>
          <div ref={netHost} class="w-full overflow-hidden" />
        </figure>
      </div>
    </Card>
  );
}
