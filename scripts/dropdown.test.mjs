import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  clampDropdownMinWidth,
  computeDropdownPosition,
  edgeActiveIndex,
  initialActiveIndex,
  nextActiveIndex,
  shouldRestoreFocus,
  typeaheadIndex,
} from "../src/components/dropdown-logic.ts";

const viewport = { width: 1000, height: 800 };

test("computeDropdownPosition places below an anchor when space allows", () => {
  const result = computeDropdownPosition({
    anchor: { left: 100, top: 80, right: 200, bottom: 120, width: 100, height: 40 },
    menuHeight: 200,
    menuWidth: 150,
    viewport,
    align: "start",
  });
  assert.equal(result.placement, "bottom");
  assert.equal(result.left, 100);
  assert.equal(result.top, 124);
  assert.equal(result.maxHeight, 800 - 120 - 4 - 8);
});

test("computeDropdownPosition flips above when below space is short and above has more", () => {
  const result = computeDropdownPosition({
    anchor: { left: 100, top: 700, right: 200, bottom: 740, width: 100, height: 40 },
    menuHeight: 200,
    menuWidth: 150,
    viewport,
    align: "start",
  });
  assert.equal(result.placement, "top");
  assert.equal(result.maxHeight, 700 - 4 - 8);
  assert.equal(result.top, 700 - 4 - 200);
});

test("computeDropdownPosition keeps bottom and caps height when neither side fits", () => {
  const result = computeDropdownPosition({
    anchor: { left: 100, top: 120, right: 200, bottom: 160, width: 100, height: 40 },
    menuHeight: 250,
    menuWidth: 150,
    viewport: { width: 1000, height: 300 },
    align: "start",
  });
  assert.equal(result.placement, "bottom");
  assert.equal(result.maxHeight, 300 - 160 - 4 - 8);
  assert.equal(result.top, 164);
  assert.ok(result.top + result.maxHeight <= 300 - 8);
});

test("computeDropdownPosition flips above and clamps to the top margin when capped", () => {
  const result = computeDropdownPosition({
    anchor: { left: 100, top: 150, right: 200, bottom: 190, width: 100, height: 40 },
    menuHeight: 250,
    menuWidth: 150,
    viewport: { width: 1000, height: 300 },
    align: "start",
  });
  assert.equal(result.placement, "top");
  assert.equal(result.maxHeight, 150 - 4 - 8);
  assert.equal(result.top, 8);
});

test("computeDropdownPosition aligns end and clamps horizontally", () => {
  const anchor = { left: 100, top: 40, right: 300, bottom: 80, width: 200, height: 40 };
  const end = computeDropdownPosition({
    anchor,
    menuHeight: 100,
    menuWidth: 150,
    viewport: { width: 400, height: 800 },
    align: "end",
  });
  assert.equal(end.left, 150);

  const leftEdge = computeDropdownPosition({
    anchor: { ...anchor, left: 2, right: 202 },
    menuHeight: 100,
    menuWidth: 150,
    viewport: { width: 400, height: 800 },
    align: "start",
  });
  assert.equal(leftEdge.left, 8);

  const rightEdgeStart = computeDropdownPosition({
    anchor: { ...anchor, left: 950, right: 999 },
    menuHeight: 100,
    menuWidth: 150,
    viewport,
    align: "start",
  });
  assert.equal(rightEdgeStart.left, 1000 - 8 - 150);

  const rightEdgeEnd = computeDropdownPosition({
    anchor: { ...anchor, left: 909, right: 999, width: 90 },
    menuHeight: 100,
    menuWidth: 150,
    viewport,
    align: "end",
  });
  assert.equal(rightEdgeEnd.left, 1000 - 8 - 150);
});

test("computeDropdownPosition uses anchor width when menuWidth is omitted", () => {
  const result = computeDropdownPosition({
    anchor: { left: 900, top: 40, right: 990, bottom: 80, width: 90, height: 40 },
    menuHeight: 100,
    viewport,
    align: "end",
  });
  assert.equal(result.left, 900);
});

test("initialActiveIndex prefers checked enabled items, then the first enabled item", () => {
  assert.equal(initialActiveIndex([{ label: "a" }, { label: "b", checked: true }]), 1);
  assert.equal(
    initialActiveIndex([{ label: "a" }, { label: "b", checked: true, disabled: true }, { label: "c" }]),
    0,
  );
  assert.equal(initialActiveIndex([{ label: "a", disabled: true }, { label: "b" }]), 1);
  assert.equal(initialActiveIndex([{ label: "a", disabled: true }]), null);
  assert.equal(initialActiveIndex([]), null);
});

