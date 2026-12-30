import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync } from "node:fs";
import {
  SEPARATOR_COLOR_PRESETS,
  SEPARATOR_STATUS_COLORS,
  SEPARATOR_THEME_COLORS,
  SEPARATOR_TINT_OPACITY,
  markerContrastOutline,
  readableTextOn,
  resolveThemeColor,
  separatorRowBackground,
  separatorRowForeground,
} from "../src/components/separator-tint.mjs";
import { LEGACY_USAGE_PATTERN } from "./legacy-ui-guard.mjs";

// Shared primitive owners are allowed to contain the raw controls and exact
// scale classes that implement the standardized primitives.
const PRIMITIVE_OWNERS = new Set([
  "src/components/ui.tsx",
  "src/components/Select.tsx",
  "src/components/Dropdown.tsx",
]);

// All screens are migrated; keep this set empty so raw controls cannot return.
export const GRANDFATHERED = new Set();

// Documented exceptions that remain after migration.
export const ALLOWED_EXCEPTIONS = [
  {
    file: "src/components/ModFileTree.tsx",
    pattern: /<button\b/,
    reason: "tree-row expand buttons keep custom indentation and row click handling",
  },
  {
    file: "src/pages/TweaksPage.tsx",
    pattern: /<input\b[\s\S]*?\btype="range"/,
    reason: "range sliders cannot use the text Input primitive",
  },
];

const RAW_CONTROL_PATTERN = /<(input|textarea|select|button)\b/g;
const OFF_SCALE_TEXT_PATTERNS = [
  "text-[10.5px]",
  "text-[11px]",
  "text-[11.5px]",
  "text-[12px]",
  "text-[13px]",
  "text-[14px]",
  "text-[15px]",
  "text-[22px]",
  "font-display text-2xl",
  "text-4xl",
];
function extractTag(content, start) {
  let quote = null;
  let braces = 0;
  for (let index = start; index < content.length; index++) {
    const char = content[index];
    if (quote) {
      if (char === "\\") {
        index++;
        continue;
      }
      if (char === quote) quote = null;
      continue;
    }
    if (char === '"' || char === "'" || char === "`") {
      quote = char;
      continue;
    }
    if (char === "{") {
      braces++;
      continue;
    }
    if (char === "}") {
      if (braces > 0) braces--;
      continue;
    }
    if (char === ">" && braces === 0) return content.slice(start, index + 1);
  }
  return content.slice(start);
}

function lineStarts(content) {
  const starts = [0];
  for (let index = 0; index < content.length; index++) {
    if (content[index] === "\n") starts.push(index + 1);
  }
  return starts;
}

function lineNumberAt(starts, index) {
  let low = 0;
  let high = starts.length - 1;
  while (low <= high) {
    const middle = Math.floor((low + high) / 2);
    if (starts[middle] <= index) low = middle + 1;
    else high = middle - 1;
  }
  return high + 1;
}

function scanSource(file, content) {
  const violations = [];
  const starts = lineStarts(content);
  const rawControl = new RegExp(RAW_CONTROL_PATTERN.source, "g");
  let match;
  while ((match = rawControl.exec(content))) {
    const tag = extractTag(content, match.index);
    violations.push({
      file,
      line: lineNumberAt(starts, match.index),
      rule: "raw-control",
      match: `<${match[1]}`,
      context: tag,
    });
  }
  const tagPattern = /<[A-Za-z][\w.-]*\b/g;
  let tagMatch;
  while ((tagMatch = tagPattern.exec(content))) {
    const tag = extractTag(content, tagMatch.index);
    if (tag.includes("rounded-lg border") && tag.includes("bg-surface")) {
      violations.push({
        file,
        line: lineNumberAt(starts, tagMatch.index),
        rule: "duplicated-panel",
        match: "rounded-lg border + bg-surface",
        context: tag,
      });
    }
  }
  const lines = content.split("\n");
  lines.forEach((line, index) => {
    const lineNumber = index + 1;
    for (const pattern of OFF_SCALE_TEXT_PATTERNS) {
      if (line.includes(pattern)) {
        violations.push({ file, line: lineNumber, rule: "off-scale-text", match: pattern, context: line });
      }
    }
    for (const match of line.matchAll(new RegExp(LEGACY_USAGE_PATTERN.source, "g"))) {
      violations.push({ file, line: lineNumber, rule: "legacy-usage", match: match[0], context: line });
    }
  });
  return violations;
}

export function findViolations(contentByFile, options = {}) {
  const grandfathered = options.grandfathered ?? GRANDFATHERED;
  const exceptions = options.exceptions ?? ALLOWED_EXCEPTIONS;
  const violations = [];
  for (const [file, content] of contentByFile) {
    if (PRIMITIVE_OWNERS.has(file) || grandfathered.has(file)) continue;
    for (const violation of scanSource(file, String(content))) {
      const exempt = exceptions.some(
        (exception) => exception.file === file && exception.pattern.test(violation.context),
      );
      if (exempt) continue;
      violations.push({
        file: violation.file,
        line: violation.line,
        rule: violation.rule,
        match: violation.match,
      });
    }
  }
  return violations;
}

function exportedBlock(source, name) {
  let start = source.indexOf(`export function ${name}`);
  if (start === -1) start = source.indexOf(`export const ${name} = forwardRef`);
  assert.ok(start !== -1, `ui.tsx must export ${name}`);
  const rest = source.slice(start + 1);
  const next = rest.search(/\nexport (function|const|interface|type) /);
  return next === -1 ? source.slice(start) : source.slice(start, start + 1 + next);
}

function assertIncludes(source, values, label) {
  for (const value of values) {
    assert.ok(source.includes(value), `${label} must include ${JSON.stringify(value)}`);
  }
}

function openingTag(source, name, token) {
  const pattern = new RegExp(`<${name}\\b`, "g");
  for (const match of source.matchAll(pattern)) {
    const tag = extractTag(source, match.index);
    if (tag.includes(token)) return tag;
  }
  return "";
}

