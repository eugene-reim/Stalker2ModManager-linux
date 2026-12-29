import {
  forwardRef,
  useEffect,
  useId,
  useState,
  type ButtonHTMLAttributes,
  type CSSProperties,
  type HTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type TextareaHTMLAttributes,
} from "react";
import { Check, Minus, X } from "lucide-react";
import { locale, t, type MessageKey } from "../i18n";
import {
  SEPARATOR_TINT_OPACITY,
  markerContrastOutline as markerContrastOutlineTint,
  separatorRowBackground as separatorRowBackgroundTint,
  separatorRowForeground as separatorRowForegroundTint,
} from "./separator-tint.mjs";

type Variant = "primary" | "secondary" | "ghost" | "danger";

const variants: Record<Variant, string> = {
  primary: "bg-accent text-accent-ink hover:brightness-110 font-semibold",
  secondary: "bg-raised text-text border border-line-strong hover:bg-hover",
  ghost: "text-muted hover:text-text hover:bg-hover",
  danger: "bg-danger-soft text-danger border border-danger/40 hover:bg-danger/25",
};

export const Button = forwardRef<
  HTMLButtonElement,
  ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; size?: "sm" | "md"; icon?: ReactNode }
>(function Button({ variant = "secondary", size = "md", icon, children, className = "", ...rest }, ref) {
  const sz = size === "sm" ? "h-7 px-2.5 text-xs gap-1.5" : "h-9 px-3.5 text-sm gap-2";
  return (
    <button
      ref={ref}
      className={`inline-flex shrink-0 items-center justify-center rounded-md transition-colors disabled:pointer-events-none disabled:opacity-40 ${sz} ${variants[variant]} ${className}`}
      {...rest}
    >
      {icon}
      {children}
    </button>
  );
});

export const IconButton = forwardRef<
  HTMLButtonElement,
  ButtonHTMLAttributes<HTMLButtonElement> & {
    label: string;
    size?: "sm" | "md";
    tone?: "muted" | "dim" | "current";
  }
