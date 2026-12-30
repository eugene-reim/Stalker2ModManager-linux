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
    "saveFailureNotice",
    "openProfileSettings",
    't("launch.dialog.profileSettingsHint")',
    't("launch.dialog.openProfileSettings")',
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

test("LaunchSettingsDialog shows the profile action only for profile failures and guards dirty navigation", () => {
  const alertStart = dialog.indexOf('role="alert"');
  const alertEnd = dialog.indexOf("<div className=\"launch-dialog-layout", alertStart);
  assert.ok(alertStart !== -1 && alertEnd > alertStart, "error alert must sit above the dialog layout");
  const alert = dialog.slice(alertStart, alertEnd);
  assert.match(alert, /\{saveError\.message\}/);
  assert.match(alert, /saveError\.showProfileAction &&/);
  assert.match(alert, /t\("launch\.dialog\.profileSettingsHint"\)/);
  assert.match(alert, /t\("launch\.dialog\.openProfileSettings"\)/);
  assert.match(dialog, /setSaveError\(saveFailureNotice\(state, message\)\)/);
  const openStart = dialog.indexOf("const openProfileSettings");
  const openEnd = dialog.indexOf("const primaryClick", openStart);
  assert.ok(openStart !== -1 && openEnd > openStart, "openProfileSettings handler must exist");
  const openHandler = dialog.slice(openStart, openEnd);
  assert.match(openHandler, /if \(dirty && !\(await confirmDialog\(t\("launch\.dialog\.confirmDiscard"\)/);
  assert.match(openHandler, /onClose\(\)/);
  assert.match(openHandler, /setPage\("settings"\)/);
  const updateStart = dialog.indexOf("const updateSelected");
  const updateEnd = dialog.indexOf("const addTool", updateStart);
  assert.ok(updateStart !== -1 && updateEnd > updateStart, "updateSelected handler must exist");
  assert.match(dialog.slice(updateStart, updateEnd), /setSaveError\(null\)/);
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
