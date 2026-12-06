/**
 * First-Launch 4-Question Futuristic Liquid Glass Calibration Wizard.
 *
 * Steps:
 *  1/4 Primary Persona
 *  2/4 Acoustics vs Speed Holographic Dial + Surface Material & Accent
 *  3/4 Network (DoH / BBR2) & SSD Care
 *  4/4 Live Hardware Blueprint Preview + 1-click Apply Optimal Setup
 */
import { For, Match, Show, Switch as SolidSwitch, createEffect, createMemo, createSignal } from "solid-js";
import {
  ArrowLeft,
  ArrowRight,
  Check,
  CheckCircle2,
  Code2,
  Cpu,
  Gauge,
  HardDrive,
  MemoryStick,
  Minus,
  Network,
  Palette,
  ShieldAlert,
  Sparkles,
  Volume1,
  Wand2,
  X,
  Zap,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type {
  CalibrationAnswers,
  CalibrationBlueprint,
  Persona,
  SurfaceMaterial,
} from "../types/arbiter";
import { ACCENT_PRESETS } from "../lib/theme";
import { cx, fmtMb, INTENT_LABEL } from "../lib/format";
import { windowControls } from "../lib/tauri";
import { Badge, Button, Card, Notice, QuasarLogo, Slider, Switch } from "../components/ui";

export interface IgnitionWizardProps {
  arb: ArbiterApi;
  onComplete: () => void;
}

interface PersonaCard {
  id: Persona;
  title: string;
  tagline: string;
  highlights: string[];
  recommendedBias: number;
}

const PERSONAS: PersonaCard[] = [
  {
    id: "balanced",
    title: "Adaptive Balanced",
    tagline: "Smart everyday responsiveness with whisper-quiet thermals and zero micromanagement.",
    highlights: ["Adaptive ProBalance 3.5", "SmartTrim cold pages", "Balanced EPP curve"],
    recommendedBias: 55,
  },
  {
    id: "developer",
    title: "Developer & Workstation",
    tagline: "Keeps editors, terminals, and local servers responsive during heavy compiles and container builds.",
    highlights: ["Restrain background build spikes", "Protect foreground IDE", "BBR2 + DoH ready"],
    recommendedBias: 72,
  },
  {
    id: "creative",
    title: "Creative & Media",
    tagline: "Prioritizes active editing, 3D, and audio/video pipelines with sustained I/O and low DPC jitter.",
    highlights: ["Throughput bias", "Call & audio protection", "NVMe TRIM verified"],
    recommendedBias: 82,
  },
  {
    id: "productivity",
    title: "Focus & Productivity",
    tagline: "Tames background browser tabs with EcoQoS and guards Zoom, Teams, and Discord calls.",
    highlights: ["Background browser EcoQoS", "Call-Aware ProBalance", "Standby headroom"],
    recommendedBias: 48,
  },
  {
    id: "quiet",
    title: "Whisper Quiet",
    tagline: "Minimizes fan ramp-up, heat, and battery drain while keeping foreground input fluid.",
    highlights: ["Efficiency EPP ceiling", "Aggressive IdleSaver", "Low acoustic profile"],
    recommendedBias: 20,
  },
];

const MATERIALS: Array<{ id: SurfaceMaterial; label: string; desc: string }> = [
  { id: "liquidGlass", label: "Liquid Glass", desc: "Frosted translucent depth & specular catch" },
  { id: "mica", label: "Mica", desc: "Whisper-quiet Windows 11 translucent surface" },
  { id: "solid", label: "Solid", desc: "Crisp high-contrast opaque Fluent surfaces" },
];

export default function IgnitionWizard(props: IgnitionWizardProps) {
  const [step, setStep] = createSignal<1 | 2 | 3 | 4>(1);
  const [persona, setPersona] = createSignal<Persona>(
    (props.arb.config()?.persona as Persona) || "balanced",
  );
  const [acousticsBias, setAcousticsBias] = createSignal<number>(props.arb.config()?.acousticsBias ?? 55);
  const [autoDnsDoh, setAutoDnsDoh] = createSignal<boolean>(true);
  const [enableBbr2, setEnableBbr2] = createSignal<boolean>(true);
  const [verifySsdCare, setVerifySsdCare] = createSignal<boolean>(true);
  const [blueprint, setBlueprint] = createSignal<CalibrationBlueprint | null>(null);
  const [loadingBlueprint, setLoadingBlueprint] = createSignal(false);
  const [applying, setApplying] = createSignal(false);

  const answers = createMemo<CalibrationAnswers>(() => ({
    persona: persona(),
    acousticsBias: acousticsBias(),
    autoDnsDoh: autoDnsDoh(),
    enableBbr2: enableBbr2(),
    verifySsdCare: verifySsdCare(),
    surfaceMaterial: props.arb.surfaceMaterial(),
    accentPreset: props.arb.accentPreset(),
  }));

  /* Load live hardware blueprint whenever Step 4 is entered */
  createEffect(() => {
    if (step() !== 4) return;
    const req = answers();
    setLoadingBlueprint(true);
    void props.arb.refreshStorage();
    void props.arb
      .previewCalibration(req)
      .then((bp) => setBlueprint(bp))
      .finally(() => setLoadingBlueprint(false));
  });

  const acousticsLabel = createMemo(() => {
    const v = acousticsBias();
    if (v <= 25) return "Whisper Quiet";
    if (v <= 55) return "Balanced Acoustics";
    if (v <= 80) return "Responsive Boost";
    return "Maximum Speed";
  });

  /* SVG arc math for Holographic Dial */
  const dialRadius = 74;
  const dialCirc = 2 * Math.PI * dialRadius;
  const dialArc = dialCirc * 0.75; // 270-degree sweep
  const dialOffset = createMemo(() => dialArc - (acousticsBias() / 100) * dialArc);
  const dialKnobAngle = createMemo(() => -225 + (acousticsBias() / 100) * 270);

  const handleSelectPersona = (p: PersonaCard) => {
    setPersona(p.id);
    setAcousticsBias(p.recommendedBias);
  };

  const handleSkip = async () => {
    await props.arb.updateConfig({ onboardingCompleted: true });
    props.onComplete();
  };

  const handleApply = async () => {
    setApplying(true);
    try {
      const res = await props.arb.applyCalibration(answers());
      if (res) {
        props.arb.pushToast(
          "success",
          "Optimal Setup Applied",
          res.skippedElevationCount > 0
            ? `${res.appliedCount} settings applied (${res.skippedElevationCount} require Admin — ready anytime in Settings).`
            : `${res.appliedCount} hardware & governor optimizations active.`,
        );
        props.onComplete();
      }
    } finally {
      setApplying(false);
    }
  };

  const topo = () => props.arb.topology();
  const snap = () => props.arb.snap();
  const elevated = () => !!props.arb.privilege()?.isElevated;

  return (
    <div class="flex h-screen w-screen flex-col overflow-hidden text-[var(--fg)]">
      {/* Frameless Top Bar */}
      <header
        data-tauri-drag-region
        class="chrome-bar flex h-11 shrink-0 select-none items-center justify-between pl-4 pr-0"
      >
        <div class="flex items-center gap-2.5" data-tauri-drag-region>
          <QuasarLogo size={22} />
          <span class="text-[13.5px] font-semibold tracking-tight">Quasar Calibration</span>
          <Badge tone="accent" class="num">
            {step()}/4
          </Badge>
        </div>

        <div class="flex h-full items-center gap-2">
          <Button variant="ghost" size="sm" onClick={() => void handleSkip()}>
            Skip for now
          </Button>
          <div class="flex h-full items-center">
            <button
              type="button"
              aria-label="Minimize window"
              onClick={() => void windowControls.minimize()}
              class="caption-btn"
            >
              <Minus size={14} />
            </button>
            <button
              type="button"
              aria-label="Close window"
              onClick={() => void windowControls.close()}
              class="caption-btn close"
            >
              <X size={15} />
            </button>
          </div>
        </div>
      </header>

      {/* Main Centered Calibration Stage */}
      <main class="flex-1 overflow-y-auto px-5 py-7">
        <div class="mx-auto max-w-[940px] space-y-6 view-enter">
          {/* Progress Bar */}
          <div class="flex items-center justify-between gap-3">
            <div class="flex items-center gap-2">
              <For each={[1, 2, 3, 4] as const}>
                {(idx) => (
                  <button
                    type="button"
                    onClick={() => setStep(idx)}
                    aria-current={step() === idx ? "step" : undefined}
                    class={cx(
                      "flex items-center gap-2 rounded-full border px-3 py-1 text-[12px] font-medium transition-all cursor-pointer",
                      step() === idx
                        ? "border-[var(--accent)] bg-[var(--accent-soft-strong)] text-[var(--accent-text)]"
                        : step() > idx
                          ? "border-transparent bg-[var(--ok-soft)] text-[var(--ok)]"
                          : "border-[var(--border)] bg-[var(--surface-2)] text-[var(--fg-muted)]",
                    )}
                  >
                    <span class="num font-semibold">{idx}</span>
                    <span class="hidden sm:inline">
                      {idx === 1 ? "Persona" : idx === 2 ? "Acoustics & Glass" : idx === 3 ? "Net & SSD" : "Blueprint"}
                    </span>
                  </button>
                )}
              </For>
            </div>
            <span class="text-[12px] text-[var(--fg-subtle)] num hidden md:inline">
              {topo()?.cpuName ?? "Detecting hardware..."}
            </span>
          </div>

          {/* Step Content Card */}
          <Card padding="lg" class="min-h-[440px] flex flex-col justify-between">
            <SolidSwitch>
              {/* STEP 1: Persona */}
              <Match when={step() === 1}>
                <div class="space-y-5">
                  <div>
                    <div class="eyebrow mb-1">Step 1 of 4 — Workload Intent</div>
                    <h1 class="text-[24px] font-semibold tracking-tight text-[var(--fg)]">
                      How do you use this Windows 11 PC?
                    </h1>
                    <p class="mt-1 text-[13.5px] text-[var(--fg-muted)]">
                      Quasar tailors ProBalance thresholds, SmartTrim guards, and hardware EPP automatically. You can
                      adjust every parameter later.
                    </p>
                  </div>

                  <div class="grid grid-cols-1 sm:grid-cols-2 lg:grid-cols-3 gap-3">
                    <For each={PERSONAS}>
                      {(p) => {
                        const active = () => persona() === p.id;
                        return (
                          <button
                            type="button"
                            aria-pressed={active()}
                            onClick={() => handleSelectPersona(p)}
                            class="glass-card selectable p-4 flex flex-col justify-between gap-3"
                          >
                            <div class="space-y-1.5">
                              <div class="flex items-center justify-between gap-2">
                                <span class="flex h-8 w-8 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent-text)]">
                                  <Show
                                    when={p.id === "developer"}
                                    fallback={
                                      <Show
                                        when={p.id === "creative"}
                                        fallback={
                                          <Show
                                            when={p.id === "quiet"}
                                            fallback={
                                              <Show when={p.id === "productivity"} fallback={<Sparkles size={16} />}>
                                                <Zap size={16} />
                                              </Show>
                                            }
                                          >
                                            <Volume1 size={16} />
                                          </Show>
                                        }
                                      >
                                        <Wand2 size={16} />
                                      </Show>
                                    }
                                  >
                                    <Code2 size={16} />
                                  </Show>
                                </span>
                                <Show when={active()}>
                                  <Badge tone="accent">Selected</Badge>
                                </Show>
                              </div>
                              <div class="text-[14.5px] font-semibold text-[var(--fg)]">{p.title}</div>
                              <p class="text-[12px] text-[var(--fg-muted)] leading-snug">{p.tagline}</p>
                            </div>
                            <ul class="space-y-1 pt-2 border-t border-[var(--border)] text-[11.5px] text-[var(--fg-subtle)]">
                              <For each={p.highlights}>
                                {(h) => (
                                  <li class="flex items-center gap-1.5">
                                    <Check size={11} class="text-[var(--accent-text)] shrink-0" />
                                    <span>{h}</span>
                                  </li>
                                )}
                              </For>
                            </ul>
                          </button>
                        );
                      }}
                    </For>
                  </div>
                </div>
              </Match>

              {/* STEP 2: Holographic Acoustics Dial + Glass Material */}
              <Match when={step() === 2}>
                <div class="space-y-5">
                  <div>
                    <div class="eyebrow mb-1">Step 2 of 4 — Acoustics & Atmosphere</div>
                    <h1 class="text-[24px] font-semibold tracking-tight text-[var(--fg)]">
                      Dial in Acoustics vs Responsiveness
                    </h1>
                    <p class="mt-1 text-[13.5px] text-[var(--fg-muted)]">
                      Balances Intel/AMD Energy Performance Preference (EPP) and idle behavior, plus previews your
                      Liquid Glass surface live.
                    </p>
                  </div>

                  <div class="grid grid-cols-1 md:grid-cols-2 gap-6 items-center">
                    {/* Holographic Dial */}
                    <div class="glass-well p-5 flex flex-col items-center gap-4">
                      <div class="relative flex items-center justify-center">
                        <svg width="196" height="196" viewBox="0 0 196 196" aria-hidden="true">
                          <defs>
                            <linearGradient id="arbiterDialGrad" x1="0%" y1="0%" x2="100%" y2="100%">
                              <stop offset="0%" stop-color="var(--ok)" />
                              <stop offset="50%" stop-color="var(--accent)" />
                              <stop offset="100%" stop-color="var(--warn)" />
                            </linearGradient>
                          </defs>
                          {/* Track arc */}
                          <circle
                            cx="98"
                            cy="98"
                            r={dialRadius}
                            fill="none"
                            stroke="var(--surface-2-hover)"
                            stroke-width="11"
                            stroke-linecap="round"
                            stroke-dasharray={`${dialArc} ${dialCirc}`}
                            transform="rotate(135 98 98)"
                          />
                          {/* Active luminous arc */}
                          <circle
                            cx="98"
                            cy="98"
                            r={dialRadius}
                            fill="none"
                            stroke="url(#arbiterDialGrad)"
                            stroke-width="11"
                            stroke-linecap="round"
                            stroke-dasharray={`${dialArc} ${dialCirc}`}
                            stroke-dashoffset={dialOffset()}
                            transform="rotate(135 98 98)"
                            style={{
                              transition: "stroke-dashoffset 0.16s ease-out",
                              filter: "drop-shadow(0 0 8px var(--accent-glow))",
                            }}
                          />
                          {/* Outer subtle tick ring */}
                          <circle
                            cx="98"
                            cy="98"
                            r="88"
                            fill="none"
                            stroke="var(--border)"
                            stroke-width="1"
                            stroke-dasharray="2 6"
                          />
                          {/* Indicator pip */}
                          <g transform={`rotate(${dialKnobAngle()} 98 98)`}>
                            <circle
                              cx={98 + dialRadius}
                              cy="98"
                              r="6"
                              fill="#ffffff"
                              stroke="var(--accent)"
                              stroke-width="2.5"
                            />
                          </g>
                        </svg>

                        <div class="absolute inset-0 flex flex-col items-center justify-center text-center pointer-events-none">
                          <span class="eyebrow">Bias</span>
                          <span class="num text-[34px] font-bold leading-none text-[var(--fg)] mt-0.5">
                            {acousticsBias()}
                          </span>
                          <span class="text-[12px] font-semibold text-[var(--accent-text)] mt-1">
                            {acousticsLabel()}
                          </span>
                        </div>
                      </div>

                      <div class="w-full space-y-2">
                        <Slider
                          min={0}
                          max={100}
                          value={acousticsBias()}
                          ariaLabel="Acoustics versus speed bias"
                          onInput={setAcousticsBias}
                          onChange={setAcousticsBias}
                        />
                        <div class="flex justify-between text-[11.5px] text-[var(--fg-muted)]">
                          <span>0 — Whisper Quiet</span>
                          <span class="num">Est. EPP {Math.max(0, 100 - acousticsBias())}</span>
                          <span>100 — Max Speed</span>
                        </div>
                      </div>
                    </div>

                    {/* Material & Accent live customization */}
                    <div class="space-y-4">
                      <div>
                        <div class="flex items-center gap-2 text-[13px] font-semibold text-[var(--fg)] mb-2">
                          <Sparkles size={14} class="text-[var(--accent-text)]" />
                          Surface Material (Live Preview)
                        </div>
                        <div class="space-y-2">
                          <For each={MATERIALS}>
                            {(m) => {
                              const active = () => props.arb.surfaceMaterial() === m.id;
                              return (
                                <button
                                  type="button"
                                  aria-pressed={active()}
                                  onClick={() => void props.arb.setSurfaceMaterial(m.id)}
                                  class={cx(
                                    "w-full rounded-xl border px-3.5 py-2.5 text-left transition-colors cursor-pointer flex items-center justify-between gap-2",
                                    active()
                                      ? "border-[var(--accent)] bg-[var(--accent-soft)]"
                                      : "border-[var(--border)] bg-[var(--surface-2)] hover:bg-[var(--surface-2-hover)]",
                                  )}
                                >
                                  <div>
                                    <div class="text-[13px] font-semibold text-[var(--fg)]">{m.label}</div>
                                    <div class="text-[11.5px] text-[var(--fg-muted)]">{m.desc}</div>
                                  </div>
                                  <Show when={active()}>
                                    <CheckCircle2 size={16} class="text-[var(--accent-text)] shrink-0" />
                                  </Show>
                                </button>
                              );
                            }}
                          </For>
                        </div>
                      </div>

                      <div>
                        <div class="flex items-center gap-2 text-[13px] font-semibold text-[var(--fg)] mb-2">
                          <Palette size={14} class="text-[var(--accent-text)]" />
                          Accent Color
                        </div>
                        <div class="flex flex-wrap items-center gap-2.5">
                          <For each={ACCENT_PRESETS}>
                            {(preset) => {
                              const active = () => props.arb.accentPreset() === preset.id;
                              const color = () => (props.arb.isDark() ? preset.dark : preset.light);
                              return (
                                <button
                                  type="button"
                                  title={preset.label}
                                  aria-label={preset.label}
                                  aria-pressed={active()}
                                  onClick={() => void props.arb.setAccentPreset(preset.id)}
                                  class={cx(
                                    "flex items-center gap-2 rounded-full border px-2.5 py-1.5 text-[12px] font-medium transition-all cursor-pointer",
                                    active()
                                      ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]"
                                      : "border-[var(--border)] bg-[var(--surface-2)] text-[var(--fg-muted)] hover:text-[var(--fg)]",
                                  )}
                                >
                                  <span
                                    class="h-3.5 w-3.5 rounded-full border border-white/30"
                                    style={{ background: color() }}
                                  />
                                  <span>{preset.label.replace(" Accent", "")}</span>
                                </button>
                              );
                            }}
                          </For>
                        </div>
                      </div>
                    </div>
                  </div>
                </div>
              </Match>

              {/* STEP 3: Network & SSD Care */}
              <Match when={step() === 3}>
                <div class="space-y-5">
                  <div>
                    <div class="eyebrow mb-1">Step 3 of 4 — Network & Storage Safety</div>
                    <h1 class="text-[24px] font-semibold tracking-tight text-[var(--fg)]">
                      Enable Zero-Risk Network & SSD Intelligence
                    </h1>
                    <p class="mt-1 text-[13.5px] text-[var(--fg-muted)]">
                      Every optimization uses documented Windows 11 APIs with atomic rollback and zero OS-breaking
                      registry hacks.
                    </p>
                  </div>

                  <div class="space-y-3">
                    <div class="glass-well p-4 flex items-start justify-between gap-4">
                      <div class="flex items-start gap-3">
                        <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--info-soft)] text-[var(--info)]">
                          <Network size={18} />
                        </div>
                        <div>
                          <div class="flex items-center gap-2">
                            <span class="text-[14px] font-semibold text-[var(--fg)]">
                              Live DNS Benchmark & Encrypted DoH
                            </span>
                            <Badge tone="info">Encrypted</Badge>
                          </div>
                          <p class="mt-1 text-[12.5px] text-[var(--fg-muted)] leading-relaxed">
                            Benchmarks Cloudflare, Quad9, Google, AdGuard, and your ISP in parallel, then enables
                            Windows 11 native DNS-over-HTTPS on the lowest-latency resolver.
                          </p>
                        </div>
                      </div>
                      <Switch checked={autoDnsDoh()} onChange={setAutoDnsDoh} label="Enable DNS over HTTPS" />
                    </div>

                    <div class="glass-well p-4 flex items-start justify-between gap-4">
                      <div class="flex items-start gap-3">
                        <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent-text)]">
                          <Gauge size={18} />
                        </div>
                        <div>
                          <div class="flex items-center gap-2">
                            <span class="text-[14px] font-semibold text-[var(--fg)]">
                              BBR2 Congestion Control + Win11 Loopback Safety Fix
                            </span>
                            <Badge tone="accent">Low Jitter</Badge>
                          </div>
                          <p class="mt-1 text-[12.5px] text-[var(--fg-muted)] leading-relaxed">
                            Switches TCP congestion control to modern BBR2 to cut bufferbloat under load while
                            automatically disabling loopback large MTU to prevent localhost stalls on Windows 11.
                          </p>
                        </div>
                      </div>
                      <Switch checked={enableBbr2()} onChange={setEnableBbr2} label="Enable BBR2 TCP" />
                    </div>

                    <div class="glass-well p-4 flex items-start justify-between gap-4">
                      <div class="flex items-start gap-3">
                        <div class="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--ok-soft)] text-[var(--ok)]">
                          <HardDrive size={18} />
                        </div>
                        <div>
                          <div class="flex items-center gap-2">
                            <span class="text-[14px] font-semibold text-[var(--fg)]">
                              NVMe / SSD TRIM Verification & ReTrim-Only Guard
                            </span>
                            <Badge tone="ok">SSD Safe</Badge>
                          </div>
                          <p class="mt-1 text-[12.5px] text-[var(--fg-muted)] leading-relaxed">
                            Verifies NTFS TRIM is active (`DisableDeleteNotify = 0`) and guarantees Quasar only ever
                            issues ReTrim on solid-state drives — never classic wear-inducing defragmentation.
                          </p>
                        </div>
                      </div>
                      <Switch checked={verifySsdCare()} onChange={setVerifySsdCare} label="Verify SSD TRIM Care" />
                    </div>
                  </div>
                </div>
              </Match>

              {/* STEP 4: Live Hardware Blueprint Preview */}
              <Match when={step() === 4}>
                <div class="space-y-5">
                  <div>
                    <div class="eyebrow mb-1">Step 4 of 4 — Live Hardware Blueprint</div>
                    <h1 class="text-[24px] font-semibold tracking-tight text-[var(--fg)]">
                      Ready to Calibrate Your Machine
                    </h1>
                    <p class="mt-1 text-[13.5px] text-[var(--fg-muted)]">
                      Every step below is logged to the explainable Decision Ledger with 1-click Undo and Global Restore
                      Defaults.
                    </p>
                  </div>

                  {/* Real Detected Hardware Strip */}
                  <div class="grid grid-cols-2 lg:grid-cols-4 gap-2.5">
                    <div class="glass-well p-3">
                      <div class="flex items-center gap-1.5 text-[11px] text-[var(--fg-subtle)] mb-1">
                        <Cpu size={12} class="text-[var(--accent-text)]" />
                        <span>Processor</span>
                      </div>
                      <div class="text-[12.5px] font-semibold text-[var(--fg)] truncate" title={topo()?.cpuName}>
                        {topo()?.cpuName ?? "Detecting..."}
                      </div>
                      <div class="num text-[11px] text-[var(--fg-muted)] mt-0.5">
                        {topo()?.physicalCores ?? "--"}C / {topo()?.logicalProcessors ?? "--"}T{" "}
                        {topo()?.isHybrid ? "Hybrid" : `${topo()?.cacheDomains ?? 1} CCD`}
                      </div>
                    </div>

                    <div class="glass-well p-3">
                      <div class="flex items-center gap-1.5 text-[11px] text-[var(--fg-subtle)] mb-1">
                        <MemoryStick size={12} style={{ color: "#b79cff" }} />
                        <span>Memory</span>
                      </div>
                      <div class="num text-[12.5px] font-semibold text-[var(--fg)]">
                        {topo() ? fmtMb(topo()!.totalMemoryMb) : "--"}
                      </div>
                      <div class="num text-[11px] text-[var(--fg-muted)] mt-0.5">
                        {snap() ? `${snap()!.memory.loadPct}% active load` : "Live telemetry"}
                      </div>
                    </div>

                    <div class="glass-well p-3">
                      <div class="flex items-center gap-1.5 text-[11px] text-[var(--fg-subtle)] mb-1">
                        <HardDrive size={12} class="text-[var(--ok)]" />
                        <span>Primary Drive</span>
                      </div>
                      <div
                        class="text-[12.5px] font-semibold text-[var(--fg)] truncate"
                        title={snap()?.storage.primaryDriveName}
                      >
                        {snap()?.storage.primaryDriveName || "System Volume"}
                      </div>
                      <div class="num text-[11px] text-[var(--fg-muted)] mt-0.5">
                        {snap()?.storage.primaryMediaType ?? "Detecting"}
                        {snap()?.storage.primaryTempC != null ? ` · ${snap()!.storage.primaryTempC}°C` : ""}
                      </div>
                    </div>

                    <div class="glass-well p-3">
                      <div class="flex items-center gap-1.5 text-[11px] text-[var(--fg-subtle)] mb-1">
                        <Network size={12} class="text-[var(--info)]" />
                        <span>Network NIC</span>
                      </div>
                      <div
                        class="text-[12.5px] font-semibold text-[var(--fg)] truncate"
                        title={snap()?.network.activeAdapter}
                      >
                        {snap()?.network.activeAdapter || "Active Adapter"}
                      </div>
                      <div class="num text-[11px] text-[var(--fg-muted)] mt-0.5">
                        {snap()?.network.linkSpeedMbps ? `${snap()?.network.linkSpeedMbps} Mbps` : "Connected"}
                        {snap()?.network.pingMs != null ? ` · ${snap()?.network.pingMs?.toFixed(0)}ms` : ""}
                      </div>
                    </div>
                  </div>

                  {/* Blueprint Summary & Steps */}
                  <Show
                    when={!loadingBlueprint() && blueprint()}
                    fallback={
                      <div class="space-y-2">
                        <div class="skeleton h-12 w-full" />
                        <div class="skeleton h-12 w-full" />
                        <div class="skeleton h-12 w-full" />
                      </div>
                    }
                  >
                    {(bp) => (
                      <div class="space-y-3">
                        <div class="flex flex-wrap items-center justify-between gap-2 text-[12.5px]">
                          <div class="flex items-center gap-2">
                            <span class="text-[var(--fg-muted)]">Recommended Posture:</span>
                            <Badge tone="accent">
                              {INTENT_LABEL[bp().recommendedIntentMode] ?? bp().recommendedIntentMode}
                            </Badge>
                            <Badge tone="neutral" class="num">
                              Target AC EPP: {bp().targetEppAc}
                            </Badge>
                          </div>
                          <span class="num text-[12px] text-[var(--fg-subtle)]">{bp().steps.length} actions queued</span>
                        </div>

                        <Show when={!elevated() && bp().steps.some((s) => s.requiresElevation)}>
                          <Notice
                            tone="warn"
                            title="Running in Standard User Mode"
                            action={
                              <Button size="sm" onClick={() => void props.arb.requestElevation()}>
                                <ShieldAlert size={13} />
                                Elevate (UAC)
                              </Button>
                            }
                          >
                            All user-mode governor settings apply immediately. Kernel/NIC steps marked{" "}
                            <strong>Admin</strong> will be safely skipped until elevated.
                          </Notice>
                        </Show>

                        <div class="max-h-[210px] overflow-y-auto pr-1 space-y-2">
                          <For each={bp().steps}>
                            {(item) => (
                              <div class="glass-well px-3.5 py-2.5 flex items-center justify-between gap-3">
                                <div class="min-w-0">
                                  <div class="flex items-center gap-2">
                                    <Badge tone="neutral" class="text-[10.5px]">
                                      {item.category}
                                    </Badge>
                                    <span class="text-[13px] font-semibold text-[var(--fg)] truncate">
                                      {item.title}
                                    </span>
                                  </div>
                                  <p class="mt-0.5 text-[12px] text-[var(--fg-muted)] leading-snug">
                                    {item.description}
                                  </p>
                                </div>
                                <Show
                                  when={item.requiresElevation && !elevated()}
                                  fallback={
                                    <Badge tone="ok" class="shrink-0">
                                      Ready
                                    </Badge>
                                  }
                                >
                                  <Badge tone="warn" class="shrink-0">
                                    Admin
                                  </Badge>
                                </Show>
                              </div>
                            )}
                          </For>
                        </div>
                      </div>
                    )}
                  </Show>
                </div>
              </Match>
            </SolidSwitch>

            {/* Footer Controls */}
            <div class="mt-6 pt-4 border-t border-[var(--border)] flex items-center justify-between gap-3">
              <div>
                <Show when={step() > 1}>
                  <Button onClick={() => setStep((s) => (s > 1 ? ((s - 1) as 1 | 2 | 3 | 4) : 1))}>
                    <ArrowLeft size={14} />
                    <span>Back</span>
                  </Button>
                </Show>
              </div>

              <div class="flex items-center gap-2.5">
                <Show
                  when={step() < 4}
                  fallback={
                    <Button variant="primary" size="lg" loading={applying()} onClick={() => void handleApply()}>
                      <Sparkles size={15} />
                      <span>Apply Optimal Setup & Enter Command Deck</span>
                    </Button>
                  }
                >
                  <Button
                    variant="primary"
                    onClick={() => setStep((s) => (s < 4 ? ((s + 1) as 1 | 2 | 3 | 4) : 4))}
                  >
                    <span>Continue</span>
                    <ArrowRight size={14} />
                  </Button>
                </Show>
              </div>
            </div>
          </Card>
        </div>
      </main>
    </div>
  );
}
