import { For, Show, createMemo, createSignal, onMount } from "solid-js";
import {
  Activity,
  CheckCircle2,
  Database,
  HardDrive,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Thermometer,
  Trash2,
  Zap,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  EmptyState,
  Meter,
  Notice,
  PageHeader,
  SettingRow,
  Switch,
  loadTone,
} from "../components/ui";
import { fmtMb, fmtMbS } from "../lib/format";

export interface StorageViewProps {
  arb: ArbiterApi;
}

export default function StorageView(props: StorageViewProps) {
  const [refreshing, setRefreshing] = createSignal(false);
  const [busyAction, setBusyAction] = createSignal<string | null>(null);
  const [includeShader, setIncludeShader] = createSignal(true);

  const doRefresh = async () => {
    setRefreshing(true);
    try {
      await props.arb.refreshStorage();
    } finally {
      setRefreshing(false);
    }
  };

  onMount(() => {
    void doRefresh();
  });

  const report = () => props.arb.storageHealth();
  const live = () => props.arb.snap()?.storage;

  const totalReclaimableMb = createMemo(() => {
    const r = report();
    if (!r) return 0;
    return r.reclaimableTempMb + r.reclaimableWinTempMb + (includeShader() ? r.reclaimableShaderMb : 0);
  });

  const lastAccessDisabled = createMemo(() => {
    const v = report()?.disableLastAccess;
    return v === 1 || v === 3;
  });

  const runBusy = async (key: string, fn: () => Promise<unknown>) => {
    setBusyAction(key);
    try {
      await fn();
    } finally {
      setBusyAction(null);
    }
  };

  return (
    <div class="view-enter flex flex-col gap-5 pb-6">
      <PageHeader
        eyebrow="Pro Mode · SSD & NVMe Intelligence"
        title="Storage Health, BypassIO & NTFS Hygiene"
        subtitle="NVMe SMART telemetry, DirectStorage BypassIO filter diagnostics, strict ReTrim-only SSD care, and dry-run safe cache cleanup."
        actions={
          <div class="flex items-center gap-2">
            <Show when={live()}>
              {(l) => (
                <Badge tone="info">
                  <Activity size={12} /> R {fmtMbS(l().readMbS)} · W {fmtMbS(l().writeMbS)}
                </Badge>
              )}
            </Show>
            <Button size="sm" loading={refreshing()} onClick={() => void doRefresh()}>
              <RefreshCw size={13} /> Refresh SMART
            </Button>
          </div>
        }
      />

      {/* Strict SSD Protection Invariant Banner */}
      <Notice tone="ok" title="Strict SSD Endurance Guarantee: ReTrim ONLY on SSDs (Never Defrag)">
        Quasar inspects physical drive media descriptors before every volume action. Solid-State Drives (NVMe & SATA
        SSDs) receive <span class="num font-semibold">ReTrim (/L)</span> exclusively to maintain sustained write speed
        without wasting NAND write cycles. Traditional defragmentation (<span class="num font-semibold">/O</span>) is
        strictly limited to mechanical spinning HDDs.
      </Notice>

      {/* Physical Drives & NVMe SMART Cards */}
      <section class="space-y-3">
        <div class="flex items-center justify-between">
          <h2 class="eyebrow">Physical Drives & NVMe SMART Telemetry</h2>
          <span class="text-[12px] text-[var(--fg-subtle)]">
            {report()?.drives.length ?? 0} physical drive{(report()?.drives.length ?? 0) === 1 ? "" : "s"} detected
          </span>
        </div>

        <Show
          when={(report()?.drives.length ?? 0) > 0}
          fallback={
            <Card>
              <EmptyState
                icon={<HardDrive size={20} />}
                title="Querying Physical Storage Descriptors"
                description="Click Refresh SMART to inspect NVMe/SATA drives, temperatures, wear level, and write cache."
              />
            </Card>
          }
        >
          <div class="grid grid-cols-1 md:grid-cols-2 gap-4">
            <For each={report()?.drives ?? []}>
              {(d) => {
                const tempTone = () => {
                  if (d.tempC == null) return "neutral" as const;
                  const warn = d.tempWarningC ?? 68;
                  if (d.tempC >= warn) return "danger" as const;
                  if (d.tempC >= warn - 10) return "warn" as const;
                  return "ok" as const;
                };
                const wearTone = () => {
                  if (d.wearPct == null) return "neutral" as const;
                  return loadTone(d.wearPct, 70, 90);
                };
                return (
                  <Card lift>
                    <CardHeader
                      icon={<HardDrive size={17} />}
                      eyebrow={`PhysicalDrive${d.index} · ${d.busType}`}
                      title={d.model}
                      action={
                        <Badge tone={d.isSsd ? "accent" : "neutral"}>
                          {d.mediaType}
                        </Badge>
                      }
                    />

                    <div class="grid grid-cols-2 sm:grid-cols-4 gap-2.5 text-[12px]">
                      <div class="glass-well p-2.5">
                        <div class="text-[11px] text-[var(--fg-subtle)] flex items-center gap-1">
                          <Thermometer size={11} /> Temp
                        </div>
                        <div class="num text-[15px] font-semibold text-[var(--fg)] mt-0.5">
                          {d.tempC != null ? `${d.tempC}°C` : "N/A"}
                        </div>
                        <Show when={d.tempC != null}>
                          <Badge tone={tempTone()} class="mt-1 text-[10px]">
                            {tempTone() === "ok" ? "Nominal" : tempTone() === "warn" ? "Warm" : "Hot"}
                          </Badge>
                        </Show>
                      </div>

                      <div class="glass-well p-2.5">
                        <div class="text-[11px] text-[var(--fg-subtle)]">Wear Used</div>
                        <div class="num text-[15px] font-semibold text-[var(--fg)] mt-0.5">
                          {d.wearPct != null ? `${d.wearPct}%` : "N/A"}
                        </div>
                        <Show when={d.wearPct != null}>
                          <Meter value={d.wearPct!} tone={wearTone()} height={4} class="mt-1.5" />
                        </Show>
                      </div>

                      <div class="glass-well p-2.5">
                        <div class="text-[11px] text-[var(--fg-subtle)]">Avail. Spare</div>
                        <div class="num text-[15px] font-semibold text-[var(--fg)] mt-0.5">
                          {d.sparePct != null ? `${d.sparePct}%` : "N/A"}
                        </div>
                        <div class="text-[10.5px] text-[var(--fg-muted)] mt-0.5">
                          Errors: <span class="num font-semibold">{d.mediaErrors ?? 0}</span>
                        </div>
                      </div>

                      <div class="glass-well p-2.5">
                        <div class="text-[11px] text-[var(--fg-subtle)]">Write Cache</div>
                        <div class="mt-1">
                          <Badge tone={d.writeCacheEnabled === true ? "ok" : d.writeCacheEnabled === false ? "warn" : "neutral"}>
                            {d.writeCacheEnabled === true
                              ? "Enabled"
                              : d.writeCacheEnabled === false
                                ? "Disabled"
                                : "Unknown"}
                          </Badge>
                        </div>
                      </div>
                    </div>
                  </Card>
                );
              }}
            </For>
          </div>
        </Show>
      </section>

      {/* Volumes & BypassIO Table */}
      <Card padding="none" class="overflow-hidden">
        <div class="p-4 border-b border-[var(--border)] flex flex-wrap items-center justify-between gap-3">
          <div>
            <h3 class="text-[14px] font-semibold text-[var(--fg)] flex items-center gap-2">
              <Zap size={15} class="text-[var(--accent-text)]" /> Volumes, DirectStorage BypassIO & 8dot3
            </h3>
            <p class="text-[12px] text-[var(--fg-muted)]">
              Inspect DirectStorage BypassIO compatibility (and any blocking legacy filter driver) plus safe per-volume
              optimization.
            </p>
          </div>
        </div>

        <div class="overflow-x-auto">
          <table class="w-full border-collapse text-[12.5px]">
            <thead class="bg-[var(--surface-2)] border-b border-[var(--border)] text-[11px] uppercase tracking-wider text-[var(--fg-subtle)]">
              <tr>
                <th class="py-2.5 px-4 text-left">Volume</th>
                <th class="py-2.5 px-4 text-left w-[240px]">Capacity</th>
                <th class="py-2.5 px-4 text-left">BypassIO / DirectStorage</th>
                <th class="py-2.5 px-4 text-left">8dot3 Short Names</th>
                <th class="py-2.5 px-4 text-right">Optimize</th>
              </tr>
            </thead>
            <tbody class="divide-y divide-[var(--border)]">
              <For each={report()?.volumes ?? []}>
                {(vol) => {
                  const isOsVol = () => vol.driveLetter.toUpperCase().startsWith("C:");
                  return (
                    <tr class="hover:bg-[var(--surface-2-hover)] transition-colors">
                      <td class="py-3 px-4">
                        <div class="flex items-center gap-2">
                          <span class="num text-[14px] font-semibold text-[var(--fg)]">{vol.driveLetter}</span>
                          <Badge tone={vol.isSsd ? "accent" : "neutral"}>{vol.isSsd ? "SSD" : "HDD"}</Badge>
                          <Show when={isOsVol()}>
                            <Badge tone="info">OS</Badge>
                          </Show>
                        </div>
                      </td>

                      <td class="py-3 px-4">
                        <div class="flex items-center justify-between text-[11.5px] mb-1">
                          <span class="num text-[var(--fg)]">{vol.usedPct}% used</span>
                          <span class="num text-[var(--fg-muted)]">
                            {vol.freeGb.toFixed(1)} GB free / {vol.totalGb.toFixed(0)} GB
                          </span>
                        </div>
                        <Meter value={vol.usedPct} tone={loadTone(vol.usedPct, 78, 90)} height={6} />
                      </td>

                      <td class="py-3 px-4">
                        <Show
                          when={vol.bypassIoSupported === true}
                          fallback={
                            <Show
                              when={vol.bypassIoSupported === false}
                              fallback={<Badge tone="neutral">Not Reported</Badge>}
                            >
                              <div class="space-y-1">
                                <Badge tone="warn">Blocked</Badge>
                                <Show when={vol.bypassIoBlocker}>
                                  {(blocker) => (
                                    <div class="text-[11px] text-[var(--fg-muted)]">
                                      Filter: <span class="num text-[var(--warn)] font-semibold">{blocker()}</span>
                                    </div>
                                  )}
                                </Show>
                              </div>
                            </Show>
                          }
                        >
                          <Badge tone="ok" dot>BypassIO Ready</Badge>
                        </Show>
                      </td>

                      <td class="py-3 px-4">
                        <div class="flex items-center gap-2">
                          <Badge tone={vol.eightDotThreeDisabled ? "ok" : "neutral"}>
                            {vol.eightDotThreeDisabled === true
                              ? "Disabled (Fast)"
                              : vol.eightDotThreeDisabled === false
                                ? "Enabled"
                                : "Unknown"}
                          </Badge>
                          <Show when={!isOsVol() && vol.eightDotThreeDisabled !== true}>
                            <Button
                              size="sm"
                              loading={busyAction() === `8dot3-${vol.driveLetter}`}
                              onClick={() =>
                                void runBusy(`8dot3-${vol.driveLetter}`, () =>
                                  props.arb.setVolume8dot3(vol.driveLetter, true),
                                )
                              }
                            >
                              Disable 8dot3
                            </Button>
                          </Show>
                          <Show when={isOsVol()}>
                            <span class="text-[11px] text-[var(--fg-subtle)]">OS protected</span>
                          </Show>
                        </div>
                      </td>

                      <td class="py-3 px-4 text-right">
                        <Button
                          size="sm"
                          variant={vol.isSsd ? "primary" : "default"}
                          loading={busyAction() === `opt-${vol.driveLetter}`}
                          onClick={() =>
                            void runBusy(`opt-${vol.driveLetter}`, () => props.arb.optimizeVolume(vol.driveLetter))
                          }
                        >
                          <Sparkles size={13} />
                          {vol.isSsd ? "ReTrim SSD" : "Optimize HDD"}
                        </Button>
                      </td>
                    </tr>
                  );
                }}
              </For>
            </tbody>
          </table>
        </div>
      </Card>

      {/* NTFS & Safe Cache Hygiene */}
      <div class="grid grid-cols-1 lg:grid-cols-2 gap-5">
        <Card>
          <CardHeader
            icon={<ShieldCheck size={17} />}
            title="NTFS & TRIM Kernel Hygiene"
            subtitle="Eliminates redundant metadata writes and ensures SSD garbage collection stays active."
          />

          <div class="divide-y divide-[var(--border)]">
            <SettingRow
              label="NTFS TRIM (DisableDeleteNotify)"
              description="Ensures Windows notifies NVMe/SATA controllers immediately when files are deleted."
              badge={
                <Badge tone={report()?.trimEnabled ? "ok" : "warn"} dot>
                  {report()?.trimEnabled ? "Verified Active" : "Needs Activation"}
                </Badge>
              }
              control={
                <Button
                  size="sm"
                  variant={report()?.trimEnabled ? "default" : "primary"}
                  loading={busyAction() === "trim"}
                  onClick={() => void runBusy("trim", () => props.arb.ensureTrimEnabled())}
                >
                  <CheckCircle2 size={13} /> Ensure TRIM
                </Button>
              }
            />

            <SettingRow
              label="Disable Last Access Timestamps"
              description="Prevents NTFS from writing a timestamp update on every directory/file read, reducing SSD I/O."
              badge={
                <Badge tone={lastAccessDisabled() ? "ok" : "neutral"}>
                  {lastAccessDisabled() ? "Disabled (Recommended)" : "Tracking Active"}
                </Badge>
              }
              control={
                <Switch
                  label="Disable NTFS Last Access Timestamps"
                  checked={lastAccessDisabled()}
                  disabled={busyAction() === "lastAccess"}
                  onChange={(v) => void runBusy("lastAccess", () => props.arb.setDisableLastAccess(v))}
                />
              }
            />
          </div>
        </Card>

        <Card class="flex flex-col justify-between gap-4">
          <div>
            <CardHeader
              icon={<Database size={17} />}
              title="Dry-Run Safe Cache Hygiene"
              subtitle="Non-destructive temporary file preview. Skips locked files and never touches user documents or browser logins."
              action={<Badge tone="accent">{fmtMb(totalReclaimableMb(), 1)} reclaimable</Badge>}
            />

            <div class="space-y-2">
              <div class="glass-well px-3 py-2.5 flex items-center justify-between text-[12.5px]">
                <div>
                  <div class="font-medium text-[var(--fg)]">User Temp (<span class="num">%TEMP%</span>)</div>
                  <div class="text-[11px] text-[var(--fg-muted)]">Unlocked installer & scratch artifacts</div>
                </div>
                <span class="num font-semibold text-[var(--fg)]">
                  {fmtMb(report()?.reclaimableTempMb ?? 0, 1)}
                </span>
              </div>

              <div class="glass-well px-3 py-2.5 flex items-center justify-between text-[12.5px]">
                <div>
                  <div class="font-medium text-[var(--fg)]">DirectX Shader Cache (<span class="num">D3DSCache</span>)</div>
                  <div class="text-[11px] text-[var(--fg-muted)]">Rebuilt automatically by GPU drivers if cleared</div>
                </div>
                <div class="flex items-center gap-3">
                  <span class="num font-semibold text-[var(--fg)]">
                    {fmtMb(report()?.reclaimableShaderMb ?? 0, 1)}
                  </span>
                  <Switch
                    label="Include DirectX Shader Cache"
                    checked={includeShader()}
                    onChange={setIncludeShader}
                  />
                </div>
              </div>

              <div class="glass-well px-3 py-2.5 flex items-center justify-between text-[12.5px]">
                <div>
                  <div class="font-medium text-[var(--fg)]">Windows Temp (<span class="num">C:\Windows\Temp</span>)</div>
                  <div class="text-[11px] text-[var(--fg-muted)]">System temporary files (requires elevation for some items)</div>
                </div>
                <span class="num font-semibold text-[var(--fg)]">
                  {fmtMb(report()?.reclaimableWinTempMb ?? 0, 1)}
                </span>
              </div>
            </div>
          </div>

          <div class="flex items-center justify-between gap-3 pt-2 border-t border-[var(--border)]">
            <span class="text-[11.5px] text-[var(--fg-muted)]">
              Safe cleanup logs reclaimed bytes in the Decision Ledger.
            </span>
            <Button
              variant="primary"
              size="sm"
              loading={busyAction() === "clean"}
              onClick={() => void runBusy("clean", () => props.arb.cleanSafeCaches(includeShader()))}
            >
              <Trash2 size={13} /> Clean Safe Caches
            </Button>
          </div>
        </Card>
      </div>
    </div>
  );
}
