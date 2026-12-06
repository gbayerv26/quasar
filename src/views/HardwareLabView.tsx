/**
 * Quasar v1.0.0 — Architectural CPU Micro-Die Hardware Lab (SolidJS 1.9 + Obsidian Glass).
 *
 * Features:
 *  - PageHeader with CPU model, vendor, physical/logical counts, hybrid badge, L2/L3 cache,
 *    cache domains, NUMA nodes, RAM, and live GPU badge when detected
 *  - Interactive SiliconDieCanvas card with floating control bar (Hero Iso, Top-Down,
 *    Horizon, Auto-Orbit, Reset Camera, Pause) and live system telemetry bar
 *  - Accessible 2D Logical Core Matrix grouped by Cache Domain (keyboard-selectable buttons
 *    with aria-pressed, load %, color ramp, P/E/SMT/Parked markers)
 *  - Selected Core Detail Panel (Core ID, CPU Set ID, Physical Core, SMT, Efficiency Class,
 *    Cache Domain, NUMA, Current/Max MHz, Load %, DPC %, Parked)
 */
import { createEffect, createMemo, createSignal, For, Show } from "solid-js";
import {
  Activity,
  ChevronLeft,
  ChevronRight,
  Compass,
  Cpu,
  Layers,
  Orbit,
  Pause,
  Play,
  RotateCcw,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { CoreTelemetry, LogicalCoreInfo } from "../types/arbiter";
import SiliconDieCanvas, { type DieCameraPreset } from "../components/SiliconDieCanvas";
import { Badge, Button, Card, CardHeader, Chip, EmptyState, Meter, PageHeader, loadTone } from "../components/ui";
import { cx, fmtMb, fmtMbS, fmtMhz, fmtPct } from "../lib/format";
import { loadColor, rgbCss } from "../lib/theme";

export interface HardwareLabViewProps {
  arb: ArbiterApi;
  initialSelectedCoreId?: number | null;
}

const CAMERA_OPTIONS: ReadonlyArray<{ value: DieCameraPreset; label: string }> = [
  { value: "hero", label: "Hero Iso" },
  { value: "top", label: "Top-Down" },
  { value: "horizon", label: "Horizon" },
];

function fmtCacheKb(kb: number): string {
  if (kb <= 0) return "—";
  if (kb >= 1024) {
    const mb = kb / 1024;
    return `${mb >= 10 ? mb.toFixed(0) : mb.toFixed(1)} MB`;
  }
  return `${kb} KB`;
}

export default function HardwareLabView(props: HardwareLabViewProps) {
  const [cameraPreset, setCameraPreset] = createSignal<DieCameraPreset>("hero");
  const [autoOrbit, setAutoOrbit] = createSignal(true);
  const [paused, setPaused] = createSignal(false);
  const [resetSignal, setResetSignal] = createSignal(0);
  const [selectedCoreId, setSelectedCoreId] = createSignal<number | null>(props.initialSelectedCoreId ?? null);

  // Sync external core selection (e.g., cross-linked from Command Deck)
  createEffect(() => {
    const ext = props.initialSelectedCoreId;
    if (ext != null) {
      setSelectedCoreId(ext);
    }
  });

  // Default select Core #0 once topology arrives
  createEffect(() => {
    const topo = props.arb.topology();
    if (topo && topo.cores.length > 0 && selectedCoreId() === null) {
      setSelectedCoreId(topo.cores[0].id);
    }
  });

  const topo = () => props.arb.topology();
  const snap = () => props.arb.snap();

  const coreTelemetryMap = createMemo(() => {
    const map = new Map<number, CoreTelemetry>();
    const s = snap();
    if (s?.cores) {
      for (const c of s.cores) map.set(c.id, c);
    }
    return map;
  });

  const groupedDomains = createMemo(() => {
    const t = topo();
    if (!t) return [] as Array<{ domainId: number; cores: LogicalCoreInfo[]; avgLoad: number; maxDpc: number }>;
    const map = new Map<number, LogicalCoreInfo[]>();
    for (const core of t.cores) {
      const list = map.get(core.cacheDomainId) ?? [];
      list.push(core);
      map.set(core.cacheDomainId, list);
    }
    const ctMap = coreTelemetryMap();
    return [...map.entries()]
      .sort(([a], [b]) => a - b)
      .map(([domainId, cores]) => {
        const sorted = cores.slice().sort((a, b) => a.id - b.id);
        let sum = 0;
        let maxDpc = 0;
        for (const c of sorted) {
          const ct = ctMap.get(c.id);
          if (ct) {
            sum += ct.usagePct;
            if (ct.dpcPct > maxDpc) maxDpc = ct.dpcPct;
          }
        }
        return {
          domainId,
          cores: sorted,
          avgLoad: sorted.length > 0 ? sum / sorted.length : 0,
          maxDpc,
        };
      });
  });

  const topologyCounts = createMemo(() => {
    const cores = topo()?.cores ?? [];
    let pCores = 0;
    let eCores = 0;
    let parked = 0;
    for (const c of cores) {
      if (c.coreKind === "P-Core") pCores++;
      else if (c.coreKind === "E-Core") eCores++;
      if (c.parked) parked++;
    }
    return { pCores, eCores, parked, total: cores.length };
  });

  const selectedCoreInfo = createMemo<LogicalCoreInfo | null>(() => {
    const t = topo();
    const id = selectedCoreId();
    if (!t || id === null) return null;
    return t.cores.find((c) => c.id === id) ?? null;
  });

  const selectedCoreTelem = createMemo<CoreTelemetry | null>(() => {
    const id = selectedCoreId();
    if (id === null) return null;
    return coreTelemetryMap().get(id) ?? null;
  });

  const stepSelectedCore = (delta: number) => {
    const cores = topo()?.cores;
    if (!cores || cores.length === 0) return;
    const curIdx = cores.findIndex((c) => c.id === selectedCoreId());
    const nextIdx = curIdx < 0 ? 0 : (curIdx + delta + cores.length) % cores.length;
    setSelectedCoreId(cores[nextIdx].id);
  };

  const handleSelectCore = (id: number) => {
    setSelectedCoreId(id);
  };

  const triggerReset = () => {
    setCameraPreset("hero");
    setResetSignal((n) => n + 1);
  };

  return (
    <div class="space-y-5 pb-10">
      {/* ------------------------------ Page Header ------------------------------ */}
      <PageHeader
        eyebrow="CPU Micro-Die Hardware Lab"
        title={topo()?.cpuName ?? "Discovering Processor Topology..."}
        subtitle={
          <Show when={topo()} fallback="Reading Win32 logical processor topology and CPU Set domains...">
            {(t) => (
              <div class="mt-1.5 flex flex-wrap items-center gap-2">
                <Badge tone="accent">{t().vendor}</Badge>
                <Badge>
                  <span class="num">
                    {t().physicalCores}C / {t().logicalProcessors}T
                  </span>
                </Badge>
                <Show when={t().isHybrid}>
                  <Badge tone="info" dot>
                    Hybrid Architecture
                  </Badge>
                </Show>
                <Badge>
                  L2 <span class="num">{fmtCacheKb(t().l2CacheKb)}</span> · L3{" "}
                  <span class="num">{fmtCacheKb(t().l3CacheKb)}</span>
                </Badge>
                <Badge>
                  <span class="num">{t().cacheDomains}</span>{" "}
                  {t().cacheDomains === 1 ? "Cache Domain" : "Cache Domains"}
                </Badge>
                <Show when={t().numaNodes > 1}>
                  <Badge>
                    <span class="num">{t().numaNodes}</span> NUMA Nodes
                  </Badge>
                </Show>
                <Show when={snap()?.gpu?.name}>
                  {(gpuName) => <Badge tone="info">{gpuName()}</Badge>}
                </Show>
                <span class="text-[12px] text-[var(--fg-subtle)]">{fmtMb(t().totalMemoryMb)} RAM</span>
              </div>
            )}
          </Show>
        }
      />

      {/* ------------------------------ Architectural 3D Silicon Micro-Die Card ------------------------------ */}
      <Card padding="none" class="overflow-hidden">
        {/* Top control bar */}
        <div class="flex flex-wrap items-center justify-between gap-3 border-b border-[var(--border)] px-4 py-3">
          <div class="flex flex-wrap items-center gap-2">
            <span class="eyebrow mr-1 flex items-center gap-1.5">
              <Compass size={13} /> Camera
            </span>
            <For each={CAMERA_OPTIONS}>
              {(opt) => (
                <Chip
                  active={cameraPreset() === opt.value}
                  onClick={() => {
                    setCameraPreset(opt.value);
                    setResetSignal((n) => n + 1);
                  }}
                >
                  {opt.label}
                </Chip>
              )}
            </For>
          </div>

          <div class="flex flex-wrap items-center gap-2">
            <Chip active={autoOrbit()} onClick={() => setAutoOrbit((v) => !v)}>
              <Orbit size={13} />
              <span>Auto-Orbit</span>
            </Chip>
            <Button size="sm" onClick={triggerReset} title="Reset camera to default angle">
              <RotateCcw size={13} />
              <span>Reset Camera</span>
            </Button>
            <Button
              size="sm"
              variant={paused() ? "primary" : "default"}
              onClick={() => setPaused((p) => !p)}
              title={paused() ? "Resume 3D micro-die rendering" : "Pause rendering (0% GPU)"}
            >
              <Show when={paused()} fallback={<Pause size={13} />}>
                <Play size={13} />
              </Show>
              <span>{paused() ? "Resume" : "Pause"}</span>
            </Button>
          </div>
        </div>

        {/* Interactive Three.js WebGL2 Architectural Silicon Micro-Die Viewport */}
        <div
          class="relative h-[430px] w-full lg:h-[470px]"
          style={{
            background: props.arb.isDark()
              ? "radial-gradient(ellipse 72% 65% at 50% 45%, rgb(var(--accent-rgb) / 0.11), transparent 72%)"
              : "radial-gradient(ellipse 72% 65% at 50% 45%, rgb(var(--accent-rgb) / 0.09), transparent 72%)",
          }}
        >
          <SiliconDieCanvas
            topology={topo()}
            snap={snap()}
            cameraPreset={cameraPreset()}
            autoOrbit={autoOrbit()}
            paused={paused()}
            accentHex={props.arb.accentHex()}
            isDark={props.arb.isDark()}
            selectedCoreId={selectedCoreId()}
            onSelectCore={handleSelectCore}
            resetSignal={resetSignal()}
          />
        </div>

        {/* Bottom stage telemetry bar */}
        <div class="flex flex-wrap items-center justify-between gap-3 border-t border-[var(--border)] px-4 py-2.5 text-[12px]">
          <div class="text-[var(--fg-muted)]">
            <span>
              Precision silicon lithography with live thermal wafer heatmap, L3 fabric pulses, and per-core load plates.
            </span>
            <span class="ml-2 text-[var(--fg-subtle)]">
              Drag to orbit · Scroll to zoom · Click any core to inspect
            </span>
          </div>
          <Show when={snap()}>
            {(s) => (
              <div class="flex flex-wrap items-center gap-3 num text-[12px]">
                <span>
                  <span class="text-[var(--fg-subtle)]">CPU </span>
                  <strong class="text-[var(--fg)]">{fmtPct(s().totalCpuPct, 1)}</strong>
                </span>
                <span>
                  <span class="text-[var(--fg-subtle)]">DPC </span>
                  <strong style={{ color: s().dpcAlert ? "var(--danger)" : "var(--fg)" }}>
                    {fmtPct(s().totalDpcPct, 1)}
                  </strong>
                </span>
                <span>
                  <span class="text-[var(--fg-subtle)]">RAM </span>
                  <strong class="text-[var(--fg)]">{s().memory.loadPct}%</strong>
                </span>
                <Show when={s().gpu}>
                  {(gpu) => (
                    <span>
                      <span class="text-[var(--fg-subtle)]">GPU </span>
                      <strong class="text-[var(--fg)]">
                        {gpu().utilPct != null ? fmtPct(gpu().utilPct!, 0) : "—"}
                        {gpu().tempC != null ? ` · ${Math.round(gpu().tempC!)}°C` : ""}
                      </strong>
                    </span>
                  )}
                </Show>
                <span>
                  <span class="text-[var(--fg-subtle)]">I/O </span>
                  <strong class="text-[var(--fg)]">
                    {fmtMbS((s().storage?.readMbS ?? 0) + (s().storage?.writeMbS ?? 0))}
                  </strong>
                </span>
                <span>
                  <span class="text-[var(--fg-subtle)]">Ping </span>
                  <strong class="text-[var(--fg)]">
                    {(() => {
                      const p = s().network?.pingMs;
                      return p != null ? `${Math.round(p)} ms` : "—";
                    })()}
                  </strong>
                </span>
              </div>
            )}
          </Show>
        </div>
      </Card>

      {/* ------------------------------ Core Matrix + Selected Core Detail ------------------------------ */}
      <div class="grid grid-cols-1 gap-5 xl:grid-cols-12">
        {/* Accessible 2D Logical Core Matrix grouped by Cache Domain */}
        <Card class="xl:col-span-7">
          <CardHeader
            eyebrow="2D Accessible Topology Map"
            title="Logical Core Matrix"
            subtitle="Grouped by L3 / CCD cache domain. Use Tab/Enter or click any logical processor to inspect telemetry."
            icon={<Layers size={16} />}
            action={
              <div class="flex flex-wrap items-center gap-1.5">
                <Show when={topologyCounts().pCores > 0}>
                  <Badge tone="accent">{topologyCounts().pCores} P-Core</Badge>
                </Show>
                <Show when={topologyCounts().eCores > 0}>
                  <Badge tone="ok">{topologyCounts().eCores} E-Core</Badge>
                </Show>
                <Show when={topologyCounts().parked > 0}>
                  <Badge tone="neutral">{topologyCounts().parked} Parked</Badge>
                </Show>
              </div>
            }
          />

          <Show
            when={groupedDomains().length > 0}
            fallback={
              <EmptyState
                icon={<Cpu size={20} />}
                title="Awaiting Processor Topology"
                description="Logical core enumeration has not returned yet."
              />
            }
          >
            <div class="space-y-4">
              <For each={groupedDomains()}>
                {(domain) => (
                  <div class="glass-well p-3">
                    <div class="mb-2.5 flex items-center justify-between gap-2">
                      <div class="flex items-center gap-2">
                        <span class="text-[12.5px] font-semibold text-[var(--fg)]">
                          Cache Domain {domain.domainId}
                        </span>
                        <Badge>{domain.cores.length} threads</Badge>
                      </div>
                      <div class="flex items-center gap-2.5 num text-[11.5px] text-[var(--fg-muted)]">
                        <span>
                          Avg <strong class="text-[var(--fg)]">{fmtPct(domain.avgLoad, 0)}</strong>
                        </span>
                        <Show when={domain.maxDpc >= 2.0}>
                          <Badge tone={domain.maxDpc >= 4.0 ? "danger" : "warn"}>
                            Peak DPC {fmtPct(domain.maxDpc, 1)}
                          </Badge>
                        </Show>
                      </div>
                    </div>

                    <div
                      class="grid grid-cols-2 gap-2 sm:grid-cols-4 md:grid-cols-4 lg:grid-cols-6"
                      role="group"
                      aria-label={`Cache Domain ${domain.domainId} logical processors`}
                    >
                      <For each={domain.cores}>
                        {(core) => {
                          const ct = () => coreTelemetryMap().get(core.id);
                          const usage = () => ct()?.usagePct ?? 0;
                          const dpc = () => ct()?.dpcPct ?? 0;
                          const isSelected = () => selectedCoreId() === core.id;
                          const rampCss = () => {
                            if (core.parked) return "rgba(148, 163, 184, 0.45)";
                            const rgb = loadColor(usage(), props.arb.accentRgb());
                            return rgbCss(rgb, 0.95);
                          };
                          const kindShort = () => {
                            if (core.parked) return "PARK";
                            if (core.coreKind === "P-Core") return core.smtSibling ? "P·SMT" : "P";
                            if (core.coreKind === "E-Core") return "E";
                            return core.smtSibling ? "SMT" : "C";
                          };

                          return (
                            <button
                              type="button"
                              aria-pressed={isSelected()}
                              aria-label={`Logical core ${core.id}, ${core.coreKind}${core.smtSibling ? ", SMT sibling" : ""}, load ${fmtPct(usage(), 0)}, DPC ${fmtPct(dpc(), 1)}${core.parked ? ", parked" : ""}`}
                              onClick={() => handleSelectCore(core.id)}
                              class={cx(
                                "group relative flex flex-col justify-between rounded-xl border p-2 text-left transition-all cursor-pointer",
                                isSelected()
                                  ? "border-[var(--accent)] bg-[var(--accent-soft)] shadow-sm"
                                  : "border-[var(--border)] bg-[var(--surface-2)] hover:bg-[var(--surface-2-hover)]",
                                core.parked && "opacity-70",
                              )}
                            >
                              <div class="flex items-center justify-between gap-1">
                                <span class="num text-[11px] font-semibold text-[var(--fg)]">C{core.id}</span>
                                <span
                                  class={cx(
                                    "rounded px-1 py-0.5 text-[9.5px] font-semibold leading-none",
                                    core.parked
                                      ? "bg-[var(--surface-2-hover)] text-[var(--fg-subtle)]"
                                      : core.coreKind === "E-Core"
                                        ? "bg-[var(--ok-soft)] text-[var(--ok)]"
                                        : "bg-[var(--accent-soft)] text-[var(--accent-text)]",
                                  )}
                                >
                                  {kindShort()}
                                </span>
                              </div>

                              <div class="mt-1.5 flex items-baseline justify-between gap-1">
                                <span class="num text-[13px] font-semibold text-[var(--fg)]">
                                  {fmtPct(usage(), 0)}
                                </span>
                                <span class="num text-[10px] text-[var(--fg-subtle)]">
                                  {ct() ? `${(ct()!.currentMhz / 1000).toFixed(1)}G` : "—"}
                                </span>
                              </div>

                              {/* Live color ramp bar */}
                              <div class="mt-1.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-2-hover)]">
                                <div
                                  class="h-full rounded-full transition-[width,background-color] duration-300"
                                  style={{
                                    width: `${Math.min(100, Math.max(core.parked ? 6 : 4, usage()))}%`,
                                    background: rampCss(),
                                  }}
                                />
                              </div>
                            </button>
                          );
                        }}
                      </For>
                    </div>
                  </div>
                )}
              </For>
            </div>
          </Show>
        </Card>

        {/* Selected Core Detail Panel */}
        <Card class="xl:col-span-5">
          <Show
            when={selectedCoreInfo()}
            fallback={
              <EmptyState
                icon={<Activity size={20} />}
                title="No Core Selected"
                description="Select a logical core in the 3D Silicon Die or the 2D Logical Core Matrix to inspect its live telemetry and topology attributes."
              />
            }
          >
            {(core) => {
              const ct = () => selectedCoreTelem();
              const usage = () => ct()?.usagePct ?? 0;
              const dpc = () => ct()?.dpcPct ?? 0;
              const curMhz = () => ct()?.currentMhz ?? 0;
              const maxMhz = () => ct()?.maxMhz ?? 0;
              const freqRatio = () => (maxMhz() > 0 ? Math.min(100, (curMhz() / maxMhz()) * 100) : 0);

              return (
                <>
                  <CardHeader
                    eyebrow="Selected Processor Telemetry"
                    title={`Logical Core #${core().id}`}
                    subtitle={
                      <div class="mt-1 flex flex-wrap items-center gap-1.5">
                        <Badge tone={core().coreKind === "E-Core" ? "ok" : "accent"}>{core().coreKind}</Badge>
                        <Show when={core().smtSibling}>
                          <Badge tone="info">SMT Sibling</Badge>
                        </Show>
                        <Badge tone={core().parked ? "neutral" : "ok"} dot>
                          {core().parked ? "Parked" : "Active"}
                        </Badge>
                      </div>
                    }
                    icon={<Cpu size={16} />}
                    action={
                      <div class="flex items-center gap-1">
                        <Button size="sm" onClick={() => stepSelectedCore(-1)} aria-label="Previous logical core">
                          <ChevronLeft size={14} />
                        </Button>
                        <Button size="sm" onClick={() => stepSelectedCore(1)} aria-label="Next logical core">
                          <ChevronRight size={14} />
                        </Button>
                      </div>
                    }
                  />

                  {/* Live Utilization, DPC & Frequency Meters */}
                  <div class="space-y-3 rounded-xl border border-[var(--border)] bg-[var(--surface-2)] p-3.5">
                    <div>
                      <div class="mb-1 flex items-center justify-between text-[12px]">
                        <span class="text-[var(--fg-muted)]">Core Utilization</span>
                        <span class="num font-semibold text-[var(--fg)]">{fmtPct(usage(), 1)}</span>
                      </div>
                      <Meter value={usage()} tone={loadTone(usage(), 65, 85)} ariaLabel="Selected core utilization" />
                    </div>

                    <div>
                      <div class="mb-1 flex items-center justify-between text-[12px]">
                        <span class="text-[var(--fg-muted)]">DPC / Interrupt Latency</span>
                        <span
                          class="num font-semibold"
                          style={{
                            color:
                              dpc() >= 4
                                ? "var(--danger)"
                                : dpc() >= 2
                                  ? "var(--warn)"
                                  : "var(--fg)",
                          }}
                        >
                          {fmtPct(dpc(), 2)}
                        </span>
                      </div>
                      <Meter
                        value={dpc()}
                        max={15}
                        tone={dpc() >= 4 ? "danger" : dpc() >= 2 ? "warn" : "ok"}
                        ariaLabel="Selected core DPC time"
                      />
                    </div>

                    <div>
                      <div class="mb-1 flex items-center justify-between text-[12px]">
                        <span class="text-[var(--fg-muted)]">Clock Frequency</span>
                        <span class="num font-semibold text-[var(--fg)]">
                          {curMhz() > 0 ? fmtMhz(curMhz()) : "—"}
                          <span class="text-[var(--fg-subtle)]">
                            {" "}
                            / {maxMhz() > 0 ? fmtMhz(maxMhz()) : "—"}
                          </span>
                        </span>
                      </div>
                      <Meter value={freqRatio()} tone="accent" ariaLabel="Selected core clock ratio" />
                    </div>
                  </div>

                  {/* Full Topology Specification Grid */}
                  <dl class="mt-4 grid grid-cols-2 gap-2.5 text-[12px]">
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Core ID</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">#{core().id}</dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Win32 CPU Set ID</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">
                        {core().cpuSetId}{" "}
                        <span class="text-[11px] font-normal text-[var(--fg-subtle)]">
                          (0x{core().cpuSetId.toString(16).toUpperCase()})
                        </span>
                      </dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Physical Core</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">Core {core().physicalCoreIndex}</dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">SMT Thread</dt>
                      <dd class="mt-0.5 font-semibold text-[var(--fg)]">
                        {core().smtSibling ? "Secondary (SMT)" : "Primary"}
                      </dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Efficiency Class</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">
                        Class {core().efficiencyClass}{" "}
                        <span class="text-[11px] font-normal text-[var(--fg-subtle)]">({core().coreKind})</span>
                      </dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Cache Domain</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">Domain {core().cacheDomainId}</dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">NUMA Node</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">Node {core().numaNode}</dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Core Parking</dt>
                      <dd class="mt-0.5 font-semibold text-[var(--fg)]">
                        {core().parked ? "Parked (Deep C-State)" : "Unparked (Active)"}
                      </dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Current / Max MHz</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">
                        {curMhz() > 0 ? `${curMhz()} / ${maxMhz()} MHz` : "—"}
                      </dd>
                    </div>
                    <div class="glass-well px-3 py-2">
                      <dt class="text-[11px] text-[var(--fg-subtle)]">Load / DPC %</dt>
                      <dd class="num mt-0.5 font-semibold text-[var(--fg)]">
                        {fmtPct(usage(), 1)} / {fmtPct(dpc(), 1)}
                      </dd>
                    </div>
                  </dl>
                </>
              );
            }}
          </Show>
        </Card>
      </div>
    </div>
  );
}