>(function IconButton({ label, size = "sm", tone = "muted", children, className = "", ...rest }, ref) {
  const sz = size === "md" ? "h-9 w-9" : "h-7 w-7";
  const toneClass =
    tone === "current"
      ? "text-current hover:bg-black/15 hover:text-current"
      : `${tone === "dim" ? "text-dim" : "text-muted"} hover:bg-hover hover:text-text`;
  return (
    <button
      ref={ref}
      aria-label={label}
      title={label}
      className={`inline-flex ${sz} shrink-0 items-center justify-center rounded-md ${toneClass} transition-colors disabled:opacity-40 ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
});

export function Toggle({
  checked,
  onChange,
  label,
  disabled,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <button
      role="switch"
      aria-checked={checked}
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className={`relative h-5 w-9 shrink-0 rounded-full transition-colors disabled:opacity-40 ${checked ? "bg-accent" : "bg-line-strong"}`}
    >
      <span
        className={`absolute top-0.5 h-4 w-4 rounded-full transition-all ${checked ? "left-[18px] bg-accent-ink" : "left-0.5 bg-muted"}`}
      />
    </button>
  );
}

export function Checkbox({
  checked,
  indeterminate = false,
  onChange,
  label,
  disabled,
  contrastColor,
  "aria-describedby": describedBy,
}: {
  checked: boolean;
  indeterminate?: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
  contrastColor?: string;
  "aria-describedby"?: string;
}) {
  const active = checked || indeterminate;
  const contrastStyle: CSSProperties | undefined = contrastColor
    ? active
      ? {
          borderColor: contrastColor,
          backgroundColor: contrastColor,
          color: readableTextOn(contrastColor),
        }
      : { borderColor: contrastColor, color: "transparent" }
    : undefined;
  return (
    <button
      type="button"
      role="checkbox"
      aria-checked={indeterminate ? "mixed" : checked}
      aria-label={label}
      aria-describedby={describedBy}
      title={label}
      disabled={disabled}
      style={contrastStyle}
      onClick={(e) => {
        e.stopPropagation();
        onChange(!checked);
      }}
      className={`inline-flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-[4px] border transition-colors disabled:opacity-40 ${
        contrastColor
          ? active
            ? "bg-transparent"
            : "bg-transparent text-transparent hover:opacity-80"
          : active
            ? "border-accent/70 bg-accent-soft text-accent"
            : "border-line-strong bg-transparent text-transparent hover:border-accent/60 hover:bg-accent-soft/40"
      }`}
    >
      {indeterminate ? <Minus size={12} strokeWidth={3} /> : <Check size={12} strokeWidth={3} />}
    </button>
  );
}

type Tone = "neutral" | "accent" | "ok" | "danger" | "info";
const tones: Record<Tone, string> = {
  neutral: "bg-raised text-muted border-line-strong",
  accent: "bg-accent-soft text-accent border-accent/30",
  ok: "bg-ok-soft text-ok border-ok/30",
  danger: "bg-danger-soft text-danger border-danger/30",
  info: "bg-info-soft text-info border-info/30",
};
const solidTones: Record<Tone, string> = {
  neutral: "bg-bg text-muted border-line-strong",
  accent: "bg-bg text-accent border-accent/60",
  ok: "bg-bg text-ok border-ok/60",
  danger: "bg-bg text-danger border-danger/60",
  info: "bg-bg text-info border-info/60",
};

export function Badge({
  tone = "neutral",
  contrast = false,
  children,
  title,
}: {
  tone?: Tone;
  contrast?: boolean;
  children: ReactNode;
  title?: string;
}) {
  return (
    <span
      title={title}
      className={`inline-flex h-5 items-center gap-1 rounded border px-1.5 font-mono text-[10.5px] uppercase tracking-wide ${
        contrast ? solidTones[tone] : tones[tone]
      }`}
    >
      {children}
    </span>
  );
}

export function Input({
  size = "md",
  leadingIcon,
  className = "",
  ...rest
}: Omit<InputHTMLAttributes<HTMLInputElement>, "size"> & { size?: "sm" | "md"; leadingIcon?: ReactNode }) {
  const sizes = {
    sm: { base: "h-7 px-2 text-xs", withIcon: "h-7 pl-7 pr-2 text-xs", icon: "left-2" },
    md: { base: "h-9 px-3 text-sm", withIcon: "h-9 pl-9 pr-3 text-sm", icon: "left-3" },
  } as const;
  const current = sizes[size];
  const baseClass = "w-full rounded-md border border-line-strong bg-bg text-text placeholder:text-dim focus:border-accent focus:outline-none";
  if (!leadingIcon) {
    return <input className={`${current.base} ${baseClass} ${className}`} {...rest} />;
  }
  return (
    <div className={`relative ${className}`}>
      <span
        className={`pointer-events-none absolute ${current.icon} top-1/2 -translate-y-1/2 text-dim [&_svg]:h-3.5 [&_svg]:w-3.5`}
      >
        {leadingIcon}
      </span>
      <input className={`${current.withIcon} ${baseClass}`} {...rest} />
    </div>
  );
}

export function Textarea({
  size = "md",
  className = "",
  ...rest
}: TextareaHTMLAttributes<HTMLTextAreaElement> & { size?: "sm" | "md" }) {
  const sz =
    size === "sm"
      ? "rounded-md border border-line-strong bg-bg px-2 py-1.5 text-xs"
      : "rounded-md border border-line-strong bg-bg px-3 py-2 text-sm";
  return (
    <textarea
      className={`w-full ${sz} text-text placeholder:text-dim focus:border-accent focus:outline-none ${className}`}
      {...rest}
    />
  );
}

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <label className="block">
      <span className="mb-1.5 block text-sm font-medium text-text">{label}</span>
      {children}
      {hint && <span className="mt-1.5 block text-xs leading-relaxed text-muted">{hint}</span>}
    </label>
  );
}

export function SectionTitle({
  children,
  secondary,
  right,
  as: Heading = "h2",
  truncate = false,
  className = "",
}: {
  children: ReactNode;
  secondary?: ReactNode;
  right?: ReactNode;
  as?: "h2" | "h3";
  truncate?: boolean;
  className?: string;
}) {
  return (
    <div className={`mb-3 flex items-center justify-between gap-3 ${className}`}>
      <Heading className={`label-caps text-[15px] text-muted ${truncate ? "min-w-0 truncate" : ""}`}>
        {children}
        {secondary && (
          <span className="ml-2 font-sans text-xs font-normal normal-case tracking-normal text-dim">{secondary}</span>
        )}
      </Heading>
      {right}
    </div>
  );
}

export function SubsectionTitle({
  children,
  right,
  className = "",
}: {
  children: ReactNode;
  right?: ReactNode;
  className?: string;
}) {
  return (
    <div className={`mb-2 flex items-center justify-between gap-3 ${className}`}>
      <h3 className="label-caps text-xs text-dim">{children}</h3>
      {right}
    </div>
  );
}

export function PageHeader({
  title,
  description,
  actions,
  leading,
}: {
  title: ReactNode;
  description?: ReactNode;
  actions?: ReactNode;
  leading?: ReactNode;
}) {
  return (
    <header className="mb-5 flex items-start justify-between gap-4">
      {leading}
      <div className="min-w-0 flex-1">
        <h1 className="font-display text-3xl font-semibold tracking-wide text-text">{title}</h1>
        {description && <p className="mt-1 text-sm text-muted">{description}</p>}
      </div>
      {actions && <div className="flex shrink-0 items-center gap-2">{actions}</div>}
    </header>
  );
}

export function Panel({
  children,
  className = "",
  as: Tag = "div",
  surface = "panel",
  selected = false,
  ...rest
}: HTMLAttributes<HTMLElement> & {
  children: ReactNode;
  className?: string;
  as?: "div" | "fieldset";
  surface?: "panel" | "inset" | "canvas" | "raised";
  selected?: boolean;
}) {
  const surfaceClass =
    surface === "inset" ? "bg-bg/40" : surface === "canvas" ? "bg-bg" : surface === "raised" ? "bg-raised" : "bg-panel";
  return (
    <Tag
      className={`rounded-lg border ${selected ? "border-accent" : "border-line"} ${surfaceClass} p-4 ${className}`}
      {...rest}
    >
      {children}
    </Tag>
  );
}

export function CardButton({
  surface = "panel",
  selected = false,
  className = "",
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { surface?: "panel" | "raised"; selected?: boolean }) {
  const surfaceClass = surface === "raised" ? "bg-raised" : "bg-panel";
  return (
    <button
      type="button"
      className={`rounded-lg border ${
        selected ? "border-accent" : "border-line-strong"
      } ${surfaceClass} px-4 py-3.5 text-left transition-colors hover:bg-raised disabled:opacity-40 ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}

export function TextButton({
  size = "md",
  tone = "accent",
  underline = true,
  className = "",
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & {
  size?: "sm" | "md";
  tone?: "accent" | "ok" | "danger" | "muted" | "dim";
  underline?: boolean;
}) {
  const toneClass =
    tone === "danger"
      ? "text-danger"
      : tone === "ok"
        ? "text-ok"
        : tone === "muted"
          ? "text-muted hover:text-text"
          : tone === "dim"
            ? "text-dim hover:text-muted"
            : "text-accent";
  return (
    <button
      type="button"
      className={`${toneClass} ${underline ? "hover:underline" : ""} disabled:opacity-40 disabled:no-underline ${
        size === "sm" ? "text-xs" : "text-sm"
      } ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}

export function Tabs({
  tabs,
  value,
  onChange,
  ariaLabel,
}: {
  tabs: { key: string; label: ReactNode }[];
  value: string;
  onChange: (key: string) => void;
  ariaLabel?: string;
}) {
  return (
    <div role="tablist" aria-label={ariaLabel} className="flex items-center gap-1 border-b border-line">
      {tabs.map((tab) => (
        <button
          key={tab.key}
          type="button"
          role="tab"
          aria-selected={value === tab.key}
          onClick={() => onChange(tab.key)}
          className={`border-b-2 px-2.5 pb-2.5 pt-1 text-sm transition-colors ${
            value === tab.key ? "border-accent text-text" : "border-transparent text-muted hover:text-text"
          }`}
        >
          {tab.label}
        </button>
      ))}
    </div>
  );
}

export function PillFilter({
  active = false,
  className = "",
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { active?: boolean }) {
  return (
    <button
      type="button"
      className={`inline-flex h-7 items-center rounded-full px-3 text-xs transition-colors ${
        active ? "bg-accent text-accent-ink font-semibold" : "text-muted hover:bg-hover hover:text-text"
      } ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
}

export function NavItem({
  active = false,
  icon,
  trailing,
  className = "",
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { active?: boolean; icon?: ReactNode; trailing?: ReactNode }) {
  return (
    <button
      type="button"
      aria-current={active ? "page" : undefined}
      className={`relative flex h-10 w-full items-center gap-2.5 px-3 text-sm rounded-md text-left transition-colors ${
        active ? "bg-raised text-text" : "text-muted hover:bg-hover/60 hover:text-text"
      } ${className}`}
      {...rest}
    >
      {active && <span className="absolute -left-3 top-2 bottom-2 w-[3px] rounded-r bg-accent" />}
      {icon && <span className={active ? "text-accent" : undefined}>{icon}</span>}
      <span className="flex-1">{children}</span>
      {trailing}
    </button>
  );
}

export function Radio({
  checked,
  onChange,
  onClick,
  disabled,
  label,
  name,
  value,
  "aria-describedby": describedBy,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  onClick?: () => void;
  disabled?: boolean;
  // String-only accessible name rendered through aria-label; use aria-describedby for rich descriptions.
  label?: string;
  name?: string;
  value?: string;
  "aria-describedby"?: string;
}) {
  return (
    <input
      type="radio"
      name={name}
      value={value}
      checked={checked}
      disabled={disabled}
      onChange={(e) => onChange(e.target.checked)}
      onClick={onClick}
      aria-label={label}
      aria-describedby={describedBy}
      className={`mt-0.5 inline-flex h-[18px] w-[18px] shrink-0 cursor-pointer appearance-none rounded-full border transition-colors disabled:cursor-default disabled:opacity-40 ${
        checked
          ? "border-accent/70 bg-accent-soft text-accent bg-[radial-gradient(circle,var(--color-accent)_0,var(--color-accent)_35%,transparent_36%)]"
          : "border-line-strong bg-transparent hover:border-accent/60 hover:bg-accent-soft/40"
      }`}
    />
  );
}

export function Overlay({
  z = 50,
  className = "",
  children,
  ...rest
}: HTMLAttributes<HTMLDivElement> & { z?: 40 | 50 }) {
  const zClass = z === 40 ? "z-40" : "z-50";
  return (
    <div className={`fixed inset-0 flex items-center justify-center bg-black/60 ${zClass} ${className}`} {...rest}>
      {children}
    </div>
  );
}

export function Modal({
  title,
  onClose,
  children,
  footer,
  width = "max-w-2xl",
  role = "dialog",
  describedBy,
}: {
  title: ReactNode;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  width?: string;
  role?: "dialog" | "alertdialog";
  describedBy?: string;
}) {
  const titleId = useId();
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <Overlay z={40} className="p-6" onMouseDown={onClose}>
      <div
        role={role}
        aria-modal="true"
        aria-labelledby={titleId}
        aria-describedby={describedBy}
        className={`flex max-h-full w-full ${width} flex-col overflow-hidden rounded-xl border border-line-strong bg-panel shadow-2xl`}
        onMouseDown={(e) => e.stopPropagation()}
      >
        <div className="flex items-center justify-between border-b border-line px-5 py-3.5">
          <h2 id={titleId} className="font-display text-xl font-semibold tracking-wide">{title}</h2>
          <IconButton label={t("common.action.close")} onClick={onClose}>
            <X size={18} />
          </IconButton>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
        {footer && <div className="flex justify-end gap-2 border-t border-line px-5 py-3">{footer}</div>}
      </div>
    </Overlay>
  );
}

const COLOR_PRESETS = [
  "#c0392b",
  "#d35400",
  "#e67e22",
  "#f1c40f",
  "#27ae60",
  "#16a085",
  "#2980b9",
  "#2c3e50",
  "#7f8c8d",
  "#8e44ad",
  "#c2185b",
  "#5d4037",
];

// Mirrors the --color-bg, --color-panel and --color-text tokens in
// src/styles.css. ui-standards.test.mjs keeps these in sync with the theme.
const THEME_COLORS = {
  bg: "#121311",
  panel: "#191a16",
  text: "#e9e5d8",
} as const;

export function normalizeHexColor(value: string): string | null {
  const raw = value.trim();
  if (!raw) return null;
  const withHash = raw.startsWith("#") ? raw : `#${raw}`;
  if (!/^#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(withHash)) return null;
  return withHash.toLowerCase();
}

function hexToRgb(hex: string): [number, number, number] {
  return [
    parseInt(hex.slice(1, 3), 16),
    parseInt(hex.slice(3, 5), 16),
    parseInt(hex.slice(5, 7), 16),
  ];
}

function srgbToLinear(channel: number): number {
  const value = channel / 255;
  return value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
}

function relativeLuminance([red, green, blue]: [number, number, number]): number {
  return 0.2126 * srgbToLinear(red) + 0.7152 * srgbToLinear(green) + 0.0722 * srgbToLinear(blue);
}

function contrastRatio(first: number, second: number): number {
  const lighter = Math.max(first, second);
  const darker = Math.min(first, second);
  return (lighter + 0.05) / (darker + 0.05);
}

export function readableTextOn(color: string | null | undefined): string {
  const hex = color ? normalizeHexColor(color) : null;
  if (!hex) return "var(--color-text)";
  const [red, green, blue] = hexToRgb(hex);
  const alpha = hex.length === 9 ? parseInt(hex.slice(7, 9), 16) / 255 : 1;
  const panel = hexToRgb(THEME_COLORS.panel);
  const blended: [number, number, number] = [
    red * alpha + panel[0] * (1 - alpha),
    green * alpha + panel[1] * (1 - alpha),
    blue * alpha + panel[2] * (1 - alpha),
  ];
  const background = relativeLuminance(blended);
  const dark = relativeLuminance(hexToRgb(THEME_COLORS.bg));
  const light = relativeLuminance(hexToRgb(THEME_COLORS.text));
  return contrastRatio(light, background) >= contrastRatio(dark, background)
    ? THEME_COLORS.text
    : THEME_COLORS.bg;
}

/** Soft separator surface: chosen color mixed over the panel at 42%. */
export function separatorRowBackground(
  color: string | null | undefined,
  panel = THEME_COLORS.panel,
  opacity = SEPARATOR_TINT_OPACITY,
): string | null {
  return separatorRowBackgroundTint(color, panel, opacity);
}

/** Readable foreground for a soft-tinted separator surface. */
export function separatorRowForeground(
  color: string | null | undefined,
  panel = THEME_COLORS.panel,
  opacity = SEPARATOR_TINT_OPACITY,
): string {
  return separatorRowForegroundTint(color, panel, opacity);
}

/** Keeps the real marker fill while adding a readable ring for dark fills. */
export function markerContrastOutline(
  color: string | null | undefined,
  track = THEME_COLORS.bg,
  minContrast = 3,
): string | null {
  return markerContrastOutlineTint(color, track, minContrast);
}

export function ColorModal({
  title,
  initialColor,
  onCancel,
  onReset,
  onApply,
}: {
  title: string;
  initialColor: string | null;
  onCancel: () => void;
  onReset: () => void;
  onApply: (color: string) => void;
}) {
  const [text, setText] = useState(initialColor ?? "");
  const normalized = normalizeHexColor(text);
  const initial = initialColor ? normalizeHexColor(initialColor) : null;
  const selected = normalized ?? initial;
  const pickerValue = (normalized ?? initial ?? "#e0a526").slice(0, 7);
  const invalid = text.trim().length > 0 && normalized === null;
  const previewBackground = selected ? (separatorRowBackground(selected) ?? "var(--color-raised)") : "var(--color-raised)";
  const previewForeground = selected ? separatorRowForeground(selected) : readableTextOn(null);
  return (
    <Modal
      title={title}
      onClose={onCancel}
      width="max-w-md"
      footer={
        <>
          <Button variant="ghost" className="mr-auto" onClick={onReset}>
            {t("common.action.reset")}
          </Button>
          <Button variant="ghost" onClick={onCancel}>
            {t("common.action.cancel")}
          </Button>
          <Button
            variant="primary"
            disabled={!normalized}
            onClick={() => {
              if (normalized) onApply(normalized);
            }}
          >
            {t("common.action.ok")}
          </Button>
        </>
      }
    >
      <div className="space-y-4">
        <div>
          <div className="mb-1.5 text-xs font-medium text-muted">{t("color.presets")}</div>
          <div role="group" aria-label={t("color.presets")} className="flex flex-wrap gap-2">
            {COLOR_PRESETS.map((color) => (
              <button
                key={color}
                type="button"
                aria-label={t("color.swatch", { color })}
                title={color}
                aria-pressed={selected?.toLowerCase() === color}
                onClick={() => setText(color)}
                className={`h-7 w-7 rounded-md border transition-transform hover:scale-105 ${
                  selected?.toLowerCase() === color ? "border-text ring-2 ring-accent" : "border-line-strong"
                }`}
                style={{ backgroundColor: color }}
              />
            ))}
          </div>
        </div>
        <div className="flex flex-wrap items-start gap-3">
          <label className="block">
            <span className="mb-1.5 block text-xs font-medium text-muted">{t("color.custom")}</span>
            <input
              type="color"
              aria-label={t("color.custom")}
              value={pickerValue}
              onChange={(e) => setText(e.target.value)}
              className="h-9 w-14 cursor-pointer rounded-md border border-line-strong bg-bg p-1"
            />
          </label>
          <div className="min-w-0 flex-1">
            <Field label={t("color.hex")} hint={invalid ? t("color.invalid") : undefined}>
              <Input
                value={text}
                onChange={(e) => setText(e.target.value)}
                placeholder={t("color.hexPlaceholder")}
                aria-label={t("color.hex")}
                aria-invalid={invalid}
                className="font-mono"
              />
            </Field>
          </div>
        </div>
        <div>
          <div className="mb-1.5 text-xs font-medium text-muted">{t("color.preview")}</div>
          <div
            className="flex h-10 items-center gap-2 rounded-md border border-line-strong px-3 text-sm"
            style={{ backgroundColor: previewBackground, color: previewForeground }}
          >
            <span className="font-medium">{t("color.preview")}</span>
            <span className="ml-auto font-mono text-xs">{selected ?? "-"}</span>
          </div>
        </div>
      </div>
    </Modal>
  );
}

export function Progress({ value }: { value: number | null }) {
  const percent = value === null ? null : Math.max(2, Math.min(100, value * 100));
  return (
    <div
      className="h-1.5 w-full overflow-hidden rounded-full bg-line"
      role="progressbar"
      aria-valuemin={0}
      aria-valuemax={100}
      aria-valuenow={percent === null ? undefined : Math.round(percent)}
    >
      <div
        className={`h-full rounded-full bg-accent ${value === null ? "w-1/3 pulse-dot" : ""}`}
        style={percent === null ? undefined : { width: `${percent}%` }}
      />
    </div>
  );
}

export function Empty({ icon, title, children }: { icon: ReactNode; title: string; children?: ReactNode }) {
  return (
    <div className="flex flex-col items-center justify-center px-6 py-16 text-center">
      <div className="mb-4 text-dim">{icon}</div>
      <h3 className="font-display text-xl font-semibold tracking-wide text-text">{title}</h3>
      {children && <div className="mt-2 max-w-md text-sm leading-relaxed text-muted">{children}</div>}
    </div>
  );
}

export function formatBytes(n: number) {
  if (n < 1024) return `${n} B`;
  const units = ["KB", "MB", "GB"];
  let v = n / 1024;
  let i = 0;
  while (v >= 1024 && i < units.length - 1) {
    v /= 1024;
    i++;
  }
  return `${v.toFixed(v < 10 ? 1 : 0)} ${units[i]}`;
}

export function formatDate(secs: number) {
  if (!secs) return "–";
  return new Date(secs * 1000).toLocaleString(locale(), { dateStyle: "medium", timeStyle: "short" });
}

export function profileName(_id?: string, name?: string) {
  return name ?? "";
}

export const platformLabel: Record<string, MessageKey> = {
  steam: "platforms.steam",
  gamePass: "platforms.gamePass",
  gog: "platforms.gog",
  epic: "platforms.epic",
  unknown: "platforms.unknown",
};

/** Labels are translation keys – render them through t(). */
export const kindLabel: Record<string, { label: MessageKey; title: MessageKey }> = {
  pak: { label: "kinds.pak.label", title: "kinds.pak.title" },
  zoneKit: { label: "kinds.zoneKit.label", title: "kinds.zoneKit.title" },
  ue4ss: { label: "kinds.ue4ss.label", title: "kinds.ue4ss.title" },
  binary: { label: "kinds.binary.label", title: "kinds.binary.title" },
  asi: { label: "kinds.asi.label", title: "kinds.asi.title" },
  gameFile: { label: "kinds.gameFile.label", title: "kinds.gameFile.title" },
};
