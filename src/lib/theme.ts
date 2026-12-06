/**
 * Accent presets + WCAG helpers. Every preset ships a hand-calibrated Dark and
 * Light accent; `buildAccentVars` additionally guarantees >= 4.5:1 for accent
 * used as text/icon on the worst-case frosted surface, and for the label on a
 * filled accent button.
 */

export interface Rgb {
  r: number;
  g: number;
  b: number;
}

export type AccentPresetId = "windows" | "cyberCyan" | "cobalt" | "emerald" | "plasmaViolet" | "solarAmber";

export interface AccentPreset {
  id: AccentPresetId;
  label: string;
  /** Accent used in Dark Frost (bright, saturated). */
  dark: string;
  /** Accent used in Light Frost (deeper, for contrast on pale glass). */
  light: string;
}

export const ACCENT_PRESETS: AccentPreset[] = [
  { id: "windows", label: "Windows Accent", dark: "#4CC2FF", light: "#005FB8" },
  { id: "cyberCyan", label: "Cyber Cyan", dark: "#22D3EE", light: "#0E7490" },
  { id: "cobalt", label: "Cobalt", dark: "#6EA8FF", light: "#1D4ED8" },
  { id: "emerald", label: "Emerald", dark: "#34D399", light: "#047857" },
  { id: "plasmaViolet", label: "Plasma Violet", dark: "#B79CFF", light: "#6D28D9" },
  { id: "solarAmber", label: "Solar Amber", dark: "#FBBF24", light: "#B45309" },
];

export const DEFAULT_ACCENT_PRESET: AccentPresetId = "windows";

export function findPreset(id: string): AccentPreset {
  return ACCENT_PRESETS.find((p) => p.id === id) ?? ACCENT_PRESETS[0];
}

/** Resolve the effective base accent hex. "windows" follows the OS accent when available. */
export function resolveAccentHex(presetId: string, isDark: boolean, windowsAccentHex?: string | null): string {
  const p = findPreset(presetId);
  if (p.id === "windows" && windowsAccentHex && /^#[0-9a-fA-F]{6}$/.test(windowsAccentHex)) {
    return windowsAccentHex;
  }
  return isDark ? p.dark : p.light;
}

/* ---------- colour math ---------- */
export function hexToRgb(hex: string): Rgb {
  const h = hex.replace("#", "").trim();
  const full = h.length === 3 ? h.split("").map((c) => c + c).join("") : h.padEnd(6, "0");
  const n = parseInt(full.slice(0, 6), 16);
  return { r: (n >> 16) & 255, g: (n >> 8) & 255, b: n & 255 };
}

const to2 = (v: number) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0");
export const rgbToHex = ({ r, g, b }: Rgb): string => `#${to2(r)}${to2(g)}${to2(b)}`;

function lum({ r, g, b }: Rgb): number {
  const f = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b);
}

export function contrast(a: Rgb, b: Rgb): number {
  const la = lum(a);
  const lb = lum(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

const mix = (a: Rgb, b: Rgb, t: number): Rgb => ({
  r: a.r + (b.r - a.r) * t,
  g: a.g + (b.g - a.g) * t,
  b: a.b + (b.b - a.b) * t,
});

const WHITE: Rgb = { r: 255, g: 255, b: 255 };
const BLACK: Rgb = { r: 0, g: 0, b: 0 };
/** Worst-case effective card surfaces the accent text must read on. */
const DARK_SURFACE: Rgb = hexToRgb("#2b3140");
const LIGHT_SURFACE: Rgb = hexToRgb("#eef1f7");

export interface AccentVars {
  "--accent": string;
  "--accent-rgb": string;
  "--accent-hover": string;
  "--accent-soft": string;
  "--accent-soft-strong": string;
  "--accent-fg": string;
  "--accent-text": string;
  "--accent-glow": string;
}

export function buildAccentVars(accentHex: string, isDark: boolean): AccentVars {
  const base = hexToRgb(accentHex);
  const labelOnFill = contrast(base, WHITE) >= 4.5 ? WHITE : BLACK;
  const surface = isDark ? DARK_SURFACE : LIGHT_SURFACE;
  const toward = isDark ? WHITE : BLACK;
  let text = base;
  for (let t = 0; t <= 1 && contrast(text, surface) < 4.6; t += 0.04) text = mix(base, toward, t);
  const hover = mix(base, labelOnFill === WHITE ? BLACK : WHITE, 0.12);
  const { r, g, b } = base;
  return {
    "--accent": rgbToHex(base),
    "--accent-rgb": `${Math.round(r)} ${Math.round(g)} ${Math.round(b)}`,
    "--accent-hover": rgbToHex(hover),
    "--accent-soft": `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${isDark ? 0.2 : 0.12})`,
    "--accent-soft-strong": `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${isDark ? 0.34 : 0.22})`,
    "--accent-fg": rgbToHex(labelOnFill),
    "--accent-text": rgbToHex(text),
    "--accent-glow": `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${isDark ? 0.45 : 0.3})`,
  };
}

/** Load (0..100) -> accent -> amber -> crimson, for WebGL & canvas. */
export function loadColor(load: number, accent: Rgb): Rgb {
  const t = Math.min(1, Math.max(0, load / 100));
  const amber: Rgb = { r: 255, g: 176, b: 0 };
  const crimson: Rgb = { r: 232, g: 17, b: 35 };
  if (t < 0.55) return mix(accent, amber, t / 0.55);
  return mix(amber, crimson, (t - 0.55) / 0.45);
}

export const rgbCss = ({ r, g, b }: Rgb, a = 1): string =>
  `rgba(${Math.round(r)}, ${Math.round(g)}, ${Math.round(b)}, ${a})`;
