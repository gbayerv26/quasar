/**
 * Reusable Dark Obsidian Liquid Glass UI primitives for Quasar (SolidJS 1.9).
 * All components respect SolidJS reactivity (no prop destructuring, `class=`).
 */
import { createUniqueId, For, Show, splitProps, type JSX } from "solid-js";
import { AlertTriangle, CheckCircle2, Info, ShieldAlert, XCircle } from "lucide-solid";
import { cx } from "../lib/format";

/** Bespoke Quasar Singularity emblem matching the native app icon (tilted gold/cyan ring + polar jets). */
export function QuasarLogo(props: { size?: number; class?: string }): JSX.Element {
  const uid = createUniqueId();
  const sz = () => props.size ?? 20;
  return (
    <svg
      width={sz()}
      height={sz()}
      viewBox="0 0 32 32"
      fill="none"
      aria-hidden="true"
      class={cx("shrink-0", props.class)}
    >
      <defs>
        <linearGradient id={`${uid}-bg`} x1="3" y1="2" x2="29" y2="30" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#1b263b" />
          <stop offset="100%" stop-color="#070b14" />
        </linearGradient>
        <linearGradient id={`${uid}-ring`} x1="5" y1="23" x2="27" y2="9" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#38bdf8" />
          <stop offset="28%" stop-color="#f59e0b" />
          <stop offset="56%" stop-color="#fde68a" />
          <stop offset="82%" stop-color="#fbbf24" />
          <stop offset="100%" stop-color="#38bdf8" />
        </linearGradient>
        <linearGradient id={`${uid}-jet`} x1="16" y1="3" x2="16" y2="29" gradientUnits="userSpaceOnUse">
          <stop offset="0%" stop-color="#7dd3fc" stop-opacity="0.15" />
          <stop offset="35%" stop-color="#e0f2fe" />
          <stop offset="65%" stop-color="#e0f2fe" />
          <stop offset="100%" stop-color="#7dd3fc" stop-opacity="0.15" />
        </linearGradient>
      </defs>
      <rect x="1.5" y="1.5" width="29" height="29" rx="7.5" fill={`url(#${uid}-bg)`} stroke="rgba(186,214,255,0.28)" stroke-width="1" />
      {/* Relativistic polar jets */}
      <path d="M16 3.5L17.4 11.4H14.6L16 3.5Z" fill={`url(#${uid}-jet)`} />
      <path d="M16 28.5L14.6 20.6H17.4L16 28.5Z" fill={`url(#${uid}-jet)`} />
      {/* Back lensed accretion halo */}
      <circle cx="16" cy="16" r="6.2" stroke={`url(#${uid}-ring)`} stroke-width="1.6" stroke-opacity="0.92" />
      {/* Pitch-black Event Horizon */}
      <circle cx="16" cy="16" r="4.9" fill="#04060b" />
      {/* Tilted front accretion ring */}
      <ellipse
        cx="16"
        cy="16"
        rx="11.4"
        ry="3.5"
        transform="rotate(-26 16 16)"
        stroke={`url(#${uid}-ring)`}
        stroke-width="1.9"
        stroke-linecap="round"
      />
      {/* Crisp center Event Horizon core mask over back half of ellipse */}
      <path d="M11.6 15.2A4.6 4.6 0 0 1 19.6 12.8" stroke="#04060b" stroke-width="2.2" stroke-linecap="round" />
    </svg>
  );
}

export type Tone = "neutral" | "accent" | "ok" | "warn" | "danger" | "info";

/** Map a 0..100 load or pressure figure to a semantic tone. */
export function loadTone(pct: number, warnAt = 65, dangerAt = 85): Tone {
  if (pct >= dangerAt) return "danger";
  if (pct >= warnAt) return "warn";
  return "ok";
}

const TONE_PILL: Record<Tone, string> = {
  neutral: "",
  accent: "pill-accent",
  ok: "pill-ok",
  warn: "pill-warn",
  danger: "pill-danger",
  info: "pill-info",
};

