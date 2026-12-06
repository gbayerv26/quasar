import { For, Show, createEffect, createMemo, createSignal } from "solid-js";
import {
  ArrowDown,
  ArrowUp,
  Cpu,
  Layers,
  Search,
  Shield,
  SlidersHorizontal,
  X,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { ProcessEntry } from "../types/arbiter";
import ProcessInspector from "../components/ProcessInspector";
import { Badge, Card, Chip, EmptyState, PageHeader, Segmented } from "../components/ui";
import { cx, fmtKbS, fmtMb, fmtPct, smartTrimGuard } from "../lib/format";

export interface ProcessesViewProps {
  arb: ArbiterApi;
  initialSelectedPid?: number | null;
}

type LensMode = "all" | "memory";
type FilterFlag = "highCpu" | "restrained" | "ecoQos" | "ruleActive" | "hideProtected";
type SortKey =
  | "name"
  | "cpuPct"
  | "workingSetMb"
  | "privateMb"
  | "io"
  | "pageFaultsPerSec"
  | "priority"
  | "memoryPriority";

const PRIO_RANK: Record<string, number> = {
  Idle: 1,
  BelowNormal: 2,
  Normal: 3,
  AboveNormal: 4,
  High: 5,
  Realtime: 6,
};

export default function ProcessesView(props: ProcessesViewProps) {
  const [search, setSearch] = createSignal("");
  const [lens, setLens] = createSignal<LensMode>("all");
  const [filters, setFilters] = createSignal<Set<FilterFlag>>(new Set());
  const [sortKey, setSortKey] = createSignal<SortKey>("cpuPct");
  const [sortDir, setSortDir] = createSignal<"asc" | "desc">("desc");
  const [selectedPid, setSelectedPid] = createSignal<number | null>(props.initialSelectedPid ?? null);

  createEffect(() => {
    if (props.initialSelectedPid != null) {
      setSelectedPid(props.initialSelectedPid);
    }
  });

  const toggleFilter = (flag: FilterFlag) => {
    setFilters((prev) => {
      const next = new Set(prev);
      if (next.has(flag)) next.delete(flag);
      else next.add(flag);
      return next;
    });
  };

  const clearFilters = () => setFilters(new Set<FilterFlag>());

  const onSort = (key: SortKey) => {
    if (sortKey() === key) {
      setSortDir((d) => (d === "desc" ? "asc" : "desc"));
    } else {
      setSortKey(key);
      setSortDir(key === "name" ? "asc" : "desc");
    }
  };

  const handleLensChange = (next: LensMode) => {
    setLens(next);
    if (next === "memory" && (sortKey() === "cpuPct" || sortKey() === "io" || sortKey() === "priority")) {
      setSortKey("workingSetMb");
      setSortDir("desc");
    }
  };

  const processes = createMemo(() => props.arb.snap()?.processes ?? []);
  const cfg = () => props.arb.config();

  const filtered = createMemo(() => {
    const q = search().trim().toLowerCase();
    const active = filters();
    const list = processes().filter((p) => {
      if (q && !p.name.toLowerCase().includes(q) && !String(p.pid).includes(q)) return false;
      if (active.has("highCpu") && p.cpuPct < 5) return false;
      if (active.has("restrained") && !p.restrainedByProbalance) return false;
      if (active.has("ecoQos") && !p.ecoQos) return false;
      if (active.has("ruleActive") && !p.matchedRuleId) return false;
      if (active.has("hideProtected") && (p.isProtected || p.pid <= 4)) return false;
      return true;
    });

    const key = sortKey();
    const mul = sortDir() === "asc" ? 1 : -1;
    return list.slice().sort((a, b) => {
      let diff = 0;
      switch (key) {
        case "name":
          diff = a.name.localeCompare(b.name);
          break;
        case "cpuPct":
          diff = a.cpuPct - b.cpuPct;
          break;
        case "workingSetMb":
          diff = a.workingSetMb - b.workingSetMb;
          break;
        case "privateMb":
          diff = a.privateMb - b.privateMb;
          break;
        case "io":
          diff = a.ioReadKbS + a.ioWriteKbS - (b.ioReadKbS + b.ioWriteKbS);
          break;
        case "pageFaultsPerSec":
          diff = a.pageFaultsPerSec - b.pageFaultsPerSec;
          break;
        case "priority":
          diff = (PRIO_RANK[a.priority] ?? 0) - (PRIO_RANK[b.priority] ?? 0);
          break;
        case "memoryPriority":
          diff = a.memoryPriority - b.memoryPriority;
          break;
      }
      return diff !== 0 ? diff * mul : a.pid - b.pid;
    });
  });

  const selectedProcess = createMemo<ProcessEntry | null>(() => {
    const pid = selectedPid();
    if (pid == null) return null;
    return processes().find((p) => p.pid === pid) ?? null;
  });

  const stats = createMemo(() => {
    const all = processes();
    let restrained = 0;
    let eco = 0;
    let ruled = 0;
    for (const p of all) {
      if (p.restrainedByProbalance) restrained++;
      if (p.ecoQos) eco++;
      if (p.matchedRuleId) ruled++;
    }
    return { total: all.length, restrained, eco, ruled };
  });

  const SortHeader = (p: { label: string; col: SortKey; align?: "left" | "right"; class?: string }) => (
    <th
      class={cx(
        "py-2.5 px-3 text-[11px] font-semibold uppercase tracking-wider text-[var(--fg-subtle)] select-none cursor-pointer hover:text-[var(--fg)] transition-colors",
        p.align === "right" ? "text-right" : "text-left",
        p.class,
      )}
      onClick={() => onSort(p.col)}
    >
      <span class={cx("inline-flex items-center gap-1", p.align === "right" && "justify-end")}>
        {p.label}
        <Show when={sortKey() === p.col}>
          <Show when={sortDir() === "asc"} fallback={<ArrowDown size={11} class="text-[var(--accent-text)]" />}>
            <ArrowUp size={11} class="text-[var(--accent-text)]" />
          </Show>
        </Show>
      </span>
    </th>
  );

  return (
    <div class="view-enter flex flex-col gap-4 h-full min-h-0">
      <PageHeader
        eyebrow="Pro Mode · Process Governor"
        title="Processes & Kernel Control"
        subtitle="Inspect live NT scheduler metrics, apply soft CPU Sets, Job Object caps, EcoQoS, and per-app GPU routing."
        actions={
          <div class="flex items-center gap-2 flex-wrap">
            <Badge tone="neutral">{stats().total} processes</Badge>
            <Show when={stats().restrained > 0}>
              <Badge tone="danger" dot>{stats().restrained} restrained</Badge>
            </Show>
            <Segmented<LensMode>
              ariaLabel="Process table lens"
              value={lens()}
              options={[
                { value: "all", label: "All Metrics", icon: <Cpu size={13} /> },
                { value: "memory", label: "Memory Focus", icon: <Layers size={13} /> },
              ]}
              onChange={handleLensChange}
            />
          </div>
        }
      />

      {/* Search & Composable Filter Chips */}
      <Card padding="sm" class="flex flex-wrap items-center justify-between gap-3">
        <div class="relative flex-1 min-w-[220px] max-w-sm">
          <Search
            size={15}
            class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--fg-subtle)]"
          />
          <input
            type="text"
            value={search()}
            onInput={(e) => setSearch(e.currentTarget.value)}
            placeholder="Filter by executable or PID..."
            aria-label="Filter processes"
            class="input pl-9 pr-8"
          />
          <Show when={search().length > 0}>
            <button
              type="button"
              onClick={() => setSearch("")}
              aria-label="Clear search"
              class="absolute right-2.5 top-1/2 -translate-y-1/2 text-[var(--fg-subtle)] hover:text-[var(--fg)] cursor-pointer"
            >
              <X size={14} />
            </button>
          </Show>
        </div>

        <div class="flex items-center gap-1.5 flex-wrap">
          <Chip active={filters().size === 0} onClick={clearFilters}>
            All
          </Chip>
          <Chip active={filters().has("highCpu")} onClick={() => toggleFilter("highCpu")}>
            High CPU
          </Chip>
          <Chip active={filters().has("restrained")} onClick={() => toggleFilter("restrained")}>
            Restrained ({stats().restrained})
          </Chip>
          <Chip active={filters().has("ecoQos")} onClick={() => toggleFilter("ecoQos")}>
            EcoQoS ({stats().eco})
          </Chip>
          <Chip active={filters().has("ruleActive")} onClick={() => toggleFilter("ruleActive")}>
            Rule Active ({stats().ruled})
          </Chip>
          <Chip active={filters().has("hideProtected")} onClick={() => toggleFilter("hideProtected")}>
            Hide Protected
          </Chip>
        </div>
      </Card>

      {/* Main Table + Inspector Split */}
      <div
        class={cx(
          "grid gap-4 flex-1 min-h-0",
          selectedProcess() ? "grid-cols-1 xl:grid-cols-[minmax(0,1fr)_390px]" : "grid-cols-1",
        )}
      >
        <Card padding="none" class="flex flex-col min-h-[420px] overflow-hidden">
          <div class="flex-1 overflow-y-auto overflow-x-hidden">
            <Show
              when={filtered().length > 0}
              fallback={
                <EmptyState
                  icon={<SlidersHorizontal size={20} />}
                  title="No matching processes"
                  description="Adjust your search query or clear one of the active filter chips."
                />
              }
            >
              <table class="w-full table-fixed border-collapse text-[12.5px]">
                <thead class="sticky top-0 z-10 bg-[var(--chrome)] border-b border-[var(--border)]">
                  <Show
                    when={lens() === "all"}
                    fallback={
                      <tr>
                        <SortHeader label="Process" col="name" class="w-[34%]" />
                        <SortHeader label="Working Set" col="workingSetMb" align="right" class="w-[15%]" />
                        <SortHeader label="Private" col="privateMb" align="right" class="w-[15%]" />
                        <SortHeader label="Faults/s" col="pageFaultsPerSec" align="right" class="w-[12%]" />
                        <SortHeader label="Mem Prio" col="memoryPriority" align="right" class="w-[10%]" />
                        <th class="py-2.5 px-3 text-right text-[11px] font-semibold uppercase tracking-wider text-[var(--fg-subtle)] w-[14%]">
                          SmartTrim
                        </th>
                      </tr>
                    }
                  >
                    <tr>
                      <SortHeader label="Process" col="name" class="w-[34%]" />
                      <SortHeader label="CPU %" col="cpuPct" align="right" class="w-[11%]" />
                      <SortHeader label="Memory" col="workingSetMb" align="right" class="w-[14%]" />
                      <SortHeader label="I/O Rate" col="io" align="right" class="w-[13%]" />
                      <SortHeader label="Priority" col="priority" align="left" class="w-[13%]" />
                      <th class="py-2.5 px-3 text-right text-[11px] font-semibold uppercase tracking-wider text-[var(--fg-subtle)] w-[15%]">
                        QoS / Cap
                      </th>
                    </tr>
                  </Show>
                </thead>
                <tbody class="divide-y divide-[var(--border)]">
                  <For each={filtered()}>
                    {(p) => {
                      const isSelected = () => selectedPid() === p.pid;
                      const ioTotal = () => p.ioReadKbS + p.ioWriteKbS;
                      const trimState = () => smartTrimGuard(p, cfg());
                      return (
                        <tr
                          onClick={() => setSelectedPid(p.pid)}
                          class={cx(
                            "cursor-pointer transition-colors",
                            isSelected()
                              ? "bg-[var(--accent-soft)]"
                              : "hover:bg-[var(--surface-2-hover)]",
                          )}
                        >
                          <td class="py-2 px-3 min-w-0">
                            <div class="flex items-center gap-2 min-w-0">
                              <Show when={p.isProtected}>
                                <Shield size={13} class="shrink-0 text-[var(--warn)]" />
                              </Show>
                              <div class="min-w-0 flex-1">
                                <div class="flex items-center gap-1.5 min-w-0">
                                  <span class="font-medium text-[var(--fg)] truncate">{p.name}</span>
                                  <Show when={p.isForeground}>
                                    <span
                                      class="h-1.5 w-1.5 rounded-full bg-[var(--accent)] shrink-0"
                                      title="Foreground window"
                                    />
                                  </Show>
                                  <Show when={p.restrainedByProbalance}>
                                    <Badge tone="danger" class="text-[10px] py-0 px-1.5">PB</Badge>
                                  </Show>
                                  <Show when={p.matchedRuleId}>
                                    <Badge tone="accent" class="text-[10px] py-0 px-1.5">Rule</Badge>
                                  </Show>
                                </div>
                                <div class="num text-[11px] text-[var(--fg-subtle)]">PID {p.pid}</div>
                              </div>
                            </div>
                          </td>

                          <Show
                            when={lens() === "all"}
                            fallback={
                              <>
                                <td class="py-2 px-3 text-right num font-medium text-[var(--fg)]">
                                  {fmtMb(p.workingSetMb)}
                                </td>
                                <td class="py-2 px-3 text-right num text-[var(--fg-muted)]">
                                  {fmtMb(p.privateMb)}
                                </td>
                                <td class="py-2 px-3 text-right num text-[var(--fg-muted)]">
                                  {p.pageFaultsPerSec.toFixed(0)}/s
                                </td>
                                <td class="py-2 px-3 text-right num text-[var(--fg)]">
                                  M{p.memoryPriority || "-"}
                                </td>
                                <td class="py-2 px-3 text-right">
                                  <Badge
                                    tone={
                                      trimState() === "Cold"
                                        ? "ok"
                                        : trimState() === "Warm"
                                          ? "warn"
                                          : trimState() === "Foreground" || trimState() === "Protected"
                                            ? "info"
                                            : "neutral"
                                    }
                                    class="text-[10.5px]"
                                  >
                                    {trimState()}
                                  </Badge>
                                </td>
                              </>
                            }
                          >
                            <td
                              class={cx(
                                "py-2 px-3 text-right num font-semibold",
                                p.cpuPct >= 25
                                  ? "text-[var(--danger)]"
                                  : p.cpuPct >= 8
                                    ? "text-[var(--warn)]"
                                    : "text-[var(--fg)]",
                              )}
                            >
                              {fmtPct(p.cpuPct)}
                            </td>
                            <td class="py-2 px-3 text-right num text-[var(--fg)]">{fmtMb(p.workingSetMb)}</td>
                            <td class="py-2 px-3 text-right num text-[var(--fg-muted)]">
                              {ioTotal() > 0.5 ? fmtKbS(ioTotal()) : "-"}
                            </td>
                            <td class="py-2 px-3 text-left text-[var(--fg-muted)] truncate">
                              {p.priority}
                            </td>
                            <td class="py-2 px-3 text-right">
                              <div class="inline-flex items-center justify-end gap-1 flex-wrap">
                                <Show when={p.ecoQos}>
                                  <Badge tone="ok" class="text-[10px] py-0 px-1.5">Eco</Badge>
                                </Show>
                                <Show when={p.cpuCapPct}>
                                  {(cap) => <Badge tone="info" class="text-[10px] py-0 px-1.5">{cap()}%</Badge>}
                                </Show>
                                <Show when={!p.ecoQos && !p.cpuCapPct}>
                                  <span class="text-[11px] text-[var(--fg-subtle)]">{p.ioPriority}</span>
                                </Show>
                              </div>
                            </td>
                          </Show>
                        </tr>
                      );
                    }}
                  </For>
                </tbody>
              </table>
            </Show>
          </div>
          <div class="px-3.5 py-2 border-t border-[var(--border)] bg-[var(--surface-2)] flex items-center justify-between text-[11.5px] text-[var(--fg-subtle)]">
            <span>Showing {filtered().length} of {processes().length} active processes</span>
            <span>Click any row to open the Kernel Process Inspector</span>
          </div>
        </Card>

        <Show when={selectedProcess()}>
          {(proc) => (
            <div class="min-h-0">
              <ProcessInspector
                arb={props.arb}
                process={proc()}
                onClose={() => setSelectedPid(null)}
              />
            </div>
          )}
        </Show>
      </div>
    </div>
  );
}
