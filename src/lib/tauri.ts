/**
 * Thin typed wrapper around the 52 Quasar Tauri IPC commands, the three
 * `arbiter://` events and native frameless window controls.
 *
 * Inside Tauri the real `@tauri-apps/api` is used. In a plain browser a rich
 * simulated backend ("Browser Preview", see ./preview.ts) is used so the UI can
 * be developed and visually QA'd with `npm run dev`.
 */
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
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
  SystemGraphicsState,
  TelemetrySnapshot,
  TcpStackState,
  WindowsThemeInfo,
} from "../types/arbiter";
import { EVENT_LEDGER, EVENT_TELEMETRY, EVENT_THEME } from "../types/arbiter";
import { previewBackend } from "./preview";

export const isTauri: boolean = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
export const isPreview: boolean = !isTauri;

/** Normalise any thrown value (Rust `Result<_, String>` rejects with a string). */
export function errorMessage(e: unknown): string {
  if (typeof e === "string") return e;
  if (e instanceof Error) return e.message;
  try {
    return JSON.stringify(e);
  } catch {
    return "Unknown error";
  }
}

function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  if (isTauri) return invoke<T>(cmd, args);
  return previewBackend().invoke(cmd, args) as Promise<T>;
}

export type Unlisten = () => void;

function subscribe<T>(
  event: string,
  cb: (payload: T) => void,
  preview: (cb: (p: T) => void) => () => void,
): Unlisten {
  if (!isTauri) return preview(cb);
  let disposed = false;
  let un: (() => void) | null = null;
  listen<T>(event, (e) => cb(e.payload))
    .then((fn) => {
      if (disposed) fn();
      else un = fn;
    })
    .catch(() => undefined);
  return () => {
    disposed = true;
    un?.();
    un = null;
  };
}

/* ------------------------------------------------------------------ */
/* IPC commands (docs/IPC_CONTRACT.md + docs/V3_IPC_CONTRACT.md)       */
/* ------------------------------------------------------------------ */
export const api = {
  /* v2 core (1-24) */
  getTopology: () => call<HardwareTopology>("get_topology"),
  getTelemetrySnapshot: () => call<TelemetrySnapshot>("get_telemetry_snapshot"),
  getPrivilegeStatus: () => call<PrivilegeStatus>("get_privilege_status"),
  getWindowsTheme: () => call<WindowsThemeInfo>("get_windows_theme"),
  getPowerPlans: () => call<PowerPlanInfo[]>("get_power_plans"),
  getConfig: () => call<ArbiterConfig>("get_config"),
  updateConfig: (config: ArbiterConfig) => call<ArbiterConfig>("update_config", { config }),
  setIntentMode: (mode: string) => call<ArbiterConfig>("set_intent_mode", { mode }),
  applyProcessAction: (req: ProcessActionRequest) => call<LedgerEntry>("apply_process_action", { req }),
  upsertRule: (rule: ProcessRule) => call<ProcessRule[]>("upsert_rule", { rule }),
  deleteRule: (ruleId: string) => call<ProcessRule[]>("delete_rule", { ruleId }),
  exportConfigJson: () => call<string>("export_config_json"),
  importConfigJson: (json: string) => call<ArbiterConfig>("import_config_json", { json }),
  setPowerOverlay: (overlay: OverlayName) => call<LedgerEntry>("set_power_overlay", { overlay }),
  setPowerScheme: (guid: string) => call<LedgerEntry>("set_power_scheme", { guid }),
  setEppValue: (value: number, onAc: boolean) => call<LedgerEntry>("set_epp_value", { value, onAc }),
  setKeepAwake: (enabled: boolean) => call<LedgerEntry>("set_keep_awake", { enabled }),
  runMemoryReclaim: (mode: MemoryReclaimMode) => call<LedgerEntry>("run_memory_reclaim", { mode }),
  getLedger: (limit?: number) => call<LedgerEntry[]>("get_ledger", { limit: limit ?? null }),
  undoLedgerEntry: (entryId: number) => call<LedgerEntry>("undo_ledger_entry", { entryId }),
  clearLedger: () => call<void>("clear_ledger"),
  requestElevation: () => call<void>("request_elevation"),
  setAutostart: (enabled: boolean) => call<boolean>("set_autostart", { enabled }),
  getAutostart: () => call<boolean>("get_autostart"),

  /* v2 network (25-29) */
  getTcpStack: () => call<TcpStackState>("get_tcp_stack"),
  setCongestionProvider: (provider: string) => call<LedgerEntry>("set_congestion_provider", { provider }),
  setTcpOption: (key: string, value: string) => call<LedgerEntry>("set_tcp_option", { key, value }),
  setNetworkThrottling: (disabled: boolean) => call<LedgerEntry>("set_network_throttling", { disabled }),
  flushDnsCache: () => call<LedgerEntry>("flush_dns_cache"),

  /* v3 storage (30-35) */
  getStorageHealth: () => call<StorageHealthReport>("get_storage_health"),
  optimizeVolume: (driveLetter: string) => call<LedgerEntry>("optimize_volume", { driveLetter }),
  ensureTrimEnabled: () => call<LedgerEntry>("ensure_trim_enabled"),
  setDisableLastAccess: (disabled: boolean) => call<LedgerEntry>("set_disable_last_access", { disabled }),
  setVolume8dot3: (driveLetter: string, disable: boolean) =>
    call<LedgerEntry>("set_volume_8dot3", { driveLetter, disable }),
  cleanSafeCaches: (includeShader: boolean) => call<LedgerEntry>("clean_safe_caches", { includeShader }),

  /* v3 network (36-44) */
  benchmarkDns: () => call<DnsBenchmarkResult[]>("benchmark_dns"),
  setDnsDoh: (providerId: string) => call<LedgerEntry>("set_dns_doh", { providerId }),
  getNicAdvanced: () => call<NicAdvancedState>("get_nic_advanced"),
  setNicEee: (enabled: boolean) => call<LedgerEntry>("set_nic_eee", { enabled }),
  setNicInterruptModeration: (enabled: boolean) =>
    call<LedgerEntry>("set_nic_interrupt_moderation", { enabled }),
  getQosPolicies: () => call<QosPolicyInfo[]>("get_qos_policies"),
  addQosPolicy: (name: string, appName: string, dscpValue: number) =>
    call<LedgerEntry>("add_qos_policy", { name, appName, dscpValue }),
  removeQosPolicy: (name: string) => call<LedgerEntry>("remove_qos_policy", { name }),
  resetTcpDefaults: () => call<LedgerEntry>("reset_tcp_defaults"),

  /* v3 graphics & startup (45-48) */
  getGraphicsState: () => call<SystemGraphicsState>("get_graphics_state"),
  setAppGpuPreference: (exePath: string, preference: number) =>
    call<LedgerEntry>("set_app_gpu_preference", { exePath, preference }),
  getStartupItems: () => call<StartupItem[]>("get_startup_items"),
  setStartupItemEnabled: (id: string, enabled: boolean) =>
    call<LedgerEntry>("set_startup_item_enabled", { id, enabled }),

  /* v3 calibration, restore & material (49-52) */
  previewCalibration: (answers: CalibrationAnswers) =>
    call<CalibrationBlueprint>("preview_calibration", { answers }),
  applyCalibration: (answers: CalibrationAnswers) =>
    call<CalibrationApplyResult>("apply_calibration", { answers }),
  restoreWindowsDefaults: () => call<LedgerEntry[]>("restore_windows_defaults"),
  setSurfaceMaterial: (material: string) => call<ArbiterConfig>("set_surface_material", { material }),

  /* dynamic NIC properties & silent elevated autostart (53-55) */
  setNicProperty: (keyword: string, value: string) =>
    call<LedgerEntry>("set_nic_property", { keyword, value }),
  getElevatedAutostart: () => call<boolean>("get_elevated_autostart"),
  setElevatedAutostart: (enabled: boolean) =>
    call<boolean>("set_elevated_autostart", { enabled }),
  quitApp: () => call<void>("quit_app"),
};

