import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";
import {
  clampDropdownMinWidth,
  computeDropdownPosition,
  computeSubmenuPosition,
  edgeActiveIndex,
  initialActiveIndex,
  nextActiveIndex,
  nextTypeaheadQuery,
  shouldResetTypeahead,
  shouldRestoreFocus,
  typeaheadIndex,
} from "../src/components/dropdown-logic.mjs";
import { LEGACY_USAGE_PATTERN } from "./legacy-ui-guard.mjs";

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

test("computeSubmenuPosition opens to the right when space allows", () => {
  const result = computeSubmenuPosition({
    anchor: { left: 100, top: 200, right: 300, bottom: 228, width: 200, height: 28 },
    menuHeight: 160,
    menuWidth: 180,
    viewport: { width: 1000, height: 800 },
  });
  assert.equal(result.side, "right");
  assert.equal(result.left, 304);
  assert.equal(result.top, 196);
  assert.equal(result.maxHeight, 800 - 16);
});

test("computeSubmenuPosition flips left when the right side is short", () => {
  const result = computeSubmenuPosition({
    anchor: { left: 800, top: 200, right: 980, bottom: 228, width: 180, height: 28 },
    menuHeight: 160,
    menuWidth: 180,
    viewport: { width: 1000, height: 800 },
  });
  assert.equal(result.side, "left");
  assert.equal(result.left, 616);
  assert.equal(result.top, 196);
});

test("computeSubmenuPosition clamps to the viewport and caps height with scrolling", () => {
  const result = computeSubmenuPosition({
    anchor: { left: 150, top: 200, right: 250, bottom: 228, width: 100, height: 28 },
    menuHeight: 400,
    menuWidth: 180,
    viewport: { width: 360, height: 300 },
  });
  assert.equal(result.side, "left");
  assert.equal(result.left, 8);
  assert.equal(result.maxHeight, 300 - 16);
  assert.ok(result.top >= 8);
  assert.ok(result.top + Math.min(400, result.maxHeight) <= 300 - 8);
});

test("computeSubmenuPosition clamps top near the bottom edge", () => {
  const result = computeSubmenuPosition({
    anchor: { left: 100, top: 760, right: 300, bottom: 788, width: 200, height: 28 },
    menuHeight: 160,
    menuWidth: 160,
    viewport: { width: 1000, height: 800 },
  });
  assert.equal(result.top, 800 - 8 - 160);
});

test("computeSubmenuPosition uses a dedicated input contract and named top inset", () => {
  const logic = readFileSync("src/components/dropdown-logic.mjs", "utf8");
  const declarations = readFileSync("src/components/dropdown-logic.d.mts", "utf8");
  assert.match(logic, /const SUBMENU_TOP_INSET = 4;/);
  const body = logic.slice(
    logic.indexOf("export function computeSubmenuPosition"),
    logic.indexOf("export function initialActiveIndex"),
  );
  assert.ok(body, "computeSubmenuPosition must be exported from dropdown-logic.mjs");
  assert.match(body, /anchor\.top - SUBMENU_TOP_INSET/);
  assert.doesNotMatch(body, /\balign\b/);
  const input = declarations.match(/export interface ComputeSubmenuPositionInput \{[\s\S]*?\n\}/)?.[0] ?? "";
  assert.ok(input, "dropdown-logic.d.mts must declare ComputeSubmenuPositionInput");
  assert.match(input, /menuWidth: number;/);
  assert.doesNotMatch(input, /menuWidth\?:/);
  assert.doesNotMatch(input, /\balign\?/);
  assert.match(declarations, /computeSubmenuPosition\(input: ComputeSubmenuPositionInput\): DropdownSubmenuPosition;/);
  assert.doesNotMatch(declarations, /computeSubmenuPosition\(input: ComputeDropdownPositionInput\)/);
});

