/**
 * Quasar v3 browser-preview backend.
 *
 * Simulates the 52 Tauri IPC commands and the telemetry / ledger / theme event
 * streams in memory when running outside Tauri (`npm run dev`). Add
 * `?preview=amd` to the URL for a dual-CCD AMD topology instead of Intel.
 */
import type {
  ArbiterConfig, CalibrationAnswers, CalibrationApplyResult, CalibrationBlueprint,
  CalibrationStepPreview, CoreTelemetry, DnsBenchmarkResult, DriveInfo, GpuAppPref,
  HardwareTopology, LedgerEntry, LogicalCoreInfo, NicAdvancedState, PowerPlanInfo,
  PrivilegeStatus, ProcessEntry, ProcessNetActivity, ProcessRule, QosPolicyInfo,
  StartupItem, StorageHealthReport, SystemGraphicsState, TcpStackState,
  TelemetrySnapshot, VolumeInfo, WindowsThemeInfo,
} from "../types/arbiter";

type Args = Record<string, unknown>;
type Listener<T> = (payload: T) => void;

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const rand = (lo: number, hi: number) => lo + Math.random() * (hi - lo);
const randInt = (lo: number, hi: number) => Math.floor(rand(lo, hi + 1));
const r1 = (v: number) => Math.round(v * 10) / 10;
const sleep = (ms: number) => new Promise<void>((res) => setTimeout(res, ms));
const clone = <T,>(v: T): T => JSON.parse(JSON.stringify(v)) as T;
const normDrive = (s: string) => `${s.trim().toUpperCase().replace(/[\\/:]+$/, "")}:`;

function reqStr(a: Args, k: string): string {
  const v = a[k];
  if (typeof v !== "string" || v === "") throw `Missing or invalid argument '${k}'`;
  return v;
}
function reqBool(a: Args, k: string): boolean {
  const v = a[k];
  if (typeof v !== "boolean") throw `Missing or invalid argument '${k}' (expected boolean)`;
  return v;
}
function reqNum(a: Args, k: string): number {
  const v = a[k];
  if (typeof v !== "number" || Number.isNaN(v)) throw `Missing or invalid argument '${k}' (expected number)`;
  return v;
}
function reqObj(a: Args, k: string): Args {
  const v = a[k];
  if (typeof v !== "object" || v === null || Array.isArray(v)) throw `Missing or invalid argument '${k}' (expected object)`;
  return v as Args;
}

const PRIORITIES = ["Idle", "BelowNormal", "Normal", "AboveNormal", "High"];
const IO_PRIORITIES = ["VeryLow", "Low", "Normal", "High"];
const OVERLAYS = ["efficiency", "balanced", "performance"];
const INTENTS = ["adaptive", "focus", "throughput", "quiet"];
const MATERIALS = ["liquidGlass", "mica", "solid"];
const CPU_SCALE = 0.32;
const ONBOARD_KEY = "arbiter.preview.onboarded";

const wildcardRe = (p: string) =>
  new RegExp(`^${p.replace(/[.+^${}()|[\]\\]/g, "\\$&").replace(/\*/g, ".*").replace(/\?/g, ".")}$`, "i");

/* ---------- topology ---------- */
function buildIntel(): HardwareTopology {
  const cores: LogicalCoreInfo[] = [];
  let id = 0;
  for (let p = 0; p < 8; p++) {
    for (let t = 0; t < 2; t++) {
      cores.push({ id, cpuSetId: 256 + id, physicalCoreIndex: p, smtSibling: t === 1, efficiencyClass: 1, coreKind: "P-Core", cacheDomainId: 0, numaNode: 0, parked: false });
      id++;
    }
  }
  for (let e = 0; e < 16; e++) {
    cores.push({ id, cpuSetId: 256 + id, physicalCoreIndex: 8 + e, smtSibling: false, efficiencyClass: 0, coreKind: "E-Core", cacheDomainId: 0, numaNode: 0, parked: false });
    id++;
  }
  return { cpuName: "Intel(R) Core(TM) i9-13900K", vendor: "Intel", physicalCores: 24, logicalProcessors: 32, isHybrid: true, cacheDomains: 1, numaNodes: 1, l2CacheKb: 32768, l3CacheKb: 36864, totalMemoryMb: 32768, osVersion: "Windows 11 Pro 24H2 (26100)", cores };
}

function buildAmd(): HardwareTopology {
  const cores: LogicalCoreInfo[] = [];
  let id = 0;
  for (let ccd = 0; ccd < 2; ccd++) {
    for (let c = 0; c < 8; c++) {
      for (let t = 0; t < 2; t++) {
        cores.push({ id, cpuSetId: 256 + id, physicalCoreIndex: ccd * 8 + c, smtSibling: t === 1, efficiencyClass: 0, coreKind: "Core", cacheDomainId: ccd, numaNode: 0, parked: ccd === 1 && c >= 6 });
        id++;
      }
    }
  }
  return { cpuName: "AMD Ryzen 9 7950X3D 16-Core Processor", vendor: "AMD", physicalCores: 16, logicalProcessors: 32, isHybrid: false, cacheDomains: 2, numaNodes: 1, l2CacheKb: 16384, l3CacheKb: 131072, totalMemoryMb: 65536, osVersion: "Windows 11 Pro 24H2 (26100)", cores };
}

/* ---------- process model ---------- */
interface BaseProc {
  name: string; cpu: number; ws: number; priv: number; faults: number; io: number;
  threads: number; handles: number; prot?: boolean; fg?: boolean; burst?: boolean; net?: [number, number];
}

const BASE_PROCS: BaseProc[] = [
  { name: "System", cpu: 0.6, ws: 0.2, priv: 0.1, faults: 0, io: 80, threads: 214, handles: 5200, prot: true },
  { name: "Registry", cpu: 0, ws: 62, priv: 4, faults: 0, io: 0, threads: 4, handles: 0, prot: true },
  { name: "smss.exe", cpu: 0, ws: 1.1, priv: 0.4, faults: 0, io: 0, threads: 2, handles: 55, prot: true },
  { name: "csrss.exe", cpu: 0.2, ws: 6.8, priv: 2.1, faults: 1, io: 4, threads: 12, handles: 890, prot: true },
  { name: "wininit.exe", cpu: 0, ws: 5.2, priv: 1.1, faults: 0, io: 0, threads: 2, handles: 160, prot: true },
  { name: "services.exe", cpu: 0.1, ws: 11, priv: 5, faults: 0, io: 12, threads: 8, handles: 640, prot: true },
  { name: "lsass.exe", cpu: 0.1, ws: 28, priv: 14, faults: 1, io: 6, threads: 11, handles: 1840, prot: true, net: [6, 4] },
  { name: "svchost.exe", cpu: 0.4, ws: 34, priv: 12, faults: 2, io: 30, threads: 18, handles: 1100, prot: true, net: [24, 18] },
  { name: "dwm.exe", cpu: 1.6, ws: 212, priv: 148, faults: 6, io: 0, threads: 26, handles: 2100, prot: true },
  { name: "explorer.exe", cpu: 0.8, ws: 340, priv: 190, faults: 8, io: 140, threads: 78, handles: 4800, fg: true },
  { name: "SearchHost.exe", cpu: 0.1, ws: 118, priv: 64, faults: 1, io: 4, threads: 36, handles: 920 },
  { name: "ShellExperienceHost.exe", cpu: 0, ws: 74, priv: 38, faults: 0, io: 0, threads: 22, handles: 690 },
  { name: "MsMpEng.exe", cpu: 2.2, ws: 286, priv: 210, faults: 14, io: 1800, threads: 38, handles: 1700, burst: true },
  { name: "chrome.exe", cpu: 5.4, ws: 612, priv: 480, faults: 22, io: 260, threads: 44, handles: 1900, fg: true, net: [46, 3] },
  { name: "chrome.exe", cpu: 2.1, ws: 420, priv: 330, faults: 9, io: 40, threads: 22, handles: 780 },
  { name: "chrome.exe", cpu: 1.4, ws: 305, priv: 240, faults: 4, io: 12, threads: 19, handles: 620 },
  { name: "chrome.exe", cpu: 0.9, ws: 188, priv: 150, faults: 1, io: 4, threads: 16, handles: 510 },
  { name: "Code.exe", cpu: 3.4, ws: 540, priv: 410, faults: 12, io: 120, threads: 62, handles: 2300, fg: true, net: [9, 2] },
  { name: "node.exe", cpu: 8.6, ws: 330, priv: 280, faults: 18, io: 420, threads: 24, handles: 640, burst: true, net: [4, 3] },
  { name: "node.exe", cpu: 1.2, ws: 164, priv: 120, faults: 3, io: 30, threads: 14, handles: 320 },
  { name: "rustc.exe", cpu: 14.8, ws: 880, priv: 790, faults: 40, io: 2400, threads: 28, handles: 520, burst: true },
  { name: "cargo.exe", cpu: 0.3, ws: 48, priv: 22, faults: 0, io: 10, threads: 9, handles: 210 },
  { name: "Spotify.exe", cpu: 1.1, ws: 320, priv: 210, faults: 2, io: 60, threads: 47, handles: 1200, net: [12, 1] },
  { name: "Discord.exe", cpu: 1.6, ws: 410, priv: 290, faults: 5, io: 28, threads: 54, handles: 1500, fg: true, net: [18, 1] },
  { name: "ms-teams.exe", cpu: 2.0, ws: 560, priv: 420, faults: 9, io: 50, threads: 70, handles: 2100, net: [22, 2] },
  { name: "OneDrive.exe", cpu: 0.7, ws: 130, priv: 84, faults: 2, io: 380, threads: 31, handles: 990, net: [14, 1] },
  { name: "Docker Desktop.exe", cpu: 1.9, ws: 270, priv: 190, faults: 3, io: 90, threads: 36, handles: 800, net: [5, 6] },
  { name: "vmmem", cpu: 3.6, ws: 4200, priv: 4100, faults: 6, io: 220, threads: 20, handles: 0, prot: true },
  { name: "Steam.exe", cpu: 0.8, ws: 210, priv: 130, faults: 1, io: 14, threads: 41, handles: 1100, net: [8, 2] },
  { name: "EasyAntiCheat.exe", cpu: 0.4, ws: 52, priv: 31, faults: 0, io: 2, threads: 12, handles: 340, prot: true },
  { name: "audiodg.exe", cpu: 0.5, ws: 41, priv: 22, faults: 0, io: 2, threads: 9, handles: 320, prot: true },
  { name: "WindowsTerminal.exe", cpu: 0.4, ws: 112, priv: 70, faults: 1, io: 4, threads: 24, handles: 760, fg: true },
  { name: "pwsh.exe", cpu: 0.1, ws: 96, priv: 62, faults: 0, io: 2, threads: 18, handles: 540 },
  { name: "Notepad.exe", cpu: 0, ws: 58, priv: 28, faults: 0, io: 0, threads: 10, handles: 280 },
  { name: "SearchIndexer.exe", cpu: 0.9, ws: 96, priv: 70, faults: 3, io: 240, threads: 18, handles: 1100, burst: true },
  { name: "TiWorker.exe", cpu: 1.8, ws: 140, priv: 90, faults: 8, io: 900, threads: 12, handles: 420, burst: true },
  { name: "Quasar.exe", cpu: 0.2, ws: 45, priv: 30, faults: 0, io: 2, threads: 14, handles: 360 },
];

