import type { ArbiterConfig, ProcessEntry } from "../types/arbiter";

/** Small formatting helpers shared by all views. */

export const fmtPct = (v: number, digits = 1) => `${v.toFixed(digits)}%`;

export function fmtMb(mb: number, digits = 0): string {
  if (mb >= 1024) return `${(mb / 1024).toFixed(mb >= 10240 ? 1 : 2)} GB`;
  return `${mb.toFixed(digits)} MB`;
}

export function fmtKbS(kb: number): string {
  if (kb >= 1024 * 1024) return `${(kb / 1024 / 1024).toFixed(1)} GB/s`;
  if (kb >= 1024) return `${(kb / 1024).toFixed(1)} MB/s`;
  return `${kb.toFixed(0)} KB/s`;
}

export function fmtMbS(mb: number): string {
  if (mb >= 1024) return `${(mb / 1024).toFixed(2)} GB/s`;
  return `${mb.toFixed(mb >= 100 ? 0 : 1)} MB/s`;
}

export function fmtMhz(mhz: number): string {
  return mhz >= 1000 ? `${(mhz / 1000).toFixed(2)} GHz` : `${mhz} MHz`;
}

export function fmtTime(ms: number): string {
  return new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit", second: "2-digit" });
}

export function fmtAgo(ms: number, now = Date.now()): string {
  const s = Math.max(0, Math.round((now - ms) / 1000));
  if (s < 5) return "just now";
  if (s < 60) return `${s}s ago`;
  if (s < 3600) return `${Math.floor(s / 60)}m ago`;
  return `${Math.floor(s / 3600)}h ago`;
}

export function fmtDuration(seconds: number): string {
  if (seconds < 60) return `${seconds}s`;
  const m = Math.floor(seconds / 60);
  if (m < 60) return `${m}m ${seconds % 60}s`;
  return `${Math.floor(m / 60)}h ${m % 60}m`;
}

export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

export function cx(...parts: Array<string | false | null | undefined>): string {
  return parts.filter(Boolean).join(" ");
}

export const INTENT_LABEL: Record<string, string> = {
  adaptive: "Adaptive Auto",
  focus: "Focus",
  throughput: "Throughput",
  quiet: "Quiet",
};

export const WORKLOAD_LABEL: Record<string, string> = {
  Interactive: "Interactive",
  HeavyCompute: "Heavy Compute",
  Idle: "Idle",
  BatterySaving: "Battery Saving",
};

export const PERSONA_LABEL: Record<string, string> = {
  balanced: "Balanced",
  developer: "Developer",
  creative: "Creative",
  productivity: "Productivity",
  quiet: "Quiet",
};

/** Download a string as a file (used for JSON exports). */
export function downloadText(filename: string, text: string, mime = "application/json") {
  const blob = new Blob([text], { type: mime });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  document.body.appendChild(a);
  a.click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1000);
}

export async function copyText(text: string): Promise<boolean> {
  try {
    await navigator.clipboard.writeText(text);
    return true;
  } catch {
    return false;
  }
}

export function smartTrimGuard(p: ProcessEntry, config: ArbiterConfig | null): string {
  if (p.isProtected || p.pid <= 4) return "Protected";
  if (p.isForeground) return "Foreground";
  if (config?.rules.some((rule) => rule.id === p.matchedRuleId && rule.excludeSmartTrim)) return "Excluded";
  if (p.cpuPct >= 2 || p.pageFaultsPerSec > (config?.smartTrimMaxFaultsPerSec ?? 5)) return "Warm";
  if (p.workingSetMb < (config?.smartTrimMinWorkingSetMb ?? 256)) return "Below min WS";
  return "Cold";
}