const TONE_COLOR: Record<Tone, string> = {
  neutral: "var(--fg-muted)",
  accent: "var(--accent)",
  ok: "var(--ok)",
  warn: "var(--warn)",
  danger: "var(--danger)",
  info: "var(--info)",
};

/* ------------------------------ Card ------------------------------ */
export interface CardProps extends JSX.HTMLAttributes<HTMLDivElement> {
  padding?: "none" | "sm" | "md" | "lg";
  lift?: boolean;
  /** Render as a nesting-safe inner well (no backdrop-filter). */
  well?: boolean;
  children?: JSX.Element;
}

const PAD_MAP = {
  none: "",
  sm: "p-3",
  md: "p-4",
  lg: "p-5",
};

function trackSheen(e: PointerEvent & { currentTarget: HTMLDivElement }) {
  const rect = e.currentTarget.getBoundingClientRect();
  e.currentTarget.style.setProperty("--mx", `${e.clientX - rect.left}px`);
  e.currentTarget.style.setProperty("--my", `${e.clientY - rect.top}px`);
}

export function Card(props: CardProps) {
  const [local, rest] = splitProps(props, ["padding", "lift", "well", "class", "children", "onPointerMove"]);
  const pad = () => PAD_MAP[local.padding ?? "md"];
  return (
    <div
      {...rest}
      class={cx(local.well ? "glass-well" : "glass-card", local.lift && "lift", pad(), local.class)}
      onPointerMove={(e) => {
        if (!local.well) trackSheen(e);
        if (typeof local.onPointerMove === "function") local.onPointerMove(e);
      }}
    >
      {local.children}
    </div>
  );
}

/* ------------------------------ CardHeader ------------------------------ */
export interface CardHeaderProps {
  title: JSX.Element;
  subtitle?: JSX.Element;
  eyebrow?: string;
  icon?: JSX.Element;
  action?: JSX.Element;
  class?: string;
}

export function CardHeader(props: CardHeaderProps) {
  return (
    <div class={cx("flex items-start justify-between gap-3 mb-3", props.class)}>
      <div class="flex items-start gap-2.5 min-w-0">
        <Show when={props.icon}>
          <div class="mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-soft)] text-[var(--accent-text)]">
            {props.icon}
          </div>
        </Show>
        <div class="min-w-0">
          <Show when={props.eyebrow}>
            <div class="eyebrow mb-0.5">{props.eyebrow}</div>
          </Show>
          <h3 class="text-[14px] font-semibold tracking-tight text-[var(--fg)] truncate">{props.title}</h3>
          <Show when={props.subtitle}>
            <p class="text-[12px] text-[var(--fg-muted)] mt-0.5 leading-snug">{props.subtitle}</p>
          </Show>
        </div>
      </div>
      <Show when={props.action}>
        <div class="flex shrink-0 items-center gap-2">{props.action}</div>
      </Show>
    </div>
  );
}

/* ------------------------------ Button ------------------------------ */
export interface ButtonProps extends JSX.ButtonHTMLAttributes<HTMLButtonElement> {
  variant?: "default" | "primary" | "ghost" | "danger";
  size?: "sm" | "md" | "lg";
  loading?: boolean;
  children?: JSX.Element;
}

export function Button(props: ButtonProps) {
  const [local, rest] = splitProps(props, ["variant", "size", "loading", "class", "children", "disabled", "type"]);
  const vClass = () => {
    switch (local.variant) {
      case "primary":
        return "btn-primary";
      case "ghost":
        return "btn-ghost";
      case "danger":
        return "btn-danger";
      default:
        return "";
    }
  };
  const sClass = () => (local.size === "sm" ? "btn-sm" : local.size === "lg" ? "btn-lg" : "");
  return (
    <button
      {...rest}
      type={local.type ?? "button"}
      disabled={local.disabled || local.loading}
      class={cx("btn", vClass(), sClass(), local.class)}
    >
      <Show when={local.loading}>
        <span
          class="inline-block h-3.5 w-3.5 rounded-full border-2 border-current border-t-transparent"
          style={{ animation: "spin-slow 0.7s linear infinite" }}
          aria-hidden="true"
        />
      </Show>
      {local.children}
    </button>
  );
}