/* ------------------------------------------------------------------ */
/* Events                                                              */
/* ------------------------------------------------------------------ */
export const events = {
  onTelemetry: (cb: (s: TelemetrySnapshot) => void): Unlisten =>
    subscribe<TelemetrySnapshot>(EVENT_TELEMETRY, cb, (c) => previewBackend().onTelemetry(c)),
  onLedger: (cb: (e: LedgerEntry) => void): Unlisten =>
    subscribe<LedgerEntry>(EVENT_LEDGER, cb, (c) => previewBackend().onLedger(c)),
  onTheme: (cb: (t: WindowsThemeInfo) => void): Unlisten =>
    subscribe<WindowsThemeInfo>(EVENT_THEME, cb, (c) => previewBackend().onTheme(c)),
};

/* ------------------------------------------------------------------ */
/* Native window controls (frameless Windows 11 caption buttons)       */
/* ------------------------------------------------------------------ */
export const windowControls = {
  minimize: async (): Promise<void> => {
    if (isTauri) await getCurrentWindow().minimize();
  },
  toggleMaximize: async (): Promise<void> => {
    if (isTauri) await getCurrentWindow().toggleMaximize();
  },
  close: async (): Promise<void> => {
    if (isTauri) await getCurrentWindow().close();
  },
  isMaximized: async (): Promise<boolean> => (isTauri ? getCurrentWindow().isMaximized() : false),
  onResized: (cb: () => void): Unlisten => {
    if (!isTauri) return () => undefined;
    let disposed = false;
    let un: (() => void) | null = null;
    getCurrentWindow()
      .onResized(() => cb())
      .then((fn) => {
        if (disposed) fn();
        else un = fn;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      un?.();
    };
  },
  /** Explicit Rust-emitted suspend/resume signal for taskbar minimize & tray hide (fixes WebView2 document.hidden). */
  onRenderActive: (cb: (active: boolean) => void): Unlisten => {
    if (!isTauri) return () => undefined;
    let disposed = false;
    let un: (() => void) | null = null;
    listen<boolean>("arbiter://render-active", (ev) => cb(!!ev.payload))
      .then((fn) => {
        if (disposed) fn();
        else un = fn;
      })
      .catch(() => undefined);
    return () => {
      disposed = true;
      un?.();
    };
  },
  /** Keep native backdrop in sync with the chosen theme (null = follow system). */
  setTheme: async (theme: "dark" | "light" | null): Promise<void> => {
    if (!isTauri) return;
    try {
      await getCurrentWindow().setTheme(theme);
    } catch {
      /* permission may be missing; backdrop simply follows the OS */
    }
  },
};
