import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const ui = readFileSync("src/components/ui.tsx", "utf8");
const dialog = readFileSync("src/components/LaunchSettingsDialog.tsx", "utf8");
const api = readFileSync("src/api.ts", "utf8");
const mock = readFileSync("src/devMock.ts", "utf8");
const styles = readFileSync("src/styles.css", "utf8");

test("ui exports the reusable launch target trigger and icon fallback", () => {
  assert.match(ui, /export const LaunchTargetTrigger = forwardRef</);
  const triggerStart = ui.indexOf("export const LaunchTargetTrigger");
  const triggerEnd = ui.indexOf("export function Toggle");
  assert.ok(triggerStart !== -1 && triggerEnd > triggerStart, "LaunchTargetTrigger must sit in ui.tsx");
  const trigger = ui.slice(triggerStart, triggerEnd);
  for (const value of [
    "h-[var(--height-control-md)]",
    "min-w-0 flex-1 truncate",
    "ChevronDown",
    "border-border-accent",
    "disabled:pointer-events-none disabled:text-text-disabled disabled:opacity-50",
    "controlBorderClass(surfaceOn)",
    "enabled:hover:border-border-control enabled:hover:bg-elevated",
    "open?: boolean",
    "icon?: ReactNode",
    "value: ReactNode",
  ]) {
    assert.ok(trigger.includes(value), `LaunchTargetTrigger must include ${JSON.stringify(value)}`);
  }
  assert.match(ui, /export function LaunchTargetIcon\b/);
  assert.match(ui, /Grid2x2/);
});

test("LaunchSettingsDialog uses the approved modal and Stage 1 commands", () => {
  for (const value of [
    'width="max-w-5xl"',
    "hideClose",
    't("launch.dialog.title")',
    't("launch.dialog.description")',
    't("launch.dialog.programs")',
    't("launch.dialog.apply")',
    't("common.action.ok")',
    't("launch.dialog.hidden")',
    't("tools.field.program")',
    't("tools.field.workDir")',
    't("tools.field.args")',
    "api.saveLaunchTargets",
    "api.launchIcons",
    "confirmDialog",
    "openDialog",
    "isDraftDirty",
    "openLaunchSettings",
    'setPage("settings")',
    'document.getElementById("launch-settings")',
    "bg-accent-soft!",
    "LaunchTargetIcon",
    "w-[calc(var(--space-48)_*_2_+_var(--space-16))]",
  ]) {
    assert.ok(dialog.includes(value), `LaunchSettingsDialog must include ${JSON.stringify(value)}`);
  }
  assert.match(styles, /\.launch-dialog-body\s*\{[^}]*height:\s*min\(calc\(var\(--space-48\) \* 11\), calc\(100vh - var\(--space-48\) \* 6\)\)/);
  assert.match(styles, /\.launch-dialog-layout\s*\{[^}]*grid-template-columns:\s*calc\(var\(--space-48\) \* 5\) minmax\(0, 1fr\)/);
});

test("Modal Escape handling is guarded by the topmost modal stack", () => {
  const modalStart = ui.indexOf("export function Modal");
  const modalEnd = ui.indexOf("export function normalizeHexColor");
  assert.ok(modalStart !== -1 && modalEnd > modalStart, "Modal must sit in ui.tsx");
  const modal = ui.slice(modalStart, modalEnd);
  assert.match(modal, /registerModal\(titleId\)/);
  assert.match(modal, /isTopModal\(titleId\)/);
  assert.match(modal, /e\.key === "Escape"/);
  assert.match(modal, /onCloseRef\.current\(\)/);
  assert.doesNotMatch(modal, /e\.key === "Escape" && onClose\(\)/);
});

test("api and devMock expose the launch icon command", () => {
  assert.match(api, /launchIcons:\s*\(\)\s*=>\s*invoke<Record<string, string>>\("launch_icons"\)/);
  assert.match(mock, /case "launch_icons":/);
});