/* ------------------------------ IconButton ------------------------------ */
export interface IconButtonProps extends JSX.ButtonHTMLAttributes<HTMLButtonElement> {
  label: string;
  variant?: "default" | "ghost" | "danger" | "primary";
  children?: JSX.Element;
}

export function IconButton(props: IconButtonProps) {
  const [local, rest] = splitProps(props, ["label", "variant", "class", "children", "type", "title"]);
  const vClass = () => {
    switch (local.variant) {
      case "primary":
        return "btn-primary";
      case "danger":
        return "btn-danger";
      case "ghost":
        return "btn-ghost";
      default:
        return "";
    }
  };
  return (
    <button
      {...rest}
      type={local.type ?? "button"}
      aria-label={local.label}
      title={local.title ?? local.label}
      class={cx("btn btn-icon", vClass(), local.class)}
    >
      {local.children}
    </button>
  );
}

/* ------------------------------ Switch ------------------------------ */
export interface SwitchProps {
  checked: boolean;
  onChange: (checked: boolean) => void;
  disabled?: boolean;
  label?: string;
  id?: string;
  class?: string;
}

export function Switch(props: SwitchProps) {
  return (
    <button
      type="button"
      role="switch"
      id={props.id}
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => !props.disabled && props.onChange(!props.checked)}
      class={cx("switch", props.class)}
    />
  );
}

/* ------------------------------ Segmented ------------------------------ */
export interface SegmentedOption<T extends string = string> {
  value: T;
  label: string;
  icon?: JSX.Element;
  disabled?: boolean;
}

export interface SegmentedProps<T extends string = string> {
  value: T;
  options: readonly SegmentedOption<T>[];
  onChange: (value: T) => void;
  ariaLabel?: string;
  class?: string;
}

export function Segmented<T extends string = string>(props: SegmentedProps<T>) {
  return (
    <div class={cx("seg", props.class)} role="radiogroup" aria-label={props.ariaLabel}>
      <For each={props.options}>
        {(opt) => (
          <button
            type="button"
            role="radio"
            aria-checked={props.value === opt.value}
            disabled={opt.disabled}
            onClick={() => props.onChange(opt.value)}
            class="seg-item"
          >
            <Show when={opt.icon}>{opt.icon}</Show>
            <span>{opt.label}</span>
          </button>
        )}
      </For>
    </div>
  );
}

/* ------------------------------ Slider ------------------------------ */
export interface SliderProps {
  value: number;
  min: number;
  max: number;
  step?: number;
  disabled?: boolean;
  onInput?: (value: number) => void;
  onChange: (value: number) => void;
  ariaLabel?: string;
  class?: string;
}

export function Slider(props: SliderProps) {
  const pct = () => {
    const span = props.max - props.min;
    if (span <= 0) return "0%";
    const clamped = Math.min(props.max, Math.max(props.min, props.value));
    return `${((clamped - props.min) / span) * 100}%`;
  };
  return (
    <input
      type="range"
      min={props.min}
      max={props.max}
      step={props.step ?? 1}
      value={props.value}
      disabled={props.disabled}
      aria-label={props.ariaLabel}
      style={{ "--pct": pct() }}
      onInput={(e) => {
        const v = Number(e.currentTarget.value);
        props.onInput?.(v);
      }}
      onChange={(e) => {
        const v = Number(e.currentTarget.value);
        props.onChange(v);
      }}
      class={cx("range", props.class)}
    />
  );
}

