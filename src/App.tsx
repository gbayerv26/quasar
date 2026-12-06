/**
 * Quasar v1.0.0 Root Router & State Bootstrap (SolidJS 1.9).
 *
 * - Lazy-loads HardwareLabView (CPU Micro-Die) and all 8 Pro Mode views via `lazy()` + `<Suspense>`.
 * - Routes First-Launch `IgnitionWizard` when `!config.onboardingCompleted` or when
 *   re-run from Settings.
 * - Coordinates cross-view deep links (`initialSelectedPid`, `initialSelectedCoreId`).
 */
import { Match, Show, Suspense, Switch, createEffect, createSignal, lazy } from "solid-js";
import { createArbiterStore } from "./stores/arbiter";
import type { ViewId } from "./types/arbiter";
import Shell from "./components/Shell";
import { QuasarLogo } from "./components/ui";
import CommandDeckView from "./views/CommandDeckView";
import IgnitionWizard from "./views/IgnitionWizard";

const HardwareLabView = lazy(() => import("./views/HardwareLabView"));
const ProcessesView = lazy(() => import("./views/ProcessesView"));
const MemoryView = lazy(() => import("./views/MemoryView"));
const StorageView = lazy(() => import("./views/StorageView"));
const NetworkView = lazy(() => import("./views/NetworkView"));
const EnergyView = lazy(() => import("./views/EnergyView"));
const StartupView = lazy(() => import("./views/StartupView"));
const RulesLedgerView = lazy(() => import("./views/RulesLedgerView"));
const SettingsView = lazy(() => import("./views/SettingsView"));

function ViewSkeleton() {
  return (
    <div class="space-y-4 py-2">
      <div class="skeleton h-10 w-64" />
      <div class="grid grid-cols-1 md:grid-cols-3 gap-4">
        <div class="skeleton h-32 w-full" />
        <div class="skeleton h-32 w-full" />
        <div class="skeleton h-32 w-full" />
      </div>
      <div class="skeleton h-72 w-full" />
    </div>
  );
}

export default function App() {
  const arb = createArbiterStore();
  const [activeView, setActiveView] = createSignal<ViewId>("deck");
  const [forceWizard, setForceWizard] = createSignal(false);
  const [selectedPid, setSelectedPid] = createSignal<number | null>(null);
  const [selectedCoreId, setSelectedCoreId] = createSignal<number | null>(null);

  /* Keep Standard Mode cleanly anchored to deck / lab */
  createEffect(() => {
    if (!arb.proMode()) {
      const v = activeView();
      if (v !== "deck" && v !== "lab") setActiveView("deck");
    }
  });

  const showWizard = () => {
    if (!arb.ready()) return false;
    if (forceWizard()) return true;
    const cfg = arb.config();
    return cfg !== null && !cfg.onboardingCompleted;
  };

  const handleNavigate = (v: ViewId) => {
    if (v !== "processes") setSelectedPid(null);
    if (v !== "lab") setSelectedCoreId(null);
    setActiveView(v);
  };

  const handleInspectProcess = (pid: number) => {
    setSelectedPid(pid);
    if (!arb.proMode()) arb.setProMode(true);
    setActiveView("processes");
  };

  const handleInspectCore = (coreId: number) => {
    setSelectedCoreId(coreId);
    setActiveView("lab");
  };

  return (
    <Show
      when={arb.ready()}
      fallback={
        <div class="flex h-screen w-screen flex-col items-center justify-center gap-4 text-[var(--fg)]">
          <div class="glass-card flex flex-col items-center gap-3 px-8 py-6">
            <QuasarLogo size={40} />
            <div class="text-[15px] font-semibold tracking-tight">Quasar</div>
            <div class="text-[12.5px] text-[var(--fg-muted)]">Connecting to Windows 11 Telemetry Engine...</div>
          </div>
        </div>
      }
    >
      <Show
        when={!showWizard()}
        fallback={
          <IgnitionWizard
            arb={arb}
            onComplete={() => {
              setForceWizard(false);
              setActiveView("deck");
            }}
          />
        }
      >
        <Shell arb={arb} activeView={activeView()} onNavigate={handleNavigate}>
          <Suspense fallback={<ViewSkeleton />}>
            <Switch>
              <Match when={activeView() === "deck"}>
                <CommandDeckView
                  arb={arb}
                  onNavigate={handleNavigate}
                  onInspectCore={handleInspectCore}
                  onInspectProcess={handleInspectProcess}
                />
              </Match>
              <Match when={activeView() === "lab"}>
                <HardwareLabView arb={arb} initialSelectedCoreId={selectedCoreId()} />
              </Match>
              <Match when={activeView() === "processes"}>
                <ProcessesView arb={arb} initialSelectedPid={selectedPid()} />
              </Match>
              <Match when={activeView() === "memory"}>
                <MemoryView arb={arb} onInspectProcess={handleInspectProcess} />
              </Match>
              <Match when={activeView() === "storage"}>
                <StorageView arb={arb} />
              </Match>
              <Match when={activeView() === "network"}>
                <NetworkView arb={arb} onInspectProcess={handleInspectProcess} />
              </Match>
              <Match when={activeView() === "energy"}>
                <EnergyView arb={arb} />
              </Match>
              <Match when={activeView() === "startup"}>
                <StartupView arb={arb} />
              </Match>
              <Match when={activeView() === "rules"}>
                <RulesLedgerView arb={arb} />
              </Match>
              <Match when={activeView() === "settings"}>
                <SettingsView
                  arb={arb}
                  onRerunWizard={() => {
                    setForceWizard(true);
                  }}
                />
              </Match>
            </Switch>
          </Suspense>
        </Shell>
      </Show>
    </Show>
  );
}
