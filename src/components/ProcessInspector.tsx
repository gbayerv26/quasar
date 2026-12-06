import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import {
  BookmarkPlus,
  Cpu,
  Gauge,
  HardDrive,
  Layers,
  Monitor,
  Scissors,
  ShieldAlert,
  SlidersHorizontal,
  Sparkles,
  X,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { CpuSetPreset, ProcessEntry, ProcessRule } from "../types/arbiter";
import { Badge, Button, Card, Meter, Notice, Segmented, Slider, loadTone } from "./ui";
import { cx, fmtKbS, fmtMb, fmtPct, smartTrimGuard } from "../lib/format";

export interface ProcessInspectorProps {
  arb: ArbiterApi;
  process: ProcessEntry;
  onClose?: () => void;
}

const PRIORITIES = ["Idle", "BelowNormal", "Normal", "AboveNormal", "High"] as const;
const IO_PRIORITIES = ["VeryLow", "Low", "Normal", "High"] as const;
const MEM_PRIORITIES = [
  { v: 1, label: "M1", desc: "Very Low" },
  { v: 2, label: "M2", desc: "Low" },
  { v: 3, label: "M3", desc: "Medium" },
  { v: 4, label: "M4", desc: "Below Normal" },
  { v: 5, label: "M5", desc: "Normal" },
] as const;

export default function ProcessInspector(props: ProcessInspectorProps) {
  const [busyKey, setBusyKey] = createSignal<string | null>(null);
  const [capDraft, setCapDraft] = createSignal<number>(props.process.cpuCapPct ?? 0);
  const [selectedCores, setSelectedCores] = createSignal<number[]>([]);
  const [selectedPreset, setSelectedPreset] = createSignal<CpuSetPreset | "default">("default");
  const [savingRule, setSavingRule] = createSignal(false);

  createEffect(() => {
    // Sync cap slider whenever user selects a different PID or external cap updates.
    const _pid = props.process.pid;
    void _pid;
    setCapDraft(props.process.cpuCapPct ?? 0);
    setSelectedCores([]);
    setSelectedPreset("default");
  });

  const isLocked = () => props.process.isProtected || props.process.pid <= 4;
  const topo = () => props.arb.topology();
  const cfg = () => props.arb.config();

  const guardLabel = createMemo(() => smartTrimGuard(props.process, cfg()));
  const guardTone = createMemo(() => {
    const g = guardLabel();
    if (g === "Cold") return "ok" as const;
    if (g === "Protected" || g === "Foreground") return "info" as const;
    if (g === "Warm") return "warn" as const;
    return "neutral" as const;
  });

  const currentGpuPref = createMemo<string>(() => {
    const prefs = props.arb.graphicsState()?.appPreferences ?? [];
    const needle = props.process.name.toLowerCase();
    const match = prefs.find((g) => {
      const base = g.exePath.split(/[/\\]/).pop()?.toLowerCase() ?? "";
      return base === needle || g.exePath.toLowerCase() === needle;
    });
    return String(match?.preference ?? 0);
  });

  const ecoModeValue = createMemo(() => (props.process.ecoQos ? "on" : "off"));

  const runAction = async (key: string, patch: Parameters<ArbiterApi["applyProcessAction"]>[0]) => {
    setBusyKey(key);
    try {
      await props.arb.applyProcessAction(patch);
    } finally {
      setBusyKey(null);
    }
  };

  const resolvePresetCpuSetIds = (preset: CpuSetPreset | "default"): number[] => {
    const t = topo();
    if (!t || preset === "default") return [];
    if (preset === "pCores") {
      return t.cores.filter((c) => c.coreKind === "P-Core" || c.efficiencyClass > 0).map((c) => c.cpuSetId);
    }
    if (preset === "eCores") {
      return t.cores.filter((c) => c.coreKind === "E-Core" || c.efficiencyClass === 0).map((c) => c.cpuSetId);
    }
    if (preset === "ccd0") {
      return t.cores.filter((c) => c.cacheDomainId === 0).map((c) => c.cpuSetId);
    }
    if (preset === "ccd1") {
      return t.cores.filter((c) => c.cacheDomainId === 1).map((c) => c.cpuSetId);
    }
    if (preset === "noSmt") {
      return t.cores.filter((c) => !c.smtSibling).map((c) => c.cpuSetId);
    }
    return selectedCores();
  };

  const applyPreset = async (preset: CpuSetPreset | "default") => {
    setSelectedPreset(preset);
    const ids = resolvePresetCpuSetIds(preset);
    if (preset !== "default") {
      setSelectedCores(ids);
    } else {
      setSelectedCores([]);
    }
    await runAction("cpuset", { pid: props.process.pid, cpuSetIds: ids });
  };

  const toggleCoreChip = (cpuSetId: number) => {
    setSelectedPreset("custom");
    setSelectedCores((prev) =>
      prev.includes(cpuSetId) ? prev.filter((id) => id !== cpuSetId) : [...prev, cpuSetId],
    );
  };

  const handleSaveRule = async () => {
    setSavingRule(true);
    try {
      const p = props.process;
      const existing = cfg()?.rules.find((r) => r.processPattern.toLowerCase() === p.name.toLowerCase());
      const preset = selectedPreset();
      const rule: ProcessRule = {
        id: existing?.id ?? `rule-${Date.now()}`,
        processPattern: p.name,
        enabled: true,
        priority: p.priority !== "Unknown" && p.priority !== "Realtime" ? p.priority : null,
        ecoQos: p.ecoQos ? "on" : null,
        ioPriority: p.ioPriority !== "Unknown" ? p.ioPriority : null,
        memoryPriority: p.memoryPriority >= 1 && p.memoryPriority <= 5 ? p.memoryPriority : null,
        cpuSetPreset: preset === "default" ? null : preset,
        customCpuSetIds: preset === "custom" && selectedCores().length > 0 ? selectedCores() : null,
        cpuCapPct: capDraft() > 0 ? capDraft() : p.cpuCapPct,
        excludeProbalance: existing?.excludeProbalance ?? false,
        excludeSmartTrim: existing?.excludeSmartTrim ?? false,
        notes: existing?.notes || `Saved from Process Inspector (PID ${p.pid})`,
      };
      const updated = await props.arb.upsertRule(rule);
      if (updated) {
        props.arb.pushToast("success", `Persistent rule saved for ${p.name}`, "Auto-applies to future instances.");
      }
    } finally {
      setSavingRule(false);
    }
  };

  return (
    <Card padding="md" class="flex flex-col gap-4 h-full overflow-y-auto">
      <div class="flex items-start justify-between gap-2 pb-3 border-b border-[var(--border)]">
        <div class="min-w-0">
          <div class="flex items-center gap-2 flex-wrap">
            <h2 class="text-[15px] font-semibold text-[var(--fg)] truncate">{props.process.name}</h2>
            <span class="num text-[11.5px] text-[var(--fg-subtle)]">PID {props.process.pid}</span>
          </div>
          <div class="flex items-center gap-1.5 flex-wrap mt-1.5">
            <Show when={props.process.isForeground}>
              <Badge tone="accent" dot>Foreground</Badge>
            </Show>
            <Show when={props.process.isProtected}>
              <Badge tone="warn">Protected Shield</Badge>
            </Show>
            <Show when={props.process.restrainedByProbalance}>
              <Badge tone="danger">Restrained</Badge>
            </Show>
            <Show when={props.process.ecoQos}>
              <Badge tone="ok">EcoQoS</Badge>
            </Show>
            <Show when={props.process.cpuCapPct}>
              {(cap) => <Badge tone="info">Cap {cap()}%</Badge>}
            </Show>
            <Show when={props.process.matchedRuleId}>
              <Badge tone="accent">Rule Active</Badge>
            </Show>
          </div>
        </div>
        <Show when={props.onClose}>
          <button
            type="button"
            onClick={() => props.onClose?.()}
            class="btn btn-icon btn-ghost shrink-0"
            aria-label="Close inspector"
            title="Close inspector"
          >
            <X size={16} />
          </button>
        </Show>
      </div>

      <Show when={isLocked()}>
        <Notice tone="warn" title="Protected Process Shield Active">
          Critical Windows, audio, security, anti-cheat, and Quasar processes are immutably shielded in Ring 3.
          Live telemetry remains visible, but mutations are blocked to preserve OS stability and HVCI/anti-cheat integrity.
        </Notice>
      </Show>

      {/* Live CPU + Memory / SmartTrim Summary */}
      <Card well padding="sm" class="space-y-3">
        <div class="flex items-center justify-between">
          <span class="eyebrow flex items-center gap-1.5">
            <Gauge size={12} /> Live Telemetry & SmartTrim
          </span>
          <Badge tone={guardTone()}>{guardLabel()}</Badge>
        </div>

        <div class="grid grid-cols-2 gap-2.5 text-[12px]">
          <div class="rounded-lg bg-[var(--surface-2)] px-2.5 py-2 border border-[var(--border)]">
            <div class="text-[11px] text-[var(--fg-subtle)]">CPU Load</div>
            <div class="num text-[15px] font-semibold text-[var(--fg)]">{fmtPct(props.process.cpuPct)}</div>
            <Meter value={props.process.cpuPct} tone={loadTone(props.process.cpuPct, 25, 60)} height={4} class="mt-1" />
          </div>
          <div class="rounded-lg bg-[var(--surface-2)] px-2.5 py-2 border border-[var(--border)]">
            <div class="text-[11px] text-[var(--fg-subtle)]">Working Set</div>
            <div class="num text-[15px] font-semibold text-[var(--fg)]">{fmtMb(props.process.workingSetMb)}</div>
            <div class="num text-[11px] text-[var(--fg-muted)] mt-0.5">
              Private {fmtMb(props.process.privateMb)}
            </div>
          </div>
          <div class="rounded-lg bg-[var(--surface-2)] px-2.5 py-2 border border-[var(--border)]">
            <div class="text-[11px] text-[var(--fg-subtle)]">Page Faults/s</div>
            <div class="num text-[13.5px] font-semibold text-[var(--fg)]">
              {props.process.pageFaultsPerSec.toFixed(1)}/s
            </div>
            <div class="text-[11px] text-[var(--fg-muted)]">
              Mem Prio <span class="num font-semibold text-[var(--fg)]">M{props.process.memoryPriority || "?"}</span>
            </div>
          </div>
          <div class="rounded-lg bg-[var(--surface-2)] px-2.5 py-2 border border-[var(--border)]">
            <div class="text-[11px] text-[var(--fg-subtle)]">Disk I/O & Kernel</div>
            <div class="num text-[12.5px] font-semibold text-[var(--fg)]">
              {fmtKbS(props.process.ioReadKbS + props.process.ioWriteKbS)}
            </div>
            <div class="num text-[11px] text-[var(--fg-muted)]">
              {props.process.threads} thr / {props.process.handles} hdl
            </div>
          </div>
        </div>

        <div class="flex items-center gap-2 pt-1">
          <Button
            size="sm"
            class="flex-1"
            disabled={isLocked()}
            loading={busyKey() === "demote"}
            onClick={() => runAction("demote", { pid: props.process.pid, memoryPriority: 2 })}
          >
            <Layers size={13} /> Demote Low (M2)
          </Button>
          <Button
            size="sm"
            class="flex-1"
            disabled={isLocked()}
            loading={busyKey() === "trim"}
            onClick={() => runAction("trim", { pid: props.process.pid, trimWorkingSet: true })}
          >
            <Scissors size={13} /> Trim Cold
          </Button>
        </div>
      </Card>

      {/* CPU Priority */}
      <div class="space-y-1.5">
        <div class="flex items-center justify-between">
          <span class="eyebrow">CPU Priority Class</span>
          <span class="text-[11px] text-[var(--fg-subtle)]">Realtime blocked for safety</span>
        </div>
        <div class="grid grid-cols-5 gap-1">
          <For each={PRIORITIES}>
            {(prio) => {
              const active = () => props.process.priority === prio;
              return (
                <button
                  type="button"
                  disabled={isLocked() || busyKey() !== null}
                  onClick={() => runAction(`prio-${prio}`, { pid: props.process.pid, priority: prio })}
                  class={cx(
                    "h-8 rounded-lg text-[11.5px] font-medium border transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed",
                    active()
                      ? "bg-[var(--accent-soft-strong)] text-[var(--accent-text)] border-[rgb(var(--accent-rgb)/0.45)]"
                      : "bg-[var(--surface-2)] text-[var(--fg-muted)] border-[var(--border)] hover:text-[var(--fg)] hover:bg-[var(--surface-2-hover)]",
                  )}
                >
                  {prio === "BelowNormal" ? "Below" : prio === "AboveNormal" ? "Above" : prio}
                </button>
              );
            }}
          </For>
        </div>
      </div>

      {/* EcoQoS */}
      <div class="space-y-1.5">
        <div class="flex items-center justify-between">
          <span class="eyebrow">Efficiency Mode (EcoQoS)</span>
          <span class="text-[11px] text-[var(--fg-subtle)]">Windows 11 Power Throttling</span>
        </div>
        <Segmented
          class="w-full grid grid-cols-3"
          ariaLabel="EcoQoS Mode"
          value={ecoModeValue()}
          options={[
            { value: "on", label: "On", disabled: isLocked() },
            { value: "off", label: "Off", disabled: isLocked() },
            { value: "auto", label: "Auto (OS)", disabled: isLocked() },
          ]}
          onChange={(v) => void runAction("eco", { pid: props.process.pid, ecoQos: v })}
        />
      </div>

      {/* I/O & Memory Priority */}
      <div class="grid grid-cols-1 gap-3">
        <div class="space-y-1.5">
          <span class="eyebrow flex items-center gap-1.5">
            <HardDrive size={12} /> I/O Priority
          </span>
          <div class="grid grid-cols-4 gap-1">
            <For each={IO_PRIORITIES}>
              {(io) => (
                <button
                  type="button"
                  disabled={isLocked() || busyKey() !== null}
                  onClick={() => runAction(`io-${io}`, { pid: props.process.pid, ioPriority: io })}
                  class={cx(
                    "h-8 rounded-lg text-[11.5px] font-medium border transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed",
                    props.process.ioPriority === io
                      ? "bg-[var(--accent-soft-strong)] text-[var(--accent-text)] border-[rgb(var(--accent-rgb)/0.45)]"
                      : "bg-[var(--surface-2)] text-[var(--fg-muted)] border-[var(--border)] hover:text-[var(--fg)]",
                  )}
                >
                  {io === "VeryLow" ? "Very Low" : io}
                </button>
              )}
            </For>
          </div>
        </div>

        <div class="space-y-1.5">
          <span class="eyebrow">Memory Page Priority (M1–M5)</span>
          <div class="grid grid-cols-5 gap-1">
            <For each={MEM_PRIORITIES}>
              {(mp) => (
                <button
                  type="button"
                  title={mp.desc}
                  disabled={isLocked() || busyKey() !== null}
                  onClick={() => runAction(`mem-${mp.v}`, { pid: props.process.pid, memoryPriority: mp.v })}
                  class={cx(
                    "h-8 rounded-lg text-[11.5px] font-medium border transition-colors cursor-pointer disabled:opacity-50 disabled:cursor-not-allowed num",
                    props.process.memoryPriority === mp.v
                      ? "bg-[var(--accent-soft-strong)] text-[var(--accent-text)] border-[rgb(var(--accent-rgb)/0.45)]"
                      : "bg-[var(--surface-2)] text-[var(--fg-muted)] border-[var(--border)] hover:text-[var(--fg)]",
                  )}
                >
                  {mp.label}
                </button>
              )}
            </For>
          </div>
        </div>
      </div>

      {/* Topology-Aware Soft CPU Sets */}
      <Card well padding="sm" class="space-y-2.5">
        <div class="flex items-center justify-between">
          <span class="eyebrow flex items-center gap-1.5">
            <Cpu size={12} /> Soft CPU Sets (Topology)
          </span>
          <span class="text-[11px] text-[var(--fg-subtle)]">Thread Director Safe</span>
        </div>

        <div class="flex flex-wrap gap-1.5">
          <Button
            size="sm"
            variant={selectedPreset() === "default" ? "primary" : "default"}
            disabled={isLocked() || busyKey() === "cpuset"}
            onClick={() => void applyPreset("default")}
          >
            OS Default
          </Button>
          <Show when={topo()?.isHybrid}>
            <Button
              size="sm"
              variant={selectedPreset() === "pCores" ? "primary" : "default"}
              disabled={isLocked() || busyKey() === "cpuset"}
              onClick={() => void applyPreset("pCores")}
            >
              P-Cores
            </Button>
            <Button
              size="sm"
              variant={selectedPreset() === "eCores" ? "primary" : "default"}
              disabled={isLocked() || busyKey() === "cpuset"}
              onClick={() => void applyPreset("eCores")}
            >
              E-Cores
            </Button>
          </Show>
          <Show when={(topo()?.cacheDomains ?? 1) > 1}>
            <Button
              size="sm"
              variant={selectedPreset() === "ccd0" ? "primary" : "default"}
              disabled={isLocked() || busyKey() === "cpuset"}
              onClick={() => void applyPreset("ccd0")}
            >
              CCD 0
            </Button>
            <Button
              size="sm"
              variant={selectedPreset() === "ccd1" ? "primary" : "default"}
              disabled={isLocked() || busyKey() === "cpuset"}
              onClick={() => void applyPreset("ccd1")}
            >
              CCD 1
            </Button>
          </Show>
          <Button
            size="sm"
            variant={selectedPreset() === "noSmt" ? "primary" : "default"}
            disabled={isLocked() || busyKey() === "cpuset"}
            onClick={() => void applyPreset("noSmt")}
          >
            No-SMT
          </Button>
        </div>

        <Show when={(topo()?.cores.length ?? 0) > 0}>
          <div class="flex flex-wrap gap-1 pt-1">
            <For each={topo()?.cores ?? []}>
              {(core) => {
                const picked = () => selectedCores().includes(core.cpuSetId);
                return (
                  <button
                    type="button"
                    disabled={isLocked()}
                    title={`Core ${core.id} (${core.coreKind}, CCD ${core.cacheDomainId}${core.smtSibling ? ", SMT" : ""})`}
                    onClick={() => toggleCoreChip(core.cpuSetId)}
                    class={cx(
                      "num h-6 min-w-[30px] px-1.5 rounded-md text-[11px] border transition-colors cursor-pointer disabled:opacity-50",
                      picked()
                        ? "bg-[var(--accent)] text-[var(--accent-fg)] border-transparent font-semibold"
                        : "bg-[var(--surface-2)] text-[var(--fg-muted)] border-[var(--border)] hover:text-[var(--fg)]",
                    )}
                  >
                    {core.id}
                  </button>
                );
              }}
            </For>
          </div>
          <Show when={selectedPreset() === "custom" && selectedCores().length > 0}>
            <div class="flex justify-end pt-1">
              <Button
                size="sm"
                variant="primary"
                disabled={isLocked()}
                loading={busyKey() === "cpuset"}
                onClick={() => void runAction("cpuset", { pid: props.process.pid, cpuSetIds: selectedCores() })}
              >
                Apply {selectedCores().length} Core Set{selectedCores().length === 1 ? "" : "s"}
              </Button>
            </div>
          </Show>
        </Show>
      </Card>

      {/* Job Object CPU Rate Cap */}
      <Card well padding="sm" class="space-y-2.5">
        <div class="flex items-center justify-between">
          <span class="eyebrow flex items-center gap-1.5">
            <SlidersHorizontal size={12} /> Job Object CPU Rate Cap
          </span>
          <span class="num text-[12px] font-semibold text-[var(--accent-text)]">
            {capDraft() === 0 ? "Uncapped" : `${capDraft()}% max`}
          </span>
        </div>
        <Slider
          min={0}
          max={100}
          step={5}
          value={capDraft()}
          disabled={isLocked()}
          ariaLabel="Job Object CPU Rate Cap percentage"
          onInput={(v) => setCapDraft(v)}
          onChange={(v) => setCapDraft(v)}
        />
        <div class="flex items-center justify-between gap-2">
          <span class="text-[11px] text-[var(--fg-subtle)]">
            {capDraft() === 0 ? "0% clears the hard Job Object cap." : "Hard NT scheduler ceiling across all threads."}
          </span>
          <Button
            size="sm"
            variant="primary"
            disabled={isLocked()}
            loading={busyKey() === "cap"}
            onClick={() => void runAction("cap", { pid: props.process.pid, cpuCapPct: capDraft() })}
          >
            {capDraft() === 0 ? "Clear Cap" : `Cap ${capDraft()}%`}
          </Button>
        </div>
      </Card>

      {/* Per-App GPU Preference */}
      <Card well padding="sm" class="space-y-2">
        <div class="flex items-center justify-between">
          <span class="eyebrow flex items-center gap-1.5">
            <Monitor size={12} /> Per-App GPU Routing
          </span>
          <span class="text-[11px] text-[var(--fg-subtle)]">DirectX Preference</span>
        </div>
        <Segmented
          class="w-full grid grid-cols-3"
          ariaLabel="Per-App GPU Preference"
          value={currentGpuPref()}
          options={[
            { value: "0", label: "System", disabled: isLocked() },
            { value: "1", label: "iGPU Save", disabled: isLocked() },
            { value: "2", label: "dGPU High", disabled: isLocked() },
          ]}
          onChange={(v) => {
            setBusyKey("gpu");
            void props.arb.setAppGpuPreference(props.process.name, Number(v)).finally(() => setBusyKey(null));
          }}
        />
      </Card>

      {/* Save as Persistent Rule */}
      <div class="pt-1 mt-auto">
        <Button
          variant="primary"
          class="w-full"
          disabled={isLocked()}
          loading={savingRule()}
          onClick={() => void handleSaveRule()}
        >
          <BookmarkPlus size={15} /> Save as Persistent Rule
        </Button>
        <Show when={!isLocked()}>
          <p class="mt-1.5 text-center text-[11px] text-[var(--fg-subtle)] flex items-center justify-center gap-1">
            <Sparkles size={11} /> Persists across reboots & future instances of {props.process.name}
          </p>
        </Show>
        <Show when={isLocked()}>
          <p class="mt-1.5 text-center text-[11px] text-[var(--fg-subtle)] flex items-center justify-center gap-1">
            <ShieldAlert size={11} /> Rules cannot target shielded processes
          </p>
        </Show>
      </div>
    </Card>
  );
}