test("nextActiveIndex wraps and skips disabled items", () => {
  const items = [
    { label: "a" },
    { label: "b", disabled: true },
    { label: "c" },
    { label: "d", disabled: true },
  ];
  assert.equal(nextActiveIndex(items, 0, 1), 2);
  assert.equal(nextActiveIndex(items, 2, 1), 0);
  assert.equal(nextActiveIndex(items, 0, -1), 2);
  assert.equal(nextActiveIndex(items, 2, -1), 0);
  assert.equal(nextActiveIndex(items, null, 1), 0);
  assert.equal(nextActiveIndex(items, null, -1), 2);
  assert.equal(nextActiveIndex([{ label: "a", disabled: true }], null, 1), null);
  assert.equal(nextActiveIndex(items, 0, 0), 0);
});

test("edgeActiveIndex jumps to the first or last enabled item", () => {
  const items = [
    { label: "a", disabled: true },
    { label: "b" },
    { label: "c" },
    { label: "d", disabled: true },
  ];
  assert.equal(edgeActiveIndex(items, false), 1);
  assert.equal(edgeActiveIndex(items, true), 2);
  assert.equal(edgeActiveIndex([{ label: "a", disabled: true }], false), null);
  assert.equal(edgeActiveIndex([{ label: "a", disabled: true }], true), null);
});

test("typeaheadIndex matches Latin and Cyrillic labels case-insensitively, skipping disabled", () => {
  const items = [
    { label: "Open" },
    { label: "Открыть", disabled: true },
    { label: "Отмена" },
    { label: "Options" },
    { label: "Close" },
  ];
  assert.equal(typeaheadIndex(items, "op", -1), 0);
  assert.equal(typeaheadIndex(items, "O", 0), 3);
  assert.equal(typeaheadIndex(items, "ОТ", -1), 2);
  assert.equal(typeaheadIndex(items, "рус", -1), null);
  assert.equal(typeaheadIndex([...items, { label: "Русский" }], "рус", -1), 5);
  assert.equal(typeaheadIndex(items, "", -1), null);
  assert.equal(typeaheadIndex(items, "zzz", -1), null);
});

test("typeaheadIndex prefers a prefix match over an earlier substring match", () => {
  const items = [{ label: "Reopen" }, { label: "Open" }, { label: "Move up" }];
  assert.equal(typeaheadIndex(items, "open", -1), 1);
  assert.equal(typeaheadIndex(items, "up", -1), 2);
  assert.equal(typeaheadIndex(items, "up", 2), 2);
});

test("clampDropdownMinWidth caps trigger width at 352px and viewport margin", () => {
  assert.equal(clampDropdownMinWidth(600, 1000), 352);
  assert.equal(clampDropdownMinWidth(600, 300), 284);
  assert.equal(clampDropdownMinWidth(120, 1000), 120);
  assert.equal(clampDropdownMinWidth(600, 100), 84);
  assert.equal(clampDropdownMinWidth(0, 1000), 0);
});

test("shouldRestoreFocus is true only for escape and select", () => {
  assert.equal(shouldRestoreFocus("escape"), true);
  assert.equal(shouldRestoreFocus("select"), true);
  assert.equal(shouldRestoreFocus("outside"), false);
  assert.equal(shouldRestoreFocus("tab"), false);
  assert.equal(shouldRestoreFocus("blur"), false);
  assert.equal(shouldRestoreFocus("toggle"), false);
  assert.equal(shouldRestoreFocus("resize"), false);
  assert.equal(shouldRestoreFocus("scroll"), false);
});

