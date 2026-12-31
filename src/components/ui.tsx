import {
  createContext,
  forwardRef,
  useContext,
  useEffect,
  useId,
  useRef,
  useState,
  type ButtonHTMLAttributes,
  type CSSProperties,
  type HTMLAttributes,
  type InputHTMLAttributes,
  type ReactNode,
  type TextareaHTMLAttributes,
} from "react";
import { Check, ChevronDown, Grid2x2, Minus, X } from "lucide-react";
import { locale, t, type MessageKey } from "../i18n";
import {
  SEPARATOR_COLOR_PRESETS as COLOR_PRESETS,
  SEPARATOR_THEME_COLORS as THEME_COLORS,
  SEPARATOR_TINT_OPACITY,
  markerContrastOutline as markerContrastOutlineTint,
  readableTextOn as readableTextOnTint,
  separatorRowBackground as separatorRowBackgroundTint,
  separatorRowForeground as separatorRowForegroundTint,
} from "./separator-tint.mjs";
import { isTopModal, registerModal } from "./modal-stack.mjs";

type Variant = "primary" | "secondary" | "ghost" | "danger";

// Bordered controls derive their rest border from the surrounding surface:
// border-strong on control/surface, border-control on elevated/overlay. Modal
// bodies and footers provide the overlay context. Hover utilities are guarded
// with enabled:; disabled controls apply the disabled text token where they
// render text or glyphs and otherwise rely on reduced opacity.
export type SurfaceOn = "surface" | "elevated" | "overlay";

const SurfaceContext = createContext<SurfaceOn>("surface");

export function useSurfaceOn(on?: SurfaceOn): SurfaceOn {
  const contextOn = useContext(SurfaceContext);
  return on ?? contextOn;
}

export function controlBorderClass(on: SurfaceOn): string {
  return on === "surface" ? "border-border-strong" : "border-border-control";
}

function fieldHoverClass(on: SurfaceOn): string {
  return on === "surface" ? "enabled:hover:border-border-control" : "enabled:hover:bg-elevated";
}

function variantClasses(variant: Variant, on: SurfaceOn): string {
  switch (variant) {
    case "primary":
      return "border-transparent bg-accent text-accent-ink enabled:hover:bg-accent-hover";
    case "secondary":
      return `${controlBorderClass(on)} bg-control text-text-primary enabled:hover:border-border-control enabled:hover:bg-elevated`;
    case "ghost":
      return "border-transparent text-text-secondary enabled:hover:bg-overlay-hover enabled:hover:text-text-primary";
    case "danger":
      return "border-transparent bg-danger text-canvas enabled:hover:brightness-110";
  }
}

// Keyboard-only focus rings from docs/design-system.md. The global :focus-visible
// outline lives in @layer base, so these utilities override it without using bare :focus.
const focusRingOffset =
  "focus-visible:border-border-accent focus-visible:[outline:var(--focus-ring-width)_solid_var(--color-focus-ring)] focus-visible:[outline-offset:var(--space-2)]";
const focusRingFlush =
  "focus-visible:border-border-accent focus-visible:[outline:none] focus-visible:shadow-[0_0_0_var(--focus-ring-width)_var(--color-focus-ring)]";

export const Button = forwardRef<
  HTMLButtonElement,
  ButtonHTMLAttributes<HTMLButtonElement> & { variant?: Variant; size?: "sm" | "md"; icon?: ReactNode; on?: SurfaceOn }
