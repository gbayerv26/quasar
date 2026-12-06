/**
 * Custom frameless Dark Obsidian Liquid Glass TitleBar for Quasar v1.0.0.
 * Features: Quasar SVG prism mark, System Vitality Pulse pill (0-100),
 * Accent Palette + Surface Material + Theme popover, sliding Standard|Pro mode switch,
 * Privilege status pill, and native Windows 11 Minimize / Maximize / Close caption buttons.
 */
import { For, Show, createMemo, createSignal, onCleanup, onMount } from "solid-js";
import { Portal } from "solid-js/web";
import {
  AlertTriangle,
  Check,
  Copy,
  Minus,
  Moon,
  Monitor,
  Palette,
  ShieldAlert,
  ShieldCheck,
  Square,
  Sun,
  X,
} from "lucide-solid";
import type { ArbiterApi } from "../stores/arbiter";
import type { SurfaceMaterial, ThemePreference, ViewId } from "../types/arbiter";
import { ACCENT_PRESETS } from "../lib/theme";
import { api, windowControls } from "../lib/tauri";
import { cx } from "../lib/format";
import { Button, loadTone, QuasarLogo } from "./ui";

const CLOSE_PREF_KEY = "quasar.closeToTray.remember";

export interface TitleBarProps {
  arb: ArbiterApi;
  activeView: ViewId;
  onNavigate: (v: ViewId) => void;
}

const MATERIALS: Array<{ id: SurfaceMaterial; label: string; hint: string }> = [
  { id: "liquidGlass", label: "Liquid Glass", hint: "Obsidian frosted" },
  { id: "mica", label: "Mica", hint: "Subtle Win11" },
  { id: "solid", label: "Solid", hint: "High-contrast" },
];

const THEMES: Array<{ id: ThemePreference; label: string }> = [
  { id: "system", label: "Auto" },
  { id: "dark", label: "Dark" },
  { id: "light", label: "Light" },
];