interface ProcState {
  pid: number; parentPid: number; base: BaseProc; mul: number; cpu: number;
  priority: string; ecoQos: boolean; ioPriority: string; memoryPriority: number;
  restrained: boolean; cap: number | null; wsScale: number; netEst: number;
  dynPrev: { priority: string; ecoQos: boolean; ioPriority: string } | null;
}

/* ---------- seed data ---------- */
const DEFAULT_STACK: TcpStackState = {
  congestionProvider: "cubic", ecn: "disabled", autoTuning: "normal", rss: "enabled",
  rsc: "enabled", pacing: "off", loopbackLargeMtuV4: "enabled", networkThrottlingIndex: 10,
};
type StackKey = "ecn" | "autoTuning" | "rss" | "rsc" | "pacing" | "loopbackLargeMtuV4";
const STACK_KEYS: StackKey[] = ["ecn", "autoTuning", "rss", "rsc", "pacing", "loopbackLargeMtuV4"];

const DNS_PROVIDERS: Record<string, { name: string; ip1: string; ip2: string; doh: string }> = {
  cloudflare: { name: "Cloudflare", ip1: "1.1.1.1", ip2: "1.0.0.1", doh: "https://cloudflare-dns.com/dns-query" },
  quad9: { name: "Quad9", ip1: "9.9.9.9", ip2: "149.112.112.112", doh: "https://dns.quad9.net/dns-query" },
  google: { name: "Google Public DNS", ip1: "8.8.8.8", ip2: "8.8.4.4", doh: "https://dns.google/dns-query" },
  adguard: { name: "AdGuard DNS", ip1: "94.140.14.14", ip2: "94.140.15.15", doh: "https://dns.adguard-dns.com/dns-query" },
};
const ROUTER_DNS = "192.168.1.1";

const PLANS: PowerPlanInfo[] = [
  { guid: "381b4222-f694-41f0-9685-ff5bb260df2e", name: "Balanced", isActive: true },
  { guid: "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c", name: "High performance", isActive: false },
  { guid: "a1841308-3541-4fab-bc81-f71556f20b4a", name: "Power saver", isActive: false },
];

const STARTUP_SEED: StartupItem[] = [
  { id: "hkcu:Discord", name: "Discord", command: "\"%LOCALAPPDATA%\\Discord\\Update.exe\" --processStart Discord.exe", location: "HKCU Run", enabled: true, impact: "High", isProtected: false },
  { id: "hkcu:Spotify", name: "Spotify", command: "\"%APPDATA%\\Spotify\\Spotify.exe\" --autostart --minimized", location: "HKCU Run", enabled: true, impact: "High", isProtected: false },
  { id: "hkcu:OneDrive", name: "Microsoft OneDrive", command: "\"%LOCALAPPDATA%\\Microsoft\\OneDrive\\OneDrive.exe\" /background", location: "HKCU Run", enabled: true, impact: "Medium", isProtected: false },
  { id: "hkcu:Steam", name: "Steam Client Bootstrapper", command: "\"C:\\Program Files (x86)\\Steam\\steam.exe\" -silent", location: "HKCU Run", enabled: false, impact: "Medium", isProtected: false },
  { id: "hkcu:Teams", name: "Microsoft Teams", command: "\"C:\\Program Files\\WindowsApps\\MSTeams_24295.605.3225.8804_x64__8wekyb3d8bbwe\\ms-teams.exe\" msteams:system-initiated", location: "HKCU Run", enabled: false, impact: "Medium", isProtected: false },
  { id: "hklm:SecurityHealth", name: "Windows Security notification icon", command: "%windir%\\system32\\SecurityHealthSystray.exe", location: "HKLM Run", enabled: true, impact: "Low", isProtected: true },
  { id: "hklm:NvBackend", name: "NVIDIA GeForce Experience", command: "\"C:\\Program Files (x86)\\NVIDIA Corporation\\NvContainer\\nvcontainer.exe\" -f \"%ProgramData%\\NVIDIA\\NvContainerUser%d.log\"", location: "HKLM Run", enabled: true, impact: "Medium", isProtected: false },
  { id: "hklm:RtkAudUService", name: "Realtek HD Audio Universal Service", command: "\"C:\\Windows\\System32\\DriverStore\\FileRepository\\realtekservice\\RtkAudUService64.exe\" -background", location: "HKLM Run", enabled: true, impact: "Low", isProtected: false },
];

const GPU_SEED: GpuAppPref[] = [
  { exePath: "C:\\Program Files\\Blender Foundation\\Blender 4.2\\blender.exe", preference: 2 },
  { exePath: "C:\\Program Files (x86)\\Steam\\steamapps\\common\\Counter-Strike Global Offensive\\game\\bin\\win64\\cs2.exe", preference: 2 },
  { exePath: "C:\\Program Files\\Mozilla Firefox\\firefox.exe", preference: 1 },
];

function defaultConfig(isHybrid: boolean): ArbiterConfig {
  let onboarded = false;
  try { onboarded = window.localStorage.getItem(ONBOARD_KEY) === "1"; } catch { onboarded = false; }
  return {
    intentMode: "adaptive", sampleIntervalMs: 1000, themePreference: "system", accentPreset: "windows",
    probalanceIoThresholdKbS: 25000, foregroundBoostEnabled: false, backgroundBrowserEcoEnabled: true,
    instanceBalancerEnabled: true, networkProbeEnabled: true,
    probalanceEnabled: true, probalanceCpuThresholdPct: 25, probalanceSystemLoadPct: 55,
    probalanceApplyEcoQos: true, probalanceApplyIoLow: true,
    smartTrimEnabled: true, smartTrimPressurePct: 80, smartTrimMinWorkingSetMb: 256, smartTrimMaxFaultsPerSec: 5,
    energyGovernorEnabled: true, idleSaverSeconds: 180, keepAwake: false, startMinimized: false,
    rules: [
      { id: "rule-seed-1", processPattern: "OneDrive.exe", enabled: true, priority: "BelowNormal", ecoQos: "on", ioPriority: "Low", memoryPriority: 2, cpuSetPreset: isHybrid ? "eCores" : "noSmt", customCpuSetIds: null, cpuCapPct: 20, excludeProbalance: false, excludeSmartTrim: false, notes: "Keep cloud sync from competing with the foreground app." },
      { id: "rule-seed-2", processPattern: "rustc.exe", enabled: true, priority: "Normal", ecoQos: "off", ioPriority: null, memoryPriority: null, cpuSetPreset: null, customCpuSetIds: null, cpuCapPct: null, excludeProbalance: true, excludeSmartTrim: true, notes: "Builds must run at full speed." },
    ],
    onboardingCompleted: onboarded, proMode: false, surfaceMaterial: "liquidGlass",
    persona: "balanced", acousticsBias: 50, callAwareProbalance: true,
  };
}

interface LogInput {
  subsystem: string; action: string; targetName: string; targetPid?: number | null;
  reason: string; apiCall: string; success?: boolean; detail: string;
}

const SLOW_MS: Record<string, number> = {
  benchmark_dns: 1100, optimize_volume: 1400, clean_safe_caches: 800,
  run_memory_reclaim: 250, flush_dns_cache: 150, apply_calibration: 600, restore_windows_defaults: 500,
};

/* ---------- simulated backend ---------- */
class PreviewBackend {
  private topology: HardwareTopology;
  private config: ArbiterConfig;
  private privilege: PrivilegeStatus = { isElevated: false, seDebug: false, seIncreaseBasePriority: false, seIncWorkingSet: true, seProfileSingleProcess: false };
  private plans: PowerPlanInfo[] = clone(PLANS);
  private stack: TcpStackState = clone(DEFAULT_STACK);
  private procs: ProcState[];
  private fgCandidates: ProcState[];
  private fgProc: ProcState;

  private ledger: LedgerEntry[] = [];
  private undoFns = new Map<number, () => void>();
  private nextLedgerId = 1;
  private telemetryListeners = new Set<Listener<TelemetrySnapshot>>();
  private ledgerListeners = new Set<Listener<LedgerEntry>>();
  private themeListeners = new Set<Listener<WindowsThemeInfo>>();
  private timer: ReturnType<typeof setInterval> | null = null;
  private last: TelemetrySnapshot | null = null;
  private t0 = Date.now();

  /* simulation state */
  private coreBias: number[];
  private spikeLeft = 0;
  private spikeTotal = 1;
  private spikePower = 0;
  private spikeProc: ProcState | null = null;
  private spikeCores = new Set<number>();
  private dpcLevel = 0.5;
  private dpcBurstLeft = 0;
  private ramDrift = 0;
  private kPaged = 410;
  private kNonpaged = 290;
  private standby: number[];
  private readonly standbyBase = [180, 520, 380, 1100, 1900, 3200, 820, 260];
  private rx = 1400;
  private tx = 260;
  private netBurstLeft = 0;
  private netTarget = 0;
  private pingBase = 13;
  private ping = 13;
  private jitter = 1.2;
  private driveTemp = 41;
  private arbCpu = 0.3;
  private arbRam = 44;
  private idleSec = 12;

