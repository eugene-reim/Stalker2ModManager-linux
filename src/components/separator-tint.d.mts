export const SEPARATOR_TINT_OPACITY: 0.42;

export const SEPARATOR_COLOR_PRESETS: readonly string[];
export const SEPARATOR_THEME_COLORS: {
  canvas: "#0F100D";
  surface: "#191B15";
  textPrimary: "#ECE8DB";
};

export const SEPARATOR_STATUS_COLORS: {
  ok: "#8BB662";
  danger: "#EC927B";
  info: "#89BACE";
};

export function relativeLuminance(rgb: readonly [number, number, number]): number;

export function contrastRatio(first: number, second: number): number;

export function separatorRowBackground(
  color: string | null | undefined,
  surface?: string,
  opacity?: number,
): string | null;

export function separatorRowForeground(
  color: string | null | undefined,
  surface?: string,
  opacity?: number,
): string;

export function readableTextOn(color: string | null | undefined): string;

export function resolveThemeColor(color: string | null | undefined): string | null | undefined;

export function markerContrastOutline(
  color: string | null | undefined,
  track?: string,
  minContrast?: number,
): string | null;