>(function Button({ variant = "secondary", size = "md", icon, on, children, className = "", ...rest }, ref) {
  const surfaceOn = useSurfaceOn(on);
  const sz =
    size === "sm"
      ? "h-[var(--height-control-sm)] px-2.5 gap-1.5 type-ui-control-sm"
      : "h-[var(--height-control-md)] px-3.5 gap-2 type-ui-control-md";
  return (
    <button
      ref={ref}
      className={`inline-flex shrink-0 items-center justify-center rounded-md border transition-colors disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled ${sz} ${variantClasses(variant, surfaceOn)} ${focusRingOffset} ${className}`}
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
  const sz =
    size === "md"
      ? "h-[var(--height-control-md)] w-[var(--height-control-md)]"
      : "h-[var(--height-control-sm)] w-[var(--height-control-sm)]";
  const toneClass =
    tone === "current"
      ? "border-transparent text-current enabled:hover:bg-canvas/15 enabled:hover:text-current"
      : `${tone === "dim" ? "border-transparent text-text-tertiary" : "border-transparent text-text-secondary"} enabled:hover:bg-overlay-hover enabled:hover:text-text-primary`;
  return (
    <button
      ref={ref}
      aria-label={label}
      title={label}
      className={`inline-flex ${sz} shrink-0 items-center justify-center rounded-md border ${toneClass} transition-colors disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled ${focusRingOffset} ${className}`}
      {...rest}
    >
      {children}
    </button>
  );
});

export function LaunchTargetIcon({ src, className = "" }: { src?: string | null; className?: string }) {
  return (
    <span className={`flex h-5 w-5 shrink-0 items-center justify-center overflow-hidden rounded-sm ${className}`}>
      {src ? (
        <img src={src} alt="" draggable={false} className="h-full w-full object-contain" />
      ) : (
        <Grid2x2 size={16} className="text-text-secondary" aria-hidden />
      )}
    </span>
  );
}

export const LaunchTargetTrigger = forwardRef<
  HTMLButtonElement,
  Omit<ButtonHTMLAttributes<HTMLButtonElement>, "children"> & {
    icon?: ReactNode;
    value: ReactNode;
    open?: boolean;
    on?: SurfaceOn;
  }
>(function LaunchTargetTrigger({ icon, value, open, on, className = "", type = "button", ...rest }, ref) {
  const surfaceOn = useSurfaceOn(on);
  const expanded = open ?? rest["aria-expanded"] === true;
  return (
    <button
      ref={ref}
      type={type}
      {...rest}
      className={`dropdown-trigger inline-flex h-[var(--height-control-md)] max-w-full items-center gap-2 rounded-md border bg-control px-2.5 text-left type-ui-control-md text-text-primary transition-colors disabled:pointer-events-none disabled:text-text-disabled disabled:opacity-50 ${
        expanded
          ? "border-border-accent shadow-[inset_0_0_0_var(--border-width)_var(--color-border-accent)]"
          : `${controlBorderClass(surfaceOn)} enabled:hover:border-border-control enabled:hover:bg-elevated`
      } ${className}`}
    >
      {icon && (
        <span className="flex h-5 w-5 shrink-0 items-center justify-center overflow-hidden rounded-sm [&_img]:h-full [&_img]:w-full [&_img]:object-contain">
          {icon}
        </span>
      )}
      <span className="min-w-0 flex-1 truncate">{value}</span>
      <ChevronDown
        size={14}
        className={`shrink-0 text-text-secondary transition-transform ${expanded ? "rotate-180" : ""}`}
      />
    </button>
  );
});

export function Toggle({
  checked,
  onChange,
  label,
  disabled,
  on,
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  on?: SurfaceOn;
}) {
  const surfaceOn = useSurfaceOn(on);
  const uncheckedClass =
    surfaceOn === "surface"
      ? "bg-control shadow-[inset_0_0_0_var(--border-width)_var(--color-border-strong)]"
      : "bg-control shadow-[inset_0_0_0_var(--border-width)_var(--color-border-control)]";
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
      className={`relative h-5 w-9 shrink-0 rounded-full border border-transparent transition-colors disabled:opacity-40 ${focusRingOffset} ${checked ? "bg-accent" : uncheckedClass}`}
    >
      {/* 36x20 outer box with 1px border leaves a 34x18 padding box; the 16px
          thumb sits 1px from the padding edge (2px visual) unchecked and at
          17px checked so it keeps a 2px gap on the right edge. */}
      <span
        className={`absolute top-1/2 h-4 w-4 -translate-y-1/2 rounded-full transition-all ${checked ? "left-[17px] bg-accent-ink" : "left-[1px] bg-text-secondary"}`}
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
  on,
  "aria-describedby": describedBy,
}: {
  checked: boolean;
  indeterminate?: boolean;
  onChange: (next: boolean) => void;
  label: string;
  disabled?: boolean;
  contrastColor?: string;
  on?: SurfaceOn;
  "aria-describedby"?: string;
}) {
  const surfaceOn = useSurfaceOn(on);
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
      className={`inline-flex h-[18px] w-[18px] shrink-0 items-center justify-center rounded-sm border transition-colors disabled:opacity-40 ${focusRingOffset} ${
        contrastColor
          ? active
            ? "bg-transparent"
            : "bg-transparent text-transparent enabled:hover:opacity-80"
          : active
            ? "border-border-accent bg-accent-soft text-text-primary disabled:text-text-disabled"
            : `${controlBorderClass(surfaceOn)} bg-transparent text-transparent enabled:hover:border-border-control enabled:hover:bg-overlay-hover`
      }`}
    >
      {indeterminate ? <Minus size={12} strokeWidth={3} /> : <Check size={12} strokeWidth={3} />}
    </button>
  );
}