test("shared primitives export the standardized component set", () => {
  const source = readFileSync("src/components/ui.tsx", "utf8");
  const names = [
    "PageHeader",
    "SubsectionTitle",
    "Panel",
    "CardButton",
    "TextButton",
    "Tabs",
    "PillFilter",
    "Textarea",
    "NavItem",
    "Radio",
    "Overlay",
    "ColorModal",
  ];
  for (const name of names) {
    assert.match(source, new RegExp(`export function ${name}\\b`), `ui.tsx must export ${name}`);
  }

  assertIncludes(
    exportedBlock(source, "PageHeader"),
    [
      "mb-5 flex items-start justify-between gap-4",
      "type-ui-page-title text-text-primary",
      "mt-1 type-ui-body text-text-secondary",
      "flex shrink-0 items-center gap-2",
    ],
    "PageHeader",
  );
  assertIncludes(
    exportedBlock(source, "SubsectionTitle"),
    ["mb-2 flex items-center justify-between gap-3", "type-ui-label-strong text-text-primary"],
    "SubsectionTitle",
  );
  assertIncludes(
    exportedBlock(source, "Panel"),
    [
      "rounded-lg border",
      'as?: "div" | "fieldset"',
      'surface = "panel"',
      "selected = false",
      "border-border-accent",
      "border-border-subtle",
      "bg-surface",
      "bg-canvas/40",
      "bg-canvas",
      "bg-elevated",
      "p-4",
    ],
    "Panel",
  );
  assertIncludes(
    exportedBlock(source, "CardButton"),
    [
      "rounded-lg border",
      'surface = "panel"',
      "selected = false",
      "controlBorderClass(borderSurface)",
      "border-border-accent",
      "bg-surface",
      "bg-elevated",
      "px-4 py-3 text-left text-text-primary transition-colors",
      "disabled:opacity-40",
    ],
    "CardButton",
  );
  assertIncludes(
    exportedBlock(source, "TextButton"),
    [
      'tone = "accent"',
      'tone?: "accent" | "ok" | "danger" | "muted" | "dim"',
      "underline = true",
      "underline?: boolean",
      'underline ? "enabled:hover:underline" : ""',
      "text-accent enabled:hover:text-accent-hover",
      "text-ok",
      "text-danger",
      "text-text-secondary enabled:hover:text-text-primary",
      "text-text-tertiary enabled:hover:text-text-secondary",
      "border border-transparent",
      "disabled:opacity-40 disabled:no-underline",
      "type-ui-control-sm",
      "type-ui-control-md",
    ],
    "TextButton",
  );
  assertIncludes(
    exportedBlock(source, "SectionTitle"),
    [
      'as: Heading = "h2"',
      'as?: "h2" | "h3"',
      "secondary",
      "right",
      "truncate = false",
      "min-w-0 truncate",
      "className",
      "type-ui-section-title text-text-primary",
      "ml-2 type-ui-caption text-text-secondary",
    ],
    "SectionTitle",
  );
  const tabs = exportedBlock(source, "Tabs");
  assert.match(tabs, /aria-selected=/);
  assertIncludes(
    tabs,
    [
      "flex items-center gap-1 border-b border-border-subtle",
      "border-b-2 px-2.5 pb-2.5 pt-1 type-ui-body",
      "border-accent text-text-primary",
      "border-transparent text-text-secondary hover:text-text-primary",
    ],
    "Tabs",
  );
  assertIncludes(
    exportedBlock(source, "PillFilter"),
    [
      "inline-flex h-[var(--height-control-sm)] items-center rounded-full border border-transparent px-[calc(var(--space-12)_-_var(--border-width))] type-ui-control-sm transition-colors disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled",
      "bg-accent text-accent-ink enabled:hover:bg-accent-hover",
      "text-text-secondary enabled:hover:bg-control enabled:hover:text-text-primary",
    ],
    "PillFilter",
  );
  assertIncludes(
    exportedBlock(source, "NavItem"),
    [
      "flex h-10 w-full items-center gap-2.5",
      "type-ui-body",
      "bg-elevated text-text-primary",
      "text-text-secondary enabled:hover:bg-overlay-hover enabled:hover:text-text-primary",
      "disabled:pointer-events-none disabled:opacity-40 disabled:text-text-disabled",
      "absolute -left-3 top-2 bottom-2 w-[3px] rounded-r bg-accent",
    ],
    "NavItem",
  );
  const radio = exportedBlock(source, "Radio");
  assert.match(radio, /<input\b/);
  assert.match(radio, /type="radio"/);
  assert.match(radio, /name=\{name\}/);
  assert.match(radio, /value=\{value\}/);
  assert.match(radio, /checked=\{checked\}/);
  assert.match(radio, /disabled=\{disabled\}/);
  assert.match(radio, /onChange=\{/);
  assert.match(radio, /label\?: string/);
  assert.doesNotMatch(radio, /label\?: ReactNode/);
  assert.match(radio, /aria-label=\{label\}/);
  assert.match(radio, /aria-describedby=\{describedBy\}/);
  assert.doesNotMatch(radio, /role="radio"/);
  assertIncludes(
    radio,
    [
      "mt-0.5",
      "h-[18px] w-[18px]",
      "rounded-full",
      "appearance-none",
      "border-border-accent bg-accent-soft",
      "${controlBorderClass(surfaceOn)} bg-transparent enabled:hover:border-border-control enabled:hover:bg-overlay-hover",
      "disabled:opacity-40",
      "radial-gradient",
      "on?: SurfaceOn",
      "useSurfaceOn(on)",
    ],
    "Radio",
  );
  assertIncludes(
    exportedBlock(source, "Overlay"),
    ["fixed inset-0 flex items-center justify-center bg-scrim", '"z-40"', '"z-50"'],
    "Overlay",
  );
  assertIncludes(
    exportedBlock(source, "Textarea"),
    [
      "rounded-md border ${controlBorderClass(surfaceOn)} bg-control px-2 py-1.5 type-ui-control-sm",
      "rounded-md border ${controlBorderClass(surfaceOn)} bg-control px-3 py-2 type-ui-control-md",
      "on?: SurfaceOn",
      "fieldHoverClass(surfaceOn)",
    ],
    "Textarea",
  );
});

test("ColorModal exposes accessible preset, custom and hex controls", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");
  const modal = exportedBlock(ui, "ColorModal");
  assert.match(modal, /<Modal\b/);
  assert.match(modal, /type="color"/);
  assert.match(modal, /aria-pressed=/);
  assert.match(modal, /role="group"/);
  assert.match(modal, /normalizeHexColor/);
  assert.match(modal, /readableTextOn/);
  assertIncludes(
    modal,
    [
      "common.action.reset",
      "common.action.cancel",
      "common.action.ok",
      "color.presets",
      "color.hex",
      "color.invalid",
    ],
    "ColorModal",
  );
  const normalize = exportedBlock(ui, "normalizeHexColor");
  assert.match(normalize, /\{6\}/);
  assert.match(normalize, /\{8\}/);
});

