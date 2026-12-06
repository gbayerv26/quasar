/**
 * Quasar v3.0.0 shared IPC data contract.
 * Mirrors docs/IPC_CONTRACT.md + docs/V3_IPC_CONTRACT.md (Rust `#[serde(rename_all = "camelCase")]`).
 */

/* ---------- System topology ---------- */
export type CoreKind = "P-Core" | "E-Core" | "Core";

export interface LogicalCoreInfo {
  id: number;
  cpuSetId: number;
  physicalCoreIndex: number;
  smtSibling: boolean;
  efficiencyClass: number;
  coreKind: CoreKind | string;
  cacheDomainId: number;
  numaNode: number;
  parked: boolean;
}

export interface HardwareTopology {
  cpuName: string;
  vendor: "AMD" | "Intel" | "ARM" | "Unknown" | string;
  physicalCores: number;
  logicalProcessors: number;
  isHybrid: boolean;
  cacheDomains: number;
  numaNodes: number;
  l2CacheKb: number;
  l3CacheKb: number;
  totalMemoryMb: number;
  osVersion: string;
  cores: LogicalCoreInfo[];
}

/* ---------- Live telemetry ---------- */
export interface CoreTelemetry {
  id: number;
  usagePct: number;
  dpcPct: number;
  currentMhz: number;
  maxMhz: number;
}

export interface MemoryTelemetry {
  totalMb: number;
  usedMb: number;
  availableMb: number;
  loadPct: number;
  commitUsedMb: number;
  commitLimitMb: number;
  cachedStandbyMb: number;
  modifiedMb: number;
  freeZeroMb: number;
  kernelPagedMb: number;
  kernelNonpagedMb: number;
  standbyByPriorityMb: number[];
  standbyBreakdownAvailable: boolean;
}

export type PowerOverlay = "efficiency" | "balanced" | "performance" | "unknown";

export interface PowerTelemetry {
  onAcPower: boolean;
  batteryPct: number | null;
  batterySaver: boolean;
  activeSchemeGuid: string;
  activeSchemeName: string;
  activeOverlay: PowerOverlay | string;
  eppAc: number | null;
  eppDc: number | null;
  idleSeconds: number;
  keepAwakeActive: boolean;
}

export type PriorityClass = "Idle" | "BelowNormal" | "Normal" | "AboveNormal" | "High" | "Realtime" | "Unknown";
export type IoPriority = "VeryLow" | "Low" | "Normal" | "High" | "Unknown";

export interface ProcessEntry {
  pid: number;
  parentPid: number;
  name: string;
  cpuPct: number;
  workingSetMb: number;
  privateMb: number;
  pageFaultsPerSec: number;
  ioReadKbS: number;
  ioWriteKbS: number;
  threads: number;
  handles: number;
  priority: PriorityClass | string;
  ecoQos: boolean;
  ioPriority: IoPriority | string;
  memoryPriority: number;
  isForeground: boolean;
  isProtected: boolean;
  restrainedByProbalance: boolean;
  cpuCapPct: number | null;
  matchedRuleId: string | null;
}

export type DetectedWorkload = "Interactive" | "HeavyCompute" | "Idle" | "BatterySaving";
export type IntentMode = "adaptive" | "focus" | "throughput" | "quiet";

export interface ProcessNetActivity {
  pid: number;
  name: string;
  established: number;
  listening: number;
  totalSockets: number;
}

export interface NetworkTelemetry {
  activeAdapter: string;
  linkSpeedMbps: number;
  rxKbS: number;
  txKbS: number;
  rxErrors: number;
  txErrors: number;
  totalTcpSockets: number;
  establishedSockets: number;
  pingMs: number | null;
  jitterMs: number | null;
  bufferbloatGrade: string;
  topProcesses: ProcessNetActivity[];
}

export interface TcpStackState {
  congestionProvider: string;
  ecn: string;
  autoTuning: string;
  rss: string;
  rsc: string;
  pacing: string;
  loopbackLargeMtuV4: string;
  networkThrottlingIndex: number | null;
}

/* ---------- v3 storage telemetry types ---------- */
export type MediaType = "NVMe SSD" | "SATA SSD" | "HDD" | "Unknown";

export interface StorageLiveTelemetry {
  readMbS: number;
  writeMbS: number;
  primaryDriveName: string;
  primaryMediaType: MediaType | string;
  primaryTempC: number | null;
  primaryWearPct: number | null;
  trimEnabled: boolean;
}