test("Dropdown source owns portal surface, ARIA wiring and focus policy", () => {
  const source = readFileSync("src/components/Dropdown.tsx", "utf8");
  assert.match(source, /export function Dropdown\b/);
  assert.match(source, /export function useDropdown\b/);
  assert.match(source, /export (type|interface) DropdownItem\b/);
  assert.match(source, /createPortal\(/);
  assert.match(source, /role=\{role\}/);
  assert.match(source, /aria-activedescendant=/);
  assert.match(source, /aria-selected=/);
  assert.match(source, /aria-checked=/);
  assert.match(source, /aria-disabled=/);
  assert.match(source, /aria-haspopup/);
  assert.match(source, /aria-expanded/);
  assert.match(source, /aria-controls/);
  assert.match(source, /shouldRestoreFocus/);
  assert.match(source, /nextActiveIndex/);
  assert.match(source, /edgeActiveIndex/);
  assert.match(source, /typeaheadIndex/);
  assert.match(source, /initialActiveIndex/);
  assert.match(source, /computeDropdownPosition/);
  assert.match(source, /clampDropdownMinWidth/);
  assert.match(source, /shouldRestoreFocus\(reason\)/);
  assert.match(source, /\[active, menuId\]/);
  assert.doesNotMatch(source, /\[active, items, menuId\]/);
  assert.match(source, /scrollIntoView/);
  assert.match(source, /pointerdown/);
  assert.match(source, /Escape/);
  assert.match(source, /Tab/);
  for (const token of [
    "bg-overlay",
    "border border-border-overlay",
    "rounded-lg",
    "shadow-[0_8px_24px_var(--color-shadow),0_2px_4px_var(--color-shadow-soft)]",
    "max-w-[min(352px,calc(100vw-16px))]",
    "h-9 px-2.5 text-sm",
    "h-7 px-2 text-xs",
    "bg-accent-soft",
    "bg-overlay-hover",
    "text-text-primary",
    "text-text-disabled",
    "shadow-[inset_0_0_0_2px_var(--color-focus-ring)]",
  ]) {
    assert.ok(source.includes(token), `Dropdown.tsx must include ${JSON.stringify(token)}`);
  }
  assert.doesNotMatch(source, /focus:border-accent|focus:outline-none/);
});

test("Select is a listbox wrapper over Dropdown without legacy Menu", () => {
  const source = readFileSync("src/components/Select.tsx", "utf8");
  assert.match(source, /from "\.\/Dropdown"/);
  assert.match(source, /<Dropdown\b/);
  assert.match(source, /role="listbox"/);
  assert.match(source, /\{\.\.\.triggerProps\}/);
  assert.match(source, /dropdown-trigger/);
  assert.match(source, /useMemo/);
  assert.match(source, /max-w-full/);
  assert.match(source, /min-w-0 flex-1 truncate/);
  assert.match(source, /checked: option\.value === value/);
  assert.match(source, /disabled: option\.disabled/);
  assert.doesNotMatch(source, /<Menu\b/);
  assert.doesNotMatch(source, /from "\.\/Menu"/);
  assert.doesNotMatch(source, /focus-visible:|focus:border-accent|focus:outline-none/);
});

test("Shell profile and run menus use shared Dropdown triggers", () => {
  const source = readFileSync("src/components/Shell.tsx", "utf8");
  assert.match(source, /import \{[^}]*\bDropdown\b[^}]*\} from "\.\/Dropdown"/);
  assert.match(source, /\bDropdownItem\b/);
  assert.equal((source.match(/<Dropdown\b/g) ?? []).length, 2, "Shell must render profile and run menus through Dropdown");
  assert.equal(
    (source.match(/trigger=\{\(triggerProps\) => \(/g) ?? []).length,
    2,
    "both Shell menus must use Dropdown render-prop triggers",
  );
  assert.equal(
    (source.match(/\.\.\.triggerProps/g) ?? []).length,
    2,
    "profile Button and run IconButton must receive shared trigger ref/ARIA props",
  );
  assert.equal((source.match(/role="menu"/g) ?? []).length, 2, "both Shell menus must keep menu role");
  assert.match(source, /role="menu"\s+align="start"\s+size="md"/);
  assert.match(source, /role="menu"\s+align="end"\s+size="md"/);
  assert.doesNotMatch(source, /from "\.\/Menu"/);
  assert.doesNotMatch(source, /<Menu\b/);
  assert.doesNotMatch(source, /\bopenMenu\b/);
  assert.doesNotMatch(source, /\bsetAnchor\b/);
  assert.doesNotMatch(source, /\bsetRunAnchor\b/);
  assert.doesNotMatch(source, /\brunTrigger\b/);
  assert.doesNotMatch(source, /\brunTriggerButton\b/);
  assert.doesNotMatch(source, /querySelector/);
  assert.doesNotMatch(source, /getBoundingClientRect/);
  assert.doesNotMatch(source, /\bignore=/);
  assert.doesNotMatch(source, /\breturnFocus=/);
  for (const token of [
    "api.switchProfile",
    "api.createProfile",
    "api.renameProfile",
    "api.deleteProfile",
    "confirmDialog",
    "api.runGame",
    "api.runTool",
    "shell.profile.title",
    "shell.topbar.runMenu",
    "shell.topbar.runGame",
  ]) {
    assert.ok(source.includes(token), `Shell.tsx must preserve ${JSON.stringify(token)}`);
  }
});

test("styles.css defines dropdown semantic tokens and keyboard-only trigger ring", () => {
  const css = readFileSync("src/styles.css", "utf8");
  for (const token of [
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
  ]) {
    assert.ok(css.includes(token), `styles.css must define ${token}`);
  }
  assert.match(css, /\.dropdown-trigger:focus-visible\s*\{[^}]*outline:\s*none/);
  assert.match(css, /\.dropdown-trigger:focus-visible\s*\{[^}]*box-shadow:\s*0 0 0 2px var\(--color-focus-ring\)/);
});
