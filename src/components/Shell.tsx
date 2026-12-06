/**
 * Dual-navigation application shell for Quasar v1.0.0:
 * - Standard Mode: Full-bleed Command Deck + Floating Frosted Lucent Dock
 *   (Command Deck, CPU Micro-Die, Quick Tune popover, Enable Pro Mode).
 * - Pro Mode: Frosted Left Navigation Rail (all 10 views + Quasar Self-Efficiency meter).
 * - Hosts hidden Chromium SVG optical refraction filter (`#obsidian-refract`).
 * - Global Ctrl+Shift+P shortcut toggles Standard <-> Pro Mode.
 * - Auto-scrolls main viewport to top on view switch.
 */
import { For, Show, createEffect, createMemo, createSignal, onCleanup, onMount, type JSX } from "solid-js";
import {
  Activity,
  Box,
  CheckCircle2,
  Cpu,
  HardDrive,
  Info,
  LayoutDashboard,
  MemoryStick,
  Network,
  PanelLeft,
  Rocket,
  ScrollText,
  Settings,
  SlidersHorizontal,
  X,
  XCircle,
  Zap,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { IntentMode, ViewId } from "../types/arbiter";
import { INTENT_LABEL, cx } from "../lib/format";
import TitleBar from "./TitleBar";
import { Badge, Button, Meter, Switch } from "./ui";

export interface ShellProps {
  arb: ArbiterApi;
  activeView: ViewId;
  onNavigate: (v: ViewId) => void;
  children: JSX.Element;
}

interface NavItem {
  id: ViewId;
  label: string;
  group: "Overview" | "Subsystems" | "Control";
  icon: () => JSX.Element;
}

const NAV_ITEMS: NavItem[] = [
  { id: "deck", label: "Command Deck", group: "Overview", icon: () => <LayoutDashboard size={16} /> },
  { id: "lab", label: "CPU Micro-Die", group: "Overview", icon: () => <Box size={16} /> },
  { id: "processes", label: "Processes", group: "Subsystems", icon: () => <Cpu size={16} /> },
  { id: "memory", label: "Memory", group: "Subsystems", icon: () => <MemoryStick size={16} /> },
  { id: "storage", label: "Storage & SSD", group: "Subsystems", icon: () => <HardDrive size={16} /> },
  { id: "network", label: "Network & QoS", group: "Subsystems", icon: () => <Network size={16} /> },
  { id: "energy", label: "Energy", group: "Subsystems", icon: () => <Zap size={16} /> },
  { id: "startup", label: "Startup & GPU", group: "Subsystems", icon: () => <Rocket size={16} /> },
  { id: "rules", label: "Rules & Ledger", group: "Control", icon: () => <ScrollText size={16} /> },
  { id: "settings", label: "Settings", group: "Control", icon: () => <Settings size={16} /> },
];

const NAV_GROUPS: Array<NavItem["group"]> = ["Overview", "Subsystems", "Control"];
const INTENT_MODES: IntentMode[] = ["adaptive", "focus", "throughput", "quiet"];

export default function Shell(props: ShellProps) {
  let mainRef: HTMLElement | undefined;
  let quickTuneRef: HTMLDivElement | undefined;
  let quickTuneBtnRef: HTMLButtonElement | undefined;
  const [quickTuneOpen, setQuickTuneOpen] = createSignal(false);
  const [trimBusy, setTrimBusy] = createSignal(false);
  const [ssdBusy, setSsdBusy] = createSignal(false);

  /* Auto-scroll viewport to top on view change */
  createEffect(() => {
    const _v = props.activeView;
    void _v;
    if (mainRef) mainRef.scrollTop = 0;
  });

  /* Close Quick Tune popover if entering Pro Mode */
  createEffect(() => {
    if (props.arb.proMode()) setQuickTuneOpen(false);
  });

  /* Global Ctrl+Shift+P shortcut + Quick Tune click-outside */
  onMount(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.key.toLowerCase() === "p") {
        e.preventDefault();
        props.arb.toggleProMode();
      } else if (e.key === "Escape" && quickTuneOpen()) {
        setQuickTuneOpen(false);
      }
    };
    const onDocDown = (e: PointerEvent) => {
      if (!quickTuneOpen()) return;
      const target = e.target as Node | null;
      if (quickTuneRef?.contains(target) || quickTuneBtnRef?.contains(target)) return;
      setQuickTuneOpen(false);
    };
    window.addEventListener("keydown", onKey);
    window.addEventListener("pointerdown", onDocDown);
    onCleanup(() => {
      window.removeEventListener("keydown", onKey);
      window.removeEventListener("pointerdown", onDocDown);
    });
  });

  const activeIntent = createMemo(() => props.arb.config()?.intentMode ?? "adaptive");
  const selfCpu = createMemo(() => props.arb.snap()?.arbiterCpuPct ?? 0.2);
  const selfRam = createMemo(() => props.arb.snap()?.arbiterRamMb ?? 42);

  const runQuickTrim = async () => {
    setTrimBusy(true);
    try {
      await props.arb.runMemoryReclaim("smartTrimCold");
    } finally {
      setTrimBusy(false);
    }
  };

  const runQuickSsd = async () => {
    setSsdBusy(true);
    try {
      await props.arb.optimizeVolume("C:");
    } finally {
      setSsdBusy(false);
    }
  };

  return (
    <div class="flex h-screen w-screen flex-col overflow-hidden text-[var(--fg)]">
      <TitleBar arb={props.arb} activeView={props.activeView} onNavigate={props.onNavigate} />

      <div class="relative flex flex-1 min-h-0 overflow-hidden">
        {/* Pro Mode Left Navigation Rail */}
        <Show when={props.arb.proMode()}>
          <aside
            aria-label="Pro Engineering Navigation"
            class="chrome-rail flex w-[232px] shrink-0 flex-col justify-between overflow-y-auto px-3 py-4"
            style={{ animation: "slide-rail 0.24s cubic-bezier(0.2, 0.8, 0.2, 1) both" }}
          >
            <nav class="space-y-4">
              <For each={NAV_GROUPS}>
                {(group) => (
                  <div>
                    <div class="eyebrow px-3 mb-1.5">{group}</div>
                    <div class="space-y-0.5">
                      <For each={NAV_ITEMS.filter((i) => i.group === group)}>
                        {(item) => (
                          <button
                            type="button"
                            aria-current={props.activeView === item.id ? "page" : undefined}
                            onClick={() => props.onNavigate(item.id)}
                            class="nav-item"
                          >
                            <span class="shrink-0 opacity-90">{item.icon()}</span>
                            <span class="truncate">{item.label}</span>
                          </button>
                        )}
                      </For>
                    </div>
                  </div>
                )}
              </For>
            </nav>

            {/* Quasar Self-Efficiency Mini-Meter */}
            <div class="mt-4 pt-3 border-t border-[var(--border)] space-y-2.5">
              <div class="glass-well p-3 space-y-2">
                <div class="flex items-center justify-between gap-2">
                  <span class="flex items-center gap-1.5 text-[11px] font-semibold text-[var(--fg-muted)]">
                    <Activity size={12} class="text-[var(--accent-text)]" />
                    Quasar Overhead
                  </span>
                  <Badge tone="ok" class="text-[10px] px-1.5 py-0.5">
                    {INTENT_LABEL[activeIntent()] ?? activeIntent()}
                  </Badge>
                </div>
                <div class="flex items-baseline justify-between text-[11.5px] num">
                  <span class="text-[var(--fg)] font-semibold">{selfCpu().toFixed(2)}% CPU</span>
                  <span class="text-[var(--fg-muted)]">{selfRam().toFixed(0)} MB RAM</span>
                </div>
                <Meter value={Math.min(100, selfCpu() * 12)} tone={selfCpu() > 2 ? "warn" : "ok"} height={4} />
              </div>
              <div class="flex items-center justify-between px-1 text-[11px] text-[var(--fg-subtle)]">
                <span>Toggle Mode</span>
                <span class="kbd">Ctrl+Shift+P</span>
              </div>
            </div>
          </aside>
        </Show>

        {/* Main Scroll Viewport */}
        <main
          ref={mainRef}
          class={cx(
            "flex-1 min-w-0 overflow-y-auto overflow-x-hidden",
            !props.arb.proMode() ? (props.activeView === "deck" ? "pb-20" : "pb-24") : "pb-8",
          )}
        >
          <div
            class={cx(
              "mx-auto w-full view-enter",
              !props.arb.proMode() && props.activeView === "deck"
                ? "max-w-[1600px] px-4 sm:px-6 pt-3.5 pb-2"
                : "max-w-[1440px] px-5 sm:px-7 py-5",
            )}
          >
            {props.children}
          </div>
        </main>

        {/* Standard Mode Floating Frosted Lucent Dock */}
        <Show when={!props.arb.proMode()}>
          <div class="fixed left-1/2 bottom-5 z-40 -translate-x-1/2">
            {/* Floating Quick Tune Popover above Dock */}
            <Show when={quickTuneOpen()}>
              <div
                ref={quickTuneRef}
                class="popover bottom-[62px] left-1/2 -translate-x-1/2 w-[360px] max-w-[92vw] p-4 space-y-3.5"
              >
                <div class="flex items-center justify-between">
                  <div>
                    <div class="eyebrow">Quick Tune</div>
                    <div class="text-[13.5px] font-semibold text-[var(--fg)]">Governor Posture & Actions</div>
                  </div>
                  <button
                    type="button"
                    aria-label="Close Quick Tune"
                    onClick={() => setQuickTuneOpen(false)}
                    class="btn btn-icon btn-ghost h-7 w-7"
                  >
                    <X size={14} />
                  </button>
                </div>

                {/* Intent Mode Selector */}
                <div class="grid grid-cols-2 gap-1.5">
                  <For each={INTENT_MODES}>
                    {(m) => {
                      const active = () => activeIntent() === m;
                      return (
                        <button
                          type="button"
                          aria-pressed={active()}
                          onClick={() => void props.arb.setIntentMode(m)}
                          class={cx(
                            "rounded-xl border px-3 py-2 text-left text-[12px] font-medium transition-colors cursor-pointer",
                            active()
                              ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]"
                              : "border-[var(--border)] bg-[var(--surface-2)] text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)]",
                          )}
                        >
                          {INTENT_LABEL[m]}
                        </button>
                      );
                    }}
                  </For>
                </div>

                {/* 1-Click Safe Actions */}
                <div class="grid grid-cols-2 gap-2">
                  <Button size="sm" loading={trimBusy()} onClick={() => void runQuickTrim()}>
                    <MemoryStick size={13} />
                    <span>Relieve RAM</span>
                  </Button>
                  <Button size="sm" loading={ssdBusy()} onClick={() => void runQuickSsd()}>
                    <HardDrive size={13} />
                    <span>Trim C: SSD</span>
                  </Button>
                </div>

                <div class="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-2)] px-3 py-2">
                  <div class="text-[12px]">
                    <div class="font-medium text-[var(--fg)]">Keep Awake</div>
                    <div class="text-[11px] text-[var(--fg-muted)]">Prevent idle display sleep</div>
                  </div>
                  <Switch
                    checked={!!props.arb.snap()?.power.keepAwakeActive}
                    onChange={(v) => void props.arb.setKeepAwake(v)}
                    label="Keep Awake"
                  />
                </div>
              </div>
            </Show>

            <nav aria-label="Lucent Command Dock" class="lucent-dock !static !transform-none !animate-none">
              <button
                type="button"
                aria-current={props.activeView === "deck" ? "page" : undefined}
                onClick={() => props.onNavigate("deck")}
                class="lucent-item"
              >
                <LayoutDashboard size={15} />
                <span>Command Deck</span>
              </button>

              <button
                type="button"
                aria-current={props.activeView === "lab" ? "page" : undefined}
                onClick={() => props.onNavigate("lab")}
                class="lucent-item"
              >
                <Box size={15} />
                <span>CPU Micro-Die</span>
              </button>

              <button
                ref={quickTuneBtnRef}
                type="button"
                aria-expanded={quickTuneOpen()}
                onClick={() => setQuickTuneOpen((v) => !v)}
                class={cx("lucent-item", quickTuneOpen() && "active")}
              >
                <SlidersHorizontal size={15} />
                <span>Quick Tune</span>
              </button>

              <span class="lucent-sep" aria-hidden="true" />

              <button
                type="button"
                onClick={() => props.arb.setProMode(true)}
                class="lucent-item text-[var(--accent-text)]"
                title="Open full 10-view Pro Engineering Workbench (Ctrl+Shift+P)"
              >
                <PanelLeft size={15} />
                <span>Enable Pro Mode</span>
              </button>
            </nav>
          </div>
        </Show>

        {/* Toast Notifications */}
        <Show when={props.arb.toasts().length > 0}>
          <div
            aria-live="polite"
            class={cx(
              "fixed right-5 z-50 flex w-[340px] max-w-[90vw] flex-col gap-2 pointer-events-none",
              props.arb.proMode() ? "bottom-5" : "bottom-20",
            )}
          >
            <For each={props.arb.toasts()}>
              {(toast) => (
                <div class="toast pointer-events-auto flex items-start gap-2.5">
                  <span
                    class="mt-0.5 shrink-0"
                    style={{
                      color:
                        toast.kind === "success"
                          ? "var(--ok)"
                          : toast.kind === "error"
                            ? "var(--danger)"
                            : "var(--info)",
                    }}
                  >
                    <Show
                      when={toast.kind === "success"}
                      fallback={
                        <Show when={toast.kind === "error"} fallback={<Info size={16} />}>
                          <XCircle size={16} />
                        </Show>
                      }
                    >
                      <CheckCircle2 size={16} />
                    </Show>
                  </span>
                  <div class="min-w-0 flex-1">
                    <div class="text-[12.5px] font-semibold text-[var(--fg)] leading-snug">{toast.message}</div>
                    <Show when={toast.detail}>
                      <div class="mt-0.5 text-[11.5px] text-[var(--fg-muted)] leading-snug break-words">
                        {toast.detail}
                      </div>
                    </Show>
                  </div>
                  <button
                    type="button"
                    aria-label="Dismiss notification"
                    onClick={() => props.arb.dismissToast(toast.id)}
                    class="shrink-0 rounded-md p-1 text-[var(--fg-subtle)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)] cursor-pointer"
                  >
                    <X size={13} />
                  </button>
                </div>
              )}
            </For>
          </div>
        </Show>
      </div>
    </div>
  );
}