/* ------------------------------ Badge ------------------------------ */
export interface BadgeProps {
  tone?: Tone;
  dot?: boolean;
  class?: string;
  children?: JSX.Element;
}

export function Badge(props: BadgeProps) {
  return (
    <span class={cx("pill", TONE_PILL[props.tone ?? "neutral"], props.class)}>
      <Show when={props.dot}>
        <span
          class="inline-block h-1.5 w-1.5 rounded-full"
          style={{ background: TONE_COLOR[props.tone ?? "neutral"] }}
          aria-hidden="true"
        />
      </Show>
      {props.children}
    </span>
  );
}

/* ------------------------------ Chip ------------------------------ */
export interface ChipProps {
  active?: boolean;
  onClick?: () => void;
  class?: string;
  children?: JSX.Element;
}

export function Chip(props: ChipProps) {
  return (
    <button
      type="button"
      aria-pressed={!!props.active}
      onClick={() => props.onClick?.()}
      class={cx("chip", props.class)}
    >
      {props.children}
    </button>
  );
}

/* ------------------------------ Meter ------------------------------ */
export interface MeterProps {
  value: number;
  max?: number;
  tone?: Tone;
  height?: number;
  ariaLabel?: string;
  class?: string;
}

export function Meter(props: MeterProps) {
  const pct = () => {
    const m = props.max ?? 100;
    if (m <= 0) return 0;
    return Math.min(100, Math.max(0, (props.value / m) * 100));
  };
  const resolvedTone = () => props.tone ?? loadTone(pct());
  return (
    <div
      class={cx("meter", props.class)}
      role="progressbar"
      aria-label={props.ariaLabel}
      aria-valuenow={Math.round(pct())}
      aria-valuemin={0}
      aria-valuemax={100}
      style={props.height ? { height: `${props.height}px` } : undefined}
    >
      <i
        style={{
          width: `${pct()}%`,
          background: TONE_COLOR[resolvedTone()],
        }}
      />
    </div>
  );
}

/* ------------------------------ PageHeader ------------------------------ */
export interface PageHeaderProps {
  eyebrow?: string;
  title: JSX.Element;
  subtitle?: JSX.Element;
  actions?: JSX.Element;
  class?: string;
}

export function PageHeader(props: PageHeaderProps) {
  return (
    <header class={cx("flex flex-wrap items-end justify-between gap-4 mb-5", props.class)}>
      <div class="min-w-0">
        <Show when={props.eyebrow}>
          <div class="eyebrow mb-1">{props.eyebrow}</div>
        </Show>
        <h1 class="text-[22px] font-semibold tracking-tight text-[var(--fg)] leading-tight">{props.title}</h1>
        <Show when={props.subtitle}>
          <p class="text-[13px] text-[var(--fg-muted)] mt-1 max-w-2xl">{props.subtitle}</p>
        </Show>
      </div>
      <Show when={props.actions}>
        <div class="flex flex-wrap items-center gap-2 shrink-0">{props.actions}</div>
      </Show>
    </header>
  );
}

/* ------------------------------ Notice ------------------------------ */
export interface NoticeProps {
  tone?: Tone;
  title?: JSX.Element;
  action?: JSX.Element;
  class?: string;
  children?: JSX.Element;
}

const NOTICE_BG: Record<Tone, string> = {
  neutral: "bg-[var(--surface-2)] border-[var(--border)] text-[var(--fg)]",
  accent: "bg-[var(--accent-soft)] border-[rgb(var(--accent-rgb)/0.3)] text-[var(--fg)]",
  ok: "bg-[var(--ok-soft)] border-transparent text-[var(--fg)]",
  warn: "bg-[var(--warn-soft)] border-transparent text-[var(--fg)]",
  danger: "bg-[var(--danger-soft)] border-transparent text-[var(--fg)]",
  info: "bg-[var(--info-soft)] border-transparent text-[var(--fg)]",
};