test("initialActiveIndex prefers checked enabled items, then the first enabled item", () => {
  assert.equal(initialActiveIndex([{ label: "a" }, { label: "b" }]), 0);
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

test("nextTypeaheadQuery cycles repeated same characters and extends on a different character", () => {
  const items = [{ label: "Open" }, { label: "Options" }, { label: "Overlay" }];
  let step = nextTypeaheadQuery("", "o");
  assert.deepEqual(step, { query: "o", cycle: false, extend: false });
  let active = typeaheadIndex(items, step.query, null, step.extend);
  assert.equal(active, 0);

  step = nextTypeaheadQuery(step.query, "o");
  assert.deepEqual(step, { query: "o", cycle: true, extend: false });
  active = typeaheadIndex(items, step.query, active, step.extend);
  assert.equal(active, 1, "repeated initial character must cycle to the next match");
  active = typeaheadIndex(items, step.query, active, step.extend);
  assert.equal(active, 2, "repeated initial character must keep cycling");
  active = typeaheadIndex(items, step.query, active, step.extend);
  assert.equal(active, 0, "cycling must wrap around the matches");

  step = nextTypeaheadQuery("o", "p");
  assert.deepEqual(step, { query: "op", cycle: false, extend: true });
  assert.equal(
    typeaheadIndex(items, step.query, 0, step.extend),
    0,
    "an extended query keeps a current match that still matches",
  );
  step = nextTypeaheadQuery(step.query, "t");
  assert.deepEqual(step, { query: "opt", cycle: false, extend: true });
  assert.equal(typeaheadIndex(items, step.query, 0, step.extend), 1, "extended query narrows to Options");
});

test("Arrow, Home and End clear the typeahead buffer so later typing starts fresh", () => {
  for (const key of ["ArrowDown", "ArrowUp", "Home", "End"]) {
    assert.equal(shouldResetTypeahead(key), true, `${key} must clear the typeahead buffer`);
  }
  assert.equal(shouldResetTypeahead("o"), false);
  assert.equal(shouldResetTypeahead("Enter"), false);

  const items = [{ label: "Open" }, { label: "Options" }, { label: "Close" }];
  const stale = nextTypeaheadQuery("o", "p");
  assert.equal(stale.query, "op");
  assert.equal(typeaheadIndex(items, `${stale.query}p`, -1), null);

  const resetBuffer = shouldResetTypeahead("ArrowDown") ? "" : stale.query;
  const fresh = nextTypeaheadQuery(resetBuffer, "p");
  assert.deepEqual(fresh, { query: "p", cycle: false, extend: false });
  assert.equal(typeaheadIndex(items, fresh.query, null, fresh.extend), 0);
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

test("dropdown logic is plain ESM with declarations and no .ts imports", () => {
  const logic = readFileSync("src/components/dropdown-logic.mjs", "utf8");
  const declarations = readFileSync("src/components/dropdown-logic.d.mts", "utf8");
  assert.doesNotMatch(logic, /^\s*(export\s+)?(interface|type)\s/m);
  assert.doesNotMatch(logic, /\bexport\s+(type|interface)\b/);
  for (const name of [
    "computeDropdownPosition",
    "computeSubmenuPosition",
    "clampDropdownMinWidth",
    "DROPDOWN_MAX_WIDTH",
    "initialActiveIndex",
    "nextActiveIndex",
    "edgeActiveIndex",
    "typeaheadIndex",
    "nextTypeaheadQuery",
    "shouldResetTypeahead",
    "shouldRestoreFocus",
  ]) {
    assert.match(logic, new RegExp(`export (function|const) ${name}\\b`));
    assert.ok(declarations.includes(name), `dropdown-logic.d.mts must declare ${name}`);
  }
  const dropdown = readFileSync("src/components/Dropdown.tsx", "utf8");
  assert.match(dropdown, /from "\.\/dropdown-logic\.mjs"/);
  assert.doesNotMatch(dropdown, /dropdown-logic(\.ts)?"/);
  const testSource = readFileSync("scripts/dropdown.test.mjs", "utf8");
  assert.match(testSource, /from "\.\.\/src\/components\/dropdown-logic\.mjs"/);
  assert.doesNotMatch(testSource, /dropdown-logic\.ts/);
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
  assert.match(source, /nextTypeaheadQuery/);
  assert.match(source, /shouldResetTypeahead/);
  assert.match(source, /aria-label=\{label \?\? heading\}/);
  assert.doesNotMatch(source, /aria-label=\{heading \?\? label\}/);
  assert.match(source, /initialActiveIndex/);
  assert.match(source, /computeDropdownPosition/);
  assert.match(source, /clampDropdownMinWidth/);
  assert.match(source, /shouldRestoreFocus\(reason\)/);
  assert.match(source, /\[activeId, menuId\]/);
  assert.doesNotMatch(source, /\[active, menuId\]/);
  assert.doesNotMatch(source, /\[active, items, menuId\]/);
  assert.match(source, /scrollIntoView/);
  assert.match(source, /pointerdown/);
  assert.match(source, /Escape/);
  assert.match(source, /Tab/);
  assert.match(source, /position\) return;[\s\S]*?menuEl\.focus/);
  assert.match(source, /usableReturnFocus/);
  assert.match(source, /rememberReturnFocus/);
  assert.match(source, /let rememberedReturnFocus/);
  assert.match(source, /const preserved = usableReturnFocus\(current\?\.returnFocus/);
  assert.match(source, /opts\.trigger\?\.contains\(activeElement\)/);
  assert.match(source, /rememberReturnFocus\(usableReturnFocus\(state\.returnFocus \?\? state\.trigger\)\)/);
  assert.match(source, /previousItemsRef/);
  assert.match(source, /items\.findIndex\(\(item\) => item\.key === previousKey\)/);
  assert.match(source, /function sanitizeItemKey/);
  assert.match(source, /itemDomId\(menuId, item\.key\)/);
  assert.match(source, /<Fragment key=\{item\.key\}>/);
  assert.match(source, /<div role="presentation" className=\{headingClass\}/);
  assert.match(source, /role=\{role === "menu" \? "separator" : "presentation"\}/);
  assert.match(source, /aria-hidden=\{role === "listbox" \? true : undefined\}/);
  assert.match(source, /target === window \|\| target instanceof Document/);
  assert.match(source, /trigger\.contains\(target\) \|\| target\.contains\(trigger\)/);
  assert.match(source, /resolveTabReference\(trigger, returnFocus, menuEl\)/);
  assert.match(source, /for \(let index = elements\.length - 1; index >= 0; index -= 1\)/);
  assert.match(source, /reference\.compareDocumentPosition\(el\) & Node\.DOCUMENT_POSITION_PRECEDING/);
  assert.doesNotMatch(source, /item-\$\{index\}/);
  assert.doesNotMatch(source, /<div key=\{item\.key\}>/);
  for (const token of [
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
  ]) {
    assert.ok(source.includes(token), `Dropdown.tsx must include ${JSON.stringify(token)}`);
  }
  assert.doesNotMatch(source, /inset_0_0_0_2px_var\(--color-border-accent\)/);
  assert.doesNotMatch(source, /max-h-\[calc\(100vh-16px\)\]/, "dropdown max height must use the space token");
  assert.doesNotMatch(source, /font-display|label-caps|uppercase/);
  assert.doesNotMatch(source, /focus:border-accent|focus:outline-none/);
});

// Active-descendant equivalence: menu rows stay non-focusable, the menu surface
// owns focus and the keyboard-active row renders the inset focus ring. The
// behavioral "opens on focus" path is ArrowRight/Enter/Space on that active item
// (plus hover); ui-regression.mjs exercises those open/close/focus-return flows.
test("Dropdown supports nested action submenus with ARIA and side positioning", () => {
  const source = readFileSync("src/components/Dropdown.tsx", "utf8");
  assert.match(source, /ARIA active-descendant pattern/);
  assert.match(source, /inset focus ring/);
  assert.match(source, /export type DropdownSubmenuItem = DropdownItemBase;/);
  assert.match(source, /submenu\?: DropdownSubmenuItem\[\]/);
  assert.doesNotMatch(source, /submenu\?: DropdownItem\[\]/);
  assert.match(source, /\bDropdownSubmenu\b/);
  assert.match(source, /aria-haspopup=\{item\.submenu \? "menu" : undefined\}/);
  assert.match(source, /aria-expanded=\{item\.submenu \? submenuOpen : undefined\}/);
  assert.match(source, /aria-checked=\{role === "menu" && item\.checked !== undefined \? item\.checked : undefined\}/);
  assert.match(source, /computeSubmenuPosition\(/);
  assert.match(source, /ArrowRight/);
  assert.match(source, /ArrowLeft/);
  assert.match(source, /onMouseEnter=/);
  assert.match(source, /role="menu"/);
  assert.match(source, /ChevronRight|chevron/i);
  assert.match(source, /submenuRef/);
  assert.match(source, /createPortal\(/);
  const submenuBlock = source.slice(source.indexOf("function DropdownSubmenu("), source.indexOf("const FOCUSABLE_SELECTOR"));
  assert.ok(submenuBlock, "DropdownSubmenu must be present");
  assert.doesNotMatch(submenuBlock, /"Escape"/, "Escape dismissal is owned by the root capture handler");
});

// Submenu focus ownership on hover, focus return when submenu items disappear,
// and root menu scroll closing an open submenu are exercised end-to-end by the
// browser fixtures in scripts/ui-regression.mjs.

test("Select is a listbox wrapper over Dropdown without legacy Menu", () => {
  const source = readFileSync("src/components/Select.tsx", "utf8");
  assert.match(source, /from "\.\/Dropdown"/);
  assert.match(source, /<Dropdown\b/);
  assert.match(source, /role="listbox"/);
  assert.match(source, /\{\.\.\.triggerProps\}/);
  assert.match(source, /dropdown-trigger/);
  assert.match(source, /useMemo/);
  assert.match(source, /sm:\s*"h-\[var\(--height-control-sm\)\] pl-2 pr-1\.5 type-ui-control-sm"/);
  assert.match(source, /md:\s*"h-\[var\(--height-control-md\)\] pl-2\.5 pr-2 type-ui-control-md"/);
  assert.match(source, /rounded-md border bg-control/);
  assert.equal((source.match(/rounded-md/g) ?? []).length, 1, "Select radius must be defined once");
  assert.match(source, /max-w-full/);
  assert.match(source, /min-w-0 flex-1 truncate/);
  assert.match(source, /checked: option\.value === value/);
  assert.match(source, /disabled: option\.disabled/);
  assert.match(source, /enabled:hover:border-border-control/);
  assert.match(source, /enabled:hover:bg-elevated/);
  assert.doesNotMatch(source, /(^|[^:])hover:(?:border-border-control|bg-elevated)/);
  assert.doesNotMatch(source, /<Menu\b/);
  assert.doesNotMatch(source, /from "\.\/Menu"/);
  assert.doesNotMatch(source, /focus-visible:|focus:border-accent|focus:outline-none/);
});

test("Shell profile and launch target menus use shared Dropdown triggers", () => {
  const source = readFileSync("src/components/Shell.tsx", "utf8");
  assert.match(source, /import \{[^}]*\bDropdown\b[^}]*\} from "\.\/Dropdown"/);
  assert.match(source, /\bDropdownItem\b/);
  assert.equal((source.match(/<Dropdown\b/g) ?? []).length, 2, "Shell must render profile and launch target menus through Dropdown");
  assert.equal(
    (source.match(/trigger=\{\(triggerProps\) => \(/g) ?? []).length,
    2,
    "both Shell menus must use Dropdown render-prop triggers",
  );
  assert.equal(
    (source.match(/\.\.\.triggerProps/g) ?? []).length,
    2,
    "profile Button and launch target trigger must receive shared trigger ref/ARIA props",
  );
  assert.equal((source.match(/role="menu"/g) ?? []).length, 2, "both Shell menus must keep menu role");
  // Check attributes per Dropdown tag so declaration order is not significant.
  const attributeBlocks = [...source.matchAll(/<Dropdown\b([\s\S]*?)trigger=\{/g)].map((match) => match[1]);
  assert.equal(attributeBlocks.length, 2, "Shell must define profile and launch target Dropdown attribute blocks");
  const expectDropdownAttrs = (attrs, label) => {
    assert.ok(
      attributeBlocks.some((block) => attrs.every((attr) => block.includes(attr))),
      `Shell ${label} Dropdown must declare ${attrs.join(", ")}`,
    );
  };
  expectDropdownAttrs(
    ['role="menu"', 'align="start"', 'size="md"', 'label={t("shell.profile.title")}'],
    "profile",
  );
  expectDropdownAttrs(
    ['role="menu"', 'align="end"', 'size="md"', 'label={t("shell.topbar.runMenu")}'],
    "launch target",
  );
  assert.doesNotMatch(source, /from "\.\/Menu"/);
  assert.doesNotMatch(source, /<Menu\b/);
  assert.doesNotMatch(source, /\bopenMenu\b/);
  assert.doesNotMatch(source, /\bsetAnchor\b/);
  assert.doesNotMatch(source, /\bsetRunAnchor\b/);
  assert.doesNotMatch(source, /\brunTrigger\b/);
  assert.doesNotMatch(source, /\brunTriggerButton\b/);
  // Guard the removed trigger-rect helpers without banning unrelated DOM work.
  assert.doesNotMatch(source, /\b(?:trigger|runTrigger)\.current\b/);
  assert.doesNotMatch(source, /\.querySelector<[^>]*>\("button"\)/);
  assert.doesNotMatch(source, /\bignore=/);
  assert.doesNotMatch(source, /\breturnFocus=/);
  assert.doesNotMatch(source, /\baria-haspopup\s*=/, "Shell triggers must inherit aria-haspopup from triggerProps");
  assert.doesNotMatch(source, /\baria-expanded\s*=/, "Shell triggers must inherit aria-expanded from triggerProps");
  assert.doesNotMatch(source, /\baria-controls\s*=/, "Shell triggers must inherit aria-controls from triggerProps");
  assert.doesNotMatch(source, /<div className="relative">\s*<Dropdown/, "ProfileMenu wrapper has no positioning role");
  assert.doesNotMatch(source, /rounded-l-none!|rounded-r-none!/, "split Run control seam must stay removed");
  assert.doesNotMatch(source, /shell\.topbar\.runGame/, "old Run game item label must stay removed");
  for (const token of [
    "api.switchProfile",
    "api.createProfile",
    "api.renameProfile",
    "api.deleteProfile",
    "confirmDialog",
    "api.runGame",
    "api.runTool",
    "api.launchIcons",
    "api.stopRun",
    "LaunchTargetTrigger",
    "LaunchTargetIcon",
    "LaunchSettingsDialog",
    "shell.profile.title",
    "shell.topbar.runMenu",
    "shell.topbar.configureLaunch",
    "shell.topbar.noTargets",
    "buildLaunchTargets",
    "orderedMenuTargets",
  ]) {
    assert.ok(source.includes(token), `Shell.tsx must preserve ${JSON.stringify(token)}`);
  }
});

test("Dropdown trigger props expose ARIA state and keyboard context-menu opening", () => {
  const source = readFileSync("src/components/Dropdown.tsx", "utf8");
  assert.match(source, /"aria-haspopup": role/);
  assert.match(source, /"aria-expanded": matchesOpen/);
  assert.match(source, /"aria-controls": matchesOpen \? menuId : undefined/);
  assert.match(source, /"ContextMenu"/);
  assert.match(source, /event\.key === "F10"/);
  assert.match(source, /openFromElement\(event\.currentTarget, \{ keyboard: true/);
  assert.match(source, /contextMenu: opts\.contextMenu \?\? false/);
  assert.match(source, /trigger\?\.contains\(target\) && \(!contextMenu \|\| event\.button === 2\)/);
  assert.match(source, /contextTrigger\?\.contains\(target\) && event\.button === 2/);
  assert.match(source, /getContextTrigger\?: \(trigger: HTMLElement\) => HTMLElement \| null/);
  assert.match(source, /optionsRef\.current\.getContextTrigger\?\.\(element\) \?\? null/);
  assert.match(source, /contextTrigger=\{openState\.contextTrigger\}/);
  assert.doesNotMatch(source, /triggerRefs|triggerRefCallbacks/, "trigger ref storage must not retain per-key elements");
});

test("ModsPage row and context menus use shared Dropdown controller", () => {
  const source = readFileSync("src/pages/ModsPage.tsx", "utf8");
  const rowSource = readFileSync("src/pages/mods-rows.tsx", "utf8");
  assert.match(source, /import \{[^}]*\buseDropdown\b[^}]*\} from "\.\.\/components\/Dropdown"/);
  assert.match(source, /\bDropdownItem\b/);
  assert.match(rowSource, /import type \{[^}]*\bDropdownTriggerProps\b[^}]*\} from "\.\.\/components\/Dropdown"/);
  assert.match(source, /useDropdown\(\{(?=[^}]*role:\s*"menu")(?=[^}]*size:\s*"sm")/);
  assert.match(source, /\bopenAt\(/);
  assert.match(source, /\bopenAt\([\s\S]{0,180}key:\s*mod\.id/);
  assert.match(source, /contextMenu:\s*true/);
  assert.match(source, /\brenderMenu\(/);
  assert.match(source, /\btriggerProps\(/);
  assert.match(source, /getContextTrigger:\s*\(trigger\) => trigger\.closest<HTMLElement>\("\[data-mod-id\]"\)/);
  assert.match(source, /menuTriggerProps=\{modMenu\.triggerProps\(m\.id\)\}/);
  assert.match(rowSource, /focus-visible:opacity-100/);
  for (const file of [source, rowSource]) {
    assert.doesNotMatch(file, /(?<!-)\bfocus:/);
  }
  const iconButton = rowSource.match(/<IconButton\b[\s\S]*?label=\{t\("mods\.row\.menu"[\s\S]*?\}>/)?.[0] ?? "";
  assert.ok(iconButton, "row component menu button must keep the localized Actions for label");
  assert.match(iconButton, /\{\.\.\.menuTriggerProps\}/, "row menu button must spread shared trigger props");
  assert.match(iconButton, /menuTriggerProps\.onClick/, "row menu button click must go through shared trigger toggle");
  assert.match(
    rowSource,
    /onContextMenu=\{\(e\) => \{[\s\S]*?e\.clientX[\s\S]*?e\.clientY[\s\S]*?e\.currentTarget/,
    "row right-click must open at the pointer and keep the row as trigger",
  );
  assert.match(rowSource, /onPointerDown=\{\(e\) => \{[\s\S]*?e\.button === 2[\s\S]*?captureContextFocus\(\)/);
  assert.match(rowSource, /onMouseDown=\{\(e\) => \{[\s\S]*?e\.button === 2[\s\S]*?captureContextFocus\(\)/);
  assert.match(rowSource, /!active\.closest\('\[role="menu"\], \[role="listbox"\]'\)/);
  assert.match(source, /onContextMenu=\{\(x, y, trigger, returnFocus\) => openModMenu\(m, x, y, trigger, returnFocus\)\}/);
  assert.match(source, /returnFocus: returnFocus \?\? undefined/);
  assert.match(rowSource, /tabIndex=\{-1\}/);
  for (const file of [source, rowSource]) {
    assert.doesNotMatch(file, /from "\.\.\/components\/Menu"/);
    assert.doesNotMatch(file, /<Menu\b/);
    assert.doesNotMatch(file, /\bMenuItem\b/);
    assert.doesNotMatch(file, /\bconst \[menu,\s*setMenu\]/);
    assert.doesNotMatch(file, /onMenu=\{/);
  }
  const scrollbarSource = source.slice(
    source.indexOf("function ModListScrollbar"),
    source.indexOf("export function ModsPage"),
  );
  const geometryCalls = source.match(/getBoundingClientRect/g) ?? [];
  assert.ok(geometryCalls.length > 0, "ModsPage scrollbar measures row geometry");
  assert.equal(
    (scrollbarSource.match(/getBoundingClientRect/g) ?? []).length,
    geometryCalls.length,
    "ModsPage geometry reads stay confined to the scrollbar overlay component",
  );
  assert.ok(rowSource.includes("mods.row.menu"), "row component must preserve the localized row menu label");
  for (const token of [
    "mods.menu.selected",
    "mods.selection.count",
    "mods.selection.selectAll",
    "mods.selection.clear",
    "confirmDialog",
    "danger: true",
    "separated: true",
    "heading:",
  ]) {
    assert.ok(source.includes(token), `ModsPage must preserve ${JSON.stringify(token)}`);
  }
});

test("legacy Menu component is retired", () => {
  assert.equal(existsSync("src/components/Menu.tsx"), false, "src/components/Menu.tsx must be removed");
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
  assert.match(
    css,
    /\.dropdown-trigger:focus-visible\s*\{[^}]*box-shadow:\s*0 0 0 var\(--focus-ring-width\) var\(--color-focus-ring\)/,
  );
  assert.doesNotMatch(css, /\.select-trigger\b/, "dead select-trigger elevation rules must stay removed");
  const legacy = [...css.matchAll(LEGACY_USAGE_PATTERN)].map((match) => match[0]);
  assert.deepEqual(legacy, [], "styles.css must not keep legacy palette, typography or font tokens");
});

test("Dropdown and Select use semantic tokens without legacy palette or font names", () => {
  for (const [name, source] of [
    ["Dropdown.tsx", readFileSync("src/components/Dropdown.tsx", "utf8")],
    ["Select.tsx", readFileSync("src/components/Select.tsx", "utf8")],
  ]) {
    const legacy = [...source.matchAll(LEGACY_USAGE_PATTERN)].map((match) => match[0]);
    assert.deepEqual(legacy, [], `${name} must not use legacy palette, typography or font names`);
    assert.match(source, /\btype-(?:ui|mono)-[a-z-]+/, `${name} must use design typography roles`);
  }
});
