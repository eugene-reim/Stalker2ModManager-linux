/**
 * Pure separator tint and contrast helpers shared by the UI and Node tests.
 * Original separator colors and stored hex values stay unchanged; the row
 * surface mixes the chosen color over the panel at 42%.
 */

export const SEPARATOR_TINT_OPACITY = 0.42;
export const SEPARATOR_THEME_COLORS = {
  bg: "#121311",
  panel: "#191a16",
  text: "#e9e5d8",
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

function relativeLuminance([red, green, blue]) {
  return 0.2126 * srgbToLinear(red) + 0.7152 * srgbToLinear(green) + 0.0722 * srgbToLinear(blue);
}

function contrastRatio(first, second) {
  const lighter = Math.max(first, second);
  const darker = Math.min(first, second);
  return (lighter + 0.05) / (darker + 0.05);
}

function tintRgb(color, panel, opacity) {
  const foreground = parseHexColor(color);
  const background = parseHexColor(panel);
  if (!foreground || !background) return null;
  const weight = Math.min(Math.max(opacity, 0), 1) * foreground.a;
  return /** @type {[number, number, number]} */ ([
    Math.round(background.r * (1 - weight) + foreground.r * weight),
    Math.round(background.g * (1 - weight) + foreground.g * weight),
    Math.round(background.b * (1 - weight) + foreground.b * weight),
  ]);
}

export function separatorRowBackground(color, panel = SEPARATOR_THEME_COLORS.panel, opacity = SEPARATOR_TINT_OPACITY) {
  const rgb = tintRgb(color, panel, opacity);
  return rgb ? `rgb(${rgb[0]}, ${rgb[1]}, ${rgb[2]})` : null;
}

function rgbTuple(parsed) {
  return /** @type {[number, number, number]} */ ([parsed.r, parsed.g, parsed.b]);
}

export function separatorRowForeground(color, panel = SEPARATOR_THEME_COLORS.panel, opacity = SEPARATOR_TINT_OPACITY) {
  const rgb = tintRgb(color, panel, opacity);
  if (!rgb) return SEPARATOR_THEME_COLORS.text;
  const background = relativeLuminance(rgb);
  const themeDark = SEPARATOR_THEME_COLORS.bg;
  const themeLight = SEPARATOR_THEME_COLORS.text;
  const dark = relativeLuminance(rgbTuple(parseHexColor(themeDark)));
  const light = relativeLuminance(rgbTuple(parseHexColor(themeLight)));
  const preferred = contrastRatio(light, background) >= contrastRatio(dark, background) ? themeLight : themeDark;
  const preferredLum = preferred === themeLight ? light : dark;
  if (contrastRatio(preferredLum, background) >= 4.5) return preferred;
  const white = relativeLuminance([255, 255, 255]);
  const black = relativeLuminance([0, 0, 0]);
  return contrastRatio(white, background) >= contrastRatio(black, background) ? "#ffffff" : "#000000";
}

/**
 * Scrollbar markers keep their real fill color; compositing translucent fills
 * over the track first, add a readable theme-colored 1px ring when contrast
 * does not reach 3:1.
 */
export function markerContrastOutline(
  color,
  track = SEPARATOR_THEME_COLORS.bg,
  minContrast = 3,
) {
  const fill = parseHexColor(color);
  const background = parseHexColor(track);
  if (!fill || !background) return null;
  const trackLum = relativeLuminance(rgbTuple(background));
  const composited = /** @type {[number, number, number]} */ ([
    background.r * (1 - fill.a) + fill.r * fill.a,
    background.g * (1 - fill.a) + fill.g * fill.a,
    background.b * (1 - fill.a) + fill.b * fill.a,
  ]);
  const contrast = contrastRatio(relativeLuminance(composited), trackLum);
  return contrast >= minContrast ? null : SEPARATOR_THEME_COLORS.text;
}
