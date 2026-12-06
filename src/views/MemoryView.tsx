import { For, Show, createMemo, createSignal } from "solid-js";
import {
  AlertTriangle,
  ArrowDown,
  ArrowUp,
  ExternalLink,
  Layers,
  MemoryStick,
  Scissors,
  Search,
  ShieldCheck,
  Sparkles,
  Trash2,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  Meter,
  Notice,
  PageHeader,
  SettingRow,
  Slider,
  Switch,
  loadTone,
} from "../components/ui";
import { fmtMb, fmtPct, smartTrimGuard } from "../lib/format";

export interface MemoryViewProps {
  arb: ArbiterApi;
  onInspectProcess: (pid: number) => void;
}

type MemSortKey = "workingSetMb" | "privateMb" | "pageFaultsPerSec" | "memoryPriority" | "name";

export default function MemoryView(props: MemoryViewProps) {
  const [search, setSearch] = createSignal("");
  const [sortKey, setSortKey] = createSignal<MemSortKey>("workingSetMb");
  const [sortDir, setSortDir] = createSignal<"asc" | "desc">("desc");
  const [confirmEmergency, setConfirmEmergency] = createSignal(false);
  const [busyMode, setBusyMode] = createSignal<string | null>(null);
  const [busyPid, setBusyPid] = createSignal<number | null>(null);

  const mem = () => props.arb.snap()?.memory;
  const cfg = () => props.arb.config();
  const isElevated = () => !!props.arb.privilege()?.isElevated;

  const segments = createMemo(() => {
    const m = mem();
    if (!m || m.totalMb <= 0) return [];
    const total = m.totalMb;
    const kernel = m.kernelPagedMb + m.kernelNonpagedMb;
    const active = Math.max(0, m.usedMb - kernel);
    return [
      { label: "Active Working Set", mb: active, pct: (active / total) * 100, color: "var(--accent)" },
      { label: "Kernel Pool", mb: kernel, pct: (kernel / total) * 100, color: "var(--info)" },
      { label: "Modified", mb: m.modifiedMb, pct: (m.modifiedMb / total) * 100, color: "var(--warn)" },
      { label: "Cached Standby", mb: m.cachedStandbyMb, pct: (m.cachedStandbyMb / total) * 100, color: "var(--ok)" },
      { label: "Free / Zeroed", mb: m.freeZeroMb, pct: (m.freeZeroMb / total) * 100, color: "var(--surface-strong)" },
    ];
  });

  const standbyBuckets = createMemo(() => {
    const arr = mem()?.standbyByPriorityMb ?? [0, 0, 0, 0, 0, 0, 0, 0];
    const maxMb = Math.max(64, ...arr);
    return arr.slice(0, 8).map((mb, prio) => ({
      prio,
      mb,
      pct: (mb / maxMb) * 100,
      isLow: prio <= 4,
    }));
  });

  const lowStandbyMb = createMemo(() => {
    const arr = mem()?.standbyByPriorityMb ?? [];
    return arr.slice(0, 5).reduce((a, b) => a + b, 0);
  });

  const topConsumers = createMemo(() => {
    const procs = props.arb.snap()?.processes ?? [];
    const q = search().trim().toLowerCase();
    const filtered = q
      ? procs.filter((p) => p.name.toLowerCase().includes(q) || String(p.pid).includes(q))
      : procs;
    const key = sortKey();
    const mul = sortDir() === "asc" ? 1 : -1;
    return filtered
      .slice()
      .sort((a, b) => {
        const diff =
          key === "name"
            ? a.name.localeCompare(b.name)
            : key === "workingSetMb"
              ? a.workingSetMb - b.workingSetMb
              : key === "privateMb"
                ? a.privateMb - b.privateMb
                : key === "pageFaultsPerSec"
                  ? a.pageFaultsPerSec - b.pageFaultsPerSec
                  : a.memoryPriority - b.memoryPriority;
        return diff !== 0 ? diff * mul : b.workingSetMb - a.workingSetMb;
      })
      .slice(0, 25);
  });

  const toggleSort = (key: MemSortKey) => {
    if (sortKey() === key) setSortDir((d) => (d === "desc" ? "asc" : "desc"));
    else {
      setSortKey(key);
      setSortDir(key === "name" ? "asc" : "desc");
    }
  };

  const runReclaim = async (mode: "smartTrimCold" | "purgeLowPriorityStandby" | "purgeStandbyEmergency") => {
    setBusyMode(mode);
    setConfirmEmergency(false);
    try {
      await props.arb.runMemoryReclaim(mode);
    } finally {
      setBusyMode(null);
    }
  };

  const quickProcessAction = async (pid: number, kind: "demote" | "trim") => {
    setBusyPid(pid);
    try {
      await props.arb.applyProcessAction(
        kind === "demote" ? { pid, memoryPriority: 2 } : { pid, trimWorkingSet: true },
      );
    } finally {
      setBusyPid(null);
    }
  };

  return (
    <div class="view-enter flex flex-col gap-5 pb-6">
      <PageHeader
        eyebrow="Pro Mode · SmartTrim 2.5"
        title="Memory & Standby List Governance"
        subtitle="Anti-thrash memory management: demotes cold background processes to MEMORY_PRIORITY_LOW before guarded working-set reclamation."
        actions={
          <Show when={mem()}>
            {(m) => (
              <Badge tone={loadTone(m().loadPct, 75, 88)} dot>
                {m().loadPct}% Physical Load ({fmtMb(m().usedMb)} / {fmtMb(m().totalMb)})
              </Badge>
            )}
          </Show>
        }
      />

      {/* Physical RAM Stacked Composition */}
      <Card>
        <CardHeader
          icon={<MemoryStick size={17} />}
          title="Physical RAM & Commit Composition"
          subtitle={
            mem()
              ? `Available: ${fmtMb(mem()!.availableMb)} · Commit Charge: ${fmtMb(mem()!.commitUsedMb)} / ${fmtMb(mem()!.commitLimitMb)}`
              : "Sampling NT Memory Manager..."
          }
          action={
            <Show when={mem()}>
              {(m) => <span class="num text-[18px] font-semibold text-[var(--fg)]">{fmtPct(m().loadPct, 0)}</span>}
            </Show>
          }
        />

        <div class="h-4 w-full rounded-full overflow-hidden flex bg-[var(--surface-2)] border border-[var(--border)]">
          <For each={segments()}>
            {(seg) => (
              <div
                title={`${seg.label}: ${fmtMb(seg.mb)} (${seg.pct.toFixed(1)}%)`}
                style={{ width: `${Math.max(seg.pct, 0)}%`, background: seg.color }}
                class="h-full transition-all duration-500"
              />
            )}
          </For>
        </div>

        <div class="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-5 gap-2.5 mt-4">
          <For each={segments()}>
            {(seg) => (
              <div class="glass-well px-3 py-2">
                <div class="flex items-center gap-1.5 text-[11.5px] text-[var(--fg-muted)]">
                  <span class="h-2 w-2 rounded-full shrink-0" style={{ background: seg.color }} />
                  <span class="truncate">{seg.label}</span>
                </div>
                <div class="num text-[14px] font-semibold text-[var(--fg)] mt-0.5">{fmtMb(seg.mb)}</div>
              </div>
            )}
          </For>
        </div>

        <Show when={mem()}>
          {(m) => {
            const commitPct = () => (m().commitLimitMb > 0 ? (m().commitUsedMb / m().commitLimitMb) * 100 : 0);
            return (
              <div class="mt-4 pt-3 border-t border-[var(--border)] flex flex-col gap-1.5">
                <div class="flex items-center justify-between text-[12px]">
                  <span class="text-[var(--fg-muted)]">Virtual Commit Charge (RAM + Pagefile)</span>
                  <span class="num text-[var(--fg)]">
                    {fmtMb(m().commitUsedMb)} / {fmtMb(m().commitLimitMb)} ({fmtPct(commitPct(), 0)})
                  </span>
                </div>
                <Meter value={commitPct()} tone={loadTone(commitPct(), 75, 90)} height={6} />
              </div>
            );
          }}
        </Show>
      </Card>

      {/* 8-Priority Standby List + SmartTrim Policy */}
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
        <Card class="lg:col-span-7 flex flex-col justify-between gap-4">
          <div>
            <CardHeader
              icon={<Layers size={17} />}
              title="Windows 8-Priority Standby List (P0–P7)"
              subtitle="Pages P0–P4 are cold/demoted caches safe to reclaim; P5–P7 hold active warm file caches."
              action={
                <Show when={mem()?.standbyBreakdownAvailable}>
                  <Badge tone="ok">Low P0–P4: {fmtMb(lowStandbyMb())}</Badge>
                </Show>
              }
            />

            <Show
              when={mem()?.standbyBreakdownAvailable}
              fallback={
                <Notice
                  tone="info"
                  title="Per-Priority Standby Telemetry Requires Elevation"
                  action={
                    <Show when={!isElevated()}>
                      <Button size="sm" variant="primary" onClick={() => void props.arb.requestElevation()}>
                        Restart Elevated (UAC)
                      </Button>
                    </Show>
                  }
                >
                  Total Standby Cache is <span class="num font-semibold">{fmtMb(mem()?.cachedStandbyMb ?? 0)}</span>.
                  Querying individual P0–P7 Standby buckets via <span class="num">NtQuerySystemInformation(80)</span>{" "}
                  requires Administrator elevation (<span class="num">SeProfileSingleProcessPrivilege</span>).
                </Notice>
              }
            >
              <div class="grid grid-cols-8 gap-2 items-end h-44 pt-4 px-1">
                <For each={standbyBuckets()}>
                  {(b) => (
                    <div class="flex flex-col items-center gap-1.5 h-full justify-end">
                      <span class="num text-[10.5px] text-[var(--fg-muted)]">
                        {b.mb >= 1024 ? `${(b.mb / 1024).toFixed(1)}G` : `${Math.round(b.mb)}M`}
                      </span>
                      <div class="w-full flex-1 flex items-end bg-[var(--surface-2)] rounded-lg p-1 border border-[var(--border)]">
                        <div
                          class="w-full rounded-md transition-all duration-500"
                          style={{
                            height: `${Math.max(4, b.pct)}%`,
                            background: b.isLow ? "var(--ok)" : "var(--accent)",
                          }}
                        />
                      </div>
                      <span class="num text-[11px] font-semibold text-[var(--fg)]">P{b.prio}</span>
                    </div>
                  )}
                </For>
              </div>
            </Show>
          </div>

          <Notice tone="neutral" title="Anti-Thrash Principle">
            Unlike legacy RAM cleaners that blindly wipe warm P5–P7 caches (causing hard NVMe page-fault storms),
            SmartTrim 2.5 demotes cold idle apps to <span class="num">M2</span> first and trims only when page-fault
            velocity stays below your guard threshold.
          </Notice>

          {/* Guarded Manual Reclaim Actions */}
          <div class="space-y-2.5 pt-2 border-t border-[var(--border)]">
            <div class="flex flex-wrap gap-2">
              <Button
                variant="primary"
                size="sm"
                loading={busyMode() === "smartTrimCold"}
                onClick={() => void runReclaim("smartTrimCold")}
              >
                <Sparkles size={14} /> SmartTrim Cold Processes
              </Button>
              <Button
                size="sm"
                loading={busyMode() === "purgeLowPriorityStandby"}
                onClick={() => void runReclaim("purgeLowPriorityStandby")}
              >
                <Scissors size={14} /> Purge Low-Priority Standby (P0–P4)
              </Button>
              <Show when={!confirmEmergency()}>
                <Button
                  size="sm"
                  variant="danger"
                  disabled={busyMode() !== null}
                  onClick={() => setConfirmEmergency(true)}
                >
                  <Trash2 size={14} /> Emergency Full Standby Purge
                </Button>
              </Show>
            </div>

            <Show when={confirmEmergency()}>
              <Notice
                tone="danger"
                title="Confirm Emergency Full Standby Purge?"
                action={
                  <div class="flex items-center gap-2">
                    <Button size="sm" onClick={() => setConfirmEmergency(false)}>
                      Cancel
                    </Button>
                    <Button
                      size="sm"
                      variant="danger"
                      loading={busyMode() === "purgeStandbyEmergency"}
                      onClick={() => void runReclaim("purgeStandbyEmergency")}
                    >
                      <AlertTriangle size={13} /> Confirm Purge
                    </Button>
                  </div>
                }
              >
                Flushes all P0–P7 standby pages immediately. Active apps may experience temporary disk reads while
                rebuilding warm file caches.
              </Notice>
            </Show>
          </div>
        </Card>

        {/* SmartTrim 2.5 Policy Controls */}
        <Card class="lg:col-span-5">
          <CardHeader
            icon={<ShieldCheck size={17} />}
            title="SmartTrim 2.5 Policy"
            subtitle="Automated cold-memory governance with page-fault velocity protection."
          />

          <Show when={cfg()}>
            {(c) => (
              <div class="divide-y divide-[var(--border)]">
                <SettingRow
                  label="Enable SmartTrim 2.5"
                  description="Automatically demote & safely trim cold background hogs under RAM pressure."
                  control={
                    <Switch
                      label="Enable SmartTrim 2.5"
                      checked={c().smartTrimEnabled}
                      onChange={(v) => void props.arb.updateConfig({ smartTrimEnabled: v })}
                    />
                  }
                />

                <div class="py-3 space-y-2">
                  <div class="flex items-center justify-between text-[13px]">
                    <span class="font-medium text-[var(--fg)]">RAM Pressure Threshold</span>
                    <span class="num font-semibold text-[var(--accent-text)]">{c().smartTrimPressurePct}%</span>
                  </div>
                  <Slider
                    min={50}
                    max={95}
                    step={1}
                    value={c().smartTrimPressurePct}
                    disabled={!c().smartTrimEnabled}
                    ariaLabel="SmartTrim pressure threshold"
                    onChange={(v) => void props.arb.updateConfig({ smartTrimPressurePct: v })}
                  />
                  <p class="text-[11.5px] text-[var(--fg-muted)]">
                    Stage 1 demotion starts at this load; Stage 2 guarded trims activate at +5%.
                  </p>
                </div>

                <div class="py-3 space-y-2">
                  <div class="flex items-center justify-between text-[13px]">
                    <span class="font-medium text-[var(--fg)]">Minimum Working Set</span>
                    <span class="num font-semibold text-[var(--accent-text)]">
                      {Math.round(c().smartTrimMinWorkingSetMb)} MB
                    </span>
                  </div>
                  <Slider
                    min={64}
                    max={2048}
                    step={64}
                    value={c().smartTrimMinWorkingSetMb}
                    disabled={!c().smartTrimEnabled}
                    ariaLabel="SmartTrim minimum working set MB"
                    onChange={(v) => void props.arb.updateConfig({ smartTrimMinWorkingSetMb: v })}
                  />
                  <p class="text-[11.5px] text-[var(--fg-muted)]">
                    Processes smaller than this are left untouched.
                  </p>
                </div>

                <div class="py-3 space-y-2">
                  <div class="flex items-center justify-between text-[13px]">
                    <span class="font-medium text-[var(--fg)]">Max Page Faults/s (Anti-Thrash Guard)</span>
                    <span class="num font-semibold text-[var(--accent-text)]">
                      {c().smartTrimMaxFaultsPerSec.toFixed(0)}/s
                    </span>
                  </div>
                  <Slider
                    min={1}
                    max={50}
                    step={1}
                    value={c().smartTrimMaxFaultsPerSec}
                    disabled={!c().smartTrimEnabled}
                    ariaLabel="SmartTrim maximum page faults per second"
                    onChange={(v) => void props.arb.updateConfig({ smartTrimMaxFaultsPerSec: v })}
                  />
                  <p class="text-[11.5px] text-[var(--fg-muted)]">
                    Processes faulting faster than this are classified Warm and never trimmed.
                  </p>
                </div>
              </div>
            )}
          </Show>
        </Card>
      </div>

      {/* Process Memory Explorer (Top 25) */}
      <Card padding="none" class="overflow-hidden">
        <div class="p-4 border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="text-[14px] font-semibold text-[var(--fg)]">Process Memory Explorer (Top 25)</h3>
            <p class="text-[12px] text-[var(--fg-muted)]">
              Demote cold bloat, trim working sets, or jump straight into the Process Inspector.
            </p>
          </div>
          <div class="relative w-full sm:w-64">
            <Search
              size={14}
              class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--fg-subtle)]"
            />
            <input
              type="text"
              value={search()}
              onInput={(e) => setSearch(e.currentTarget.value)}
              placeholder="Search memory consumers..."
              aria-label="Search memory consumers"
              class="input pl-9 h-8 text-[12.5px]"
            />
          </div>
        </div>

        <div class="overflow-x-auto">
          <table class="w-full border-collapse text-[12.5px]">
            <thead class="bg-[var(--surface-2)] border-b border-[var(--border)] text-[11px] uppercase tracking-wider text-[var(--fg-subtle)]">
              <tr>
                <th class="py-2.5 px-3 text-left cursor-pointer" onClick={() => toggleSort("name")}>
                  Process
                </th>
                <th class="py-2.5 px-3 text-right cursor-pointer" onClick={() => toggleSort("workingSetMb")}>
                  <span class="inline-flex items-center gap-1">
                    Working Set
                    <Show when={sortKey() === "workingSetMb"}>
                      {sortDir() === "asc" ? <ArrowUp size={11} /> : <ArrowDown size={11} />}
                    </Show>
                  </span>
                </th>
                <th class="py-2.5 px-3 text-right cursor-pointer" onClick={() => toggleSort("privateMb")}>
                  Private
                </th>
                <th class="py-2.5 px-3 text-right cursor-pointer" onClick={() => toggleSort("pageFaultsPerSec")}>
                  Faults/s
                </th>
                <th class="py-2.5 px-3 text-right cursor-pointer" onClick={() => toggleSort("memoryPriority")}>
                  Prio
                </th>
                <th class="py-2.5 px-3 text-left">Guard</th>
                <th class="py-2.5 px-3 text-right">Actions</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-[var(--border)]">
              <For each={topConsumers()}>
                {(p) => {
                  const guard = () => smartTrimGuard(p, cfg());
                  const locked = () => p.isProtected || p.pid <= 4;
                  return (
                    <tr class="hover:bg-[var(--surface-2-hover)] transition-colors">
                      <td class="py-2 px-3">
                        <div class="font-medium text-[var(--fg)] truncate max-w-[200px]">{p.name}</div>
                        <div class="num text-[11px] text-[var(--fg-subtle)]">PID {p.pid}</div>
                      </td>
                      <td class="py-2 px-3 text-right num font-semibold text-[var(--fg)]">{fmtMb(p.workingSetMb)}</td>
                      <td class="py-2 px-3 text-right num text-[var(--fg-muted)]">{fmtMb(p.privateMb)}</td>
                      <td class="py-2 px-3 text-right num text-[var(--fg-muted)]">
                        {p.pageFaultsPerSec.toFixed(1)}/s
                      </td>
                      <td class="py-2 px-3 text-right num text-[var(--fg)]">M{p.memoryPriority || "-"}</td>
                      <td class="py-2 px-3">
                        <Badge
                          tone={
                            guard() === "Cold"
                              ? "ok"
                              : guard() === "Warm"
                                ? "warn"
                                : guard() === "Protected" || guard() === "Foreground"
                                  ? "info"
                                  : "neutral"
                          }
                        >
                          {guard()}
                        </Badge>
                      </td>
                      <td class="py-2 px-3 text-right">
                        <div class="inline-flex items-center gap-1.5">
                          <Button
                            size="sm"
                            disabled={locked() || busyPid() === p.pid}
                            onClick={() => void quickProcessAction(p.pid, "demote")}
                          >
                            Demote
                          </Button>
                          <Button
                            size="sm"
                            disabled={locked() || busyPid() === p.pid}
                            onClick={() => void quickProcessAction(p.pid, "trim")}
                          >
                            Trim
                          </Button>
                          <Button
                            size="sm"
                            variant="ghost"
                            onClick={() => props.onInspectProcess(p.pid)}
                          >
                            Inspect <ExternalLink size={12} />
                          </Button>
                        </div>
                      </td>
                    </tr>
                  );
                }}
              </For>
            </tbody>
          </table>
        </div>
      </Card>
    </div>
  );
}
