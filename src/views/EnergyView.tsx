import { For, Show, createEffect, createSignal, onMount } from "solid-js";
import {
  BatteryCharging,
  Clock,
  Coffee,
  Cpu,
  Flame,
  Gauge,
  Leaf,
  Plug,
  Power,
  Sparkles,
  Zap,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { OverlayName } from "../types/arbiter";
import {
  Badge,
  Button,
  Card,
  CardHeader,
  PageHeader,
  Segmented,
  SettingRow,
  Slider,
  Switch,
} from "../components/ui";
import { INTENT_LABEL, WORKLOAD_LABEL, cx, fmtDuration } from "../lib/format";

export interface EnergyViewProps {
  arb: ArbiterApi;
}

const OVERLAYS: Array<{
  id: OverlayName;
  title: string;
  subtitle: string;
  eppHint: string;
}> = [
  {
    id: "efficiency",
    title: "Best Power Efficiency",
    subtitle: "Prioritizes C-states, cooler acoustics, and extended battery runtime.",
    eppHint: "High EPP (70–90)",
  },
  {
    id: "balanced",
    title: "Balanced",
    subtitle: "Dynamic Intel HWP / AMD CPPC2 scaling that bursts on demand and idles quietly.",
    eppHint: "Mid EPP (35–55)",
  },
  {
    id: "performance",
    title: "Best Performance",
    subtitle: "Aggressive clock ramp and minimal scheduling latency for heavy builds or renders.",
    eppHint: "Low EPP (0–20)",
  },
];

export default function EnergyView(props: EnergyViewProps) {
  const [eppAcDraft, setEppAcDraft] = createSignal(33);
  const [eppDcDraft, setEppDcDraft] = createSignal(65);
  const [busyKey, setBusyKey] = createSignal<string | null>(null);

  onMount(() => {
    void props.arb.refreshPowerPlans();
  });

  const power = () => props.arb.snap()?.power;
  const cfg = () => props.arb.config();
  const plans = () => props.arb.powerPlans();

  createEffect(() => {
    const p = power();
    if (p?.eppAc != null) setEppAcDraft(p.eppAc);
    if (p?.eppDc != null) setEppDcDraft(p.eppDc);
  });

  const runBusy = async (key: string, fn: () => Promise<unknown>) => {
    setBusyKey(key);
    try {
      await fn();
    } finally {
      setBusyKey(null);
    }
  };

  return (
    <div class="view-enter flex flex-col gap-5 pb-6">
      <PageHeader
        eyebrow="Pro Mode · Silicon Power & EPP"
        title="Energy, Power Overlays & Hardware EPP"
        subtitle="Control Windows 11 Effective Power Overlays, hardware PERFEPP (Intel HWP / AMD CPPC2), power schemes, IdleSaver, and Keep-Awake."
        actions={
          <Show when={props.arb.snap()}>
            {(s) => (
              <div class="flex items-center gap-2">
                <Badge tone="accent">{INTENT_LABEL[s().activeIntentMode] ?? s().activeIntentMode}</Badge>
                <Badge tone="info">{WORKLOAD_LABEL[s().detectedWorkload] ?? s().detectedWorkload}</Badge>
              </div>
            )}
          </Show>
        }
      />

      {/* 4 Live Energy KPI Cards */}
      <div class="grid grid-cols-1 sm:grid-cols-2 xl:grid-cols-4 gap-4">
        <Card lift>
          <div class="flex items-center justify-between">
            <span class="eyebrow">Power Source</span>
            <Show when={power()?.onAcPower} fallback={<BatteryCharging size={15} class="text-[var(--warn)]" />}>
              <Plug size={15} class="text-[var(--ok)]" />
            </Show>
          </div>
          <div class="mt-2 flex items-center gap-2">
            <span class="text-[18px] font-semibold text-[var(--fg)]">
              {power()?.onAcPower ? "AC Plugged In" : "On Battery (DC)"}
            </span>
          </div>
          <div class="mt-1.5 flex items-center gap-2 text-[12px] text-[var(--fg-muted)]">
            <Show
              when={power()?.batteryPct != null}
              fallback={<span>Desktop PSU (No Battery)</span>}
            >
              <span class="num font-semibold text-[var(--fg)]">{power()!.batteryPct}%</span>
              <Show when={power()?.batterySaver}>
                <Badge tone="warn">Battery Saver</Badge>
              </Show>
            </Show>
          </div>
        </Card>

        <Card lift>
          <div class="flex items-center justify-between">
            <span class="eyebrow">Active Overlay</span>
            <Zap size={15} class="text-[var(--accent-text)]" />
          </div>
          <div class="mt-2 text-[18px] font-semibold text-[var(--fg)] capitalize">
            {power()?.activeOverlay || "Balanced"}
          </div>
          <div class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)] truncate">
            Plan: {power()?.activeSchemeName || "Balanced"}
          </div>
        </Card>

        <Card lift>
          <div class="flex items-center justify-between">
            <span class="eyebrow">User Idle Timer</span>
            <Clock size={15} class="text-[var(--accent-text)]" />
          </div>
          <div class="mt-2 num text-[18px] font-semibold text-[var(--fg)]">
            {fmtDuration(power()?.idleSeconds ?? 0)}
          </div>
          <div class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)]">
            IdleSaver threshold: <span class="num">{fmtDuration(cfg()?.idleSaverSeconds ?? 180)}</span>
          </div>
        </Card>

        <Card lift>
          <div class="flex items-center justify-between">
            <span class="eyebrow">Keep-Awake</span>
            <Coffee size={15} class={power()?.keepAwakeActive ? "text-[var(--warn)]" : "text-[var(--fg-subtle)]"} />
          </div>
          <div class="mt-2 flex items-center justify-between gap-2">
            <span class="text-[15px] font-semibold text-[var(--fg)]">
              {power()?.keepAwakeActive ? "Awake Locked" : "Normal Sleep"}
            </span>
            <Switch
              label="Toggle Keep-Awake"
              checked={!!power()?.keepAwakeActive}
              disabled={busyKey() === "awake"}
              onChange={(v) => void runBusy("awake", () => props.arb.setKeepAwake(v))}
            />
          </div>
          <div class="mt-1.5 text-[11.5px] text-[var(--fg-subtle)]">
            Uses <span class="num">PowerSetRequest</span> (system + display).
          </div>
        </Card>
      </div>

      {/* Windows 11 Power Overlay Cards */}
      <Card>
        <CardHeader
          icon={<Sparkles size={17} />}
          title="Windows 11 Effective Power Overlay"
          subtitle="Adjusts Windows 11's native scheduler & turbo envelope without corrupting OEM power plan defaults."
        />
        <div class="grid grid-cols-1 md:grid-cols-3 gap-3">
          <For each={OVERLAYS}>
            {(ov) => {
              const active = () => (power()?.activeOverlay ?? "").toLowerCase() === ov.id;
              return (
                <button
                  type="button"
                  aria-pressed={active()}
                  disabled={busyKey() === `ov-${ov.id}`}
                  onClick={() => void runBusy(`ov-${ov.id}`, () => props.arb.setPowerOverlay(ov.id))}
                  class={cx(
                    "selectable glass-well p-4 flex flex-col gap-2 text-left border",
                    active() ? "border-[var(--accent)]" : "border-[var(--border)]",
                  )}
                >
                  <div class="flex items-center justify-between gap-2">
                    <span class="flex items-center gap-2 font-semibold text-[13.5px] text-[var(--fg)]">
                      <Show
                        when={ov.id === "efficiency"}
                        fallback={
                          <Show when={ov.id === "performance"} fallback={<Gauge size={15} class="text-[var(--accent-text)]" />}>
                            <Flame size={15} class="text-[var(--danger)]" />
                          </Show>
                        }
                      >
                        <Leaf size={15} class="text-[var(--ok)]" />
                      </Show>
                      {ov.title}
                    </span>
                    <Show when={active()}>
                      <Badge tone="accent" dot>Active</Badge>
                    </Show>
                  </div>
                  <p class="text-[12px] text-[var(--fg-muted)] leading-snug">{ov.subtitle}</p>
                  <div class="mt-auto pt-1 text-[11px] num text-[var(--fg-subtle)]">{ov.eppHint}</div>
                </button>
              );
            }}
          </For>
        </div>
      </Card>

      {/* Hardware EPP Sliders + Adaptive Governor */}
      <div class="grid grid-cols-1 lg:grid-cols-12 gap-5">
        <Card class="lg:col-span-6 space-y-5">
          <CardHeader
            icon={<Cpu size={17} />}
            title="Hardware Energy Performance Preference (PERFEPP)"
            subtitle="Direct silicon hint (0 = maximum turbo responsiveness, 100 = deepest energy efficiency)."
          />

          <div class="glass-well p-4 space-y-3">
            <div class="flex items-center justify-between">
              <div>
                <div class="text-[13px] font-semibold text-[var(--fg)]">AC Power (Plugged In)</div>
                <div class="text-[11.5px] text-[var(--fg-muted)]">Applied immediately to active scheme</div>
              </div>
              <span class="num text-[18px] font-semibold text-[var(--accent-text)]">{eppAcDraft()}</span>
            </div>
            <Slider
              min={0}
              max={100}
              step={1}
              value={eppAcDraft()}
              ariaLabel="AC Hardware EPP"
              onInput={(v) => setEppAcDraft(v)}
              onChange={(v) => void runBusy("epp-ac", () => props.arb.setEppValue(v, true))}
            />
            <div class="flex justify-between text-[11px] text-[var(--fg-subtle)]">
              <span>0 · Max Turbo Ramp</span>
              <span>50 · Balanced</span>
              <span>100 · Max Efficiency</span>
            </div>
          </div>

          <div class="glass-well p-4 space-y-3">
            <div class="flex items-center justify-between">
              <div>
                <div class="text-[13px] font-semibold text-[var(--fg)]">DC Power (Battery)</div>
                <div class="text-[11.5px] text-[var(--fg-muted)]">Protects battery runtime when unplugged</div>
              </div>
              <span class="num text-[18px] font-semibold text-[var(--accent-text)]">{eppDcDraft()}</span>
            </div>
            <Slider
              min={0}
              max={100}
              step={1}
              value={eppDcDraft()}
              ariaLabel="DC Hardware EPP"
              onInput={(v) => setEppDcDraft(v)}
              onChange={(v) => void runBusy("epp-dc", () => props.arb.setEppValue(v, false))}
            />
            <div class="flex justify-between text-[11px] text-[var(--fg-subtle)]">
              <span>0 · Performance</span>
              <span>65 · Recommended</span>
              <span>100 · Whisper Battery</span>
            </div>
          </div>
        </Card>

        <Card class="lg:col-span-6">
          <CardHeader
            icon={<Power size={17} />}
            title="Adaptive Energy & IdleSaver Governor"
            subtitle="Automatically adapts overlays and EPP across Interactive, Heavy Compute, Idle, and Battery states."
          />

          <Show when={cfg()}>
            {(c) => (
              <div class="divide-y divide-[var(--border)]">
                <SettingRow
                  label="Adaptive Energy Governor"
                  description="Enables hysteresis-stabilized workload detection and automatic EPP/overlay switching."
                  control={
                    <Switch
                      label="Enable Adaptive Energy Governor"
                      checked={c().energyGovernorEnabled}
                      onChange={(v) => void props.arb.updateConfig({ energyGovernorEnabled: v })}
                    />
                  }
                />

                <div class="py-3 space-y-2">
                  <div class="text-[13px] font-medium text-[var(--fg)]">Governor Intent Mode</div>
                  <Segmented
                    class="w-full grid grid-cols-4"
                    ariaLabel="Governor Intent Mode"
                    value={c().intentMode}
                    options={[
                      { value: "adaptive", label: "Adaptive" },
                      { value: "focus", label: "Focus" },
                      { value: "throughput", label: "Throughput" },
                      { value: "quiet", label: "Quiet" },
                    ]}
                    onChange={(m) => void props.arb.setIntentMode(m)}
                  />
                </div>

                <div class="py-3 space-y-2">
                  <div class="flex items-center justify-between text-[13px]">
                    <span class="font-medium text-[var(--fg)]">IdleSaver Delay</span>
                    <span class="num font-semibold text-[var(--accent-text)]">
                      {fmtDuration(c().idleSaverSeconds)}
                    </span>
                  </div>
                  <Slider
                    min={60}
                    max={900}
                    step={30}
                    value={c().idleSaverSeconds}
                    ariaLabel="IdleSaver delay in seconds"
                    onChange={(v) => void props.arb.updateConfig({ idleSaverSeconds: v })}
                  />
                  <p class="text-[11.5px] text-[var(--fg-muted)]">
                    Steps silicon into efficiency mode after sustained keyboard/mouse inactivity.
                  </p>
                </div>

                <div class="py-3 space-y-2">
                  <div class="flex items-center justify-between text-[13px]">
                    <span class="font-medium text-[var(--fg)]">Acoustics vs. Responsiveness Bias</span>
                    <span class="num font-semibold text-[var(--accent-text)]">{c().acousticsBias}/100</span>
                  </div>
                  <Slider
                    min={0}
                    max={100}
                    step={5}
                    value={c().acousticsBias}
                    ariaLabel="Acoustics bias"
                    onChange={(v) => void props.arb.updateConfig({ acousticsBias: v })}
                  />
                  <div class="flex justify-between text-[11px] text-[var(--fg-subtle)]">
                    <span>0 · Whisper Quiet</span>
                    <span>50 · Balanced</span>
                    <span>100 · Max Responsiveness</span>
                  </div>
                </div>
              </div>
            )}
          </Show>
        </Card>
      </div>

      {/* Windows Power Plans List */}
      <Card>
        <CardHeader
          icon={<Zap size={17} />}
          title="Windows Power Plans"
          subtitle="Installed PowerProf schemes on this machine. Balanced is recommended on Windows 11 for Modern Standby & Power Overlays."
        />
        <div class="grid grid-cols-1 md:grid-cols-2 lg:grid-cols-3 gap-3">
          <For each={plans()}>
            {(plan) => (
              <div
                class={cx(
                  "glass-well p-3.5 flex items-center justify-between gap-3 border",
                  plan.isActive ? "border-[var(--accent)]" : "border-[var(--border)]",
                )}
              >
                <div class="min-w-0">
                  <div class="text-[13px] font-semibold text-[var(--fg)] truncate">{plan.name}</div>
                  <div class="num text-[10.5px] text-[var(--fg-subtle)] truncate mt-0.5">{plan.guid}</div>
                </div>
                <Show
                  when={plan.isActive}
                  fallback={
                    <Button
                      size="sm"
                      loading={busyKey() === `plan-${plan.guid}`}
                      onClick={() => void runBusy(`plan-${plan.guid}`, () => props.arb.setPowerScheme(plan.guid))}
                    >
                      Activate
                    </Button>
                  }
                >
                  <Badge tone="ok" dot>Active</Badge>
                </Show>
              </div>
            )}
          </For>
        </div>
      </Card>
    </div>
  );
}