export interface DriveInfo {
  index: number;
  model: string;
  busType: "NVMe" | "SATA" | "USB" | "RAID" | "Unknown" | string;
  mediaType: MediaType | string;
  isSsd: boolean;
  tempC: number | null;
  tempWarningC: number | null;
  wearPct: number | null;
  sparePct: number | null;
  mediaErrors: number | null;
  writeCacheEnabled: boolean | null;
}

export interface VolumeInfo {
  driveLetter: string;
  totalGb: number;
  freeGb: number;
  usedPct: number;
  isSsd: boolean;
  bypassIoSupported: boolean | null;
  bypassIoBlocker: string | null;
  eightDotThreeDisabled: boolean | null;
}

export interface StorageHealthReport {
  drives: DriveInfo[];
  volumes: VolumeInfo[];
  trimEnabled: boolean;
  disableLastAccess: number | null;
  reclaimableTempMb: number;
  reclaimableShaderMb: number;
  reclaimableWinTempMb: number;
}

export interface GpuLiveTelemetry {
  name: string;
  vendor: "AMD" | "NVIDIA" | "Intel" | "Unknown" | string;
  utilPct: number | null;
  tempC: number | null;
  vramUsedMb: number | null;
  vramTotalMb: number | null;
  powerW: number | null;
  clockMhz: number | null;
}

export interface TelemetrySnapshot {
  network: NetworkTelemetry;
  timestampMs: number;
  totalCpuPct: number;
  totalDpcPct: number;
  totalIoKbS: number;
  processCount: number;
  threadCount: number;
  handleCount: number;
  foregroundPid: number;
  foregroundName: string;
  detectedWorkload: DetectedWorkload | string;
  activeIntentMode: IntentMode | string;
  cores: CoreTelemetry[];
  memory: MemoryTelemetry;
  power: PowerTelemetry;
  processes: ProcessEntry[];
  /* v3 additions */
  storage: StorageLiveTelemetry;
  arbiterCpuPct: number;
  arbiterRamMb: number;
  vitalityScore: number;
  dpcAlert: boolean;
  /* additional fields */
  gpu?: GpuLiveTelemetry;
}

/* ---------- Privilege, theme & power plans ---------- */
export interface PrivilegeStatus {
  isElevated: boolean;
  seDebug: boolean;
  seIncreaseBasePriority: boolean;
  seIncWorkingSet: boolean;
  seProfileSingleProcess: boolean;
}

export interface WindowsThemeInfo {
  isDark: boolean;
  accentHex: string;
}

export interface PowerPlanInfo {
  guid: string;
  name: string;
  isActive: boolean;
}

/* ---------- Process control & rules ---------- */
export interface ProcessActionRequest {
  pid: number;
  priority?: string | null;
  ecoQos?: string | null;
  ioPriority?: string | null;
  memoryPriority?: number | null;
  cpuSetIds?: number[] | null;
  cpuCapPct?: number | null;
  trimWorkingSet?: boolean | null;
}

export type CpuSetPreset = "pCores" | "eCores" | "ccd0" | "ccd1" | "noSmt" | "custom";

export interface ProcessRule {
  id: string;
  processPattern: string;
  enabled: boolean;
  priority: string | null;
  ecoQos: string | null;
  ioPriority: string | null;
  memoryPriority: number | null;
  cpuSetPreset: CpuSetPreset | string | null;
  customCpuSetIds: number[] | null;
  cpuCapPct: number | null;
  excludeProbalance: boolean;
  excludeSmartTrim: boolean;
  notes: string;
}

/* ---------- Configuration & ledger ---------- */
export type ThemePreference = "system" | "dark" | "light";
export type SurfaceMaterial = "liquidGlass" | "mica" | "solid";
export type Persona = "balanced" | "developer" | "creative" | "productivity" | "quiet";

export interface ArbiterConfig {
  intentMode: IntentMode | string;
  sampleIntervalMs: number;
  themePreference: ThemePreference | string;
  accentPreset: string;
  probalanceIoThresholdKbS: number;
  foregroundBoostEnabled: boolean;
  backgroundBrowserEcoEnabled: boolean;
  instanceBalancerEnabled: boolean;
  networkProbeEnabled: boolean;
  probalanceEnabled: boolean;
  probalanceCpuThresholdPct: number;
  probalanceSystemLoadPct: number;
  probalanceApplyEcoQos: boolean;
  probalanceApplyIoLow: boolean;
  smartTrimEnabled: boolean;
  smartTrimPressurePct: number;
  smartTrimMinWorkingSetMb: number;
  smartTrimMaxFaultsPerSec: number;
  energyGovernorEnabled: boolean;
  idleSaverSeconds: number;
  keepAwake: boolean;
  startMinimized: boolean;
  rules: ProcessRule[];
  /* v3 additions */
  onboardingCompleted: boolean;
  proMode: boolean;
  surfaceMaterial: SurfaceMaterial | string;
  persona: Persona | string;
  acousticsBias: number;
  callAwareProbalance: boolean;
}