test("separator contrast derives from theme tokens with WCAG luminance", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");
  const tint = readFileSync("src/components/separator-tint.mjs", "utf8");
  const styles = readFileSync("src/styles.css", "utf8");
  for (const token of ["--color-canvas: #0F100D", "--color-surface: #191B15", "--color-text-primary: #ECE8DB"]) {
    assert.ok(styles.includes(token), `styles.css must define ${token}`);
  }
  assert.deepEqual(SEPARATOR_THEME_COLORS, {
    canvas: "#0F100D",
    surface: "#191B15",
    textPrimary: "#ECE8DB",
  });
  assert.deepEqual(SEPARATOR_STATUS_COLORS, {
    ok: "#8BB662",
    danger: "#EC927B",
    info: "#89BACE",
  });
  for (const [token, value] of [
    ["--color-ok", SEPARATOR_STATUS_COLORS.ok],
    ["--color-danger", SEPARATOR_STATUS_COLORS.danger],
    ["--color-info", SEPARATOR_STATUS_COLORS.info],
  ]) {
    assert.ok(styles.includes(`${token}: ${value}`), `styles.css must match separator status token ${token}`);
  }
  assert.match(
    tint,
    /export const SEPARATOR_THEME_COLORS = \{[\s\S]*?canvas: "#0F100D"[\s\S]*?surface: "#191B15"[\s\S]*?textPrimary: "#ECE8DB"[\s\S]*?\}/,
    "separator-tint.mjs must document theme token constants matching styles.css",
  );
  assert.match(ui, /SEPARATOR_THEME_COLORS as THEME_COLORS/);
  const readable = exportedBlock(tint, "readableTextOn");
  assert.match(readable, /SEPARATOR_THEME_COLORS/);
  assert.match(readable, /readableTextForRgb\(/);
  const helperStart = tint.indexOf("function readableTextForRgb");
  assert.notEqual(helperStart, -1, "separator-tint.mjs must define readableTextForRgb");
  const helperEnd = tint.indexOf("\nexport function separatorRowForeground", helperStart);
  assert.notEqual(helperEnd, -1, "separatorRowForeground must follow readableTextForRgb");
  const readableForRgb = tint.slice(helperStart, helperEnd);
  assert.match(readableForRgb, /SEPARATOR_THEME_COLORS/);
  assert.match(readableForRgb, /relativeLuminance/);
  assert.match(readableForRgb, /contrastRatio/);
  assert.match(readableForRgb, />=\s*4\.5/, "readable text must enforce WCAG AA contrast");
  assert.doesNotMatch(readableForRgb, />\s*142/, "contrast must not use the old 0..255 threshold");
  assert.match(ui, /export function readableTextOn\b/);
  assert.match(ui, /readableTextOn as readableTextOnTint/);
  for (const value of ["0.03928", "2.4", "0.2126", "0.7152", "0.0722", "0.05"]) {
    assert.ok(tint.includes(value), `separator-tint.mjs must use WCAG contrast value ${value}`);
  }
  assert.doesNotMatch(ui, /const THEME_COLORS = \{/);
  assert.doesNotMatch(ui, /function srgbToLinear/);
  assert.doesNotMatch(ui, /function relativeLuminance/);
  assert.doesNotMatch(ui, /function contrastRatio/);
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  const rowSource = readFileSync("src/pages/mods-rows.tsx", "utf8");
  assertIncludes(
    rowSource,
    [
      'tone={separator.color ? "current" : "muted"}',
      "contrast={Boolean(separator.color)}",
      "contrastColor={rowForeground}",
    ],
    "colored separator contrast",
  );
  assertIncludes(
    page,
    ["collapseDisabled = !collapsible || filtering", "mods.separator.collapseFiltered"],
    "collapse menus disabled while filtering",
  );
});

test("ModsPage consumes ordered entries and separator commands", () => {
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  const rowSource = readFileSync("src/pages/mods-rows.tsx", "utf8");
  for (const value of [
    "state?.entries",
    "api.reorderEntries",
    "api.createSeparator",
    "api.renameSeparator",
    "api.removeSeparator",
    "api.setSeparatorColor",
    "api.setCollapsed",
    "api.sendModsToSeparator",
    "api.rescanState",
    "<ColorModal",
  ]) {
    assert.ok(page.includes(value), `ModsPage must use ${value}`);
  }
  assert.ok(rowSource.includes("<Checkbox"), "mod rows must use shared Checkbox primitive");
  assert.doesNotMatch(page, /api\.reorderMods\b/, "ModsPage must use reorderEntries");
});

test("types and devMock share the separator contracts", () => {
  const types = readFileSync("src/types.ts", "utf8");
  assert.match(types, /export type ListEntry\s*=/);
  assert.match(
    types,
    /\{ kind: "separator"; id: string; name: string; color: string \| null; collapsed: boolean; priority: number \}/,
  );
  assert.match(types, /\{ kind: "mod"; id: string; priority: number \}/);
  assert.match(types, /\bentries: ListEntry\[\]/);
  for (const field of [
    "collapsibleSeparators",
    "separatorSummary",
    "separatorScrollbarColors",
    "modScrollbarMarks",
    "lastSeparatorColor",
  ]) {
    assert.ok(types.includes(`${field}:`), `types.ts must declare Settings.${field}`);
  }
  assert.doesNotMatch(types, /separatorHighlightGroup/, "types.ts must drop settings.separatorHighlightGroup");
  assert.doesNotMatch(
    readFileSync("src/devMock.ts", "utf8"),
    /separatorHighlightGroup/,
    "devMock must drop settings.separatorHighlightGroup",
  );
  const mock = readFileSync("src/devMock.ts", "utf8");
  assert.doesNotMatch(mock, /\b(MockListEntry|MockSettings|MockState)\b/);
  assert.match(mock, /\bListEntry\b/);
  assert.match(mock, /case "remove_mod"/);
  assert.match(mock, /case "remove_mods"/);
  assert.match(mock, /priority: index \+ 1|priority: position \+ 1|priority: .*\+ 1/);
  assert.doesNotMatch(mock, /\bpriority:\s*0\b/);
  const createSeparator = mock.slice(mock.indexOf('case "create_separator":'), mock.indexOf('case "rename_separator":'));
  assert.match(createSeparator, /entries = withEntryPriorities\(next\)/);
});

test("soft separator tint mixes colors with the panel at 42% and keeps readable contrast", () => {
  assert.equal(SEPARATOR_TINT_OPACITY, 0.42);
  assert.equal(separatorRowBackground("#e0a526"), "rgb(109, 85, 28)");
  assert.equal(separatorRowBackground("#e0a526", "#191a16", 0), "rgb(25, 26, 22)");
  assert.equal(separatorRowBackground("#e0a526", "#191a16", 1), "rgb(224, 165, 38)");
  assert.equal(separatorRowBackground("not-a-color"), null);
  assert.equal(separatorRowBackground("#e0a52680", "#191a16", 0.42), "rgb(67, 55, 25)");

  const bg = separatorRowBackground("#e0a526");
  const fg = separatorRowForeground("#e0a526");
  assert.equal(fg, "#ECE8DB", "light text reads best on the muted accent tint");
  assert.notEqual(fg, separatorRowForeground("#ffffff"), "very bright tints may switch to dark text");
  for (const color of ["#e0a526", "#f1c40f", "#ffffff", "#00ff00", "#000000", "#7f8c8d", "#ffffff33"]) {
    const background = separatorRowBackground(color);
    const foreground = separatorRowForeground(color);
    assert.ok(
      contrastRatioRgb(parseRgbString(foreground), parseRgbString(background)) >= 4.5,
      `${color} tint needs WCAG AA foreground contrast: ${background} / ${foreground}`,
    );
  }

  const ui = readFileSync("src/components/ui.tsx", "utf8");
  assert.match(ui, /export function separatorRowBackground\b/);
  assert.match(ui, /export function separatorRowForeground\b/);
  assert.match(ui, /from "\.\/separator-tint\.mjs"/);
  const preview = exportedBlock(ui, "ColorModal");
  assert.match(preview, /separatorRowBackground\(/);
  assert.match(preview, /separatorRowForeground\(/);
});

test("every separator color preset keeps WCAG AA contrast", () => {
  assert.ok(SEPARATOR_COLOR_PRESETS.length > 0, "separator presets must not be empty");
  for (const color of SEPARATOR_COLOR_PRESETS) {
    const background = separatorRowBackground(color);
    const foreground = separatorRowForeground(color);
    assert.ok(
      contrastRatioRgb(parseRgbString(foreground), parseRgbString(background)) >= 4.5,
      `${color} separator row tint needs WCAG AA foreground contrast`,
    );
    const readable = readableTextOn(color);
    assert.ok(
      contrastRatioRgb(parseRgbString(readable), parseRgbString(color)) >= 4.5,
      `${color} readableTextOn needs WCAG AA contrast, got ${readable}`,
    );
  }
  const ui = readFileSync("src/components/ui.tsx", "utf8");
  assert.match(ui, /SEPARATOR_COLOR_PRESETS as COLOR_PRESETS/);
});

test("readableTextOn handles missing, invalid and translucent colors", () => {
  for (const input of [null, undefined, "", "   ", "not-a-color", "#12"]) {
    assert.equal(readableTextOn(input), "var(--color-text-primary)", `invalid input ${JSON.stringify(input)} must use the CSS fallback`);
  }
  assert.equal(readableTextOn("#f1c40f"), "#0F100D");
  assert.equal(readableTextOn("f1c40f"), "#0F100D", "hex input without # keeps working");
  assert.equal(readableTextOn("#f1c40f80"), "#ffffff", "translucent color blends over the panel before choosing text");
  assert.equal(readableTextOn("#00000080"), "#ECE8DB", "translucent dark color composites over the panel");
});

test("marker contrast outline guards dark scrollbar markers without changing their fill", () => {
  assert.equal(markerContrastOutline("#f1c40f"), null, "bright marker fills need no extra outline");
  assert.equal(markerContrastOutline("#2c3e50"), "#ECE8DB", "dark marker fills get a readable theme outline");
  assert.equal(markerContrastOutline("#121311"), "#ECE8DB", "near-track fills get a readable theme outline");
  assert.equal(
    markerContrastOutline("#ffffff33"),
    "#ECE8DB",
    "translucent bright marker fills composite over the track before measuring contrast",
  );
  assert.equal(
    markerContrastOutline("#ffffff33", "#191a16", 3),
    "#ECE8DB",
    "translucent fills composite over a custom track color too",
  );
  assert.equal(resolveThemeColor("var(--color-canvas)"), "#0F100D", "canvas theme token resolves for contrast checks");
  assert.equal(resolveThemeColor("var(--color-surface)"), "#191B15", "surface theme token resolves for contrast checks");
  assert.equal(
    resolveThemeColor("var(--color-text-primary)"),
    "#ECE8DB",
    "primary text theme token resolves for contrast checks",
  );
  assert.equal(resolveThemeColor("var(--color-danger)"), "#EC927B", "status theme tokens resolve for contrast checks");
  assert.equal(
    markerContrastOutline("var(--color-canvas)"),
    "#ECE8DB",
    "CSS variable marker fills resolve before measuring contrast",
  );
  assert.equal(
    markerContrastOutline("var(--color-danger)", "#121311", 10),
    "#ECE8DB",
    "resolved status tokens participate in the marker contrast threshold",
  );
  assert.equal(markerContrastOutline("var(--color-unknown)"), null, "unknown runtime colors keep their fill");
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  assert.match(page, /markerContrastOutline\(/);
  assert.match(page, /backgroundColor: mark\.color/);
  assert.match(page, /boxShadow: mark\.outline/);
});

function parseRgbString(value) {
  const match = value.match(/^#([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i);
  if (match) return [parseInt(match[1], 16), parseInt(match[2], 16), parseInt(match[3], 16)];
  const rgb = value.match(/^rgb\((\d+),\s*(\d+),\s*(\d+)\)$/);
  return rgb ? [Number(rgb[1]), Number(rgb[2]), Number(rgb[3])] : null;
}

function contrastRatioRgb(first, second) {
  const luminance = ([r, g, b]) => {
    const linear = (channel) => {
      const value = channel / 255;
      return value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b);
  };
  const a = luminance(first);
  const b = luminance(second);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

test("separator rows show aligned entry priorities and drop child group highlighting", () => {
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  const rowSource = readFileSync("src/pages/mods-rows.tsx", "utf8");
  assert.match(rowSource, /String\(separator\.priority\)\.padStart\(2, "0"\)/);
  assert.match(rowSource, /String\(mod\.priority\)\.padStart\(2, "0"\)/);
  assert.match(rowSource, /separatorRowBackground\(separator\.color\)/);
  assert.match(rowSource, /separatorRowForeground\(separator\.color\)/);
  for (const file of [page, rowSource]) {
    assert.doesNotMatch(file, /w-7 text-right font-mono text-xs opacity-80/);
    assert.doesNotMatch(file, /shrink-0 font-mono text-xs opacity-80/);
    assert.doesNotMatch(file, /separatorHighlightGroup/);
    assert.doesNotMatch(file, /highlightedGroup/);
    assert.doesNotMatch(file, /hoveredSeparator/);
  }
  const settings = readFileSync("src/pages/SettingsPage.tsx", "utf8");
  assert.doesNotMatch(settings, /separatorHighlightGroup|settings\.modList\.highlight/);
  for (const locale of ["src/locales/en.json", "src/locales/ru.json"]) {
    const keys = Object.keys(JSON.parse(readFileSync(locale, "utf8")));
    assert.equal(keys.some((key) => /highlight/i.test(key) && /modList|mods\.separator/.test(key)), false, `${locale} must drop highlight keys`);
    assert.equal(keys.includes("mods.separator.resetColor"), false, `${locale} must drop the separate reset menu label`);
  }
});

test("separator menu uses approved submenus and modal actions", () => {
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  for (const token of [
    "mods.separator.create",
    "mods.separator.selectColor",
    "mods.separator.moveMenu",
    "mods.separator.moveToPriority",
    "mods.separator.sendAction",
    "mods.separator.collapseMenu",
    "mods.separator.collapseOthers",
    "mods.separator.infoTitle",
    "mods.separator.remove",
    "priorityDialog",
    "infoDialog",
    "reorderEntries",
    "sendModsToSeparator",
  ]) {
    assert.ok(page.includes(token), `ModsPage must support ${token}`);
  }
  assert.doesNotMatch(page, /mods\.separator\.resetColor/);
  assert.match(page, /setCreateDialog\(\{ aboveId: [^}]*entries\[index \+ 1\]/);
});

test("separator follow-up copy and priority error handling match the contract", () => {
  const en = JSON.parse(readFileSync("src/locales/en.json", "utf8"));
  const ru = JSON.parse(readFileSync("src/locales/ru.json", "utf8"));
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  assert.equal(typeof en["mods.separator.createUnavailable"], "string");
  assert.ok(en["mods.separator.createUnavailable"].length > 0);
  assert.notEqual(en["mods.separator.createUnavailable"], en["mods.separator.moveUnavailable"]);
  assert.equal(typeof ru["mods.separator.createUnavailable"], "string");
  assert.ok(ru["mods.separator.createUnavailable"].trim().length > 0);
  assert.ok(en["settings.modList.scrollbarColorsHint"].includes("scroll bar"));
  assert.ok(en["settings.modList.scrollbarMarksHint"].includes("scroll bar"));
  assert.equal(en["settings.modList.scrollbarColorsHint"].includes("rail"), false);
  assert.equal(en["settings.modList.scrollbarMarksHint"].includes("rail"), false);
  assert.equal(ru["mods.separator.infoModsValue"], "{total} ({enabled} включено)");
  assert.match(
    page,
    /t\("mods\.separator\.createUnavailable"\)/,
    "ModsPage must use the createUnavailable message key",
  );
  const priorityDialogTag = openingTag(page, "PriorityDialog", "onSubmit");
  assert.ok(priorityDialogTag, "ModsPage must render PriorityDialog");
  assert.match(
    priorityDialogTag,
    /onSubmit=\{async\s*\([^)]*\)\s*=>\s*\{[\s\S]*?if\s*\(\s*await\s+[\w.]+\([^)]*\)\s*\)\s*[^}]*\(null\)/,
    "priority dialog must close only when the awaited move succeeds",
  );
});

test("mod list scrollbar overlay replaces the separate marks rail", () => {
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  const css = readFileSync("src/styles.css", "utf8");
  assert.match(page, /from "\.\/mod-list-scroll\.mjs"/);
  assert.match(page, /scrollbarMetrics\(/);
  assert.match(page, /markerTop\(/);
  assert.match(page, /scrollTopForRowCenter\(/);
  assert.match(page, /mod-list-scrollbar/);
  assert.doesNotMatch(page, /absolute inset-y-0 right-3 w-2/);
  assert.match(css, /\.mod-list-scroll\s*\{[^}]*scrollbar-width:\s*none/s);
  assert.match(css, /\.mod-list-scroll::-webkit-scrollbar\s*\{[^}]*display:\s*none/s);
});

test("control primitives use only sm/md canonical sizes", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");

  const iconButton = exportedBlock(ui, "IconButton");
  assert.match(iconButton, /h-\[var\(--height-control-sm\)\] w-\[var\(--height-control-sm\)\]/);
  assert.match(iconButton, /h-\[var\(--height-control-md\)\] w-\[var\(--height-control-md\)\]/);
  assertIncludes(
    iconButton,
    ['tone = "muted"', 'tone?: "muted" | "dim"', "text-text-secondary", "text-text-tertiary"],
    "IconButton tone",
  );

  const input = exportedBlock(ui, "Input");
  assert.match(input, /h-\[var\(--height-control-sm\)\]/);
  assert.match(input, /h-\[var\(--height-control-md\)\]/);
  assert.match(input, /type-ui-control-sm/);
  assert.match(input, /type-ui-control-md/);
  assert.doesNotMatch(input, /text-\[/);
  assertIncludes(
    input,
    [
      "h-[var(--height-control-sm)] px-2 type-ui-control-sm",
      "h-[var(--height-control-md)] px-3 type-ui-control-md",
      "pl-7",
      "pl-9",
      "left-2",
      "left-3",
      "[&_svg]:h-3.5",
      "[&_svg]:w-3.5",
      "relative ${className}",
    ],
    "Input",
  );

  const field = exportedBlock(ui, "Field");
  assert.match(field, /type-ui-label-strong/);
  assert.match(field, /type-ui-caption/);
  assert.doesNotMatch(field, /text-\[13px\]/);
  assertIncludes(field, ["mb-1.5 block type-ui-label-strong text-text-primary"], "Field");
  assertIncludes(field, ["mt-1.5 block type-ui-caption text-text-secondary"], "Field hint");

  const empty = exportedBlock(ui, "Empty");
  assert.match(empty, /type-ui-section-title/);
  assert.doesNotMatch(empty, /text-2xl/);
  assertIncludes(empty, ["type-ui-section-title text-text-primary"], "Empty");

  const select = readFileSync("src/components/Select.tsx", "utf8");
  assert.match(select, /sm:\s*"h-\[var\(--height-control-sm\)\] pl-2 pr-1\.5 type-ui-control-sm"/);
  assert.match(select, /md:\s*"h-\[var\(--height-control-md\)\] pl-2\.5 pr-2 type-ui-control-md"/);
  assert.match(select, /rounded-md border/);
  assert.match(select, /import \{ Dropdown/);
  assert.match(select, /role="listbox"/);
  assert.match(select, /\{\.\.\.triggerProps\}/);
  assert.match(select, /dropdown-trigger/);
  assert.match(select, /useMemo/);
  assert.match(select, /max-w-full/);
  assert.match(select, /min-w-0 flex-1 truncate/);
  assert.doesNotMatch(select, /<Menu\b/);
  assert.doesNotMatch(select, /focus-visible:|focus:border-accent|focus:outline-none/);

  const dropdown = readFileSync("src/components/Dropdown.tsx", "utf8");
  assertIncludes(
    dropdown,
    [
      "bg-overlay",
      "border border-border-overlay",
      "rounded-lg",
      "shadow-[0_var(--space-8)_var(--space-24)_var(--color-shadow),0_var(--space-2)_var(--space-4)_var(--color-shadow-soft)]",
      "max-w-[min(calc(var(--space-48)_*_7_+_var(--space-16)),calc(100vw_-_var(--space-16)))]",
      "max-h-[calc(100vh_-_var(--space-16))]",
      "h-[var(--height-control-md)] px-2.5 type-ui-control-md",
      "h-[var(--height-control-sm)] px-2 type-ui-control-sm",
      "type-ui-caption text-text-secondary",
      "bg-accent-soft",
      "bg-overlay-hover",
      "text-text-primary",
      "text-text-disabled",
      "shadow-[inset_0_0_0_var(--focus-ring-width)_var(--color-focus-ring)]",
      "clampDropdownMinWidth",
      '"aria-haspopup"',
      '"aria-expanded"',
      '"aria-controls"',
      "aria-activedescendant",
      "aria-selected",
      "aria-checked",
      "scrollIntoView",
      "createPortal",
    ],
    "Dropdown",
  );
  assert.doesNotMatch(dropdown, /text-\[/);
  assert.doesNotMatch(dropdown, /max-h-\[calc\(100vh-16px\)\]/, "dropdown max height must use the space token");

  const css = readFileSync("src/styles.css", "utf8");
  assertIncludes(
    css,
    [
      "--color-control: #24261E",
      "--color-elevated: #2A2C24",
      "--color-overlay: #32342B",
      "--color-border-overlay: rgba(236,232,219,0.16)",
      "--color-border-control: #8A8C77",
      "--color-overlay-hover: rgba(236,232,219,0.07)",
      "--color-accent-soft: rgba(224,165,38,0.14)",
      "--color-focus-ring: rgba(224,165,38,0.9)",
      "--color-shadow: rgba(0,0,0,0.55)",
      "--color-shadow-soft: rgba(0,0,0,0.35)",
      ".dropdown-trigger:focus-visible",
    ],
    "dropdown styles",
  );
  assert.match(css, /\.dropdown-trigger:focus-visible\s*\{[^}]*border-color:\s*var\(--color-border-accent\)/);
  assert.match(
    css,
    /\.dropdown-trigger:focus-visible\s*\{[^}]*box-shadow:\s*0 0 0 var\(--focus-ring-width\) var\(--color-focus-ring\)/,
  );
});

test("shared primitives use semantic tokens, typography roles and keyboard-only focus", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");
  const dropdown = readFileSync("src/components/Dropdown.tsx", "utf8");
  const select = readFileSync("src/components/Select.tsx", "utf8");
  const confirm = readFileSync("src/components/ConfirmDialog.tsx", "utf8");
  for (const [name, source] of [
    ["ui.tsx", ui],
    ["Dropdown.tsx", dropdown],
    ["Select.tsx", select],
    ["ConfirmDialog.tsx", confirm],
  ]) {
    const matches = [...source.matchAll(new RegExp(LEGACY_USAGE_PATTERN.source, "g"))].map((match) => match[0]);
    assert.deepEqual(matches, [], `${name} must not use legacy palette, font or label classes`);
  }
  for (const [name, source] of [
    ["ui.tsx", ui],
    ["Dropdown.tsx", dropdown],
    ["Select.tsx", select],
    ["ConfirmDialog.tsx", confirm],
  ]) {
    assert.doesNotMatch(source, /(?<!-)\bfocus:(?=\S)/, `${name} must use keyboard-only :focus-visible`);
  }
  assert.match(
    ui,
    /const focusRingOffset =[\s\S]*?focus-visible:border-border-accent[\s\S]*?focus-visible:\[outline:var\(--focus-ring-width\)_solid_var\(--color-focus-ring\)\][\s\S]*?focus-visible:\[outline-offset:var\(--space-2\)\]/,
  );
  assert.match(
    ui,
    /const focusRingFlush =[\s\S]*?focus-visible:border-border-accent[\s\S]*?focus-visible:\[outline:none\][\s\S]*?focus-visible:shadow-\[0_0_0_var\(--focus-ring-width\)_var\(--color-focus-ring\)\]/,
  );
  assert.doesNotMatch(
    ui,
    /focus-visible:\[[^\]]+\]!/,
    "focus utilities must not rely on !important because the global outline lives in @layer base",
  );
  for (const role of [
    "type-ui-page-title",
    "type-ui-modal-title",
    "type-ui-section-title",
    "type-ui-label-strong",
    "type-ui-body",
    "type-ui-caption",
    "type-ui-control-sm",
    "type-ui-control-md",
    "type-mono-code-path",
    "type-mono-keycap-metadata",
  ]) {
    assert.ok(ui.includes(role), `ui.tsx must use design typography role ${role}`);
  }
  assertIncludes(
    ui,
    [
      "border-transparent bg-accent text-accent-ink enabled:hover:bg-accent-hover",
      "${controlBorderClass(on)} bg-control text-text-primary enabled:hover:border-border-control enabled:hover:bg-elevated",
      "border-transparent text-text-secondary enabled:hover:bg-overlay-hover enabled:hover:text-text-primary",
      "border-transparent bg-danger text-canvas enabled:hover:brightness-110",
    ],
    "Button variants",
  );
  assertIncludes(
    exportedBlock(ui, "Button"),
    [
      "h-[var(--height-control-sm)] px-2.5 gap-1.5 type-ui-control-sm",
      "h-[var(--height-control-md)] px-3.5 gap-2 type-ui-control-md",
      "focusRingOffset",
      "on?: SurfaceOn",
      "useSurfaceOn(on)",
      "variantClasses(variant, surfaceOn)",
      "disabled:text-text-disabled",
    ],
    "Button",
  );
  assertIncludes(
    exportedBlock(ui, "Checkbox"),
    [
      "rounded-sm",
      "border-border-accent bg-accent-soft text-text-primary",
      "${controlBorderClass(surfaceOn)} bg-transparent text-transparent enabled:hover:border-border-control enabled:hover:bg-overlay-hover",
      "focusRingOffset",
      "on?: SurfaceOn",
      "useSurfaceOn(on)",
    ],
    "Checkbox",
  );
  assertIncludes(
    exportedBlock(ui, "Toggle"),
    [
      "bg-accent",
      "bg-control shadow-[inset_0_0_0_var(--border-width)_var(--color-border-strong)]",
      "bg-control shadow-[inset_0_0_0_var(--border-width)_var(--color-border-control)]",
      "bg-accent-ink",
      "bg-text-secondary",
      "focusRingOffset",
      "on?: SurfaceOn",
      "useSurfaceOn(on)",
    ],
    "Toggle",
  );
  assertIncludes(
    exportedBlock(ui, "Badge"),
    ["rounded-sm", "type-mono-keycap-metadata uppercase"],
    "Badge",
  );
  assertIncludes(
    ui,
    ["bg-elevated text-text-secondary", "bg-canvas text-text-secondary"],
    "Badge tones",
  );
  assertIncludes(
    exportedBlock(ui, "Modal"),
    [
      "rounded-xl border border-border-overlay bg-overlay text-text-primary",
      "shadow-[0_var(--space-16)_var(--space-40)_var(--color-shadow),0_var(--space-2)_var(--space-8)_var(--color-shadow-soft)]",
      "border-b border-border-subtle",
      "type-ui-modal-title text-text-primary",
      "border-t border-border-subtle",
    ],
    "Modal",
  );
  assertIncludes(
    exportedBlock(ui, "Overlay"),
    ["bg-scrim"],
    "Overlay",
  );
  assertIncludes(
    exportedBlock(ui, "Progress"),
    ["bg-control", "bg-accent"],
    "Progress",
  );
  assertIncludes(
    exportedBlock(ui, "ColorModal"),
    ["var(--color-elevated)", "type-mono-code-path", "type-ui-body"],
    "ColorModal",
  );
  assertIncludes(exportedBlock(confirm, "ConfirmDialog"), ["type-ui-body text-text-primary"], "ConfirmDialog");
});

test("bordered controls follow the modal overlay surface and disabled state contract", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");
  const select = readFileSync("src/components/Select.tsx", "utf8");
  assert.match(ui, /const SurfaceContext = createContext<SurfaceOn>\("surface"\)/);
  assert.match(
    ui,
    /export function useSurfaceOn\(on\?: SurfaceOn\): SurfaceOn \{\s*const contextOn = useContext\(SurfaceContext\);\s*return on \?\? contextOn;\s*\}/,
    "useSurfaceOn must always call useContext before falling back to the prop",
  );
  assert.match(
    ui,
    /export function controlBorderClass\(on: SurfaceOn\): string \{\s*return on === "surface" \? "border-border-strong" : "border-border-control";/,
    "controlBorderClass must use border-control on elevated and overlay surfaces",
  );
  assert.match(
    ui,
    /function fieldHoverClass\(on: SurfaceOn\): string \{\s*return on === "surface" \? "enabled:hover:border-border-control" : "enabled:hover:bg-elevated";\s*\}/,
    "fieldHoverClass must guard hover with enabled:",
  );
  assert.match(
    ui,
    /case "secondary":\s*return `\$\{controlBorderClass\(on\)\} bg-control text-text-primary enabled:hover:border-border-control enabled:hover:bg-elevated`;/,
    "secondary Button must use the resolved surface border",
  );
  for (const name of ["Button", "Checkbox", "Toggle", "Input", "Textarea", "CardButton", "Radio"]) {
    const block = exportedBlock(ui, name);
    assert.match(block, /on\?: SurfaceOn/, `${name} must accept an on surface prop`);
  }
  for (const name of ["Button", "Checkbox", "Toggle", "Input", "Textarea", "Radio"]) {
    assert.match(exportedBlock(ui, name), /useSurfaceOn\(on\)/, `${name} must consume the modal surface context`);
  }
  assert.match(exportedBlock(ui, "Input"), /controlBorderClass\(surfaceOn\)/);
  assert.match(exportedBlock(ui, "Input"), /fieldHoverClass\(surfaceOn\)/);
  assert.match(exportedBlock(ui, "Textarea"), /controlBorderClass\(surfaceOn\)/);
  assert.match(exportedBlock(ui, "Checkbox"), /controlBorderClass\(surfaceOn\)/);
  assert.match(exportedBlock(ui, "Radio"), /controlBorderClass\(surfaceOn\)/);
  assert.match(exportedBlock(ui, "Toggle"), /var\(--color-border-control\)/);
  for (const name of ["Panel", "CardButton"]) {
    const block = exportedBlock(ui, name);
    assert.match(
      block,
      /const surfaceOn: SurfaceOn = surface === "raised" \? "elevated" : "surface";|const ownSurface: SurfaceOn = surface === "raised" \? "elevated" : "surface";/,
      `${name} must derive its surface context from its own surface prop`,
    );
    assert.match(block, /<SurfaceContext\.Provider value=\{(?:surfaceOn|ownSurface)\}>/, `${name} must provide its surface context`);
  }
  assert.match(exportedBlock(ui, "CardButton"), /const borderSurface = on \?\? ownSurface;/);
  assert.match(exportedBlock(ui, "CardButton"), /controlBorderClass\(borderSurface\)/);
  assert.match(select, /import \{[^}]*controlBorderClass[^}]*useSurfaceOn/);
  assert.match(select, /on\?: SurfaceOn/);
  assert.match(select, /useSurfaceOn\(on\)/);
  assert.match(select, /controlBorderClass\(surfaceOn\)/);
  assert.match(
    select,
    /open\s*\?\s*"border-border-accent shadow-\[inset_0_0_0_var\(--border-width\)_var\(--color-border-accent\)\]"\s*:\s*`\$\{controlBorderClass\(surfaceOn\)\} enabled:hover:border-border-control enabled:hover:bg-elevated`/,
    "Select trigger must keep the open accent border and guard closed hover states",
  );
  const modal = exportedBlock(ui, "Modal");
  assert.match(modal, /<SurfaceContext\.Provider value="overlay">/);
  assert.match(
    modal,
    /<SurfaceContext\.Provider value="overlay">[\s\S]*?\{children\}[\s\S]*?\{footer\}[\s\S]*?<\/SurfaceContext\.Provider>/,
    "Modal body and footer must inherit the overlay surface",
  );
  for (const name of ["Button", "IconButton", "TextButton", "CardButton", "Input", "Textarea", "Checkbox", "PillFilter", "NavItem"]) {
    assert.match(exportedBlock(ui, name), /disabled:text-text-disabled/, `${name} must apply the disabled text token`);
  }
  for (const name of ["IconButton", "TextButton", "Checkbox", "Radio", "CardButton", "PillFilter", "NavItem"]) {
    assert.match(exportedBlock(ui, name), /enabled:hover:/, `${name} hover must be guarded by enabled:`);
  }
  assert.match(
    ui,
    /function variantClasses\(variant: Variant, on: SurfaceOn\): string \{[\s\S]*?enabled:hover:/,
    "Button variants hover must be guarded by enabled:",
  );
});

test("keyboard and overlay contracts preserved", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");

  const tabs = exportedBlock(ui, "Tabs");
  assert.match(tabs, /role="tablist"/);
  assert.match(tabs, /role="tab"/);

  const modal = exportedBlock(ui, "Modal");
  assert.match(modal, /keydown/);
  assert.match(modal, /Escape/);
  assert.match(modal, /<Overlay z=\{40\}/);

  const overlay = exportedBlock(ui, "Overlay");
  assert.match(overlay, /"z-40"/);
  assert.match(overlay, /"z-50"/);

  const css = readFileSync("src/styles.css", "utf8");
  assert.match(
    css,
    /@layer base\s*\{\s*:focus-visible\s*\{[^}]*outline:\s*var\(--focus-ring-width\) solid var\(--color-focus-ring\);[^}]*outline-offset:\s*var\(--space-2\);/,
    "global focus-visible outline must use the focus tokens inside @layer base",
  );

  const options = readFileSync("src/pages/OptionsDialog.tsx", "utf8");
  assert.match(options, /<Panel as="fieldset"/);
  assert.match(options, /<label\b[\s\S]*?<Radio\b/);
  assert.doesNotMatch(options, /role="radio"/);
  assert.match(options, /g\.kind === "all"/);
  const radioTag = options.match(/<Radio\b[\s\S]*?\/>/)?.[0] ?? "";
  assertIncludes(
    radioTag,
    [
      "name={g.id}",
      "value={o.id}",
      "checked={checked}",
      "disabled={g.kind === \"all\"}",
      "aria-describedby={descriptionId}",
      "onClick={() => {",
    ],
    "OptionsDialog Radio",
  );
  const radioClick = radioTag.match(/onClick=\{\(\) => \{([\s\S]*?)\}\}/)?.[1] ?? "";
  assert.match(
    radioClick,
    /if \(checked && g\.kind === "atMostOne"\) toggle\(g, o\);/,
    "OptionsDialog Radio onClick must keep the atMostOne deselect branch inside the handler",
  );
  const checkboxTag = options.match(/<Checkbox\b[\s\S]*?\/>/)?.[0] ?? "";
  assertIncludes(
    checkboxTag,
    [
      "checked={checked}",
      "disabled={g.kind === \"all\"}",
      "label={o.name}",
      "aria-describedby={descriptionId}",
    ],
    "OptionsDialog Checkbox",
  );
  assert.match(options, /id=\{descriptionId\}/);
});

test("confirmation dialogs use the shared in-app alert dialog", () => {
  const ui = readFileSync("src/components/ui.tsx", "utf8");
  assert.doesNotMatch(ui, /@tauri-apps\/plugin-dialog/);
  assert.doesNotMatch(ui, /export function confirmDialog\b/);
  const button = exportedBlock(ui, "Button");
  assert.match(button, /export const Button = forwardRef/);
  assert.match(button, /<button\b/);
  assert.match(button, /ref=\{ref\}/);
  const modal = exportedBlock(ui, "Modal");
  assert.match(modal, /role\?: "dialog" \| "alertdialog"/);
  assert.match(modal, /role = "dialog"/);
  assert.match(modal, /aria-labelledby=\{titleId\}/);
  assert.match(modal, /aria-describedby=\{describedBy\}/);
  assert.match(modal, /<h2 id=\{titleId\}/);

  const dialog = readFileSync("src/components/ConfirmDialog.tsx", "utf8");
  assert.doesNotMatch(dialog, /@tauri-apps\/plugin-dialog/);
  assert.match(dialog, /export function confirmDialog\b/);
  assert.match(dialog, /export function ConfirmHost\b/);
  const confirm = exportedBlock(dialog, "ConfirmDialog");
  assert.match(confirm, /<Modal\b/);
  assert.match(confirm, /role="alertdialog"/);
  assert.match(confirm, /whitespace-pre-line/);
  assert.match(confirm, /cancelRef\.current\?\.focus\(\)/);
  assert.match(confirm, /previous\?\.focus\(\)/);
  assertIncludes(confirm, ['t("common.action.cancel")', 'variant="danger"', "onClose={onCancel}"], "ConfirmDialog");

  const main = readFileSync("src/main.tsx", "utf8");
  assert.match(main, /<ConfirmHost\s*\/>/);
});

test("deferred UI minor follow-ups use primitive contracts", () => {
  const shell = readFileSync("src/components/Shell.tsx", "utf8");
  const keybinds = readFileSync("src/pages/KeybindsPage.tsx", "utf8");
  const options = readFileSync("src/pages/OptionsDialog.tsx", "utf8");
  const mcm = readFileSync("src/pages/McmPage.tsx", "utf8");
  const setup = readFileSync("src/pages/SetupScreen.tsx", "utf8");
  const tweaks = readFileSync("src/pages/TweaksPage.tsx", "utf8");

  assert.match(
    shell,
    /<TextButton[\s\S]*?tone="dim"[\s\S]*?underline=\{false\}[\s\S]*?onClick=\{\(\) => setPage\("settings"\)\}/,
  );
  assert.doesNotMatch(shell, /text-dim hover:text-muted/);
  assert.match(shell, /shrink! justify-start! gap-2!/);
  assert.match(shell, /<LaunchTargetTrigger\b/, "topbar launch target must use the shared trigger");
  assert.doesNotMatch(shell, /rounded-r-none!|rounded-l-none!/, "split Run trigger seams must stay removed");

  for (const [name, source, toggle] of [
    ["Shell", shell, "setCopy"],
    ["KeybindsPage", keybinds, "setOnlyActive"],
    ["McmPage", mcm, "setShowText"],
  ]) {
    assert.doesNotMatch(
      source,
      /<label\b(?:(?!<\/label>)[\s\S])*<Checkbox\b/,
      `${name} must not wrap Checkbox in a label element`,
    );
    assert.ok(
      source.includes(`onClick={() => ${toggle}((value) => !value)}`),
      `${name} checkbox text wrapper must toggle explicitly`,
    );
  }

  assertIncludes(
    openingTag(options, "SectionTitle", 'as="h3"'),
    ['as="h3"', 'className="mb-0!"'],
    "OptionsDialog SectionTitle",
  );
  const keybindsSectionTitle = openingTag(keybinds, "SectionTitle", "keybinds.conflictOnly");
  assert.ok(keybindsSectionTitle, "KeybindsPage must render the conflict SectionTitle");
  assertIncludes(
    keybindsSectionTitle,
    ["secondary={", 'source === "game"', 't("keybinds.conflictOnly")'],
    "KeybindsPage SectionTitle secondary",
  );
  assert.doesNotMatch(keybinds, /font-sans text-xs font-normal normal-case tracking-normal text-dim/);
  assertIncludes(openingTag(mcm, "SectionTitle", "truncate"), ["truncate"], "McmPage SectionTitle");

  assertIncludes(
    openingTag(options, "Panel", 'as="fieldset"'),
    ['as="fieldset"', 'surface="inset"', "key={g.id}", 'className="p-3!"'],
    "OptionsDialog option group Panel",
  );
  assertIncludes(
    openingTag(options, "Panel", 'surface="canvas"'),
    [
      'surface="canvas"',
      'className="flex aspect-video items-center justify-center overflow-hidden p-0!"',
    ],
    "OptionsDialog preview Panel",
  );
  assertIncludes(
    openingTag(setup, "CardButton", 'surface={active ? "raised" : "panel"}'),
    ['surface={active ? "raised" : "panel"}', "selected={active}"],
    "SetupScreen detected game CardButton",
  );
  assertIncludes(
    openingTag(setup, "Panel", 'surface="raised"'),
    ['surface="raised"', "selected", 'aria-current="true"'],
    "SetupScreen manual game Panel",
  );
  assertIncludes(
    openingTag(tweaks, "CardButton", 'surface="raised"'),
    ['surface="raised"', 'className="hover:border-accent/60"'],
    "TweaksPage import CardButton",
  );
  assert.doesNotMatch(tweaks, /bg-raised!/);

  assertIncludes(
    openingTag(mcm, "span", "max-w-full truncate"),
    [
      'className="block max-w-full truncate type-mono-code-path text-text-tertiary"',
      "title={dir ?? undefined}",
    ],
    "McmPage empty directory path",
  );
});

test("source guard flags raw controls and off-scale sizes outside primitives", () => {
  assert.equal(GRANDFATHERED.size, 0, "all screens must be migrated out of GRANDFATHERED");
  const offending = [
    '    <input value={name} onChange={(e) => setName(e.target.value)} />',
    "    <textarea value={notes} />",
    "    <select value={kind} />",
    "    <button onClick={() => save()}>Save</button>",
    '    <div className="text-[13px] font-display text-2xl text-4xl">Heading</div>',
    '    <div className="rounded-lg border border-border-subtle bg-surface p-4">Panel</div>',
  ].join("\n");
  const violations = findViolations(new Map([["src/pages/Example.tsx", offending]]));
  assert.equal(violations.filter((v) => v.rule === "raw-control").length, 4);
  assert.equal(violations.filter((v) => v.rule === "off-scale-text").length, 3);
  assert.equal(violations.filter((v) => v.rule === "duplicated-panel").length, 1);
  assert.equal(violations.filter((v) => v.rule === "legacy-usage").length, 1);

  const legacyFixture = [
    '<div className="bg-panel text-muted border-line font-display label-caps font-sans">x</div>',
    '<div className="bg-raised bg-hover bg-line bg-line-strong border-line-strong text-text text-dim divide-line">y</div>',
    '<div style={{ color: "var(--color-bg)", fontFamily: "var(--font-display)" }}>Segoe UI Barlow Condensed Roboto Condensed IBM Plex Mono</div>',
  ].join("\n");
  const legacyViolations = findViolations(new Map([["src/pages/Legacy.tsx", legacyFixture]])).filter(
    (v) => v.rule === "legacy-usage",
  );
  assert.equal(legacyViolations.length, 20, "every retired class, token and font name must be reported");

  const multilinePanel = new Map([
    [
      "src/pages/ExampleMultiline.tsx",
      [
        "    <div",
        "      className={`mt-4 rounded-lg border border-border-subtle ${",
        '        active ? "border-accent bg-elevated" : "bg-surface"',
        "      }`}",
        "    >",
        "      content",
        "    </div>",
      ].join("\n"),
    ],
  ]);
  const multilineViolations = findViolations(multilinePanel);
  assert.equal(multilineViolations.filter((v) => v.rule === "duplicated-panel").length, 1);
  assert.equal(multilineViolations.filter((v) => v.rule === "legacy-usage").length, 0);

  const separateTags = new Map([
    [
      "src/pages/ExampleSeparate.tsx",
      '<div className="rounded-lg border border-border-subtle"></div>\n<div className="bg-surface"></div>',
    ],
  ]);
  assert.deepEqual(findViolations(separateTags), []);

  const skipped = new Map([
    [
      "src/components/ui.tsx",
      '<input />\n<button>x</button>\n<div className="rounded-lg border bg-surface" />\n<p className="text-[13px]">x</p>',
    ],
    ["src/pages/FutureScreen.tsx", '<button className="text-[13px]">x</button>'],
  ]);
  assert.deepEqual(findViolations(skipped, { grandfathered: new Set(["src/pages/FutureScreen.tsx"]) }), []);

  const exceptionFixtures = new Map([
    ["src/components/ModFileTree.tsx", '<button className="flex w-full">row</button>'],
    [
      "src/pages/TweaksPage.tsx",
      '<input\n type="range"\n value={value}\n onChange={(e) => set(e.target.value)}\n />',
    ],
  ]);
  assert.deepEqual(findViolations(exceptionFixtures, { grandfathered: new Set() }), []);

  const caught = new Map([
    [
      "src/pages/TweaksPage.tsx",
      '<input type="number" value={count} onChange={(e) => setCount(e.target.value)} />',
    ],
    ["src/components/Shell.tsx", '<span className="text-[13px]">detail</span>'],
  ]);
  const caughtViolations = findViolations(caught, { grandfathered: new Set() });
  assert.deepEqual(
    caughtViolations.map((violation) => violation.rule).sort(),
    ["off-scale-text", "raw-control"],
  );

  const files = execFileSync("git", ["ls-files", "src"], { encoding: "utf8" })
    .split("\n")
    .filter((file) => file.endsWith(".tsx"));
  const contentByFile = new Map(files.map((file) => [file, readFileSync(file, "utf8")]));
  const real = findViolations(contentByFile);
  assert.deepEqual(real, [], `UI standard violations: ${JSON.stringify(real)}`);
});

test("app source contains no legacy palette, typography or font names", () => {
  const files = execFileSync("git", ["ls-files", "src"], { encoding: "utf8" })
    .split("\n")
    .filter(Boolean)
    .filter((file) => /\.(?:tsx?|mjs|css)$/.test(file));
  const violations = [];
  for (const file of files) {
    const lines = readFileSync(file, "utf8").split("\n");
    lines.forEach((line, index) => {
      for (const match of line.matchAll(new RegExp(LEGACY_USAGE_PATTERN.source, "g"))) {
        violations.push({ file, line: index + 1, match: match[0] });
      }
    });
  }
  assert.deepEqual(violations, [], `legacy palette or font usage remains: ${JSON.stringify(violations)}`);
});

test("styles.css removes legacy tokens and draws the app on the canvas surface", () => {
  const css = readFileSync("src/styles.css", "utf8");
  for (const legacy of [
    "--color-bg:",
    "--color-panel:",
    "--color-raised:",
    "--color-hover:",
    "--color-line:",
    "--color-line-strong:",
    "--color-text:",
    "--color-muted:",
    "--color-dim:",
    "--font-sans:",
    "--font-display:",
    ".label-caps",
    "Segoe UI",
    "Barlow Condensed",
    "Roboto Condensed",
    "IBM Plex Mono",
  ]) {
    assert.equal(css.includes(legacy), false, `styles.css must not define legacy ${legacy}`);
  }
  assert.match(css, /body\s*\{[^}]*background:\s*var\(--color-canvas\)/);
  assert.match(css, /body\s*\{[^}]*color:\s*var\(--color-text-primary\)/);
  assert.match(css, /body\s*\{[^}]*font-family:\s*"Inter Variable", var\(--font-ui\)/);
  assert.match(css, /@layer utilities\s*\{[\s\S]*?\.font-ui\s*\{[^}]*Inter Variable[\s\S]*?\.font-mono\s*\{[^}]*JetBrains Mono Variable/);
  const app = readFileSync("src/App.tsx", "utf8");
  assert.match(app, /<main className="[^"]*\bbg-canvas\b/, "main must paint the canvas surface");
});

test("migrated screens use design typography roles and semantic color tokens", () => {
  const screens = execFileSync("git", ["ls-files", "src"], { encoding: "utf8" })
    .split("\n")
    .filter(Boolean)
    .filter((file) => file.endsWith(".tsx"));
  let checked = 0;
  for (const file of screens) {
    const source = readFileSync(file, "utf8");
    if (!source.includes("className=")) continue;
    checked += 1;
    assert.match(source, /\btype-(?:ui|mono)-[a-z-]+/, `${file} must use design typography roles`);
    assert.match(source, /\btext-text-(?:primary|secondary|tertiary|disabled)\b/, `${file} must use semantic text tokens`);
    assert.doesNotMatch(source, /\btext-(?:xs|sm|base|lg|xl|2xl|3xl|4xl)\b/, `${file} must not use off-role text sizes`);
  }
  assert.ok(checked > 0, "migrated visual TSX files must be discovered from git ls-files");
});
