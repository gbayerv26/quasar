import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import {
  Cpu,
  Monitor,
  Plus,
  RefreshCw,
  Rocket,
  Search,
  Shield,
  Sparkles,
  Trash2,
  X,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  Chip,
  EmptyState,
  Notice,
  PageHeader,
  Segmented,
  Switch,
} from "../components/ui";

export interface StartupViewProps {
  arb: ArbiterApi;
}

type StartupFilter = "all" | "enabled" | "high";

export default function StartupView(props: StartupViewProps) {
  const [search, setSearch] = createSignal("");
  const [filter, setFilter] = createSignal<StartupFilter>("all");
  const [busyKey, setBusyKey] = createSignal<string | null>(null);
  const [refreshing, setRefreshing] = createSignal(false);

  const [newGpuExe, setNewGpuExe] = createSignal("");
  const [newGpuPref, setNewGpuPref] = createSignal("2");

  const doRefresh = async () => {
    setRefreshing(true);
    try {
      await Promise.all([props.arb.refreshStartup(), props.arb.refreshGraphics()]);
    } finally {
      setRefreshing(false);
    }
  };

  onMount(() => {
    void doRefresh();
  });

  const items = () => props.arb.startupItems();
  const gfx = () => props.arb.graphicsState();

  const filteredItems = createMemo(() => {
    const q = search().trim().toLowerCase();
    const f = filter();
    return items().filter((it) => {
      if (f === "enabled" && !it.enabled) return false;
      if (f === "high" && it.impact.toLowerCase() !== "high") return false;
      if (q && !it.name.toLowerCase().includes(q) && !it.command.toLowerCase().includes(q)) return false;
      return true;
    });
  });

  const enabledCount = createMemo(() => items().filter((i) => i.enabled).length);
  const highImpactCount = createMemo(() => items().filter((i) => i.enabled && i.impact.toLowerCase() === "high").length);

  const runBusy = async (key: string, fn: () => Promise<unknown>) => {
    setBusyKey(key);
    try {
      await fn();
    } finally {
      setBusyKey(null);
    }
  };

  const handleAddGpuPref = async (e: SubmitEvent) => {
    e.preventDefault();
    const exe = newGpuExe().trim();
    if (!exe) {
      props.arb.pushToast("info", "Enter an executable path or filename", "Example: C:\\Program Files\\Blender\\blender.exe");
      return;
    }
    await runBusy("gpu-add", async () => {
      const res = await props.arb.setAppGpuPreference(exe, Number(newGpuPref()));
      if (res?.success) {
        setNewGpuExe("");
      }
    });
  };

  const statusBadge = (label: string, val: boolean | null | undefined) => (
    <div class="glass-well px-3.5 py-2.5 flex items-center justify-between gap-3">
      <span class="text-[12.5px] font-medium text-[var(--fg)]">{label}</span>
      <Badge tone={val === true ? "ok" : val === false ? "neutral" : "warn"} dot={val === true}>
        {val === true ? "Enabled" : val === false ? "Disabled" : "Unknown"}
      </Badge>
    </div>
  );

  return (
    <div class="view-enter flex flex-col gap-5 pb-6">
      <PageHeader
        eyebrow="Pro Mode · Boot & Graphics Routing"
        title="Startup Apps & Per-App GPU Governor"
        subtitle="Non-destructive Windows StartupApproved management for HKCU/HKLM Run entries, plus DirectX iGPU/dGPU routing."
        actions={
          <div class="flex items-center gap-2">
            <Badge tone="neutral">{enabledCount()} active at boot</Badge>
            <Show when={highImpactCount() > 0}>
              <Badge tone="warn">{highImpactCount()} High Impact</Badge>
            </Show>
            <Button size="sm" loading={refreshing()} onClick={() => void doRefresh()}>
              <RefreshCw size={13} /> Refresh
            </Button>
          </div>
        }
      />

      {/* Startup Apps Governor */}
      <Card padding="none" class="overflow-hidden">
        <div class="p-4 border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="text-[14px] font-semibold text-[var(--fg)] flex items-center gap-2">
              <Rocket size={15} class="text-[var(--accent-text)]" /> Startup Apps Governor
            </h3>
            <p class="text-[12px] text-[var(--fg-muted)]">
              Uses native Windows <span class="num">StartupApproved</span> flags so disabled entries stay intact and can
              be re-enabled anytime.
            </p>
          </div>

          <div class="flex items-center gap-2 flex-wrap">
            <div class="relative w-56">
              <Search
                size={14}
                class="pointer-events-none absolute left-3 top-1/2 -translate-y-1/2 text-[var(--fg-subtle)]"
              />
              <input
                type="text"
                value={search()}
                onInput={(e) => setSearch(e.currentTarget.value)}
                placeholder="Search startup apps..."
                aria-label="Search startup apps"
                class="input pl-9 pr-7 h-8 text-[12.5px]"
              />
              <Show when={search().length > 0}>
                <button
                  type="button"
                  onClick={() => setSearch("")}
                  aria-label="Clear search"
                  class="absolute right-2 top-1/2 -translate-y-1/2 text-[var(--fg-subtle)] hover:text-[var(--fg)] cursor-pointer"
                >
                  <X size={13} />
                </button>
              </Show>
            </div>
            <Chip active={filter() === "all"} onClick={() => setFilter("all")}>
              All ({items().length})
            </Chip>
            <Chip active={filter() === "enabled"} onClick={() => setFilter("enabled")}>
              Enabled ({enabledCount()})
            </Chip>
            <Chip active={filter() === "high"} onClick={() => setFilter("high")}>
              High Impact
            </Chip>
          </div>
        </div>

        <Show
          when={filteredItems().length > 0}
          fallback={
            <EmptyState
              icon={<Rocket size={20} />}
              title="No matching startup entries"
              description="Try clearing the search query or switching the filter chip."
            />
          }
        >
          <div class="divide-y divide-[var(--border)]">
            <For each={filteredItems()}>
              {(item) => {
                const impactTone = () => {
                  const imp = item.impact.toLowerCase();
                  if (imp === "high") return "danger" as const;
                  if (imp === "medium") return "warn" as const;
                  return "ok" as const;
                };
                return (
                  <div class="px-4 py-3 flex items-center justify-between gap-4 hover:bg-[var(--surface-2-hover)] transition-colors">
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-2 flex-wrap">
                        <Show when={item.isProtected}>
                          <Shield size={13} class="text-[var(--warn)] shrink-0" />
                        </Show>
                        <span class="text-[13px] font-semibold text-[var(--fg)] truncate">{item.name}</span>
                        <Badge tone="neutral" class="text-[10.5px]">{item.location}</Badge>
                        <Badge tone={impactTone()} class="text-[10.5px]">{item.impact} Impact</Badge>
                        <Show when={item.isProtected}>
                          <Badge tone="warn" class="text-[10.5px]">Protected OS</Badge>
                        </Show>
                      </div>
                      <div
                        class="num text-[11.5px] text-[var(--fg-subtle)] truncate mt-0.5"
                        title={item.command}
                      >
                        {item.command}
                      </div>
                    </div>

                    <div class="flex items-center gap-3 shrink-0">
                      <span class="text-[11.5px] text-[var(--fg-muted)]">
                        {item.enabled ? "Enabled" : "Disabled"}
                      </span>
                      <Switch
                        label={`Toggle startup item ${item.name}`}
                        checked={item.enabled}
                        disabled={item.isProtected || busyKey() === `st-${item.id}`}
                        onChange={(v) =>
                          void runBusy(`st-${item.id}`, () => props.arb.setStartupItemEnabled(item.id, v))
                        }
                      />
                    </div>
                  </div>
                );
              }}
            </For>
          </div>
        </Show>
      </Card>

      {/* Per-App GPU Routing & System Graphics */}
      <Card class="space-y-4">
        <CardHeader
          icon={<Monitor size={17} />}
          title="Per-App GPU Routing & System Graphics"
          subtitle="Read-only Windows 11 graphics kernel flags and DirectX UserGpuPreferences per executable."
        />

        <div class="grid grid-cols-1 sm:grid-cols-3 gap-3">
          {statusBadge("Hardware-Accelerated GPU Scheduling (HAGS)", gfx()?.hagsEnabled)}
          {statusBadge("Core Isolation / Memory Integrity (VBS-HVCI)", gfx()?.vbsHvciEnabled)}
          {statusBadge("Windows 11 Game Mode", gfx()?.gameModeEnabled)}
        </div>

        <Notice tone="info" title="Hybrid Laptop & Dual-GPU Efficiency">
          Route background browsers, Electron apps, and terminals to <span class="font-semibold">Power Saving (iGPU)</span>{" "}
          to keep discrete GPUs asleep, while pinning 3D tools and games to{" "}
          <span class="font-semibold">High Performance (dGPU)</span>.
        </Notice>

        <form onSubmit={(e) => void handleAddGpuPref(e)} class="glass-well p-3 grid grid-cols-1 sm:grid-cols-12 gap-2.5 items-center">
          <div class="sm:col-span-6">
            <input
              type="text"
              value={newGpuExe()}
              onInput={(e) => setNewGpuExe(e.currentTarget.value)}
              placeholder="Executable path or name (e.g. C:\Program Files\Blender\blender.exe)"
              aria-label="Executable path for GPU preference"
              class="input h-9 text-[12.5px]"
            />
          </div>
          <div class="sm:col-span-4">
            <Segmented
              class="w-full grid grid-cols-2"
              ariaLabel="New App GPU Preference"
              value={newGpuPref()}
              options={[
                { value: "1", label: "iGPU Save" },
                { value: "2", label: "dGPU High" },
              ]}
              onChange={setNewGpuPref}
            />
          </div>
          <div class="sm:col-span-2">
            <Button type="submit" variant="primary" size="sm" class="w-full h-9" loading={busyKey() === "gpu-add"}>
              <Plus size={13} /> Assign
            </Button>
          </div>
        </form>

        <Show
          when={(gfx()?.appPreferences.length ?? 0) > 0}
          fallback={
            <EmptyState
              icon={<Cpu size={18} />}
              title="No Per-App GPU Overrides Configured"
              description="Assign an executable above (or from the Process Inspector) to route it to your iGPU or dGPU."
            />
          }
        >
          <div class="divide-y divide-[var(--border)]">
            <For each={gfx()?.appPreferences ?? []}>
              {(pref) => {
                const fileName = () => pref.exePath.split(/[/\\]/).pop() || pref.exePath;
                return (
                  <div class="py-3 flex flex-wrap items-center justify-between gap-3">
                    <div class="min-w-0 flex-1">
                      <div class="flex items-center gap-2">
                        <Sparkles size={13} class="text-[var(--accent-text)] shrink-0" />
                        <span class="text-[13px] font-semibold text-[var(--fg)] truncate">{fileName()}</span>
                      </div>
                      <div class="num text-[11px] text-[var(--fg-subtle)] truncate mt-0.5" title={pref.exePath}>
                        {pref.exePath}
                      </div>
                    </div>

                    <div class="flex items-center gap-2 shrink-0">
                      <Segmented
                        ariaLabel={`GPU preference for ${fileName()}`}
                        value={String(pref.preference)}
                        options={[
                          { value: "0", label: "System" },
                          { value: "1", label: "iGPU" },
                          { value: "2", label: "dGPU" },
                        ]}
                        onChange={(v) =>
                          void runBusy(`gpu-${pref.exePath}`, () =>
                            props.arb.setAppGpuPreference(pref.exePath, Number(v)),
                          )
                        }
                      />
                      <Button
                        size="sm"
                        variant="ghost"
                        title="Reset to System Default"
                        loading={busyKey() === `gpu-rm-${pref.exePath}`}
                        onClick={() =>
                          void runBusy(`gpu-rm-${pref.exePath}`, () =>
                            props.arb.setAppGpuPreference(pref.exePath, 0),
                          )
                        }
                      >
                        <Trash2 size={13} />
                      </Button>
                    </div>
                  </div>
                );
              }}
            </For>
          </div>
        </Show>
      </Card>
    </div>
  );
}
