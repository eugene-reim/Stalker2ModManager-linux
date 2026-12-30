/**
 * Pure separator tint and contrast helpers shared by the UI and Node tests.
 * Original separator colors and stored hex values stay unchanged; the row
 * surface mixes the chosen color over the panel at 42%.
 */

export const SEPARATOR_TINT_OPACITY = 0.42;

// Checked by ui-standards.test.mjs: every preset keeps WCAG AA contrast
// through readableTextOn and the tinted separator row helpers.
export const SEPARATOR_COLOR_PRESETS = [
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

// Mirrors the semantic --color-canvas, --color-surface and --color-text-primary
// tokens in src/styles.css. ui-standards.test.mjs keeps these in sync with the theme.
export const SEPARATOR_THEME_COLORS = {
  canvas: "#0F100D",
  surface: "#191B15",
  textPrimary: "#ECE8DB",
};

// Mirrors the --color-ok, --color-danger and --color-info tokens used by mod
// status markers. ui-standards.test.mjs keeps these in sync with styles.css.
export const SEPARATOR_STATUS_COLORS = {
  ok: "#8BB662",
  danger: "#EC927B",
  info: "#89BACE",
};

function parseHexColor(value) {
  if (typeof value !== "string") return null;
  const match = value.trim().match(/^#([0-9a-fA-F]{6})([0-9a-fA-F]{2})?$/);
  if (!match) return null;
  const hex = match[1];
  return {
    r: parseInt(hex.slice(0, 2), 16),
    g: parseInt(hex.slice(2, 4), 16),
    b: parseInt(hex.slice(4, 6), 16),
    a: match[2] ? parseInt(match[2], 16) / 255 : 1,
  };
}

function srgbToLinear(channel) {
  const value = channel / 255;
  return value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
}

export function relativeLuminance([red, green, blue]) {
  return 0.2126 * srgbToLinear(red) + 0.7152 * srgbToLinear(green) + 0.0722 * srgbToLinear(blue);
}

export function contrastRatio(first, second) {
  const lighter = Math.max(first, second);
  const darker = Math.min(first, second);
  return (lighter + 0.05) / (darker + 0.05);
}

function tintRgb(color, surface, opacity) {
  const foreground = parseHexColor(color);
  const background = parseHexColor(surface);
  if (!foreground || !background) return null;
  const weight = Math.min(Math.max(opacity, 0), 1) * foreground.a;
  return /** @type {[number, number, number]} */ ([
    Math.round(background.r * (1 - weight) + foreground.r * weight),
    Math.round(background.g * (1 - weight) + foreground.g * weight),
    Math.round(background.b * (1 - weight) + foreground.b * weight),
  ]);
}

export function separatorRowBackground(color, surface = SEPARATOR_THEME_COLORS.surface, opacity = SEPARATOR_TINT_OPACITY) {
  const rgb = tintRgb(color, surface, opacity);
  return rgb ? `rgb(${rgb[0]}, ${rgb[1]}, ${rgb[2]})` : null;
}

function rgbTuple(parsed) {
  return /** @type {[number, number, number]} */ ([parsed.r, parsed.g, parsed.b]);
}

function readableTextForRgb(rgb) {
  const background = relativeLuminance(rgb);
  const themeDark = SEPARATOR_THEME_COLORS.canvas;
  const themeLight = SEPARATOR_THEME_COLORS.textPrimary;
  const dark = relativeLuminance(rgbTuple(parseHexColor(themeDark)));
  const light = relativeLuminance(rgbTuple(parseHexColor(themeLight)));
  const preferred = contrastRatio(light, background) >= contrastRatio(dark, background) ? themeLight : themeDark;
  const preferredLum = preferred === themeLight ? light : dark;
  if (contrastRatio(preferredLum, background) >= 4.5) return preferred;
  const white = relativeLuminance([255, 255, 255]);
  const black = relativeLuminance([0, 0, 0]);
  return contrastRatio(white, background) >= contrastRatio(black, background) ? "#ffffff" : "#000000";
}

export function separatorRowForeground(color, surface = SEPARATOR_THEME_COLORS.surface, opacity = SEPARATOR_TINT_OPACITY) {
  const rgb = tintRgb(color, surface, opacity);
  if (!rgb) return SEPARATOR_THEME_COLORS.textPrimary;
  return readableTextForRgb(rgb);
}

export function readableTextOn(color) {
  const raw = typeof color === "string" ? color.trim() : "";
  const foreground = parseHexColor(raw.startsWith("#") ? raw : `#${raw}`);
  if (!foreground) return "var(--color-text-primary)";
  const surface = parseHexColor(SEPARATOR_THEME_COLORS.surface);
  const alpha = foreground.a;
  const blended = /** @type {[number, number, number]} */ ([
    foreground.r * alpha + surface.r * (1 - alpha),
    foreground.g * alpha + surface.g * (1 - alpha),
    foreground.b * alpha + surface.b * (1 - alpha),
  ]);
  return readableTextForRgb(blended);
}

export function resolveThemeColor(color) {
  if (typeof color !== "string") return color;
  const match = color.trim().match(/^var\(--color-([a-z0-9-]+)\)$/i);
  if (!match) return color;
  const key = match[1].replace(/-([a-z0-9])/g, (_, letter) => letter.toUpperCase());
  if (Object.prototype.hasOwnProperty.call(SEPARATOR_THEME_COLORS, key)) return SEPARATOR_THEME_COLORS[key];
  if (Object.prototype.hasOwnProperty.call(SEPARATOR_STATUS_COLORS, key)) return SEPARATOR_STATUS_COLORS[key];
  return color;
}

/**
 * Scrollbar markers keep their real fill color. Translucent fills are
 * composited over the track before contrast is measured, and a readable
 * theme-colored 1px ring is added when contrast does not reach 3:1.
 */
export function markerContrastOutline(
  color,
  track = SEPARATOR_THEME_COLORS.canvas,
  minContrast = 3,
) {
  const fill = parseHexColor(resolveThemeColor(color));
  const background = parseHexColor(resolveThemeColor(track));
  if (!fill || !background) return null;
  const trackLum = relativeLuminance(rgbTuple(background));
  const composited = /** @type {[number, number, number]} */ ([
    background.r * (1 - fill.a) + fill.r * fill.a,
    background.g * (1 - fill.a) + fill.g * fill.a,
    background.b * (1 - fill.a) + fill.b * fill.a,
  ]);
  const contrast = contrastRatio(relativeLuminance(composited), trackLum);
  return contrast >= minContrast ? null : SEPARATOR_THEME_COLORS.textPrimary;
}
