export const SEPARATOR_TINT_OPACITY: 0.42;
export const SEPARATOR_THEME_COLORS: {
  bg: "#121311";
  panel: "#191a16";
  text: "#e9e5d8";
};

export function separatorRowBackground(
  color: string | null | undefined,
  panel?: string,
  opacity?: number,
): string | null;

export function separatorRowForeground(
  color: string | null | undefined,
  panel?: string,
  opacity?: number,
): string;

export function markerContrastOutline(
  color: string | null | undefined,
  track?: string,
  minContrast?: number,
): string | null;