  /* subsystem state */
  private overlay = "balanced";
  private eppAc = 33;
  private eppDc = 70;
  private keepAwake = false;
  private autostart = false;
  private elevatedAutostart = false;
  private gpuUtil = 18;
  private gpuTemp = 48;
  private gpuVramUsed = 2840;
  private onAc = true;
  private battery: number | null = 87;
  private trimEnabled = true;
  private disableLastAccess = 2;
  private reclaimable = { temp: 1840, shader: 620, winTemp: 940 };
  private volumes: VolumeInfo[] = [
    { driveLetter: "C:", totalGb: 930.5, freeGb: 412.8, usedPct: 56, isSsd: true, bypassIoSupported: false, bypassIoBlocker: "bindflt.sys", eightDotThreeDisabled: false },
    { driveLetter: "D:", totalGb: 3726, freeGb: 2410.3, usedPct: 35, isSsd: false, bypassIoSupported: null, bypassIoBlocker: null, eightDotThreeDisabled: false },
    { driveLetter: "E:", totalGb: 931.5, freeGb: 640.2, usedPct: 31, isSsd: true, bypassIoSupported: true, bypassIoBlocker: null, eightDotThreeDisabled: true },
  ];
  private nic: NicAdvancedState = {
    adapterName: "Wi-Fi (Intel(R) Wi-Fi 6E AX210 160MHz)",
    interfaceIndex: 12,
    mediaType: "Wi-Fi",
    isWifi: true,
    rssEnabled: null,
    eeeEnabled: null,
    interruptModeration: null,
    activeDnsServers: [ROUTER_DNS],
    dohEnabled: false,
    dohIpv6Enabled: false,
    properties: [
      {
        registryKeyword: "MIMOPowerSaveMode",
        displayName: "MIMO Power Save Mode",
        currentValue: "No SMPS",
        currentDisplayValue: "No SMPS",
        validValues: ["Auto SMPS", "No SMPS"],
        explanation: "No SMPS keeps all spatial radio streams awake, eliminating wireless wake-up latency spikes.",
      },
      {
        registryKeyword: "*PacketCoalescing",
        displayName: "Packet Coalescing",
        currentValue: "Disabled",
        currentDisplayValue: "Disabled",
        validValues: ["Enabled", "Disabled"],
        explanation: "Disabling packet coalescing delivers incoming packets immediately for lower real-time jitter.",
      },
      {
        registryKeyword: "uAPSDSupport",
        displayName: "U-APSD Support",
        currentValue: "Disabled",
        currentDisplayValue: "Disabled",
        validValues: ["Enabled", "Disabled"],
        explanation: "Disabling WMM U-APSD prevents wireless power-save micro-stutters during interactive sessions.",
      },
      {
        registryKeyword: "ThroughputBoosterEnabled",
        displayName: "Throughput Booster",
        currentValue: "Enabled",
        currentDisplayValue: "Enabled",
        validValues: ["Enabled", "Disabled"],
        explanation: "Increases contiguous wireless frame aggregation for faster sustained downloads.",
      },
      {
        registryKeyword: "RoamAggressiveness",
        displayName: "Roaming Aggressiveness",
        currentValue: "3. Medium",
        currentDisplayValue: "3. Medium",
        validValues: ["1. Lowest", "2. Medium-Low", "3. Medium", "4. Medium-High", "5. Highest"],
        explanation: "Controls how aggressively the adapter switches access points; lower values reduce handoff drops.",
      },
    ],
  };
  private dnsId = "dhcp";
  private qos: QosPolicyInfo[] = [
    { name: "Quasar - Teams calls", appName: "ms-teams.exe", dscpValue: 46 },
    { name: "Quasar - Game traffic", appName: "cs2.exe", dscpValue: 34 },
  ];
  private gpuPrefs: GpuAppPref[] = clone(GPU_SEED);
  private startup: StartupItem[] = clone(STARTUP_SEED);

  constructor() {
    const flavor = typeof window !== "undefined" ? new URLSearchParams(window.location.search).get("preview") : null;
    this.topology = flavor === "amd" ? buildAmd() : buildIntel();
    this.config = defaultConfig(this.topology.isHybrid);
    const scale = this.topology.totalMemoryMb / 32768;
    this.standby = this.standbyBase.map((s) => s * scale);
    this.coreBias = this.topology.cores.map((c) => {
      const b = c.coreKind === "E-Core" ? 0.7 : c.coreKind === "P-Core" ? 1.25 : 1;
      return c.smtSibling ? b * 0.75 : b;
    });

    let pid = 4;
    this.procs = BASE_PROCS.map((b, i) => {
      pid += i === 0 ? 0 : 4 + randInt(0, 900) * 4;
      return {
        pid, parentPid: i < 8 ? 4 : 1000 + randInt(0, 7) * 4, base: b, mul: rand(0.6, 1.4), cpu: b.cpu,
        priority: b.name === "OneDrive.exe" ? "BelowNormal" : "Normal",
        ecoQos: b.name === "OneDrive.exe" || b.name === "Spotify.exe" || b.name === "MsMpEng.exe",
        ioPriority: b.name === "MsMpEng.exe" || b.name === "OneDrive.exe" ? "Low" : "Normal",
        memoryPriority: b.name === "OneDrive.exe" ? 2 : 5,
        restrained: b.name === "SearchIndexer.exe" || b.name === "TiWorker.exe",
        cap: b.name === "OneDrive.exe" ? 20 : null, wsScale: 1, netEst: b.net ? b.net[0] : 0, dynPrev: null,
      };
    });
    this.fgCandidates = this.procs.filter((p) => p.base.fg);
    this.fgProc = this.fgCandidates[0];
    this.seedLedger();
    if (typeof window !== "undefined" && typeof window.matchMedia === "function") {
      window.matchMedia("(prefers-color-scheme: dark)").addEventListener("change", () => {
        const info = this.theme();
        this.themeListeners.forEach((l) => l(info));
      });
    }
  }

  onTelemetry(cb: Listener<TelemetrySnapshot>): () => void {
    this.telemetryListeners.add(cb);
    this.startTimer();
    return () => {
      this.telemetryListeners.delete(cb);
      if (this.telemetryListeners.size === 0) this.stopTimer();
    };
  }
  onLedger(cb: Listener<LedgerEntry>): () => void {
    this.ledgerListeners.add(cb);
    return () => { this.ledgerListeners.delete(cb); };
  }
  onTheme(cb: Listener<WindowsThemeInfo>): () => void {
    this.themeListeners.add(cb);
    return () => { this.themeListeners.delete(cb); };
  }

  private startTimer() {
    if (this.timer != null || this.telemetryListeners.size === 0) return;
    this.timer = setInterval(() => {
      const snap = this.step();
      this.last = snap;
      this.telemetryListeners.forEach((l) => l(snap));
    }, clamp(this.config.sampleIntervalMs, 500, 5000));
  }
  private stopTimer() {
    if (this.timer != null) clearInterval(this.timer);
    this.timer = null;
  }
  private restartTimer() {
    if (this.timer == null) return;
    this.stopTimer();
    this.startTimer();
  }

  private theme(): WindowsThemeInfo {
    const dark = typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia("(prefers-color-scheme: dark)").matches;
    return { isDark: dark, accentHex: "#0078D4" };
  }

  private log(e: LogInput, undo?: () => void): LedgerEntry {
    const success = e.success ?? true;
    const entry: LedgerEntry = {
      id: this.nextLedgerId++, timestampMs: Date.now(), subsystem: e.subsystem, action: e.action,
      targetName: e.targetName, targetPid: e.targetPid ?? null, reason: e.reason, apiCall: e.apiCall,
      success, detail: e.detail, undoable: !!undo && success,
    };
    this.ledger.unshift(entry);
    if (this.ledger.length > 500) {
      const dropped = this.ledger.pop();
      if (dropped) this.undoFns.delete(dropped.id);
    }
    if (undo && success) this.undoFns.set(entry.id, undo);
    this.ledgerListeners.forEach((l) => l(clone(entry)));
    return clone(entry);
  }

  private manual(action: string, target: string, api: string, detail: string, undo?: () => void): LedgerEntry {
    return this.log({ subsystem: "Manual", action, targetName: target, reason: "Requested manually from the Quasar interface.", apiCall: api, detail }, undo);
  }

  private seedLedger() {
    const now = Date.now();
    const byName = (n: string) => this.procs.find((p) => p.base.name === n);
    const seed: Array<{ ago: number; e: LogInput; undo?: () => void }> = [
      { ago: 186, e: { subsystem: "Energy", action: "Switched to Efficiency power mode", targetName: "System Power", reason: "No keyboard or mouse input for 3 minutes, so Quasar lowered power use.", apiCall: "PowerSetActiveOverlayScheme(EFFICIENCY)", detail: "Overlay changed from Balanced to Efficiency." } },
      { ago: 151, e: { subsystem: "ProBalance", action: "Restrained CPU + EcoQoS", targetName: "SearchIndexer.exe", reason: "Used 31% CPU for 8 seconds while the whole system was above 55% load, so it was slowed to keep your apps smooth.", apiCall: "SetPriorityClass(BELOW_NORMAL); SetProcessInformation(ProcessPowerThrottling)", detail: "Priority lowered and EcoQoS enabled. It will be released when load drops." }, undo: () => { const p = byName("SearchIndexer.exe"); if (p) p.restrained = false; } },
      { ago: 122, e: { subsystem: "SmartTrim", action: "Trimmed idle working set", targetName: "ms-teams.exe", reason: "Memory use hit 81% and this background app had not been used for 12 minutes.", apiCall: "K32EmptyWorkingSet", detail: "Returned about 212 MB to the system. Pages reload on demand." }, undo: () => { const p = byName("ms-teams.exe"); if (p) p.wsScale = 1; } },
      { ago: 118, e: { subsystem: "Energy", action: "Restored Balanced power mode", targetName: "System Power", reason: "Keyboard input detected after an idle period.", apiCall: "PowerSetActiveOverlayScheme(BALANCED)", detail: "Overlay changed from Efficiency to Balanced." } },
      { ago: 74, e: { subsystem: "Rule", action: "Applied rule for OneDrive.exe", targetName: "OneDrive.exe", reason: "A saved rule matches this process: keep cloud sync from competing with the foreground app.", apiCall: "SetPriorityClass; SetProcessInformation; SetInformationJobObject", detail: "Below Normal priority, EcoQoS on, low I/O priority and a 20% CPU cap." } },
      { ago: 41, e: { subsystem: "ProBalance", action: "Restrained CPU + EcoQoS", targetName: "TiWorker.exe", reason: "Windows Update servicing used 28% CPU while you were working in the foreground.", apiCall: "SetPriorityClass(BELOW_NORMAL); SetProcessInformation(ProcessPowerThrottling)", detail: "Priority lowered and EcoQoS enabled." }, undo: () => { const p = byName("TiWorker.exe"); if (p) p.restrained = false; } },
      { ago: 23, e: { subsystem: "SmartTrim", action: "Trimmed idle working set", targetName: "Docker Desktop.exe", reason: "Memory use hit 82% and this app was idle with very few page faults.", apiCall: "K32EmptyWorkingSet", detail: "Returned about 148 MB to the system." }, undo: () => { const p = byName("Docker Desktop.exe"); if (p) p.wsScale = 1; } },
      { ago: 6, e: { subsystem: "Manual", action: "Set intent mode to Adaptive", targetName: "Quasar", reason: "Requested manually from the Quasar interface.", apiCall: "update_config", detail: "Quasar now picks the best mode for what you are doing." } },
    ];
    for (const s of seed) {
      const entry = this.log(s.e, s.undo);
      const stored = this.ledger.find((x) => x.id === entry.id);
      if (stored) stored.timestampMs = now - s.ago * 60_000;
    }
  }