export default function TitleBar(props: TitleBarProps) {
  const [maximized, setMaximized] = createSignal(false);
  const [paletteOpen, setPaletteOpen] = createSignal(false);
  const [closePromptOpen, setClosePromptOpen] = createSignal(false);
  const [rememberTray, setRememberTray] = createSignal(false);
  let popoverRef: HTMLDivElement | undefined;
  let triggerRef: HTMLButtonElement | undefined;

  const handleCloseClick = () => {
    let saved = false;
    try {
      saved = window.localStorage.getItem(CLOSE_PREF_KEY) === "1";
    } catch {
      saved = false;
    }
    if (saved) {
      if (props.arb.isPreview) {
        props.arb.pushToast("info", "Minimized to System Tray", "Quasar keeps running in the background. Right-click the tray icon to Quit.");
      } else {
        void windowControls.close();
      }
      return;
    }
    setClosePromptOpen(true);
  };

  const confirmMinimizeToTray = () => {
    if (rememberTray()) {
      try {
        window.localStorage.setItem(CLOSE_PREF_KEY, "1");
      } catch {
        /* ignore storage errors */
      }
    }
    setClosePromptOpen(false);
    if (props.arb.isPreview) {
      props.arb.pushToast("info", "Minimized to System Tray", "Quasar keeps running in the background. Right-click the tray icon to Quit.");
    } else {
      void windowControls.close();
    }
  };

  const confirmQuitApp = () => {
    setClosePromptOpen(false);
    if (props.arb.isPreview) {
      props.arb.pushToast("info", "Quit Quasar", "In the native desktop app, this exits Quasar completely.");
    } else {
      void api.quitApp();
    }
  };

  onMount(() => {
    void windowControls.isMaximized().then(setMaximized);
    const unResize = windowControls.onResized(() => {
      void windowControls.isMaximized().then(setMaximized);
    });

    const onDocDown = (e: PointerEvent) => {
      if (!paletteOpen()) return;
      const target = e.target as Node | null;
      if (popoverRef?.contains(target) || triggerRef?.contains(target)) return;
      setPaletteOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        if (paletteOpen()) setPaletteOpen(false);
        if (closePromptOpen()) setClosePromptOpen(false);
      }
    };
    window.addEventListener("pointerdown", onDocDown);
    window.addEventListener("keydown", onKey);
    onCleanup(() => {
      unResize();
      window.removeEventListener("pointerdown", onDocDown);
      window.removeEventListener("keydown", onKey);
    });
  });

  const vitality = createMemo(() => props.arb.snap()?.vitalityScore ?? 100);
  const vitalityColor = createMemo(() => {
    const score = vitality();
    if (score >= 75) return "var(--ok)";
    if (score >= 45) return "var(--warn)";
    return "var(--danger)";
  });
  const dpcAlert = createMemo(() => !!props.arb.snap()?.dpcAlert);
  const elevated = createMemo(() => !!props.arb.privilege()?.isElevated);

  return (
    <header
      data-tauri-drag-region
      class="chrome-bar relative z-50 flex h-11 shrink-0 select-none items-center justify-between pl-3.5 pr-0"
    >
      {/* Left: Brand mark + Vitality Pulse Pill */}
      <div class="flex items-center gap-3 min-w-0" data-tauri-drag-region>
        <button
          type="button"
          onClick={() => props.onNavigate("deck")}
          class="flex items-center gap-2 rounded-lg px-1.5 py-1 hover:bg-[var(--surface-2-hover)] transition-colors cursor-pointer"
          title="Quasar Command Deck"
        >
          <QuasarLogo size={22} />
          <span class="text-[13.5px] font-semibold tracking-tight text-[var(--fg)]">Quasar</span>
        </button>

        <Show when={props.arb.isPreview}>
          <span class="pill pill-info text-[10.5px] py-0.5 px-2">Browser Preview</span>
        </Show>

        {/* System Vitality Pulse Pill (0-100) */}
        <button
          type="button"
          onClick={() => props.onNavigate(props.activeView === "deck" ? "lab" : "deck")}
          title="System Vitality Score (0-100) — click to switch between Command Deck and CPU Micro-Die"
          class="flex items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface-2)] hover:bg-[var(--surface-2-hover)] px-2.5 py-1 text-[11.5px] transition-colors cursor-pointer"
        >
          <span
            class="inline-block h-2 w-2 rounded-full shrink-0"
            style={{
              background: vitalityColor(),
              animation: vitality() >= 75 ? "pulse-ring 2.2s infinite" : undefined,
            }}
          />
          <span class="text-[var(--fg-muted)] font-medium hidden sm:inline">Vitality</span>
          <span class="num font-semibold" style={{ color: vitalityColor() }}>
            {vitality()}
          </span>
          <Show when={props.arb.snap()}>
            {(s) => (
              <span class="hidden md:inline-flex items-center gap-1.5 pl-1.5 border-l border-[var(--border)] text-[11px] text-[var(--fg-subtle)] num">
                <span
                  style={{
                    color:
                      loadTone(s().totalCpuPct) === "danger"
                        ? "var(--danger)"
                        : loadTone(s().totalCpuPct) === "warn"
                          ? "var(--warn)"
                          : undefined,
                  }}
                >
                  CPU {s().totalCpuPct.toFixed(0)}%
                </span>
                <span>RAM {s().memory.loadPct}%</span>
                <Show when={s().gpu?.utilPct != null}>
                  <span class="hidden lg:inline">GPU {s().gpu!.utilPct!.toFixed(0)}%</span>
                </Show>
              </span>
            )}
          </Show>
        </button>

        <Show when={dpcAlert()}>
          <button
            type="button"
            onClick={() => props.onNavigate("lab")}
            class="pill pill-warn text-[11px] cursor-pointer"
            title="Elevated kernel DPC/interrupt latency detected"
          >
            <AlertTriangle size={12} />
            <span class="num">DPC {props.arb.snap()?.totalDpcPct.toFixed(1)}%</span>
          </button>
        </Show>
      </div>

      {/* Right: Palette Popover + Standard|Pro Switch + Privilege + Caption Buttons */}
      <div class="flex h-full items-center gap-2">
        {/* Accent & Material Popover */}
        <div class="relative">
          <button
            ref={triggerRef}
            type="button"
            aria-label="Appearance: Accent palette and surface material"
            aria-expanded={paletteOpen()}
            onClick={() => setPaletteOpen((v) => !v)}
            class={cx(
              "flex items-center gap-1.5 h-7 rounded-full border border-[var(--border)] bg-[var(--surface-2)] hover:bg-[var(--surface-2-hover)] px-2.5 text-[12px] text-[var(--fg-muted)] hover:text-[var(--fg)] transition-colors cursor-pointer",
              paletteOpen() && "border-[var(--accent)] text-[var(--fg)]",
            )}
            title="Accent palette & glass material"
          >
            <span
              class="h-3 w-3 rounded-full border border-white/30"
              style={{ background: props.arb.accentHex() }}
            />
            <Palette size={13} />
          </button>

          <Show when={paletteOpen()}>
            <div ref={popoverRef} class="popover right-0 top-9 w-[280px] p-3.5 space-y-3.5">
              <div>
                <div class="eyebrow mb-2">Accent Color</div>
                <div class="grid grid-cols-6 gap-2">
                  <For each={ACCENT_PRESETS}>
                    {(preset) => {
                      const active = () => props.arb.accentPreset() === preset.id;
                      const swatch = () => (props.arb.isDark() ? preset.dark : preset.light);
                      return (
                        <button
                          type="button"
                          title={preset.label}
                          aria-label={preset.label}
                          aria-pressed={active()}
                          onClick={() => void props.arb.setAccentPreset(preset.id)}
                          class={cx(
                            "flex h-8 w-8 items-center justify-center rounded-full border-2 transition-transform hover:scale-110 cursor-pointer",
                            active() ? "border-[var(--fg)] scale-105" : "border-transparent",
                          )}
                          style={{ background: swatch() }}
                        >
                          <Show when={active()}>
                            <Check size={14} class="text-white drop-shadow" />
                          </Show>
                        </button>
                      );
                    }}
                  </For>
                </div>
              </div>

              <div>
                <div class="eyebrow mb-2">Surface Material</div>
                <div class="grid grid-cols-3 gap-1.5">
                  <For each={MATERIALS}>
                    {(mat) => {
                      const active = () => props.arb.surfaceMaterial() === mat.id;
                      return (
                        <button
                          type="button"
                          aria-pressed={active()}
                          onClick={() => void props.arb.setSurfaceMaterial(mat.id)}
                          class={cx(
                            "rounded-xl border px-2 py-2 text-left transition-colors cursor-pointer",
                            active()
                              ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]"
                              : "border-[var(--border)] bg-[var(--surface-2)] text-[var(--fg-muted)] hover:bg-[var(--surface-2-hover)] hover:text-[var(--fg)]",
                          )}
                        >
                          <div class="text-[11.5px] font-semibold leading-tight">{mat.label}</div>
                          <div class="text-[10px] opacity-80 mt-0.5 leading-tight">{mat.hint}</div>
                        </button>
                      );
                    }}
                  </For>
                </div>
              </div>

              <div>
                <div class="eyebrow mb-2">Theme Mode</div>
                <div class="grid grid-cols-3 gap-1.5">
                  <For each={THEMES}>
                    {(t) => {
                      const active = () => props.arb.themePreference() === t.id;
                      return (
                        <button
                          type="button"
                          aria-pressed={active()}
                          onClick={() => void props.arb.setThemePreference(t.id)}
                          class={cx(
                            "flex items-center justify-center gap-1.5 rounded-lg border py-1.5 text-[11.5px] font-medium transition-colors cursor-pointer",
                            active()
                              ? "border-[var(--accent)] bg-[var(--accent-soft)] text-[var(--accent-text)]"
                              : "border-[var(--border)] bg-[var(--surface-2)] text-[var(--fg-muted)] hover:text-[var(--fg)]",
                          )}
                        >
                          <Show
                            when={t.id === "dark"}
                            fallback={
                              <Show when={t.id === "light"} fallback={<Monitor size={12} />}>
                                <Sun size={12} />
                              </Show>
                            }
                          >
                            <Moon size={12} />
                          </Show>
                          <span>{t.label}</span>
                        </button>
                      );
                    }}
                  </For>
                </div>
              </div>
            </div>
          </Show>
        </div>

        {/* Standard | Pro Sliding Mode Switch */}
        <div
          class="mode-switch"
          data-pro={props.arb.proMode()}
          role="group"
          aria-label="Interface Mode"
          title="Switch Standard / Pro Mode (Ctrl+Shift+P)"
        >
          <span class="thumb" aria-hidden="true" />
          <button
            type="button"
            aria-pressed={!props.arb.proMode()}
            onClick={() => props.arb.setProMode(false)}
          >
            Standard
          </button>
          <button
            type="button"
            aria-pressed={props.arb.proMode()}
            onClick={() => props.arb.setProMode(true)}
          >
            Pro
          </button>
        </div>

        {/* Privilege Pill */}
        <button
          type="button"
          onClick={() => (elevated() ? props.onNavigate("settings") : void props.arb.requestElevation())}
          title={
            elevated()
              ? "Running with Administrator kernel privileges"
              : "Standard user token — click to elevate (UAC) for kernel standby/TCP/DoH controls"
          }
          class={cx(
            "pill cursor-pointer transition-opacity hover:opacity-90 hidden sm:inline-flex",
            elevated() ? "pill-ok" : "pill-warn",
          )}
        >
          <Show when={elevated()} fallback={<ShieldAlert size={12} />}>
            <ShieldCheck size={12} />
          </Show>
          <span>{elevated() ? "Admin" : "Standard"}</span>
        </button>

        {/* Native Windows 11 Caption Buttons */}
        <div class="flex h-full items-center ml-1">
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
            aria-label={maximized() ? "Restore window" : "Maximize window"}
            onClick={() => void windowControls.toggleMaximize()}
            class="caption-btn"
          >
            <Show when={maximized()} fallback={<Square size={12} />}>
              <Copy size={12} />
            </Show>
          </button>
          <button
            type="button"
            aria-label="Close window"
            title="Minimize to System Tray (or Quit Quasar)"
            onClick={handleCloseClick}
            class="caption-btn close"
          >
            <X size={15} />
          </button>
        </div>
      </div>

      {/* Close Confirmation Dialog — portaled to body so chrome-bar backdrop-filter never clips position:fixed */}
      <Show when={closePromptOpen()}>
        <Portal>
          <div
            class="fixed inset-0 z-[100] flex items-center justify-center bg-black/65 p-4 backdrop-blur-sm select-text"
            onClick={() => setClosePromptOpen(false)}
          >
            <div
              role="dialog"
              aria-modal="true"
              aria-labelledby="quasar-close-title"
              class="glass-card w-full max-w-[420px] p-5 space-y-4"
              onClick={(e) => e.stopPropagation()}
            >
              <div class="flex items-start justify-between gap-3">
                <div>
                  <div class="eyebrow">Background Governance</div>
                  <h2 id="quasar-close-title" class="mt-0.5 text-[15px] font-semibold text-[var(--fg)]">
                    Quasar keeps running in the background
                  </h2>
                </div>
                <button
                  type="button"
                  aria-label="Cancel"
                  onClick={() => setClosePromptOpen(false)}
                  class="btn btn-icon btn-ghost h-7 w-7"
                >
                  <X size={14} />
                </button>
              </div>

              <p class="text-[12.5px] leading-relaxed text-[var(--fg-muted)]">
                Closing this window minimizes Quasar to the Windows System Tray (bottom-right near the clock) so
                ProBalance, SmartTrim, and Energy governance stay active. Right-click the tray icon anytime to reopen or
                Quit completely.
              </p>

              <label class="flex items-center gap-2 text-[12px] text-[var(--fg-muted)] cursor-pointer select-none">
                <input
                  type="checkbox"
                  checked={rememberTray()}
                  onChange={(e) => setRememberTray(e.currentTarget.checked)}
                  class="h-3.5 w-3.5 accent-[var(--accent)] cursor-pointer"
                />
                <span>Always minimize to tray (don&apos;t ask again)</span>
              </label>

              <div class="flex items-center justify-end gap-2 pt-1">
                <Button size="sm" variant="danger" onClick={confirmQuitApp}>
                  Quit Completely
                </Button>
                <Button size="sm" variant="primary" onClick={confirmMinimizeToTray}>
                  Minimize to Tray
                </Button>
              </div>
            </div>
          </div>
        </Portal>
      </Show>
    </header>
  );
}
