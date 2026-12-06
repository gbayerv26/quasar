/**
 * Quasar application store: fine-grained SolidJS signals (no VDOM churn).
 *
 * `createArbiterStore()` must be called once under a reactive owner (App). It
 * boots the IPC layer, wires the three `arbiter://` events, keeps the
 * `<html class="dark|light" data-material="...">` + `--accent*` variables in
 * sync and exposes typed async actions for all 52 IPC commands.
 */
import { batch, createEffect, createMemo, createSignal, onCleanup, type Accessor } from "solid-js";
import type {
  ArbiterConfig,
  CalibrationAnswers,
  CalibrationApplyResult,
  CalibrationBlueprint,
  DnsBenchmarkResult,
  HardwareTopology,
  LedgerEntry,
  MemoryReclaimMode,
  NicAdvancedState,
  OverlayName,
  PowerPlanInfo,
  PrivilegeStatus,
  ProcessActionRequest,
  ProcessRule,
  QosPolicyInfo,
  StartupItem,
  StorageHealthReport,
  SurfaceMaterial,
  SystemGraphicsState,
  TcpStackState,
  TelemetryHistoryPoint,
  TelemetrySnapshot,
  ThemePreference,
  Toast,
  ToastKind,
  WindowsThemeInfo,
} from "../types/arbiter";
import { api, errorMessage, events, isPreview as isPreviewMode, windowControls } from "../lib/tauri";
import { buildAccentVars, hexToRgb, resolveAccentHex, type Rgb } from "../lib/theme";

export const HISTORY_CAPACITY = 120;
const LEDGER_CAP = 300;

export interface ArbiterApi {
  /* ---- reactive state (getters) ---- */
  ready: Accessor<boolean>;
  topology: Accessor<HardwareTopology | null>;
  snap: Accessor<TelemetrySnapshot | null>;
  config: Accessor<ArbiterConfig | null>;
  privilege: Accessor<PrivilegeStatus | null>;
  powerPlans: Accessor<PowerPlanInfo[]>;
  tcpStack: Accessor<TcpStackState | null>;
  storageHealth: Accessor<StorageHealthReport | null>;
  nicAdvanced: Accessor<NicAdvancedState | null>;
  qosPolicies: Accessor<QosPolicyInfo[]>;
  graphicsState: Accessor<SystemGraphicsState | null>;
  startupItems: Accessor<StartupItem[]>;
  ledger: Accessor<LedgerEntry[]>;
  /** Pre-bounded ring (max 120 points, oldest first). Mutated in place; read via this accessor. */
  history: Accessor<TelemetryHistoryPoint[]>;
  toasts: Accessor<Toast[]>;
  isPreview: boolean;
  isDark: Accessor<boolean>;
  accentHex: Accessor<string>;
  accentRgb: Accessor<Rgb>;
  accentPreset: Accessor<string>;
  themePreference: Accessor<ThemePreference>;
  surfaceMaterial: Accessor<SurfaceMaterial>;
  proMode: Accessor<boolean>;
  /** Last DNS race result (kept so views survive navigation). */
  dnsResults: Accessor<DnsBenchmarkResult[]>;
  dnsBusy: Accessor<boolean>;

  /* ---- UI actions ---- */
  pushToast: (kind: ToastKind, message: string, detail?: string) => void;
  dismissToast: (id: number) => void;
  toggleProMode: () => void;
  setProMode: (on: boolean) => void;
  setSurfaceMaterial: (m: SurfaceMaterial) => Promise<void>;
  setAccentPreset: (id: string) => Promise<void>;
  setThemePreference: (p: ThemePreference) => Promise<void>;

  /* ---- refreshers ---- */
  refreshStorage: () => Promise<StorageHealthReport | null>;
  refreshNetwork: () => Promise<void>;
  refreshGraphics: () => Promise<SystemGraphicsState | null>;
  refreshStartup: () => Promise<StartupItem[]>;
  refreshPowerPlans: () => Promise<void>;
  refreshLedger: () => Promise<void>;