  private ruleFor = (name: string): ProcessRule | undefined =>
    this.config.rules.find((r) => r.enabled && wildcardRe(r.processPattern).test(name));

  private restrain(p: ProcState, cpu: number, total: number) {
    p.dynPrev = { priority: p.priority, ecoQos: p.ecoQos, ioPriority: p.ioPriority };
    p.restrained = true;
    p.priority = "BelowNormal";
    if (this.config.probalanceApplyEcoQos) p.ecoQos = true;
    if (this.config.probalanceApplyIoLow) p.ioPriority = "Low";
    this.log({
      subsystem: "ProBalance",
      action: this.config.probalanceApplyEcoQos ? "Restrained CPU + EcoQoS" : "Restrained CPU",
      targetName: p.base.name, targetPid: p.pid,
      reason: `Used ${r1(cpu)}% CPU while the system was at ${r1(total)}% load (limits: ${this.config.probalanceCpuThresholdPct}% per app, ${this.config.probalanceSystemLoadPct}% system).`,
      apiCall: "SetPriorityClass(BELOW_NORMAL); SetProcessInformation(ProcessPowerThrottling); NtSetInformationProcess(ProcessIoPriority)",
      detail: "Priority lowered so the foreground app stays responsive. It is released when the spike ends.",
    }, () => this.release(p));
  }
  private release(p: ProcState) {
    if (p.dynPrev) {
      p.priority = p.dynPrev.priority;
      p.ecoQos = p.dynPrev.ecoQos;
      p.ioPriority = p.dynPrev.ioPriority;
      p.dynPrev = null;
    }
    p.restrained = false;
  }

  /* ---------- telemetry simulation ---------- */
  private step(): TelemetrySnapshot {
    const now = Date.now();
    const elapsed = (now - this.t0) / 1000;
    const cfg = this.config;
    const topo = this.topology;
    const nCores = topo.cores.length;

    if (this.spikeLeft > 0) {
      this.spikeLeft--;
      if (this.spikeLeft === 0) {
        if (this.spikeProc?.dynPrev) this.release(this.spikeProc);
        this.spikeProc = null;
        this.spikeCores.clear();
      }
    } else if (Math.random() < 0.04) {
      const cands = this.procs.filter((p) => p.base.burst);
      this.spikeProc = cands[randInt(0, cands.length - 1)];
      this.spikeTotal = this.spikeLeft = randInt(7, 15);
      this.spikePower = rand(28, 50);
      this.spikeCores.clear();
      for (let i = 0; i < randInt(2, 4); i++) this.spikeCores.add(randInt(0, nCores - 1));
    }
    const env = this.spikeLeft > 0 ? Math.sin(Math.PI * (1 - this.spikeLeft / this.spikeTotal)) : 0;
    if (Math.random() < 0.03) this.fgProc = this.fgCandidates[randInt(0, this.fgCandidates.length - 1)];

    for (const p of this.procs) {
      const b = p.base;
      p.mul = clamp(p.mul + (1 - p.mul) * 0.12 + rand(-0.1, 0.1), 0.2, 2.2);
      const burstNow = b.burst && Math.sin(elapsed / (9 + (p.pid % 7))) > 0.4 ? 1.8 : 1;
      let cpu = b.cpu * CPU_SCALE * p.mul * burstNow;
      if (p === this.spikeProc) cpu += this.spikePower * env;
      if (p.restrained) cpu *= 0.35;
      if (p.cap != null) cpu = Math.min(cpu, p.cap);
      p.cpu = cpu;
      p.wsScale = Math.min(1, p.wsScale + 0.03);
      if (b.net) p.netEst = Math.max(1, Math.round(p.netEst + (b.net[0] - p.netEst) * 0.2 + rand(-2, 2)));
    }
    this.procs[this.procs.length - 1].cpu = this.arbCpu;

    let sumCpu = this.procs.reduce((a, p) => a + p.cpu, 0);
    const sp = this.spikeProc;
    if (
      sp && cfg.probalanceEnabled && !sp.restrained && sp !== this.fgProc && !sp.base.prot &&
      sp.cpu >= cfg.probalanceCpuThresholdPct && sumCpu >= cfg.probalanceSystemLoadPct &&
      !this.ruleFor(sp.base.name)?.excludeProbalance
    ) {
      this.restrain(sp, sp.cpu, sumCpu);
      sp.cpu *= 0.35;
      sumCpu = this.procs.reduce((a, p) => a + p.cpu, 0);
    }
    const target = clamp(sumCpu + rand(0.4, 1.4), 0.3, 99);

    this.dpcBurstLeft = this.dpcBurstLeft > 0 ? this.dpcBurstLeft - 1 : Math.random() < 0.008 ? randInt(3, 6) : 0;
    this.dpcLevel = clamp(this.dpcLevel + ((this.dpcBurstLeft > 0 ? rand(6, 9) : 0.55) - this.dpcLevel) * 0.25 + rand(-0.12, 0.12), 0.1, 12);
    const raw = topo.cores.map((c, i) => (c.parked ? 0 : target * this.coreBias[i] * rand(0.7, 1.3) + (this.spikeCores.has(i) ? env * this.spikePower * 1.5 : 0)));
    const factor = (target * nCores) / (raw.reduce((a, v) => a + v, 0) || 1);
    const dpcW = topo.cores.map((_, i) => (i < 2 ? 3 : 0.8));
    const dpcWMean = dpcW.reduce((a, v) => a + v, 0) / nCores;
    const cores: CoreTelemetry[] = topo.cores.map((c, i) => {
      const usage = clamp(raw[i] * factor, 0, 100);
      const max = c.coreKind === "E-Core" ? 4300 : topo.vendor === "AMD" ? (c.cacheDomainId === 0 ? 5700 : 5100) : 5800;
      return {
        id: c.id, usagePct: r1(usage), dpcPct: r1(clamp((this.dpcLevel * dpcW[i] * rand(0.8, 1.2)) / dpcWMean, 0, 40)),
        currentMhz: c.parked ? 400 : Math.round(max * (0.28 + 0.72 * (usage / 100)) * (cfg.intentMode === "quiet" ? 0.7 : 1)), maxMhz: max,
      };
    });
    const totalCpu = r1(cores.reduce((a, c) => a + c.usagePct, 0) / nCores);
    const totalDpc = r1(cores.reduce((a, c) => a + c.dpcPct, 0) / nCores);

    this.arbCpu = clamp(this.arbCpu + rand(-0.08, 0.08), 0.1, 0.6);
    this.arbRam = clamp(this.arbRam + rand(-0.8, 0.8), 38, 52);

    const procEntries: ProcessEntry[] = this.procs.map((p) => {
      const b = p.base;
      const io = b.io * rand(0.3, 1.1) * (p.restrained ? 0.5 : 1);
      const rule = this.ruleFor(b.name);
      return {
        pid: p.pid, parentPid: p.parentPid, name: b.name, cpuPct: r1(p.cpu),
        workingSetMb: r1(b.name === "Quasar.exe" ? this.arbRam : b.ws * p.wsScale * rand(0.98, 1.02)),
        privateMb: r1(b.priv * p.wsScale), pageFaultsPerSec: r1(b.faults * rand(0.4, 1.8)),
        ioReadKbS: r1(io * 0.6), ioWriteKbS: r1(io * 0.4), threads: b.threads, handles: b.handles,
        priority: p.priority, ecoQos: p.ecoQos, ioPriority: p.ioPriority, memoryPriority: p.memoryPriority,
        isForeground: p === this.fgProc, isProtected: !!b.prot, restrainedByProbalance: p.restrained,
        cpuCapPct: p.cap, matchedRuleId: rule ? rule.id : null,
      };
    });
    const readKb = procEntries.reduce((a, p) => a + p.ioReadKbS, 0);
    const writeKb = procEntries.reduce((a, p) => a + p.ioWriteKbS, 0);
    const readMb = r1(readKb / 1024);
    const writeMb = r1(writeKb / 1024);
    this.driveTemp = clamp(this.driveTemp + (39 + Math.min(10, (readMb + writeMb) / 3) + 2 * Math.sin(elapsed / 60) - this.driveTemp) * 0.1 + rand(-0.3, 0.3), 38, 52);

    const total = topo.totalMemoryMb;
    this.ramDrift = clamp(this.ramDrift + rand(-60, 70), -600, 900);
    this.kPaged = clamp(this.kPaged + rand(-3, 3), 380, 460);
    this.kNonpaged = clamp(this.kNonpaged + rand(-2, 2), 270, 330);
    const modified = 180 + Math.round(rand(-20, 30));
    const used = Math.min(total - 400, Math.round(procEntries.reduce((a, p) => a + p.workingSetMb, 0) + total * 0.1 + this.kPaged + this.kNonpaged + modified + this.ramDrift));
    const scale = total / 32768;
    this.standby = this.standby.map((s, i) => clamp(s + (this.standbyBase[i] * scale - s) * 0.02 + rand(-30, 34) * scale, 0, 5000 * scale));
    let standbyTotal = this.standby.reduce((a, v) => a + v, 0);
    const standbyCap = Math.max(0, total - used - 120);
    const standbyShown = standbyTotal > standbyCap ? this.standby.map((s) => (s * standbyCap) / standbyTotal) : this.standby;
    standbyTotal = standbyShown.reduce((a, v) => a + v, 0);
    const elevated = this.privilege.isElevated;
    const memory = {
      totalMb: total, usedMb: used, availableMb: total - used, loadPct: Math.round((used / total) * 100),
      commitUsedMb: Math.round(used * 1.18), commitLimitMb: Math.round(total * 1.35),
      cachedStandbyMb: Math.round(standbyTotal), modifiedMb: modified, freeZeroMb: Math.max(120, Math.round(total - used - standbyTotal)),
      kernelPagedMb: Math.round(this.kPaged), kernelNonpagedMb: Math.round(this.kNonpaged),
      standbyByPriorityMb: elevated ? standbyShown.map((s) => Math.round(s)) : [0, 0, 0, 0, 0, 0, 0, 0],
      standbyBreakdownAvailable: elevated,
    };

    if (this.netBurstLeft > 0) this.netBurstLeft--;
    else if (Math.random() < 0.03) { this.netBurstLeft = randInt(4, 10); this.netTarget = rand(15000, 55000); }
    else this.netTarget = rand(900, 2600);
    this.rx = clamp(this.rx + (this.netTarget - this.rx) * 0.35 + rand(-180, 180), 20, 120000);
    this.tx = clamp(this.tx + (this.rx * 0.08 + 180 - this.tx) * 0.3 + rand(-40, 40), 5, 20000);
    this.pingBase = clamp(this.pingBase + rand(-0.8, 0.8) + (13 - this.pingBase) * 0.1, 8, 20);
    const prevPing = this.ping;
    this.ping = clamp(this.pingBase + (this.netBurstLeft > 0 ? Math.min(14, this.rx / 4000) : 0) + rand(-0.6, 0.6), 8, 30);
    this.jitter = clamp(this.jitter * 0.7 + Math.abs(this.ping - prevPing) * 0.5 + rand(0.1, 0.4), 0.3, 6);
    const bloat = this.ping - this.pingBase;
    const grade = bloat < 3 ? "A+" : bloat < 7 ? "A" : bloat < 12 ? "B" : bloat < 18 ? "C" : "D";
    const netProcs = this.procs.filter((p) => p.base.net);
    const top: ProcessNetActivity[] = netProcs
      .map((p) => { const listening = p.base.net![1]; return { pid: p.pid, name: p.base.name, established: p.netEst, listening, totalSockets: p.netEst + listening + randInt(0, 4) }; })
      .sort((a, b) => b.established - a.established).slice(0, 5);
    const established = netProcs.reduce((a, p) => a + p.netEst, 0) + 40;

    this.idleSec = this.keepAwake || Math.random() < 0.01 || target > 40 ? 0 : this.idleSec + cfg.sampleIntervalMs / 1000;
    const plan = this.plans.find((p) => p.isActive);
    const workload = this.idleSec >= cfg.idleSaverSeconds ? "Idle" : !this.onAc ? "BatterySaving" : totalCpu >= 55 ? "HeavyCompute" : "Interactive";
    const vitality = Math.round(clamp(100 - totalCpu * 0.5 - Math.max(0, memory.loadPct - 60) * 0.8 - totalDpc * 4 - Math.max(0, this.ping - 20) * 0.6 - Math.max(0, this.driveTemp - 50), 0, 100));

    return {
      network: {
        activeAdapter: this.nic.adapterName, linkSpeedMbps: 2500, rxKbS: r1(this.rx), txKbS: r1(this.tx), rxErrors: 0, txErrors: 0,
        totalTcpSockets: established + netProcs.reduce((a, p) => a + p.base.net![1], 0) + 22,
        establishedSockets: established, pingMs: r1(this.ping), jitterMs: r1(this.jitter), bufferbloatGrade: grade, topProcesses: top,
      },
      timestampMs: now, totalCpuPct: totalCpu, totalDpcPct: totalDpc, totalIoKbS: Math.round(readKb + writeKb),
      processCount: procEntries.length, threadCount: procEntries.reduce((a, p) => a + p.threads, 0),
      handleCount: procEntries.reduce((a, p) => a + p.handles, 0),
      foregroundPid: this.fgProc.pid, foregroundName: this.fgProc.base.name,
      detectedWorkload: workload, activeIntentMode: cfg.intentMode, cores, memory,
      power: {
        onAcPower: this.onAc, batteryPct: this.battery, batterySaver: false,
        activeSchemeGuid: plan ? plan.guid : PLANS[0].guid, activeSchemeName: plan ? plan.name : PLANS[0].name,
        activeOverlay: this.overlay, eppAc: this.eppAc, eppDc: this.eppDc, idleSeconds: Math.round(this.idleSec), keepAwakeActive: this.keepAwake,
      },
      processes: procEntries,
      storage: { readMbS: readMb, writeMbS: writeMb, primaryDriveName: "Samsung 990 PRO 2TB", primaryMediaType: "NVMe SSD", primaryTempC: Math.round(this.driveTemp), primaryWearPct: 4, trimEnabled: this.trimEnabled },
      arbiterCpuPct: r1(this.arbCpu), arbiterRamMb: r1(this.arbRam), vitalityScore: vitality, dpcAlert: totalDpc >= 5,
      gpu: (() => {
        this.gpuUtil = clamp(this.gpuUtil + rand(-3, 3.2) + (totalCpu > 35 ? 1.5 : -0.4), 3, 96);
        this.gpuTemp = clamp(this.gpuTemp + (42 + this.gpuUtil * 0.36 - this.gpuTemp) * 0.12 + rand(-0.4, 0.4), 34, 82);
        this.gpuVramUsed = clamp(this.gpuVramUsed + rand(-30, 35), 1400, 10800);
        return {
          name: "AMD Radeon RX 6700 XT",
          vendor: "AMD",
          utilPct: r1(this.gpuUtil),
          tempC: Math.round(this.gpuTemp),
          vramUsedMb: Math.round(this.gpuVramUsed),
          vramTotalMb: 12288,
          powerW: r1(24 + this.gpuUtil * 1.65),
          clockMhz: Math.round(620 + this.gpuUtil * 19.5),
        };
      })(),
    };
  }