type Tone = "neutral" | "accent" | "ok" | "danger" | "info";
const tones: Record<Tone, string> = {
  neutral: "border-border-strong bg-elevated text-text-secondary",
  accent: "border-accent/30 bg-accent-soft text-accent",
  ok: "border-ok/30 bg-ok-soft text-ok",
  danger: "border-danger/30 bg-danger-soft text-danger",
  info: "border-info/30 bg-info-soft text-info",
};
const solidTones: Record<Tone, string> = {
  neutral: "border-border-strong bg-canvas text-text-secondary",
  accent: "border-accent/60 bg-canvas text-accent",
  ok: "border-ok/60 bg-canvas text-ok",
  danger: "border-danger/60 bg-canvas text-danger",
  info: "border-info/60 bg-canvas text-info",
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
      className={`inline-flex h-5 items-center gap-1 rounded-sm border px-1.5 type-mono-keycap-metadata uppercase ${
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
  on,
  ...rest
}: Omit<InputHTMLAttributes<HTMLInputElement>, "size"> & { size?: "sm" | "md"; leadingIcon?: ReactNode; on?: SurfaceOn }) {
  const surfaceOn = useSurfaceOn(on);
  const sizes = {
    sm: {
      base: "h-[var(--height-control-sm)] px-2 type-ui-control-sm",
      withIcon: "h-[var(--height-control-sm)] pl-7 pr-2 type-ui-control-sm",
      icon: "left-2",
    },
    md: {
      base: "h-[var(--height-control-md)] px-3 type-ui-control-md",
      withIcon: "h-[var(--height-control-md)] pl-9 pr-3 type-ui-control-md",
      icon: "left-3",
    },
  } as const;
  const current = sizes[size];
  const baseClass = `w-full rounded-md border ${controlBorderClass(surfaceOn)} bg-control text-text-primary placeholder:text-text-tertiary transition-colors ${fieldHoverClass(surfaceOn)} disabled:cursor-not-allowed disabled:text-text-disabled disabled:opacity-50 ${focusRingFlush}`;
  if (!leadingIcon) {
    return <input className={`${current.base} ${baseClass} ${className}`} {...rest} />;
  }
  return (
    <div className={`relative ${className}`}>
      <span
        className={`pointer-events-none absolute ${current.icon} top-1/2 -translate-y-1/2 text-text-tertiary [&_svg]:h-3.5 [&_svg]:w-3.5`}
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
  on,
  ...rest
}: TextareaHTMLAttributes<HTMLTextAreaElement> & { size?: "sm" | "md"; on?: SurfaceOn }) {
  const surfaceOn = useSurfaceOn(on);
  const sz =
    size === "sm"
      ? `rounded-md border ${controlBorderClass(surfaceOn)} bg-control px-2 py-1.5 type-ui-control-sm`
      : `rounded-md border ${controlBorderClass(surfaceOn)} bg-control px-3 py-2 type-ui-control-md`;
  return (
    <textarea
      className={`w-full ${sz} text-text-primary placeholder:text-text-tertiary transition-colors ${fieldHoverClass(surfaceOn)} disabled:cursor-not-allowed disabled:text-text-disabled disabled:opacity-50 ${focusRingFlush} ${className}`}
      {...rest}
    />
  );
}

export function Field({ label, hint, children }: { label: string; hint?: ReactNode; children: ReactNode }) {
  return (
    <label className="block">
      <span className="mb-1.5 block type-ui-label-strong text-text-primary">{label}</span>
      {children}
      {hint && <span className="mt-1.5 block type-ui-caption text-text-secondary">{hint}</span>}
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
      <Heading className={`type-ui-section-title text-text-primary ${truncate ? "min-w-0 truncate" : ""}`}>
        {children}
        {secondary && (
          <span className="ml-2 type-ui-caption text-text-secondary">{secondary}</span>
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
      <h3 className="type-ui-label-strong text-text-primary">{children}</h3>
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
        <h1 className="type-ui-page-title text-text-primary">{title}</h1>
        {description && <p className="mt-1 type-ui-body text-text-secondary">{description}</p>}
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
    surface === "inset"
      ? "bg-canvas/40"
      : surface === "canvas"
        ? "bg-canvas"
        : surface === "raised"
          ? "bg-elevated"
          : "bg-surface";
  const surfaceOn: SurfaceOn = surface === "raised" ? "elevated" : "surface";
  return (
    <SurfaceContext.Provider value={surfaceOn}>
      <Tag
        className={`rounded-lg border ${selected ? "border-border-accent" : "border-border-subtle"} ${surfaceClass} p-4 text-text-primary ${className}`}
        {...rest}
      >
        {children}
      </Tag>
    </SurfaceContext.Provider>
  );
}

export function CardButton({
  surface = "panel",
  selected = false,
  className = "",
  on,
  children,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { surface?: "panel" | "raised"; selected?: boolean; on?: SurfaceOn }) {
  const ownSurface: SurfaceOn = surface === "raised" ? "elevated" : "surface";
  const borderSurface = on ?? ownSurface;
  const surfaceClass = surface === "raised" ? "bg-elevated enabled:hover:bg-overlay" : "bg-surface enabled:hover:bg-elevated";
  const borderClass = selected ? "border-border-accent" : controlBorderClass(borderSurface);
  return (
    <SurfaceContext.Provider value={ownSurface}>
      <button
        type="button"
        className={`rounded-lg border ${borderClass} ${surfaceClass} px-4 py-3 text-left text-text-primary transition-colors disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled ${focusRingFlush} ${className}`}
        {...rest}
      >
        {children}
      </button>
    </SurfaceContext.Provider>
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
          ? "text-text-secondary enabled:hover:text-text-primary"
          : tone === "dim"
            ? "text-text-tertiary enabled:hover:text-text-secondary"
            : "text-accent enabled:hover:text-accent-hover";
  return (
    <button
      type="button"
      className={`rounded-sm border border-transparent ${toneClass} ${underline ? "enabled:hover:underline" : ""} disabled:text-text-disabled disabled:opacity-40 disabled:no-underline ${
        size === "sm" ? "type-ui-control-sm" : "type-ui-control-md"
      } ${focusRingFlush} ${className}`}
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
    <div role="tablist" aria-label={ariaLabel} className="flex items-center gap-1 border-b border-border-subtle">
      {tabs.map((tab) => (
        <button
          key={tab.key}
          type="button"
          role="tab"
          aria-selected={value === tab.key}
          onClick={() => onChange(tab.key)}
          className={`border-b-2 px-2.5 pb-2.5 pt-1 type-ui-body transition-colors ${focusRingFlush} ${
            value === tab.key ? "border-accent text-text-primary" : "border-transparent text-text-secondary hover:text-text-primary"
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
      className={`inline-flex h-[var(--height-control-sm)] items-center rounded-full border border-transparent px-[calc(var(--space-12)_-_var(--border-width))] type-ui-control-sm transition-colors disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled ${focusRingFlush} ${
        active
          ? "bg-accent text-accent-ink enabled:hover:bg-accent-hover"
          : "text-text-secondary enabled:hover:bg-control enabled:hover:text-text-primary"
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
      className={`relative flex h-10 w-full items-center gap-2.5 rounded-md border border-transparent px-3 text-left type-ui-body transition-colors disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled ${focusRingFlush} ${
        active
          ? "bg-elevated text-text-primary"
          : "text-text-secondary enabled:hover:bg-overlay-hover enabled:hover:text-text-primary"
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
  on,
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
  on?: SurfaceOn;
  "aria-describedby"?: string;
}) {
  const surfaceOn = useSurfaceOn(on);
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
      className={`mt-0.5 inline-flex h-[18px] w-[18px] shrink-0 cursor-pointer appearance-none rounded-full border transition-colors disabled:cursor-default disabled:opacity-40 ${focusRingOffset} ${
        checked
          ? "border-border-accent bg-accent-soft bg-[radial-gradient(circle,var(--color-accent)_0,var(--color-accent)_35%,transparent_36%)]"
          : `${controlBorderClass(surfaceOn)} bg-transparent enabled:hover:border-border-control enabled:hover:bg-overlay-hover`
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
    <div className={`fixed inset-0 flex items-center justify-center bg-scrim ${zClass} ${className}`} {...rest}>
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
  hideClose = false,
  dismissible = true,
  bodyClassName = "overflow-y-auto",
}: {
  title: ReactNode;
  onClose: () => void;
  children: ReactNode;
  footer?: ReactNode;
  width?: string;
  role?: "dialog" | "alertdialog";
  describedBy?: string;
  hideClose?: boolean;
  dismissible?: boolean;
  bodyClassName?: string;
}) {
  const titleId = useId();
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;
  const dismissibleRef = useRef(dismissible);
  dismissibleRef.current = dismissible;
  useEffect(() => registerModal(titleId), [titleId]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && isTopModal(titleId) && dismissibleRef.current) onCloseRef.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [titleId]);
  return (
    <Overlay z={40} className="p-6" onMouseDown={dismissible ? onClose : undefined}>
      <SurfaceContext.Provider value="overlay">
        <div
          role={role}
          aria-modal="true"
          aria-labelledby={titleId}
          aria-describedby={describedBy}
          className={`flex max-h-full w-full ${width} flex-col overflow-hidden rounded-xl border border-border-overlay bg-overlay text-text-primary shadow-[0_var(--space-16)_var(--space-40)_var(--color-shadow),0_var(--space-2)_var(--space-8)_var(--color-shadow-soft)]`}
          onMouseDown={(e) => e.stopPropagation()}
        >
          <div className="flex items-center justify-between gap-4 border-b border-border-subtle px-5 py-3">
            <h2 id={titleId} className="type-ui-modal-title text-text-primary">{title}</h2>
            {!hideClose && (
              <IconButton label={t("common.action.close")} onClick={onClose}>
                <X size={18} />
              </IconButton>
            )}
          </div>
          <div className={`min-h-0 flex-1 px-5 py-4 ${bodyClassName}`}>{children}</div>
          {footer && <div className="flex justify-end gap-2 border-t border-border-subtle px-5 py-3">{footer}</div>}
        </div>
      </SurfaceContext.Provider>
    </Overlay>
  );
}

export function normalizeHexColor(value: string): string | null {
  const raw = value.trim();
  if (!raw) return null;
  const withHash = raw.startsWith("#") ? raw : `#${raw}`;
  if (!/^#(?:[0-9a-fA-F]{6}|[0-9a-fA-F]{8})$/.test(withHash)) return null;
  return withHash.toLowerCase();
}

export function readableTextOn(color: string | null | undefined): string {
  return readableTextOnTint(color);
}

/** Soft separator surface: chosen color mixed over the surface at 42%. */
export function separatorRowBackground(
  color: string | null | undefined,
  surface = THEME_COLORS.surface,
  opacity = SEPARATOR_TINT_OPACITY,
): string | null {
  return separatorRowBackgroundTint(color, surface, opacity);
}

/** Readable foreground for a soft-tinted separator surface. */
export function separatorRowForeground(
  color: string | null | undefined,
  surface = THEME_COLORS.surface,
  opacity = SEPARATOR_TINT_OPACITY,
): string {
  return separatorRowForegroundTint(color, surface, opacity);
}

/** Keeps the real marker fill while adding a readable ring for dark fills. */
export function markerContrastOutline(
  color: string | null | undefined,
  track = THEME_COLORS.canvas,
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
  const previewBackground = selected ? (separatorRowBackground(selected) ?? "var(--color-elevated)") : "var(--color-elevated)";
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
          <div className="mb-1.5 type-ui-label-strong text-text-primary">{t("color.presets")}</div>
          <div role="group" aria-label={t("color.presets")} className="flex flex-wrap gap-2">
            {COLOR_PRESETS.map((color) => (
              <button
                key={color}
                type="button"
                aria-label={t("color.swatch", { color })}
                title={color}
                aria-pressed={selected?.toLowerCase() === color}
                onClick={() => setText(color)}
                className={`h-[var(--height-control-sm)] w-[var(--height-control-sm)] rounded-md border transition-transform hover:scale-105 ${focusRingFlush} ${
                  selected?.toLowerCase() === color ? "border-border-accent ring-2 ring-accent" : "border-border-control"
                }`}
                style={{ backgroundColor: color }}
              />
            ))}
          </div>
        </div>
        <div className="flex flex-wrap items-start gap-3">
          <label className="block">
            <span className="mb-1.5 block type-ui-label-strong text-text-primary">{t("color.custom")}</span>
            <input
              type="color"
              aria-label={t("color.custom")}
              value={pickerValue}
              onChange={(e) => setText(e.target.value)}
              className={`h-[var(--height-control-md)] w-14 cursor-pointer rounded-md border border-border-control bg-control p-1 transition-colors ${focusRingFlush}`}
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
          <div className="mb-1.5 type-ui-label-strong text-text-primary">{t("color.preview")}</div>
          <div
            className="flex h-10 items-center gap-2 rounded-md border border-border-subtle px-3 type-ui-body"
            style={{ backgroundColor: previewBackground, color: previewForeground }}
          >
            <span className="type-ui-label-strong">{t("color.preview")}</span>
            <span className="ml-auto type-mono-code-path">{selected ?? "-"}</span>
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
      className="h-1.5 w-full overflow-hidden rounded-full bg-control"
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
      <div className="mb-4 text-text-tertiary">{icon}</div>
      <h3 className="type-ui-section-title text-text-primary">{title}</h3>
      {children && <div className="mt-2 max-w-md type-ui-body text-text-secondary">{children}</div>}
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