  /* ---- config & rules ---- */
  updateConfig: (patch: Partial<ArbiterConfig>) => Promise<ArbiterConfig | null>;
  setIntentMode: (mode: string) => Promise<ArbiterConfig | null>;
  upsertRule: (rule: ProcessRule) => Promise<ProcessRule[] | null>;
  deleteRule: (ruleId: string) => Promise<ProcessRule[] | null>;
  exportConfigJson: () => Promise<string | null>;
  importConfigJson: (json: string) => Promise<ArbiterConfig | null>;

  /* ---- process / memory / power ---- */
  applyProcessAction: (req: ProcessActionRequest, quiet?: boolean) => Promise<LedgerEntry | null>;
  runMemoryReclaim: (mode: MemoryReclaimMode) => Promise<LedgerEntry | null>;
  setPowerOverlay: (overlay: OverlayName) => Promise<LedgerEntry | null>;
  setPowerScheme: (guid: string) => Promise<LedgerEntry | null>;
  setEppValue: (value: number, onAc: boolean) => Promise<LedgerEntry | null>;
  setKeepAwake: (enabled: boolean) => Promise<LedgerEntry | null>;

  /* ---- ledger / privilege / autostart ---- */
  undoLedgerEntry: (id: number) => Promise<LedgerEntry | null>;
  clearLedger: () => Promise<void>;
  requestElevation: () => Promise<void>;
  setAutostart: (enabled: boolean) => Promise<boolean | null>;
  getAutostart: () => Promise<boolean>;
  getElevatedAutostart: () => Promise<boolean>;
  setElevatedAutostart: (enabled: boolean) => Promise<boolean | null>;

  /* ---- network ---- */
  setCongestionProvider: (provider: string) => Promise<LedgerEntry | null>;
  setTcpOption: (key: string, value: string) => Promise<LedgerEntry | null>;
  setNetworkThrottling: (disabled: boolean) => Promise<LedgerEntry | null>;
  flushDnsCache: () => Promise<LedgerEntry | null>;
  benchmarkDns: () => Promise<DnsBenchmarkResult[]>;
  setDnsDoh: (providerId: string) => Promise<LedgerEntry | null>;
  setNicEee: (enabled: boolean) => Promise<LedgerEntry | null>;
  setNicInterruptModeration: (enabled: boolean) => Promise<LedgerEntry | null>;
  setNicProperty: (keyword: string, value: string) => Promise<LedgerEntry | null>;
  addQosPolicy: (name: string, appName: string, dscpValue: number) => Promise<LedgerEntry | null>;
  removeQosPolicy: (name: string) => Promise<LedgerEntry | null>;
  resetTcpDefaults: () => Promise<LedgerEntry | null>;

  /* ---- storage ---- */
  optimizeVolume: (driveLetter: string) => Promise<LedgerEntry | null>;
  ensureTrimEnabled: () => Promise<LedgerEntry | null>;
  setDisableLastAccess: (disabled: boolean) => Promise<LedgerEntry | null>;
  setVolume8dot3: (driveLetter: string, disable: boolean) => Promise<LedgerEntry | null>;
  cleanSafeCaches: (includeShader: boolean) => Promise<LedgerEntry | null>;

  /* ---- graphics & startup ---- */
  setAppGpuPreference: (exePath: string, preference: number) => Promise<LedgerEntry | null>;
  setStartupItemEnabled: (id: string, enabled: boolean) => Promise<LedgerEntry | null>;

  /* ---- calibration & recovery ---- */
  previewCalibration: (answers: CalibrationAnswers) => Promise<CalibrationBlueprint | null>;
  applyCalibration: (answers: CalibrationAnswers) => Promise<CalibrationApplyResult | null>;
  restoreWindowsDefaults: () => Promise<LedgerEntry[]>;
}

