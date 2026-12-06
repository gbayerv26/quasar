import { For, Show, createSignal, onMount } from "solid-js";
import {
  Activity,
  AlertTriangle,
  Check,
  Copy,
  Download,
  Palette,
  RotateCcw,
  Shield,
  ShieldAlert,
  SlidersHorizontal,
  Sparkles,
  Wand2,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { SurfaceMaterial, ThemePreference } from "../types/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  ElevateButton,
  Notice,
  PageHeader,
  Segmented,
  SettingRow,
  Slider,
  Switch,
} from "../components/ui";
import { ACCENT_PRESETS } from "../lib/theme";
import { copyText, cx, downloadText, fmtKbS, fmtMb, fmtPct } from "../lib/format";

export interface SettingsViewProps {
  arb: ArbiterApi;
  onRerunWizard: () => void;
}

export default function SettingsView(props: SettingsViewProps) {
  const [autostart, setAutostartState] = createSignal(false);
  const [elevatedAutostart, setElevatedAutostartState] = createSignal(false);
  const [confirmRestore, setConfirmRestore] = createSignal(false);
  const [restoring, setRestoring] = createSignal(false);
  const [busyAuto, setBusyAuto] = createSignal(false);
  const [busyElevAuto, setBusyElevAuto] = createSignal(false);

  onMount(() => {
    void props.arb.getAutostart().then((v) => setAutostartState(v));
    void props.arb.getElevatedAutostart().then((v) => setElevatedAutostartState(v));
  });

  const cfg = () => props.arb.config();
  const priv = () => props.arb.privilege();
  const snap = () => props.arb.snap();
  const topo = () => props.arb.topology();

  const toggleAutostart = async (next: boolean) => {
    setBusyAuto(true);
    try {
      const saved = await props.arb.setAutostart(next);
      if (saved != null) {
        setAutostartState(saved);
        props.arb.pushToast("success", saved ? "Start with Windows enabled" : "Start with Windows disabled");
      }
    } finally {
      setBusyAuto(false);
    }
  };

  const toggleElevatedAutostart = async (next: boolean) => {
    setBusyElevAuto(true);
    try {
      const saved = await props.arb.setElevatedAutostart(next);
      if (saved != null) {
        setElevatedAutostartState(saved);
        props.arb.pushToast(
          "success",
          saved ? "Auto-Elevate at Login enabled" : "Auto-Elevate at Login removed",
          saved
            ? "QuasarElevatedBoot scheduled task active (/RL HIGHEST, zero UAC prompts at sign-in)."
            : "QuasarElevatedBoot scheduled task cleanly deleted.",
        );
      }
    } finally {
      setBusyElevAuto(false);
    }
  };

  const buildDiagnosticsJson = () =>
    JSON.stringify(
      {
        app: "Quasar v1.0.0",
        generatedAt: new Date().toISOString(),
        topology: topo(),
        privilege: priv(),
        config: cfg(),
        selfEfficiency: {
          arbiterCpuPct: snap()?.arbiterCpuPct ?? 0,
          arbiterRamMb: snap()?.arbiterRamMb ?? 0,
          vitalityScore: snap()?.vitalityScore ?? 0,
        },
        gpu: snap()?.gpu ?? null,
        tcpStack: props.arb.tcpStack(),
        nicAdvanced: props.arb.nicAdvanced(),
        storageHealth: props.arb.storageHealth(),
        recentLedger: props.arb.ledger().slice(0, 25),
      },
      null,
      2,
    );

  const handleCopyDiag = async () => {
    const ok = await copyText(buildDiagnosticsJson());
    props.arb.pushToast(ok ? "success" : "error", ok ? "Diagnostics JSON copied" : "Clipboard copy failed");
  };

  const handleExportDiag = () => {
    downloadText(`quasar-diagnostics-${new Date().toISOString().slice(0, 10)}.json`, buildDiagnosticsJson());
    props.arb.pushToast("success", "Diagnostics JSON downloaded");
  };

  const handleRestoreDefaults = async () => {
    setRestoring(true);
    try {
      await props.arb.restoreWindowsDefaults();
      setConfirmRestore(false);
    } finally {
      setRestoring(false);
    }
  };

  const privRows = () => {
    const p = priv();
    return [
      { label: "Administrator Elevation (UAC)", ok: !!p?.isElevated, desc: "Cross-session services, TCP/DoH, Standby P0–P7" },
      { label: "SeDebugPrivilege", ok: !!p?.seDebug, desc: "Inspect & govern elevated background services" },
      { label: "SeIncreaseBasePriorityPrivilege", ok: !!p?.seIncreaseBasePriority, desc: "Assign High CPU/I/O priority classes" },
      { label: "SeIncreaseWorkingSetPrivilege", ok: !!p?.seIncWorkingSet, desc: "Guarded working-set trimming across sessions" },
      { label: "SeProfileSingleProcessPrivilege", ok: !!p?.seProfileSingleProcess, desc: "Query & purge 8-priority Standby List buckets" },
    ];
  };

  return (
    <div class="view-enter flex flex-col gap-5 pb-8">
      <PageHeader
        eyebrow="Pro Mode · System & Appearance"
        title="Settings, Dark Obsidian Liquid Glass & Recovery"
        subtitle="Configure Windows privilege elevation, silent Auto-Elevate at login, Dark Obsidian Liquid Glass surfaces, ProBalance 3.5 thresholds, and one-click Windows default recovery."
        actions={
          <Button variant="primary" size="sm" onClick={() => props.onRerunWizard()}>
            <Wand2 size={14} /> Re-run Smart Calibration Wizard
          </Button>
        }
      />

      {/* Privilege Matrix & Silent Auto-Elevate */}
      <Card>
        <CardHeader
          icon={<Shield size={17} />}
          title="Ring-3 Privilege Matrix & Silent Auto-Elevate"
          subtitle="Quasar launches cleanly as asInvoker by default (zero UAC friction). Elevate on demand or opt into silent Task Scheduler elevation at sign-in."
          action={
            <Show
              when={!priv()?.isElevated}
              fallback={<Badge tone="ok" dot>Running Elevated (Admin)</Badge>}
            >
              <Button variant="primary" size="sm" onClick={() => void props.arb.requestElevation()}>
                <ShieldAlert size={14} /> Restart Elevated (UAC)
              </Button>
            </Show>
          }
        />

        <div class="grid grid-cols-1 md:grid-cols-2 gap-2.5">
          <For each={privRows()}>
            {(row) => (
              <div class="glass-well px-3.5 py-2.5 flex items-start justify-between gap-2">
                <div class="min-w-0">
                  <div class="num text-[12px] font-semibold text-[var(--fg)] break-all">{row.label}</div>
                  <div class="text-[11px] text-[var(--fg-muted)] mt-0.5 leading-snug">{row.desc}</div>
                </div>
                <Badge tone={row.ok ? "ok" : "neutral"} dot={row.ok} class="shrink-0">
                  {row.ok ? "Granted" : "Standard"}
                </Badge>
              </div>
            )}
          </For>
        </div>

        {/* Opt-in Silent Auto-Elevate at Login (QuasarElevatedBoot /RL HIGHEST) */}
        <div class="mt-3.5 pt-2 border-t border-[var(--border)]">
          <SettingRow
            label="Auto-Elevate at Login (Zero UAC Prompts)"
            description="Registers the reversible QuasarElevatedBoot Windows Task Scheduler entry (/RL HIGHEST) so Quasar launches with Administrator privileges automatically at sign-in with zero UAC popups."
            badge={
              <Badge tone={elevatedAutostart() ? "ok" : "neutral"} dot={elevatedAutostart()}>
                {elevatedAutostart() ? "Scheduled" : "Opt-In"}
              </Badge>
            }
            control={
              <div class="flex items-center gap-2.5">
                <Show when={!priv()?.isElevated}>
                  <ElevateButton onElevate={() => props.arb.requestElevation()} />
                </Show>
                <Switch
                  label="Auto-Elevate at Login (Zero UAC Prompts)"
                  checked={elevatedAutostart()}
                  disabled={busyElevAuto() || !priv()?.isElevated}
                  onChange={(v) => void toggleElevatedAutostart(v)}
                />
              </div>
            }
          />
        </div>
      </Card>

      {/* Appearance & Dark Obsidian Liquid Glass */}
      <Card>
        <CardHeader
          icon={<Palette size={17} />}
          title="Appearance & Dark Obsidian Liquid Glass"
          subtitle="Synchronizes directly with Windows 11 DWM backdrop attributes, optical refraction lenses, and WCAG >= 4.5:1 Dark Obsidian / Light Frost palettes."
          action={
            <Button size="sm" onClick={() => props.onRerunWizard()}>
              <Wand2 size={13} /> Calibration Wizard
            </Button>
          }
        />

        <div class="divide-y divide-[var(--border)]">
          <SettingRow
            label="Window Surface Material"
            description="Dark Obsidian Liquid Glass pairs smoky volcanic translucency and optical refraction with native Windows 11 Acrylic; Mica Subtle uses DWMSBT_MAINWINDOW."
            control={
              <Segmented<SurfaceMaterial>
                ariaLabel="Window Surface Material"
                value={props.arb.surfaceMaterial()}
                options={[
                  { value: "liquidGlass", label: "Dark Obsidian Liquid Glass" },
                  { value: "mica", label: "Mica Subtle" },
                  { value: "solid", label: "Solid" },
                ]}
                onChange={(m) => void props.arb.setSurfaceMaterial(m)}
              />
            }
          />

          <SettingRow
            label="Theme Mode"
            description="Follow Windows Light/Dark mode live or pin Dark Obsidian or Light Frost."
            control={
              <Segmented<ThemePreference>
                ariaLabel="Theme Mode"
                value={props.arb.themePreference()}
                options={[
                  { value: "system", label: "Follow Windows" },
                  { value: "dark", label: "Dark Obsidian" },
                  { value: "light", label: "Light Frost" },
                ]}
                onChange={(p) => void props.arb.setThemePreference(p)}
              />
            }
          />

          <div class="py-3.5 space-y-2.5">
            <div>
              <div class="text-[13px] font-medium text-[var(--fg)]">Accent Color Swatches</div>
              <p class="text-[12px] text-[var(--fg-muted)]">
                Auto-calibrated for crisp text contrast on both Dark Obsidian and Light Frost glass surfaces.
              </p>
            </div>
            <div class="grid grid-cols-2 sm:grid-cols-3 lg:grid-cols-6 gap-2">
              <For each={ACCENT_PRESETS}>
                {(preset) => {
                  const active = () => props.arb.accentPreset() === preset.id;
                  const swatchColor = () => (props.arb.isDark() ? preset.dark : preset.light);
                  return (
                    <button
                      type="button"
                      aria-pressed={active()}
                      onClick={() => void props.arb.setAccentPreset(preset.id)}
                      class={cx(
                        "glass-well px-3 py-2 flex items-center gap-2 text-left cursor-pointer border transition-all",
                        active()
                          ? "border-[var(--accent)] ring-1 ring-[var(--accent)]"
                          : "border-[var(--border)] hover:bg-[var(--surface-2-hover)]",
                      )}
                    >
                      <span
                        class="h-4 w-4 rounded-full shrink-0 flex items-center justify-center"
                        style={{ background: swatchColor() }}
                      >
                        <Show when={active()}>
                          <Check size={10} class="text-white" />
                        </Show>
                      </span>
                      <span class="text-[12px] font-medium text-[var(--fg)] truncate">{preset.label}</span>
                    </button>
                  );
                }}
              </For>
            </div>
          </div>

          <SettingRow
            label="Pro Mode Engineering Workbench"
            description="Reveals all 10 Pro views (Processes, Memory, Storage, Network, Energy, Startup, Rules, Settings)."
            control={
              <Switch
                label="Toggle Pro Mode"
                checked={props.arb.proMode()}
                onChange={(v) => props.arb.setProMode(v)}
              />
            }
          />
        </div>
      </Card>

      {/* ProBalance 3.5 & Governor Tuning */}
      <Card>
        <CardHeader
          icon={<SlidersHorizontal size={17} />}
          title="ProBalance 3.5 & Governor Tuning"
          subtitle="Hysteresis-stabilized background CPU & I/O restraint with Call-Aware protection."
        />

        <Show when={cfg()}>
          {(c) => (
            <div class="divide-y divide-[var(--border)]">
              <SettingRow
                label="Enable ProBalance 3.5"
                description="Dynamically restrains sustained background CPU & I/O hogs while keeping foreground apps responsive."
                control={
                  <Switch
                    label="Enable ProBalance 3.5"
                    checked={c().probalanceEnabled}
                    onChange={(v) => void props.arb.updateConfig({ probalanceEnabled: v })}
                  />
                }
              />

              <div class="py-3 grid grid-cols-1 md:grid-cols-3 gap-4">
                <div class="space-y-2">
                  <div class="flex items-center justify-between text-[12.5px]">
                    <span class="font-medium text-[var(--fg)]">Per-Process CPU Threshold</span>
                    <span class="num font-semibold text-[var(--accent-text)]">
                      {c().probalanceCpuThresholdPct.toFixed(0)}%
                    </span>
                  </div>
                  <Slider
                    min={10}
                    max={80}
                    step={5}
                    value={c().probalanceCpuThresholdPct}
                    disabled={!c().probalanceEnabled}
                    ariaLabel="ProBalance CPU threshold"
                    onChange={(v) => void props.arb.updateConfig({ probalanceCpuThresholdPct: v })}
                  />
                </div>

                <div class="space-y-2">
                  <div class="flex items-center justify-between text-[12.5px]">
                    <span class="font-medium text-[var(--fg)]">System Load Trigger</span>
                    <span class="num font-semibold text-[var(--accent-text)]">
                      {c().probalanceSystemLoadPct.toFixed(0)}%
                    </span>
                  </div>
                  <Slider
                    min={20}
                    max={90}
                    step={5}
                    value={c().probalanceSystemLoadPct}
                    disabled={!c().probalanceEnabled}
                    ariaLabel="ProBalance system load trigger"
                    onChange={(v) => void props.arb.updateConfig({ probalanceSystemLoadPct: v })}
                  />
                </div>

                <div class="space-y-2">
                  <div class="flex items-center justify-between text-[12.5px]">
                    <span class="font-medium text-[var(--fg)]">I/O Flood Threshold</span>
                    <span class="num font-semibold text-[var(--accent-text)]">
                      {fmtKbS(c().probalanceIoThresholdKbS)}
                    </span>
                  </div>
                  <Slider
                    min={5000}
                    max={200000}
                    step={5000}
                    value={c().probalanceIoThresholdKbS}
                    disabled={!c().probalanceEnabled}
                    ariaLabel="ProBalance I/O flood threshold"
                    onChange={(v) => void props.arb.updateConfig({ probalanceIoThresholdKbS: v })}
                  />
                </div>
              </div>

              <SettingRow
                label="Apply EcoQoS & Low I/O During Restraint"
                description="Pairs BelowNormal CPU priority with Windows 11 Efficiency Mode and Low I/O priority."
                control={
                  <div class="flex items-center gap-4">
                    <label class="inline-flex items-center gap-2 text-[12px] text-[var(--fg-muted)]">
                      <span>EcoQoS</span>
                      <Switch
                        label="Apply EcoQoS on ProBalance restraint"
                        checked={c().probalanceApplyEcoQos}
                        disabled={!c().probalanceEnabled}
                        onChange={(v) => void props.arb.updateConfig({ probalanceApplyEcoQos: v })}
                      />
                    </label>
                    <label class="inline-flex items-center gap-2 text-[12px] text-[var(--fg-muted)]">
                      <span>Low I/O</span>
                      <Switch
                        label="Apply Low I/O on ProBalance restraint"
                        checked={c().probalanceApplyIoLow}
                        disabled={!c().probalanceEnabled}
                        onChange={(v) => void props.arb.updateConfig({ probalanceApplyIoLow: v })}
                      />
                    </label>
                  </div>
                }
              />

              <SettingRow
                label="Call-Aware ProBalance"
                description="Automatically shields active Zoom, Microsoft Teams, Discord, and OBS calls from restraint."
                badge={<Badge tone="ok">Active</Badge>}
                control={
                  <Switch
                    label="Call-Aware ProBalance"
                    checked={c().callAwareProbalance}
                    onChange={(v) => void props.arb.updateConfig({ callAwareProbalance: v })}
                  />
                }
              />

              <SettingRow
                label="Foreground Responsiveness Boost"
                description="Elevates the active focused desktop window briefly during background contention."
                control={
                  <Switch
                    label="Foreground Boost"
                    checked={c().foregroundBoostEnabled}
                    onChange={(v) => void props.arb.updateConfig({ foregroundBoostEnabled: v })}
                  />
                }
              />

              <SettingRow
                label="Background Browser EcoQoS"
                description="Places unfocused Chromium/Firefox background renderers into Efficiency Mode automatically."
                control={
                  <Switch
                    label="Background Browser EcoQoS"
                    checked={c().backgroundBrowserEcoEnabled}
                    onChange={(v) => void props.arb.updateConfig({ backgroundBrowserEcoEnabled: v })}
                  />
                }
              />

              <SettingRow
                label="Multi-Instance Balancer"
                description="Prevents fleets of duplicate background workers (e.g. build/node tasks) from starving UI threads."
                control={
                  <Switch
                    label="Instance Balancer"
                    checked={c().instanceBalancerEnabled}
                    onChange={(v) => void props.arb.updateConfig({ instanceBalancerEnabled: v })}
                  />
                }
              />

              <SettingRow
                label="Live Network Latency & Bufferbloat Probe"
                description="Lightweight periodic latency check powering the Network KPI grade."
                control={
                  <Switch
                    label="Network Probe"
                    checked={c().networkProbeEnabled}
                    onChange={(v) => void props.arb.updateConfig({ networkProbeEnabled: v })}
                  />
                }
              />

              <SettingRow
                label="Telemetry Sample Interval"
                description="1000 ms balances crisp real-time telemetry with sub-0.5% self-CPU overhead."
                control={
                  <Segmented
                    ariaLabel="Sample Interval"
                    value={String(c().sampleIntervalMs)}
                    options={[
                      { value: "500", label: "500 ms" },
                      { value: "1000", label: "1.0 s" },
                      { value: "2000", label: "2.0 s" },
                      { value: "3000", label: "3.0 s" },
                    ]}
                    onChange={(v) => void props.arb.updateConfig({ sampleIntervalMs: Number(v) })}
                  />
                }
              />

              <SettingRow
                label="Start with Windows"
                description="Registers Quasar cleanly under HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run (standard user mode)."
                control={
                  <Switch
                    label="Start with Windows"
                    checked={autostart()}
                    disabled={busyAuto()}
                    onChange={(v) => void toggleAutostart(v)}
                  />
                }
              />

              <SettingRow
                label="Start Minimized to System Tray"
                description="Launches silently in the notification tray on Windows sign-in."
                control={
                  <Switch
                    label="Start Minimized"
                    checked={c().startMinimized}
                    onChange={(v) => void props.arb.updateConfig({ startMinimized: v })}
                  />
                }
              />
            </div>
          )}
        </Show>
      </Card>

      {/* Self-Efficiency Monitor & Safety Recovery */}
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
        <Card class="lg:col-span-6 space-y-4">
          <CardHeader
            icon={<Activity size={17} />}
            title="Quasar Self-Efficiency Monitor"
            subtitle="Live instrumentation of Quasar's own Ring-3 telemetry footprint."
          />

          <div class="grid grid-cols-3 gap-3">
            <div class="glass-well p-3">
              <div class="text-[11px] text-[var(--fg-subtle)]">Quasar CPU</div>
              <div class="num text-[18px] font-semibold text-[var(--ok)] mt-0.5">
                {fmtPct(snap()?.arbiterCpuPct ?? 0, 2)}
              </div>
            </div>
            <div class="glass-well p-3">
              <div class="text-[11px] text-[var(--fg-subtle)]">Quasar RAM</div>
              <div class="num text-[18px] font-semibold text-[var(--fg)] mt-0.5">
                {fmtMb(snap()?.arbiterRamMb ?? 0, 1)}
              </div>
            </div>
            <div class="glass-well p-3">
              <div class="text-[11px] text-[var(--fg-subtle)]">PC Vitality</div>
              <div class="num text-[18px] font-semibold text-[var(--accent-text)] mt-0.5">
                {snap()?.vitalityScore ?? 0}/100
              </div>
            </div>
          </div>

          <div class="flex items-center gap-2 flex-wrap pt-1">
            <Button size="sm" onClick={() => void handleCopyDiag()}>
              <Copy size={13} /> Copy Diagnostics JSON
            </Button>
            <Button size="sm" onClick={handleExportDiag}>
              <Download size={13} /> Export Diagnostics JSON
            </Button>
          </div>
        </Card>

        <Card class="lg:col-span-6 flex flex-col justify-between gap-4">
          <div>
            <CardHeader
              icon={<RotateCcw size={17} />}
              title="Global Safety Recovery"
              subtitle="Reverts Windows TCP/DNS/DoH, Power Overlays, active process restraints, and Job caps cleanly back to stock Windows defaults."
            />

            <Show
              when={!confirmRestore()}
              fallback={
                <Notice
                  tone="danger"
                  title="Confirm Restore Windows Defaults?"
                  action={
                    <div class="flex items-center gap-2">
                      <Button size="sm" onClick={() => setConfirmRestore(false)}>
                        Cancel
                      </Button>
                      <Button
                        size="sm"
                        variant="danger"
                        loading={restoring()}
                        onClick={() => void handleRestoreDefaults()}
                      >
                        <AlertTriangle size={13} /> Restore Now
                      </Button>
                    </div>
                  }
                >
                  Resets network stack to CUBIC/DHCP, releases all active ProBalance/Job caps, and restores Balanced
                  Windows power defaults. Every action is recorded in the Decision Ledger.
                </Notice>
              }
            >
              <Button variant="danger" onClick={() => setConfirmRestore(true)}>
                <RotateCcw size={14} /> Restore Windows Defaults
              </Button>
            </Show>
          </div>

          <div class="pt-3 border-t border-[var(--border)] flex flex-wrap items-center justify-between gap-2 text-[12px] text-[var(--fg-subtle)]">
            <span class="flex items-center gap-1.5 font-medium text-[var(--fg-muted)]">
              <Sparkles size={13} class="text-[var(--accent-text)]" />
              Quasar v1.0.0 — SolidJS + Rust Ring-3 Windows Governor
            </span>
            <Show when={topo()}>
              {(t) => <span class="num text-[11px]">{t().osVersion}</span>}
            </Show>
          </div>
        </Card>
      </div>
    </div>
  );
}