export type LedgerSubsystem = "ProBalance" | "SmartTrim" | "Energy" | "Rule" | "Manual" | "JobCap";

export interface LedgerEntry {
  id: number;
  timestampMs: number;
  subsystem: LedgerSubsystem | string;
  action: string;
  targetName: string;
  targetPid: number | null;
  reason: string;
  apiCall: string;
  success: boolean;
  detail: string;
  undoable: boolean;
}

/* ---------- v3 network types ---------- */
export interface DnsBenchmarkResult {
  id: "current" | "cloudflare" | "quad9" | "google" | "adguard" | string;
  name: string;
  primaryIp: string;
  secondaryIp: string;
  dohTemplate: string;
  medianMs: number | null;
  jitterMs: number | null;
  lossPct: number;
  recommended: boolean;
}

export interface NicProperty {
  registryKeyword: string;
  displayName: string;
  currentValue: string;
  currentDisplayValue: string;
  validValues: string[];
  explanation: string;
}

export interface NicAdvancedState {
  adapterName: string;
  interfaceIndex?: number | null;
  mediaType?: "Wi-Fi" | "Ethernet" | "Unknown" | string;
  isWifi?: boolean;
  rssEnabled: boolean | null;
  eeeEnabled: boolean | null;
  interruptModeration: string | null;
  activeDnsServers: string[];
  dohEnabled: boolean;
  dohIpv6Enabled?: boolean;
  properties?: NicProperty[];
}

export interface QosPolicyInfo {
  name: string;
  appName: string;
  dscpValue: number;
}

/* ---------- v3 GPU & startup types ---------- */
export interface GpuAppPref {
  exePath: string;
  /** 0 = System Default, 1 = Power Saving (iGPU), 2 = High Performance (dGPU) */
  preference: number;
}

export interface SystemGraphicsState {
  hagsEnabled: boolean | null;
  vbsHvciEnabled: boolean | null;
  gameModeEnabled: boolean | null;
  appPreferences: GpuAppPref[];
}

export interface StartupItem {
  id: string;
  name: string;
  command: string;
  location: "HKCU Run" | "HKLM Run" | string;
  enabled: boolean;
  impact: "High" | "Medium" | "Low" | string;
  isProtected: boolean;
}

/* ---------- v3 calibration ---------- */
export interface CalibrationAnswers {
  persona: Persona | string;
  acousticsBias: number;
  autoDnsDoh: boolean;
  enableBbr2: boolean;
  verifySsdCare: boolean;
  surfaceMaterial: SurfaceMaterial | string;
  accentPreset: string;
}

export interface CalibrationStepPreview {
  id: string;
  title: string;
  description: string;
  category: "CPU" | "Memory" | "Storage" | "Network" | "Power" | "UI" | string;
  requiresElevation: boolean;
}

export interface CalibrationBlueprint {
  recommendedIntentMode: string;
  targetEppAc: number;
  steps: CalibrationStepPreview[];
}

export interface CalibrationApplyResult {
  appliedCount: number;
  skippedElevationCount: number;
  entries: LedgerEntry[];
  config: ArbiterConfig;
}

/* ---------- Command argument helpers & event names ---------- */
export type OverlayName = "efficiency" | "balanced" | "performance";
export type MemoryReclaimMode = "smartTrimCold" | "purgeLowPriorityStandby" | "purgeStandbyEmergency";

export const EVENT_TELEMETRY = "arbiter://telemetry";
export const EVENT_LEDGER = "arbiter://ledger";
export const EVENT_THEME = "arbiter://theme";

/* ---------- UI-only helper types ---------- */
export type ViewId =
  | "deck"
  | "lab"
  | "processes"
  | "memory"
  | "storage"
  | "network"
  | "energy"
  | "startup"
  | "rules"
  | "settings";

export interface TelemetryHistoryPoint {
  timestampSec: number;
  cpu: number;
  dpc: number;
  ram: number;
  diskReadMb: number;
  diskWriteMb: number;
  gpuUtil: number;
  netRxKb: number;
  netTxKb: number;
  pingMs: number;
  eventTag?: string;
}

export type ToastKind = "success" | "error" | "info";
export interface Toast {
  id: number;
  kind: ToastKind;
  message: string;
  detail?: string;
}