  /* ---------- action helpers ---------- */
  private setConfig(next: ArbiterConfig) {
    const intervalChanged = next.sampleIntervalMs !== this.config.sampleIntervalMs;
    next.sampleIntervalMs = clamp(Math.round(next.sampleIntervalMs) || 1000, 500, 5000);
    this.config = next;
    try {
      if (next.onboardingCompleted) window.localStorage.setItem(ONBOARD_KEY, "1");
      else window.localStorage.removeItem(ONBOARD_KEY);
    } catch { /* storage unavailable */ }
    if (intervalChanged) this.restartTimer();
  }
  private patchConfig(patch: Partial<ArbiterConfig>) { this.setConfig({ ...this.config, ...patch }); }

  private processAction(req: Args): LedgerEntry {
    const pid = reqNum(req, "pid");
    const p = this.procs.find((x) => x.pid === pid);
    if (!p) throw `Process ${pid} is no longer running.`;
    const name = p.base.name;
    if (p.base.prot) throw `Access is denied: ${name} is a protected system process. Quasar will not modify it (Protected Process Shield).`;
    const prev = { priority: p.priority, ecoQos: p.ecoQos, ioPriority: p.ioPriority, memoryPriority: p.memoryPriority, cap: p.cap, restrained: p.restrained };
    const changes: string[] = [];
    const apis: string[] = [];
    if (typeof req.priority === "string") {
      if (req.priority === "Realtime") throw "Realtime priority is blocked because it can freeze the whole system.";
      if (!PRIORITIES.includes(req.priority)) throw `Invalid priority class '${req.priority}'.`;
      p.priority = req.priority; changes.push(`priority ${req.priority}`); apis.push("SetPriorityClass");
    }
    if (typeof req.ecoQos === "string") {
      if (!["on", "off", "auto"].includes(req.ecoQos)) throw `Invalid EcoQoS value '${req.ecoQos}'.`;
      p.ecoQos = req.ecoQos === "on" ? true : req.ecoQos === "off" ? false : p !== this.fgProc;
      changes.push(`EcoQoS ${req.ecoQos}`); apis.push("SetProcessInformation(ProcessPowerThrottling)");
    }
    if (typeof req.ioPriority === "string") {
      if (!IO_PRIORITIES.includes(req.ioPriority)) throw `Invalid I/O priority '${req.ioPriority}'.`;
      p.ioPriority = req.ioPriority; changes.push(`I/O priority ${req.ioPriority}`); apis.push("NtSetInformationProcess(ProcessIoPriority)");
    }
    if (typeof req.memoryPriority === "number") {
      p.memoryPriority = clamp(Math.round(req.memoryPriority), 1, 5);
      changes.push(`memory priority ${p.memoryPriority}`); apis.push("SetProcessInformation(ProcessMemoryPriority)");
    }
    if (Array.isArray(req.cpuSetIds)) {
      changes.push(req.cpuSetIds.length === 0 ? "CPU set reset to OS default" : `CPU set limited to ${req.cpuSetIds.length} logical processors`);
      apis.push("SetProcessDefaultCpuSets");
    }
    if (typeof req.cpuCapPct === "number") {
      p.cap = req.cpuCapPct <= 0 ? null : clamp(Math.round(req.cpuCapPct), 1, 100);
      changes.push(p.cap == null ? "CPU cap cleared" : `CPU cap ${p.cap}%`); apis.push("SetInformationJobObject(CpuRateControl)");
    }
    if (req.trimWorkingSet === true) {
      p.wsScale = Math.max(0.5, p.wsScale * 0.55);
      changes.push("working set trimmed"); apis.push("K32EmptyWorkingSet");
    }
    if (changes.length === 0) throw "No changes were requested.";
    const text = changes.join(", ");
    const onlyCap = typeof req.cpuCapPct === "number" && changes.length === 1;
    return this.log({
      subsystem: onlyCap ? "JobCap" : "Manual", action: text.charAt(0).toUpperCase() + text.slice(1),
      targetName: name, targetPid: pid, reason: "Requested manually from the Processes view.",
      apiCall: apis.join("; "), detail: `Applied to ${name} (PID ${pid}). Changes last until the process exits.`,
    }, () => { Object.assign(p, prev); });
  }

  private reclaim(mode: string): LedgerEntry {
    if (mode === "smartTrimCold") {
      const cands = this.procs.filter((p) => !p.base.prot && p !== this.fgProc && p.base.ws * p.wsScale >= this.config.smartTrimMinWorkingSetMb && !this.ruleFor(p.base.name)?.excludeSmartTrim)
        .sort((a, b) => b.base.ws * b.wsScale - a.base.ws * a.wsScale).slice(0, 4);
      let freed = 0;
      for (const p of cands) { freed += p.base.ws * p.wsScale * 0.45; p.wsScale *= 0.55; }
      return this.log({
        subsystem: "SmartTrim", action: "Trimmed cold background apps",
        targetName: cands.length ? `${cands.length} background processes` : "Background processes",
        reason: "Requested manually from the Memory view.", apiCall: "K32EmptyWorkingSet",
        detail: cands.length ? `Returned about ${Math.round(freed)} MB from ${cands.map((c) => c.base.name).join(", ")}. Pages reload on demand.` : "No idle background app was above the working-set threshold, so nothing was trimmed.",
      });
    }
    if (mode !== "purgeLowPriorityStandby" && mode !== "purgeStandbyEmergency") throw `Unknown memory reclaim mode '${mode}'.`;
    const emergency = mode === "purgeStandbyEmergency";
    const api = `NtSetInformationSystem(SystemMemoryListInformation, ${emergency ? "MemoryPurgeStandbyList" : "MemoryPurgeLowPriorityStandbyList"})`;
    const action = emergency ? "Emergency standby purge" : "Purged low-priority standby memory";
    if (!this.privilege.isElevated) {
      return this.log({ subsystem: "Manual", action, targetName: "System Memory", reason: "Requested manually from the Memory view.", apiCall: api, success: false, detail: "Needs administrator rights (SeProfileSingleProcessPrivilege is not held). Restart Quasar as administrator to use this." });
    }
    let freed = 0;
    this.standby = this.standby.map((s, i) => { if (emergency || i < 4) { freed += s; return 0; } return s; });
    return this.log({ subsystem: "Manual", action, targetName: "System Memory", reason: "Requested manually from the Memory view.", apiCall: api, detail: `Freed about ${Math.round(freed)} MB of cached standby memory. It refills as you work.` });
  }