export function createArbiterStore(): ArbiterApi {
  const [ready, setReady] = createSignal(false);
  const [topology, setTopology] = createSignal<HardwareTopology | null>(null);
  const [snap, setSnap] = createSignal<TelemetrySnapshot | null>(null);
  const [config, setConfig] = createSignal<ArbiterConfig | null>(null);
  const [privilege, setPrivilege] = createSignal<PrivilegeStatus | null>(null);
  const [powerPlans, setPowerPlans] = createSignal<PowerPlanInfo[]>([]);
  const [tcpStack, setTcpStack] = createSignal<TcpStackState | null>(null);
  const [storageHealth, setStorageHealth] = createSignal<StorageHealthReport | null>(null);
  const [nicAdvanced, setNicAdvanced] = createSignal<NicAdvancedState | null>(null);
  const [qosPolicies, setQosPolicies] = createSignal<QosPolicyInfo[]>([]);
  const [graphicsState, setGraphicsState] = createSignal<SystemGraphicsState | null>(null);
  const [startupItems, setStartupItems] = createSignal<StartupItem[]>([]);
  const [ledger, setLedger] = createSignal<LedgerEntry[]>([]);
  const [toasts, setToasts] = createSignal<Toast[]>([]);
  const [windowsTheme, setWindowsTheme] = createSignal<WindowsThemeInfo>({ isDark: true, accentHex: "#0078D4" });
  const [dnsResults, setDnsResults] = createSignal<DnsBenchmarkResult[]>([]);
  const [dnsBusy, setDnsBusy] = createSignal(false);

  /* Pre-bounded ring buffer, mutated in place, signal notified every tick. */
  const ring: TelemetryHistoryPoint[] = [];
  const [history, setHistory] = createSignal<TelemetryHistoryPoint[]>(ring, { equals: false });

  /* ------------------------------ derived theme ------------------------------ */
  const themePreference = createMemo<ThemePreference>(() => {
    const p = config()?.themePreference;
    return p === "dark" || p === "light" ? p : "system";
  });
  const isDark = createMemo(() => {
    const p = themePreference();
    return p === "system" ? windowsTheme().isDark : p === "dark";
  });
  const accentPreset = createMemo(() => config()?.accentPreset || "windows");
  const accentHex = createMemo(() => resolveAccentHex(accentPreset(), isDark(), windowsTheme().accentHex));
  const accentRgb = createMemo(() => hexToRgb(accentHex()));
  const surfaceMaterial = createMemo<SurfaceMaterial>(() => {
    const m = config()?.surfaceMaterial;
    return m === "mica" || m === "solid" ? m : "liquidGlass";
  });
  const proMode = createMemo(() => !!config()?.proMode);

  createEffect(() => {
    const dark = isDark();
    const root = document.documentElement;
    root.classList.toggle("dark", dark);
    root.classList.toggle("light", !dark);
    root.style.colorScheme = dark ? "dark" : "light";
    root.dataset.material = surfaceMaterial();
    const vars = buildAccentVars(accentHex(), dark);
    for (const [k, v] of Object.entries(vars)) root.style.setProperty(k, v);
    const pref = themePreference();
    void windowControls.setTheme(pref === "system" ? null : pref);
  });

  /* ------------------------------ toasts ------------------------------ */
  let toastSeq = 1;
  const dismissToast = (id: number) => setToasts((t) => t.filter((x) => x.id !== id));
  const pushToast = (kind: ToastKind, message: string, detail?: string) => {
    const id = toastSeq++;
    setToasts((t) => [...t.slice(-3), { id, kind, message, detail }]);
    window.setTimeout(() => dismissToast(id), kind === "error" ? 7000 : 4200);
  };

  /* ------------------------------ ledger ------------------------------ */
  const mergeLedger = (e: LedgerEntry) =>
    setLedger((l) => {
      const idx = l.findIndex((x) => x.id === e.id);
      if (idx >= 0) {
        const copy = l.slice();
        copy[idx] = e;
        return copy;
      }
      return [e, ...l].slice(0, LEDGER_CAP);
    });

  /* ------------------------------ history ring ------------------------------ */
  const pushHistory = (s: TelemetrySnapshot) => {
    const standbyUsed = s.memory.loadPct;
    const pt: TelemetryHistoryPoint = {
      timestampSec: s.timestampMs / 1000,
      cpu: s.totalCpuPct,
      dpc: s.totalDpcPct,
      ram: standbyUsed,
      diskReadMb: s.storage?.readMbS ?? 0,
      diskWriteMb: s.storage?.writeMbS ?? 0,
      gpuUtil: s.gpu?.utilPct ?? 0,
      netRxKb: s.network?.rxKbS ?? 0,
      netTxKb: s.network?.txKbS ?? 0,
      pingMs: s.network?.pingMs ?? 0,
    };
    ring.push(pt);
    if (ring.length > HISTORY_CAPACITY) ring.splice(0, ring.length - HISTORY_CAPACITY);
    setHistory(ring);
  };

  /* ------------------------------ action plumbing ------------------------------ */
  async function guard<T>(fn: () => Promise<T>, fallback: T, label?: string): Promise<T> {
    try {
      return await fn();
    } catch (e) {
      pushToast("error", label ?? "Action failed", errorMessage(e));
      return fallback;
    }
  }

  /** Run a ledger-producing command, surface the outcome as a toast, merge into ledger. */
  async function act(
    fn: () => Promise<LedgerEntry>,
    after?: () => Promise<unknown>,
    quiet = false,
  ): Promise<LedgerEntry | null> {
    try {
      const e = await fn();
      mergeLedger(e);
      if (!quiet) pushToast(e.success ? "success" : "error", e.action, e.detail || e.reason);
      if (after) void after().catch(() => undefined);
      return e;
    } catch (err) {
      pushToast("error", "Action failed", errorMessage(err));
      return null;
    }
  }

  /* ------------------------------ refreshers ------------------------------ */
  const refreshStorage = () =>
    guard(async () => {
      const r = await api.getStorageHealth();
      setStorageHealth(r);
      return r;
    }, null as StorageHealthReport | null, "Could not read storage health");

  const refreshNetwork = async () => {
    const [t, n, q] = await Promise.allSettled([api.getTcpStack(), api.getNicAdvanced(), api.getQosPolicies()]);
    batch(() => {
      if (t.status === "fulfilled") setTcpStack(t.value);
      if (n.status === "fulfilled") setNicAdvanced(n.value);
      if (q.status === "fulfilled") setQosPolicies(q.value);
    });
  };

  const refreshGraphics = () =>
    guard(async () => {
      const r = await api.getGraphicsState();
      setGraphicsState(r);
      return r;
    }, null as SystemGraphicsState | null, "Could not read graphics state");

  const refreshStartup = () =>
    guard(async () => {
      const r = await api.getStartupItems();
      setStartupItems(r);
      return r;
    }, [] as StartupItem[], "Could not read startup items");

  const refreshPowerPlans = async () => {
    try {
      setPowerPlans(await api.getPowerPlans());
    } catch {
      /* non-fatal */
    }
  };

  const refreshLedger = async () => {
    try {
      setLedger(await api.getLedger(LEDGER_CAP));
    } catch {
      /* non-fatal */
    }
  };

  /* ------------------------------ config ------------------------------ */
  const updateConfig = async (patch: Partial<ArbiterConfig>) => {
    const cur = config();
    if (!cur) return null;
    const next = { ...cur, ...patch };
    setConfig(next); // optimistic
    try {
      const saved = await api.updateConfig(next);
      setConfig(saved);
      return saved;
    } catch (e) {
      setConfig(cur);
      pushToast("error", "Could not save settings", errorMessage(e));
      return null;
    }
  };

  const setProMode = (on: boolean) => {
    void updateConfig({ proMode: on });
  };
  const toggleProMode = () => setProMode(!proMode());

  const setSurfaceMaterial = async (m: SurfaceMaterial) => {
    const cur = config();
    if (cur) setConfig({ ...cur, surfaceMaterial: m });
    try {
      setConfig(await api.setSurfaceMaterial(m));
    } catch (e) {
      if (cur) setConfig(cur);
      pushToast("error", "Could not change surface material", errorMessage(e));
    }
  };

  const setAccentPreset = async (id: string) => {
    await updateConfig({ accentPreset: id });
  };
  const setThemePreference = async (p: ThemePreference) => {
    await updateConfig({ themePreference: p });
  };

  /* ------------------------------ boot ------------------------------ */
  let disposed = false;
  const unsubs: Array<() => void> = [];

  const boot = async () => {
    unsubs.push(
      events.onTelemetry((s) => {
        if (disposed) return;
        batch(() => {
          setSnap(s);
          pushHistory(s);
        });
      }),
      events.onLedger((e) => {
        mergeLedger(e);
        const last = ring[ring.length - 1];
        if (last && e.success) last.eventTag = e.action;
      }),
      events.onTheme((t) => setWindowsTheme(t)),
    );

    const [top, cfg, priv, theme, plans, s, led, tcp] = await Promise.allSettled([
      api.getTopology(),
      api.getConfig(),
      api.getPrivilegeStatus(),
      api.getWindowsTheme(),
      api.getPowerPlans(),
      api.getTelemetrySnapshot(),
      api.getLedger(LEDGER_CAP),
      api.getTcpStack(),
    ]);
    if (disposed) return;
    batch(() => {
      if (top.status === "fulfilled") setTopology(top.value);
      if (cfg.status === "fulfilled") setConfig(cfg.value);
      if (priv.status === "fulfilled") setPrivilege(priv.value);
      if (theme.status === "fulfilled") setWindowsTheme(theme.value);
      if (plans.status === "fulfilled") setPowerPlans(plans.value);
      if (s.status === "fulfilled") {
        setSnap(s.value);
        pushHistory(s.value);
      }
      if (led.status === "fulfilled") setLedger(led.value);
      if (tcp.status === "fulfilled") setTcpStack(tcp.value);
      setReady(true);
    });
    if (cfg.status === "rejected") pushToast("error", "Could not load configuration", errorMessage(cfg.reason));
  };
  void boot();

  onCleanup(() => {
    disposed = true;
    unsubs.forEach((u) => u());
  });

  /* ------------------------------ public surface ------------------------------ */
  return {
    ready,
    topology,
    snap,
    config,
    privilege,
    powerPlans,
    tcpStack,
    storageHealth,
    nicAdvanced,
    qosPolicies,
    graphicsState,
    startupItems,
    ledger,
    history,
    toasts,
    isPreview: isPreviewMode,
    isDark,
    accentHex,
    accentRgb,
    accentPreset,
    themePreference,
    surfaceMaterial,
    proMode,
    dnsResults,
    dnsBusy,

    pushToast,
    dismissToast,
    toggleProMode,
    setProMode,
    setSurfaceMaterial,
    setAccentPreset,
    setThemePreference,

    refreshStorage,
    refreshNetwork,
    refreshGraphics,
    refreshStartup,
    refreshPowerPlans,
    refreshLedger,

    updateConfig,
    setIntentMode: (mode) =>
      guard(async () => {
        const c = await api.setIntentMode(mode);
        setConfig(c);
        return c;
      }, null as ArbiterConfig | null),
    upsertRule: (rule) =>
      guard(async () => {
        const rules = await api.upsertRule(rule);
        const c = config();
        if (c) setConfig({ ...c, rules });
        return rules;
      }, null as ProcessRule[] | null, "Could not save rule"),
    deleteRule: (ruleId) =>
      guard(async () => {
        const rules = await api.deleteRule(ruleId);
        const c = config();
        if (c) setConfig({ ...c, rules });
        return rules;
      }, null as ProcessRule[] | null, "Could not delete rule"),
    exportConfigJson: () => guard(() => api.exportConfigJson(), null as string | null, "Export failed"),
    importConfigJson: (json) =>
      guard(async () => {
        const c = await api.importConfigJson(json);
        setConfig(c);
        pushToast("success", "Configuration imported");
        return c;
      }, null as ArbiterConfig | null, "Import failed"),

    applyProcessAction: (req, quiet) => act(() => api.applyProcessAction(req), undefined, quiet),
    runMemoryReclaim: (mode) => act(() => api.runMemoryReclaim(mode)),
    setPowerOverlay: (o) => act(() => api.setPowerOverlay(o), refreshPowerPlans),
    setPowerScheme: (g) => act(() => api.setPowerScheme(g), refreshPowerPlans),
    setEppValue: (v, ac) => act(() => api.setEppValue(v, ac)),
    setKeepAwake: (en) => act(() => api.setKeepAwake(en), async () => setConfig(await api.getConfig())),

    undoLedgerEntry: (id) => act(() => api.undoLedgerEntry(id), refreshLedger),
    clearLedger: () =>
      guard(async () => {
        await api.clearLedger();
        setLedger([]);
      }, undefined, "Could not clear ledger"),
    requestElevation: () => guard(() => api.requestElevation(), undefined, "Elevation was not granted"),
    setAutostart: (en) => guard(() => api.setAutostart(en), null as boolean | null, "Could not change autostart"),
    getAutostart: () => guard(() => api.getAutostart(), false),
    getElevatedAutostart: () => guard(() => api.getElevatedAutostart(), false),
    setElevatedAutostart: (en) =>
      guard(() => api.setElevatedAutostart(en), null as boolean | null, "Could not change elevated autostart"),

    setCongestionProvider: (p) => act(() => api.setCongestionProvider(p), refreshNetwork),
    setTcpOption: (k, v) => act(() => api.setTcpOption(k, v), refreshNetwork),
    setNetworkThrottling: (d) => act(() => api.setNetworkThrottling(d), refreshNetwork),
    flushDnsCache: () => act(() => api.flushDnsCache()),
    benchmarkDns: async () => {
      setDnsBusy(true);
      try {
        const r = await api.benchmarkDns();
        setDnsResults(r);
        return r;
      } catch (e) {
        pushToast("error", "DNS race failed", errorMessage(e));
        return [];
      } finally {
        setDnsBusy(false);
      }
    },
    setDnsDoh: (id) => act(() => api.setDnsDoh(id), refreshNetwork),
    setNicEee: (en) => act(() => api.setNicEee(en), refreshNetwork),
    setNicInterruptModeration: (en) => act(() => api.setNicInterruptModeration(en), refreshNetwork),
    setNicProperty: (kw, val) => act(() => api.setNicProperty(kw, val), refreshNetwork),
    addQosPolicy: (n, a, d) => act(() => api.addQosPolicy(n, a, d), refreshNetwork),
    removeQosPolicy: (n) => act(() => api.removeQosPolicy(n), refreshNetwork),
    resetTcpDefaults: () => act(() => api.resetTcpDefaults(), refreshNetwork),

    optimizeVolume: (d) => act(() => api.optimizeVolume(d), refreshStorage),
    ensureTrimEnabled: () => act(() => api.ensureTrimEnabled(), refreshStorage),
    setDisableLastAccess: (d) => act(() => api.setDisableLastAccess(d), refreshStorage),
    setVolume8dot3: (d, dis) => act(() => api.setVolume8dot3(d, dis), refreshStorage),
    cleanSafeCaches: (inc) => act(() => api.cleanSafeCaches(inc), refreshStorage),

    setAppGpuPreference: (p, pref) => act(() => api.setAppGpuPreference(p, pref), refreshGraphics),
    setStartupItemEnabled: (id, en) => act(() => api.setStartupItemEnabled(id, en), refreshStartup),

    previewCalibration: (a) => guard(() => api.previewCalibration(a), null as CalibrationBlueprint | null, "Could not build blueprint"),
    applyCalibration: (a) =>
      guard(async () => {
        const r = await api.applyCalibration(a);
        batch(() => {
          setConfig(r.config);
          r.entries.forEach(mergeLedger);
        });
        return r;
      }, null as CalibrationApplyResult | null, "Calibration failed"),
    restoreWindowsDefaults: () =>
      guard(async () => {
        const entries = await api.restoreWindowsDefaults();
        entries.forEach(mergeLedger);
        pushToast("success", "Windows defaults restored", `${entries.length} settings reverted`);
        void refreshNetwork();
        void refreshPowerPlans();
        return entries;
      }, [] as LedgerEntry[], "Restore failed"),
  };
}