export function Notice(props: NoticeProps) {
  const t = () => props.tone ?? "info";
  return (
    <div
      role={t() === "danger" || t() === "warn" ? "alert" : "status"}
      class={cx("flex items-start justify-between gap-3 rounded-xl border px-3.5 py-2.5 text-[12.5px]", NOTICE_BG[t()], props.class)}
    >
      <div class="flex items-start gap-2.5 min-w-0">
        <span class="mt-0.5 shrink-0" style={{ color: TONE_COLOR[t()] }}>
          <Show
            when={t() === "ok"}
            fallback={
              <Show
                when={t() === "warn"}
                fallback={
                  <Show when={t() === "danger"} fallback={<Info size={16} />}>
                    <XCircle size={16} />
                  </Show>
                }
              >
                <AlertTriangle size={16} />
              </Show>
            }
          >
            <CheckCircle2 size={16} />
          </Show>
        </span>
        <div class="min-w-0">
          <Show when={props.title}>
            <div class="font-semibold text-[var(--fg)] mb-0.5">{props.title}</div>
          </Show>
          <div class="text-[var(--fg-muted)] leading-snug">{props.children}</div>
        </div>
      </div>
      <Show when={props.action}>
        <div class="shrink-0">{props.action}</div>
      </Show>
    </div>
  );
}

/* ------------------------------ EmptyState ------------------------------ */
export interface EmptyStateProps {
  icon?: JSX.Element;
  title: JSX.Element;
  description?: JSX.Element;
  action?: JSX.Element;
  class?: string;
}

export function EmptyState(props: EmptyStateProps) {
  return (
    <div class={cx("flex flex-col items-center justify-center text-center py-10 px-4", props.class)}>
      <Show when={props.icon}>
        <div class="mb-3 flex h-11 w-11 items-center justify-center rounded-2xl bg-[var(--surface-2)] text-[var(--fg-muted)]">
          {props.icon}
        </div>
      </Show>
      <div class="text-[14px] font-semibold text-[var(--fg)]">{props.title}</div>
      <Show when={props.description}>
        <p class="mt-1 max-w-md text-[12.5px] text-[var(--fg-muted)]">{props.description}</p>
      </Show>
      <Show when={props.action}>
        <div class="mt-4">{props.action}</div>
      </Show>
    </div>
  );
}

/* ------------------------------ SettingRow ------------------------------ */
export interface SettingRowProps {
  label: JSX.Element;
  description?: JSX.Element;
  badge?: JSX.Element;
  control: JSX.Element;
  class?: string;
}

export function SettingRow(props: SettingRowProps) {
  return (
    <div class={cx("flex items-center justify-between gap-4 py-3 border-b border-[var(--border)] last:border-b-0", props.class)}>
      <div class="min-w-0">
        <div class="flex items-center gap-2 text-[13px] font-medium text-[var(--fg)]">
          <span>{props.label}</span>
          <Show when={props.badge}>{props.badge}</Show>
        </div>
        <Show when={props.description}>
          <p class="mt-0.5 text-[12px] text-[var(--fg-muted)] leading-snug">{props.description}</p>
        </Show>
      </div>
      <div class="shrink-0 flex items-center gap-2">{props.control}</div>
    </div>
  );
}

/* ------------------------------ ElevateButton ------------------------------ */
export interface ElevateButtonProps {
  onElevate: () => void | Promise<void>;
  label?: string;
  class?: string;
  title?: string;
}

export function ElevateButton(props: ElevateButtonProps) {
  return (
    <button
      type="button"
      onClick={() => void props.onElevate()}
      title={props.title ?? "Relaunch Quasar with Administrator privileges (UAC)"}
      class={cx("btn-elevate", props.class)}
    >
      <ShieldAlert size={12} class="shrink-0" />
      <span>{props.label ?? "Elevate Now (UAC)"}</span>
    </button>
  );
}