  private drive(letter: string): VolumeInfo {
    const v = this.volumes.find((x) => x.driveLetter === normDrive(letter));
    if (!v) throw `Volume ${normDrive(letter)} was not found.`;
    return v;
  }

  private storageReport(): StorageHealthReport {
    const drives: DriveInfo[] = [
      { index: 0, model: "Samsung 990 PRO 2TB", busType: "NVMe", mediaType: "NVMe SSD", isSsd: true, tempC: Math.round(this.driveTemp), tempWarningC: 75, wearPct: 4, sparePct: 100, mediaErrors: 0, writeCacheEnabled: true },
      { index: 1, model: "WDC WD40EZAZ-00SF3B0", busType: "SATA", mediaType: "HDD", isSsd: false, tempC: 34, tempWarningC: 60, wearPct: null, sparePct: null, mediaErrors: 0, writeCacheEnabled: true },
    ];
    return { drives, volumes: clone(this.volumes), trimEnabled: this.trimEnabled, disableLastAccess: this.disableLastAccess, reclaimableTempMb: this.reclaimable.temp, reclaimableShaderMb: this.reclaimable.shader, reclaimableWinTempMb: this.reclaimable.winTemp };
  }

  private dnsBenchmark(): DnsBenchmarkResult[] {
    const med: Record<string, [number, number]> = { cloudflare: [5.5, 8.5], google: [10, 14], quad9: [12, 17], adguard: [15, 21] };
    const out: DnsBenchmarkResult[] = [{ id: "current", name: "Current (router DHCP)", primaryIp: ROUTER_DNS, secondaryIp: "", dohTemplate: "", medianMs: r1(rand(22, 30)), jitterMs: r1(rand(3, 6)), lossPct: 0, recommended: false }];
    for (const id of Object.keys(DNS_PROVIDERS)) {
      const d = DNS_PROVIDERS[id];
      out.push({ id, name: d.name, primaryIp: d.ip1, secondaryIp: d.ip2, dohTemplate: d.doh, medianMs: r1(rand(med[id][0], med[id][1])), jitterMs: r1(rand(0.6, 3)), lossPct: id === "adguard" ? 0.5 : 0, recommended: id === "cloudflare" });
    }
    return out;
  }

  private setDns(id: string) {
    this.dnsId = id;
    const d = DNS_PROVIDERS[id];
    this.nic.activeDnsServers = d ? [d.ip1, d.ip2] : [ROUTER_DNS];
    this.nic.dohEnabled = !!d;
  }

  private answers(a: Args): CalibrationAnswers {
    const raw = reqObj(a, "answers");
    return {
      persona: typeof raw.persona === "string" ? raw.persona : "balanced",
      acousticsBias: typeof raw.acousticsBias === "number" ? clamp(raw.acousticsBias, 0, 100) : 50,
      autoDnsDoh: raw.autoDnsDoh === true, enableBbr2: raw.enableBbr2 === true, verifySsdCare: raw.verifySsdCare === true,
      surfaceMaterial: typeof raw.surfaceMaterial === "string" && MATERIALS.includes(raw.surfaceMaterial) ? raw.surfaceMaterial : "liquidGlass",
      accentPreset: typeof raw.accentPreset === "string" ? raw.accentPreset : "windows",
    };
  }

  private blueprint(a: CalibrationAnswers): CalibrationBlueprint {
    const byPersona: Record<string, [string, number]> = { developer: ["throughput", 40], creative: ["throughput", 55], productivity: ["adaptive", 30], quiet: ["quiet", 15], balanced: ["adaptive", 33] };
    const [personaMode, baseEpp] = byPersona[a.persona] ?? byPersona.balanced;
    const mode = a.acousticsBias < 25 ? "quiet" : personaMode;
    const epp = Math.round(clamp(baseEpp + (a.acousticsBias - 50) * 0.3, 0, 100));
    const steps: CalibrationStepPreview[] = [
      { id: "cpu-intent", title: `Use ${mode} mode`, description: `Quasar will favor ${mode === "quiet" ? "low noise and cool temperatures" : mode === "throughput" ? "sustained heavy work" : "whatever you are doing right now"} when sharing CPU time.`, category: "CPU", requiresElevation: false },
      { id: "cpu-probalance", title: "Protect calls and the foreground app", description: "Slow down background apps that hog the CPU, but never touch Zoom, Teams, Discord or OBS while a call is running.", category: "CPU", requiresElevation: false },
      { id: "mem-smarttrim", title: "Turn on guarded memory trimming", description: "Return unused memory from idle background apps when RAM gets tight, without causing slowdowns.", category: "Memory", requiresElevation: false },
      { id: "power-epp", title: `Set plugged-in energy bias to ${epp}`, description: "Tunes how eagerly the CPU boosts. Lower is quieter and cooler, higher is more responsive.", category: "Power", requiresElevation: false },
    ];
    if (a.verifySsdCare) steps.push({ id: "storage-ssd", title: "Check SSD care settings", description: "Make sure TRIM is on and stop Windows from writing a timestamp every time a file is read.", category: "Storage", requiresElevation: true });
    if (a.autoDnsDoh) steps.push({ id: "net-doh", title: "Use the fastest encrypted DNS", description: "Switch to the quickest DNS provider found on your connection, using DNS over HTTPS.", category: "Network", requiresElevation: true });
    if (a.enableBbr2) steps.push({ id: "net-bbr2", title: "Switch to BBR2 congestion control", description: "A newer way for Windows to pace network traffic that can lower latency under load.", category: "Network", requiresElevation: true });
    steps.push({ id: "ui-surface", title: "Apply your look", description: `Use the ${a.surfaceMaterial} window material with the ${a.accentPreset} accent color.`, category: "UI", requiresElevation: false });
    return { recommendedIntentMode: mode, targetEppAc: epp, steps };
  }

  private applyStep(id: string, a: CalibrationAnswers, bp: CalibrationBlueprint): LedgerEntry | null {
    switch (id) {
      case "cpu-intent":
        this.patchConfig({ intentMode: bp.recommendedIntentMode });
        return this.manual(`Set intent mode to ${bp.recommendedIntentMode}`, "Quasar", "update_config", "Chosen during first-run setup.");
      case "cpu-probalance":
        this.patchConfig({ probalanceEnabled: true, callAwareProbalance: true });
        return this.log({ subsystem: "ProBalance", action: "Enabled call-aware ProBalance", targetName: "Quasar", reason: "Chosen during first-run setup.", apiCall: "update_config", detail: "Background CPU hogs are restrained, and active calls are left alone." });
      case "mem-smarttrim":
        this.patchConfig({ smartTrimEnabled: true });
        return this.log({ subsystem: "SmartTrim", action: "Enabled guarded memory trimming", targetName: "Quasar", reason: "Chosen during first-run setup.", apiCall: "update_config", detail: `Trims idle apps above ${this.config.smartTrimPressurePct}% memory use.` });
      case "power-epp":
        this.eppAc = bp.targetEppAc;
        this.overlay = a.persona === "quiet" ? "efficiency" : a.persona === "developer" || a.persona === "creative" ? "performance" : "balanced";
        return this.log({ subsystem: "Energy", action: `Set plugged-in energy bias to ${bp.targetEppAc}`, targetName: "System Power", reason: "Chosen during first-run setup.", apiCall: "PowerWriteACValueIndex(GUID_PROCESSOR_PERF_ENERGY_PREFERENCE)", detail: `Power mode set to ${this.overlay}.` });
      case "storage-ssd":
        this.trimEnabled = true; this.disableLastAccess = 3;
        return this.manual("Verified SSD care settings", "Storage", "fsutil behavior set DisableDeleteNotify 0; fsutil behavior set DisableLastAccess 1", "TRIM is on and last-access timestamps are off.");
      case "net-doh":
        this.setDns("cloudflare");
        return this.manual("Switched to Cloudflare DNS over HTTPS", "Network", "Set-DnsClientServerAddress; Add-DnsClientDohServerAddress", "Fastest provider on your connection (about 7 ms).");
      case "net-bbr2":
        this.stack.congestionProvider = "bbr2";
        return this.manual("Switched to BBR2 congestion control", "Network", "Set-NetTCPSetting -CongestionProvider BBR2", "New connections will use BBR2.");
      case "ui-surface":
        this.patchConfig({ surfaceMaterial: a.surfaceMaterial, accentPreset: a.accentPreset });
        return this.manual(`Applied ${a.surfaceMaterial} look`, "Quasar", "set_surface_material", `Accent color: ${a.accentPreset}.`);
      default:
        return null;
    }
  }

  private restoreDefaults(): LedgerEntry[] {
    const entries: LedgerEntry[] = [];
    this.overlay = "balanced"; this.eppAc = 33; this.eppDc = 70; this.keepAwake = false;
    this.plans.forEach((p, i) => (p.isActive = i === 0));
    this.patchConfig({ intentMode: "adaptive", keepAwake: false });
    entries.push(this.log({ subsystem: "Energy", action: "Restored Windows power defaults", targetName: "System Power", reason: "Restore Windows defaults was requested.", apiCall: "PowerSetActiveScheme; PowerWriteACValueIndex", detail: "Balanced plan, Balanced overlay and default energy bias are back." }));
    this.stack = clone(DEFAULT_STACK);
    entries.push(this.manual("Restored TCP defaults", "Network", "netsh int tcp reset; Set-NetTCPSetting", "Congestion control is CUBIC again."));
    this.setDns("dhcp"); this.nic.eeeEnabled = true; this.nic.interruptModeration = "Adaptive";
    entries.push(this.manual("Restored DNS and network adapter defaults", this.nic.adapterName, "Set-DnsClientServerAddress -ResetServerAddresses; Set-NetAdapterAdvancedProperty", "DNS comes from your router again."));
    this.qos = []; this.gpuPrefs = [];
    entries.push(this.manual("Removed Quasar QoS and GPU preferences", "Network and Graphics", "Remove-NetQosPolicy; reg delete UserGpuPreferences", "All Quasar traffic labels and per-app GPU choices were removed."));
    this.disableLastAccess = 2;
    entries.push(this.manual("Restored file system defaults", "Storage", "fsutil behavior set DisableLastAccess 2", "Windows manages last-access timestamps again."));
    for (const p of this.procs) {
      if (p.base.prot) continue;
      p.priority = "Normal"; p.ecoQos = false; p.ioPriority = "Normal"; p.memoryPriority = 5; p.cap = null; p.restrained = false; p.dynPrev = null;
    }
    entries.push(this.manual("Reset all process settings", "All processes", "SetPriorityClass; SetProcessInformation; SetInformationJobObject", "Priorities, EcoQoS, I/O priority and CPU caps are back to Windows defaults."));
    return entries;
  }

  /* ---------- command dispatch (all 52 commands) ---------- */
  async invoke(cmd: string, a: Args = {}): Promise<unknown> {
    await sleep(SLOW_MS[cmd] ?? randInt(20, 70));
    switch (cmd) {
      case "get_topology": return clone(this.topology);
      case "get_telemetry_snapshot": {
        const snap = this.timer != null && this.last ? this.last : this.step();
        if (this.timer == null) this.last = snap;
        return clone(snap);
      }
      case "get_privilege_status": return clone(this.privilege);
      case "get_windows_theme": return this.theme();
      case "get_power_plans": return clone(this.plans);
      case "get_config": return clone(this.config);
      case "update_config": {
        const inc = reqObj(a, "config") as Partial<ArbiterConfig>;
        this.setConfig({ ...this.config, ...inc, rules: Array.isArray(inc.rules) ? inc.rules : this.config.rules });
        return clone(this.config);
      }
      case "set_intent_mode": {
        const mode = reqStr(a, "mode");
        if (!INTENTS.includes(mode)) throw `Unknown intent mode '${mode}'.`;
        this.patchConfig({ intentMode: mode });
        return clone(this.config);
      }
      case "set_surface_material": {
        const m = reqStr(a, "material");
        if (!MATERIALS.includes(m)) throw `Unknown surface material '${m}'.`;
        this.patchConfig({ surfaceMaterial: m });
        return clone(this.config);
      }
      case "upsert_rule": {
        const rule = reqObj(a, "rule") as unknown as ProcessRule;
        if (typeof rule.id !== "string" || typeof rule.processPattern !== "string" || rule.processPattern.trim() === "") throw "A rule needs an id and a process pattern.";
        const rules = this.config.rules.slice();
        const i = rules.findIndex((r) => r.id === rule.id);
        if (i >= 0) rules[i] = clone(rule); else rules.push(clone(rule));
        this.patchConfig({ rules });
        return clone(this.config.rules);
      }
      case "delete_rule": {
        const id = reqStr(a, "ruleId");
        this.patchConfig({ rules: this.config.rules.filter((r) => r.id !== id) });
        return clone(this.config.rules);
      }
      case "export_config_json": return JSON.stringify(this.config, null, 2);
      case "import_config_json": {
        let parsed: unknown;
        try { parsed = JSON.parse(reqStr(a, "json")); } catch (e) { throw `Invalid configuration JSON: ${e instanceof Error ? e.message : String(e)}`; }
        if (typeof parsed !== "object" || parsed === null || Array.isArray(parsed)) throw "Invalid configuration JSON: expected an object.";
        const merged = { ...defaultConfig(this.topology.isHybrid), ...(parsed as Partial<ArbiterConfig>) };
        if (!Array.isArray(merged.rules)) merged.rules = [];
        this.setConfig(merged);
        return clone(this.config);
      }
      case "apply_process_action": return this.processAction(reqObj(a, "req"));
      case "set_power_overlay": {
        const o = reqStr(a, "overlay");
        if (!OVERLAYS.includes(o)) throw `Unknown power overlay '${o}'.`;
        const prev = this.overlay; this.overlay = o;
        return this.log({ subsystem: "Energy", action: `Switched to ${o} power mode`, targetName: "System Power", reason: "Requested manually from the Energy view.", apiCall: `PowerSetActiveOverlayScheme(${o.toUpperCase()})`, detail: `Overlay changed from ${prev} to ${o}.` }, () => { this.overlay = prev; });
      }
      case "set_power_scheme": {
        const guid = reqStr(a, "guid").toLowerCase();
        const plan = this.plans.find((p) => p.guid === guid);
        if (!plan) throw `Power plan ${guid} does not exist.`;
        const prev = this.plans.find((p) => p.isActive);
        this.plans.forEach((p) => (p.isActive = p === plan));
        return this.log({ subsystem: "Energy", action: `Activated the ${plan.name} power plan`, targetName: "System Power", reason: "Requested manually from the Energy view.", apiCall: "PowerSetActiveScheme", detail: `Active plan changed from ${prev ? prev.name : "unknown"} to ${plan.name}.` }, () => { this.plans.forEach((p) => (p.isActive = p === prev)); });
      }
      case "set_epp_value": {
        const v = Math.round(clamp(reqNum(a, "value"), 0, 100));
        const onAc = reqBool(a, "onAc");
        const prev = onAc ? this.eppAc : this.eppDc;
        if (onAc) this.eppAc = v; else this.eppDc = v;
        return this.log({ subsystem: "Energy", action: `Set ${onAc ? "plugged-in" : "battery"} energy bias to ${v}`, targetName: "System Power", reason: "Requested manually from the Energy view.", apiCall: `PowerWrite${onAc ? "AC" : "DC"}ValueIndex(GUID_PROCESSOR_PERF_ENERGY_PREFERENCE)`, detail: `Changed from ${prev} to ${v}. Lower favors efficiency, higher favors speed.` }, () => { if (onAc) this.eppAc = prev; else this.eppDc = prev; });
      }
      case "set_keep_awake": {
        const on = reqBool(a, "enabled");
        const prev = this.keepAwake; this.keepAwake = on; this.patchConfig({ keepAwake: on });
        return this.log({ subsystem: "Energy", action: on ? "Keep-Awake turned on" : "Keep-Awake turned off", targetName: "System Power", reason: "Requested manually from the Energy view.", apiCall: "SetThreadExecutionState(ES_CONTINUOUS | ES_SYSTEM_REQUIRED)", detail: on ? "Your PC will not go to sleep while Quasar is running." : "Your PC can sleep normally again." }, () => { this.keepAwake = prev; this.patchConfig({ keepAwake: prev }); });
      }
      case "run_memory_reclaim": return this.reclaim(reqStr(a, "mode"));
      case "get_ledger": {
        const limit = typeof a.limit === "number" && a.limit > 0 ? Math.floor(a.limit) : this.ledger.length;
        return clone(this.ledger.slice(0, limit));
      }
      case "undo_ledger_entry": {
        const id = reqNum(a, "entryId");
        const orig = this.ledger.find((e) => e.id === id);
        if (!orig) throw `Ledger entry ${id} was not found.`;
        const fn = this.undoFns.get(id);
        if (!orig.undoable || !fn) throw `Entry ${id} cannot be undone.`;
        fn(); this.undoFns.delete(id); orig.undoable = false;
        return this.log({ subsystem: "Manual", action: `Undid: ${orig.action}`, targetName: orig.targetName, targetPid: orig.targetPid, reason: `You asked to reverse ledger entry #${id}.`, apiCall: "Restore previous settings", detail: `Settings for ${orig.targetName} are back to what they were before.` });
      }
      case "clear_ledger": this.ledger = []; this.undoFns.clear(); return null;
      case "request_elevation":
        this.privilege = { isElevated: true, seDebug: true, seIncreaseBasePriority: true, seIncWorkingSet: true, seProfileSingleProcess: true };
        return null;
      case "set_autostart": this.autostart = reqBool(a, "enabled"); return this.autostart;
      case "get_autostart": return this.autostart;
      case "get_elevated_autostart": return this.elevatedAutostart;
      case "set_elevated_autostart": {
        if (!this.privilege.isElevated) throw "Administrator privileges are required to configure Elevated Autostart.";
        this.elevatedAutostart = reqBool(a, "enabled");
        return this.elevatedAutostart;
      }
      case "get_tcp_stack": return clone(this.stack);
      case "set_congestion_provider": {
        const p = reqStr(a, "provider").toLowerCase();
        if (!["cubic", "bbr2", "ctcp", "dctcp"].includes(p)) throw `Unsupported congestion provider '${p}'.`;
        const prev = this.stack.congestionProvider; this.stack.congestionProvider = p;
        return this.manual(`Switched congestion control to ${p.toUpperCase()}`, "TCP stack", `Set-NetTCPSetting -CongestionProvider ${p.toUpperCase()}`, `Changed from ${prev.toUpperCase()}. New connections use it.`, () => { this.stack.congestionProvider = prev; });
      }
      case "set_tcp_option": {
        const rawKey = reqStr(a, "key").toLowerCase();
        const keyMap: Record<string, StackKey> = {
          ecn: "ecn",
          autotuning: "autoTuning",
          autotuninglevel: "autoTuning",
          rss: "rss",
          rsc: "rsc",
          pacing: "pacing",
          pacingprofile: "pacing",
          loopbacklargemtuv4: "loopbackLargeMtuV4",
        };
        const key = keyMap[rawKey];
        const value = String(a.value ?? "");
        if (!key || !STACK_KEYS.includes(key)) throw `Unknown TCP option '${rawKey}'.`;
        if (value === "") throw "Missing or invalid argument 'value'";
        const prev = this.stack[key]; this.stack[key] = value;
        return this.manual(`Set TCP ${key} to ${value}`, "TCP stack", "Set-NetTCPSetting", `Changed from ${prev} to ${value}.`, () => { this.stack[key] = prev; });
      }
      case "set_network_throttling": {
        const disabled = reqBool(a, "disabled");
        const prev = this.stack.networkThrottlingIndex;
        this.stack.networkThrottlingIndex = disabled ? 4294967295 : 10;
        return this.manual(disabled ? "Disabled network throttling" : "Restored network throttling", "Multimedia scheduler", "reg add HKLM\\...\\Multimedia\\SystemProfile /v NetworkThrottlingIndex", disabled ? "Windows no longer limits network packets while media plays." : "Windows limits network packets while media plays (default).", () => { this.stack.networkThrottlingIndex = prev; });
      }
      case "flush_dns_cache":
        return this.manual("Flushed the DNS cache", "DNS Client", "DnsFlushResolverCache", "Cleared 184 cached lookups. The next visits will look up addresses fresh.");
      case "reset_tcp_defaults": {
        const prev = clone(this.stack); this.stack = clone(DEFAULT_STACK);
        return this.manual("Reset TCP settings to Windows defaults", "TCP stack", "netsh int tcp reset", "Congestion control is CUBIC and all options are back to default.", () => { this.stack = prev; });
      }
      case "benchmark_dns": return this.dnsBenchmark();
      case "set_dns_doh": {
        const id = reqStr(a, "providerId");
        if (id !== "dhcp" && !DNS_PROVIDERS[id]) throw `Unknown DNS provider '${id}'.`;
        const prevId = this.dnsId; this.setDns(id); const d = DNS_PROVIDERS[id];
        return this.manual(d ? `Switched to ${d.name} DNS over HTTPS` : "Restored DNS from router", this.nic.adapterName, d ? "Set-DnsClientServerAddress; Add-DnsClientDohServerAddress" : "Set-DnsClientServerAddress -ResetServerAddresses", d ? `Lookups are now encrypted. Servers: ${d.ip1}, ${d.ip2}.` : `DNS comes from your router (${ROUTER_DNS}).`, () => this.setDns(prevId));
      }
      case "get_nic_advanced": return clone(this.nic);
      case "set_nic_eee": {
        const on = reqBool(a, "enabled"); const prev = this.nic.eeeEnabled; this.nic.eeeEnabled = on;
        return this.manual(`${on ? "Enabled" : "Disabled"} Energy-Efficient Ethernet`, this.nic.adapterName, "Set-NetAdapterAdvancedProperty -DisplayName 'Energy-Efficient Ethernet'", on ? "The adapter can save power when idle." : "The adapter stays at full power, which removes wake-up delay.", () => { this.nic.eeeEnabled = prev; });
      }
      case "set_nic_interrupt_moderation": {
        const on = reqBool(a, "enabled"); const prev = this.nic.interruptModeration;
        this.nic.interruptModeration = on ? "Adaptive" : "Disabled";
        return this.manual(`${on ? "Enabled" : "Disabled"} interrupt moderation`, this.nic.adapterName, "Set-NetAdapterAdvancedProperty -DisplayName 'Interrupt Moderation'", on ? "Packets are batched, which lowers CPU use." : "Packets are handled immediately, which lowers latency but raises CPU use.", () => { this.nic.interruptModeration = prev; });
      }
      case "set_nic_property": {
        const kw = reqStr(a, "keyword");
        const val = reqStr(a, "value");
        const prop = (this.nic.properties ?? []).find((p) => p.registryKeyword === kw);
        if (!prop) throw `Property '${kw}' is not supported by ${this.nic.adapterName}.`;
        if (!prop.validValues.includes(val)) throw `Invalid value '${val}' for ${prop.displayName}.`;
        const prev = prop.currentValue;
        prop.currentValue = val;
        prop.currentDisplayValue = val;
        return this.manual(`Set ${prop.displayName} to ${val}`, this.nic.adapterName, `Set-NetAdapterAdvancedProperty -RegistryKeyword ${kw}`, `Changed from ${prev} to ${val} and verified readback.`, () => {
          prop.currentValue = prev;
          prop.currentDisplayValue = prev;
        });
      }
      case "get_qos_policies": return clone(this.qos);
      case "add_qos_policy": {
        const name = reqStr(a, "name"); const appName = reqStr(a, "appName"); const dscp = reqNum(a, "dscpValue");
        if (dscp < 0 || dscp > 63 || !Number.isInteger(dscp)) throw "DSCP value must be a whole number from 0 to 63.";
        if (this.qos.some((q) => q.name.toLowerCase() === name.toLowerCase())) throw `A QoS policy named '${name}' already exists.`;
        this.qos.push({ name, appName, dscpValue: dscp });
        return this.manual(`Added QoS policy '${name}'`, appName, "New-NetQosPolicy -AppPathNameMatchCondition -DSCPAction", `Traffic from ${appName} is now labeled DSCP ${dscp}${dscp === 46 ? " (Expedited Forwarding)" : dscp === 34 ? " (AF41)" : ""}.`, () => { this.qos = this.qos.filter((q) => q.name !== name); });
      }
      case "remove_qos_policy": {
        const name = reqStr(a, "name"); const found = this.qos.find((q) => q.name === name);
        if (!found) throw `QoS policy '${name}' was not found.`;
        this.qos = this.qos.filter((q) => q !== found);
        return this.manual(`Removed QoS policy '${name}'`, found.appName, "Remove-NetQosPolicy", `Traffic from ${found.appName} is no longer labeled.`, () => { this.qos.push(found); });
      }
      case "get_storage_health": return this.storageReport();
      case "optimize_volume": {
        const v = this.drive(reqStr(a, "driveLetter"));
        return this.manual(v.isSsd ? `Ran ReTrim on ${v.driveLetter}` : `Defragmented ${v.driveLetter}`, v.driveLetter, v.isSsd ? `defrag ${v.driveLetter} /L` : `defrag ${v.driveLetter} /O`, v.isSsd ? "TRIM sent for all free space. SSDs are never defragmented." : "Files were rearranged on the hard drive for faster reads.");
      }
      case "ensure_trim_enabled": {
        const was = this.trimEnabled; this.trimEnabled = true;
        return this.manual(was ? "Checked TRIM, already on" : "Turned on TRIM", "Storage", "fsutil behavior set DisableDeleteNotify 0", was ? "TRIM was already enabled (DisableDeleteNotify = 0)." : "TRIM is now enabled so your SSD can clean up deleted data.");
      }
      case "set_disable_last_access": {
        const disabled = reqBool(a, "disabled"); const prev = this.disableLastAccess; this.disableLastAccess = disabled ? 3 : 2;
        return this.manual(disabled ? "Stopped last-access timestamps" : "Restored last-access timestamps", "NTFS", `fsutil behavior set DisableLastAccess ${this.disableLastAccess}`, disabled ? "Windows no longer writes to disk every time a file is read." : "Windows manages last-access timestamps again.", () => { this.disableLastAccess = prev; });
      }
      case "set_volume_8dot3": {
        const v = this.drive(reqStr(a, "driveLetter")); const disable = reqBool(a, "disable");
        if (v.driveLetter === "C:") throw "Refusing to change short (8.3) file names on the system volume C:. Older installers may still depend on them.";
        const prev = v.eightDotThreeDisabled; v.eightDotThreeDisabled = disable;
        return this.manual(`${disable ? "Disabled" : "Enabled"} 8.3 file names on ${v.driveLetter}`, v.driveLetter, `fsutil 8dot3name set ${v.driveLetter} ${disable ? 1 : 0}`, disable ? "New files no longer get a legacy short name, which speeds up creating files in big folders." : "New files get a legacy short name again.", () => { v.eightDotThreeDisabled = prev; });
      }
      case "clean_safe_caches": {
        const includeShader = reqBool(a, "includeShader"); const r = this.reclaimable;
        const freed = r.temp + r.winTemp + (includeShader ? r.shader : 0);
        const parts = [`user temp ${r.temp} MB`, `Windows temp ${r.winTemp} MB`];
        if (includeShader) parts.push(`shader cache ${r.shader} MB`);
        r.temp = randInt(8, 40); r.winTemp = randInt(4, 30); if (includeShader) r.shader = 0;
        const c = this.volumes[0]; c.freeGb = r1(c.freeGb + freed / 1024); c.usedPct = Math.round(((c.totalGb - c.freeGb) / c.totalGb) * 100);
        return this.manual("Cleaned safe caches", "Temporary files", "DeleteFileW (temp, WinTemp, D3DSCache)", `Freed ${freed} MB (${parts.join(", ")}). Files in use were skipped.`);
      }
      case "get_graphics_state": {
        const s: SystemGraphicsState = { hagsEnabled: true, vbsHvciEnabled: true, gameModeEnabled: true, appPreferences: clone(this.gpuPrefs) };
        return s;
      }
      case "set_app_gpu_preference": {
        const exePath = reqStr(a, "exePath"); const pref = reqNum(a, "preference");
        if (![0, 1, 2].includes(pref)) throw "GPU preference must be 0 (default), 1 (power saving) or 2 (high performance).";
        const prev = this.gpuPrefs.find((g) => g.exePath.toLowerCase() === exePath.toLowerCase());
        const prevPref = prev ? prev.preference : 0;
        this.gpuPrefs = this.gpuPrefs.filter((g) => g !== prev);
        if (pref !== 0) this.gpuPrefs.push({ exePath, preference: pref });
        const label = pref === 2 ? "High Performance GPU" : pref === 1 ? "Power Saving GPU" : "System Default";
        const file = exePath.split(/[\\/]/).pop() ?? exePath;
        return this.manual(`Set ${file} to ${label}`, file, "HKCU\\Software\\Microsoft\\DirectX\\UserGpuPreferences", `Takes effect the next time ${file} starts.`, () => {
          this.gpuPrefs = this.gpuPrefs.filter((g) => g.exePath !== exePath);
          if (prevPref !== 0) this.gpuPrefs.push({ exePath, preference: prevPref });
        });
      }
      case "get_startup_items": return clone(this.startup);
      case "set_startup_item_enabled": {
        const id = reqStr(a, "id"); const enabled = reqBool(a, "enabled");
        const item = this.startup.find((s) => s.id === id);
        if (!item) throw `Startup item '${id}' was not found.`;
        if (item.isProtected) throw `Refusing to change '${item.name}': it is a protected Windows or security item.`;
        const prev = item.enabled; item.enabled = enabled;
        return this.manual(`${enabled ? "Enabled" : "Disabled"} ${item.name} at startup`, item.name, "StartupApproved\\Run", enabled ? "It will launch the next time you sign in." : "It will no longer launch when you sign in.", () => { item.enabled = prev; });
      }
      case "preview_calibration": return this.blueprint(this.answers(a));
      case "apply_calibration": {
        const ans = this.answers(a); const bp = this.blueprint(ans);
        this.patchConfig({ persona: ans.persona, acousticsBias: ans.acousticsBias, onboardingCompleted: true });
        const entries: LedgerEntry[] = []; let skipped = 0;
        for (const s of bp.steps) {
          if (s.requiresElevation && !this.privilege.isElevated) { skipped++; continue; }
          const e = this.applyStep(s.id, ans, bp);
          if (e) entries.push(e);
        }
        const res: CalibrationApplyResult = { appliedCount: entries.length, skippedElevationCount: skipped, entries, config: clone(this.config) };
        return res;
      }
      case "restore_windows_defaults": return this.restoreDefaults();
      case "quit_app": return null;
      default: throw `Unknown command: ${cmd}`;
    }
  }
}

let instance: PreviewBackend | null = null;
const get = (): PreviewBackend => (instance ??= new PreviewBackend());

export function previewBackend(): {
  invoke(cmd: string, args?: Record<string, unknown>): Promise<unknown>;
  onTelemetry(cb: (s: TelemetrySnapshot) => void): () => void;
  onLedger(cb: (e: LedgerEntry) => void): () => void;
  onTheme(cb: (t: WindowsThemeInfo) => void): () => void;
} {
  const b = get();
  return {
    invoke: (cmd, args) => b.invoke(cmd, args ?? {}),
    onTelemetry: (cb) => b.onTelemetry(cb),
    onLedger: (cb) => b.onLedger(cb),
    onTheme: (cb) => b.onTheme(cb),
  };
}
