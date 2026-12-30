import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

import {
  buildLaunchTargets,
  orderedMenuTargets,
  resolveLaunchTarget,
} from "../src/components/launch-targets.mjs";

const profile = (overrides = {}) => ({
  root: "/games/stalker2",
  exe: "Stalker2.exe",
  prefix: "/prefix",
  runner: "/proton",
  title: null,
  workDir: null,
  hidden: false,
  lutrisId: null,
  ...overrides,
});

const tool = (id, name, overrides = {}) => ({
  id,
  name,
  path: `/tools/${name || id}.exe`,
  args: "",
  workDir: null,
  hidden: false,
  ...overrides,
});

const makeState = ({ gameProfile = profile(), externalTools = [] } = {}) => ({
  game: { path: "/games/stalker2" },
  settings: { gameProfile },
  externalTools,
});

test("visible launch targets put the game first and omit hidden targets", () => {
  const state = makeState({
    gameProfile: profile({ title: "  My Stalker  " }),
    externalTools: [
      tool("a", "Alpha"),
      tool("b", "Beta", { hidden: true }),
      tool("c", "Gamma"),
    ],
  });
  const targets = buildLaunchTargets(state, "Fallback game");
  assert.deepEqual(
    targets.map((target) => [target.id, target.kind, target.label, target.iconKey]),
    [
      ["game", "game", "My Stalker", "game"],
      ["a", "tool", "Alpha", "a"],
      ["c", "tool", "Gamma", "c"],
    ],
  );
});

test("game target falls back to its fallback label and can be hidden", () => {
  const untitled = buildLaunchTargets(makeState({ gameProfile: profile({ title: "   " }) }), "Fallback game");
  assert.equal(untitled[0].label, "Fallback game");

  const hiddenGame = buildLaunchTargets(
    makeState({
      gameProfile: profile({ hidden: true }),
      externalTools: [tool("a", "Alpha")],
    }),
    "Fallback game",
  );
  assert.deepEqual(
    hiddenGame.map((target) => target.id),
    ["a"],
  );

  const mismatchedProfile = buildLaunchTargets(
    {
      game: { path: "/games/stalker2" },
      settings: { gameProfile: profile({ root: "/games/other", hidden: true, title: "Other" }) },
      externalTools: [],
    },
    "Fallback game",
  );
  assert.deepEqual(
    mismatchedProfile.map((target) => [target.id, target.label]),
    [["game", "Fallback game"]],
  );
});

test("tool labels fall back to the file name and then the id", () => {
  const state = makeState({
    externalTools: [
      tool("a", "", { path: "/tools/Editor.exe" }),
      tool("b", "  ", { path: "" }),
    ],
  });
  const targets = buildLaunchTargets(state, "Game");
  assert.deepEqual(
    targets.map((target) => [target.id, target.label]),
    [
      ["game", "Game"],
      ["a", "Editor"],
      ["b", "b"],
    ],
  );
});

test("selected target falls back to the first visible target", () => {
  const targets = buildLaunchTargets(
    makeState({
      gameProfile: profile({ hidden: true }),
      externalTools: [tool("a", "Alpha"), tool("b", "Beta", { hidden: true })],
    }),
    "Game",
  );
  assert.equal(resolveLaunchTarget(targets, "b")?.id, "a");
  assert.equal(resolveLaunchTarget(targets, "removed")?.id, "a");
  assert.equal(resolveLaunchTarget(targets, "a")?.id, "a");
  assert.equal(resolveLaunchTarget([], "game"), null);
});

test("launch menu orders the selected target first and keeps the rest in stored order", () => {
  const targets = buildLaunchTargets(
    makeState({ externalTools: [tool("a", "Alpha"), tool("b", "Beta")] }),
    "Game",
  );
  assert.deepEqual(
    orderedMenuTargets(targets, "game").map((target) => target.id),
    ["game", "a", "b"],
  );
  assert.deepEqual(
    orderedMenuTargets(targets, "b").map((target) => target.id),
    ["b", "game", "a"],
  );
  assert.deepEqual(
    orderedMenuTargets(targets, "hidden-or-removed").map((target) => target.id),
    ["game", "a", "b"],
  );
  assert.deepEqual(orderedMenuTargets([], "game"), []);
});

test("topbar renders the target selector, separate Run button and launch settings dialog", () => {
  const shell = readFileSync("src/components/Shell.tsx", "utf8");
  const app = readFileSync("src/App.tsx", "utf8");
  const store = readFileSync("src/store.tsx", "utf8");
  const resources = [
    "buildLaunchTargets",
    "resolveLaunchTarget",
    "orderedMenuTargets",
    "LaunchTargetTrigger",
    "LaunchTargetIcon",
    "LaunchSettingsDialog",
    "api.launchIcons",
    "api.runGame",
    "api.runTool",
    "api.stopRun",
    "shell.topbar.configureLaunch",
    "shell.topbar.run",
    "shell.topbar.runMenu",
    "shell.topbar.dllConflictConfirm",
    "shell.topbar.stopConfirmTool",
    "shell.topbar.stopWarningTool",
    "shell.topbar.externalGame",
  ];
  for (const value of resources) {
    assert.ok(shell.includes(value), `Shell.tsx must use ${JSON.stringify(value)}`);
  }
  assert.ok(shell.includes("<LaunchSettingsDialog"), "TopBar must mount LaunchSettingsDialog");
  assert.ok(shell.includes("open={launchSettingsOpen}"), "TopBar must pass the dialog open state");
  assert.match(shell, /onClose=\{\(\) => setLaunchSettingsOpen\(false\)\}/);
  assert.match(shell, /t\("shell\.topbar\.configureLaunch"\)[\s\S]{0,120}setLaunchSettingsOpen\(true\)/);
  assert.ok(
    (shell.match(/<LaunchTargetIcon\b/g) ?? []).length >= 2,
    "selector and menu targets must both render LaunchTargetIcon",
  );
  assert.equal(shell.includes("shell.topbar.runGame"), false, "old Run game menu label must be removed");
  assert.equal(shell.includes("shell.nav.externalTools"), false, "External tools sidebar item must be removed");
  assert.equal(shell.includes('id: "tools"'), false, "External tools page route must be removed from the sidebar");
  assert.equal(shell.includes("rounded-l-none!"), false, "old split Run dropdown seam must be removed");
  assert.equal(shell.includes("rounded-r-none!"), false, "old split Run button seam must be removed");
  assert.equal(app.includes("ToolsPage"), false, "App must not import or render ToolsPage");
  assert.equal(app.includes('page === "tools"'), false, "App must not route the tools page");
  assert.equal(existsSync("src/pages/ToolsPage.tsx"), false, "ToolsPage implementation must be removed");
  assert.doesNotMatch(store, /export type Page = [^;]*"tools"/, "Page union must not include tools");
});

test("BEHAVIOR documents launch targets, dialog, icons and removed tools page", () => {
  const behavior = readFileSync("docs/BEHAVIOR.md", "utf8");
  const prose = behavior.replace(/\s+/g, " ");
  for (const text of [
    "Launch settings",
    "Настройка запуска",
    "Configure launch…",
    "selected target, then the",
    "Game launch uses the configured working folder",
    "Hide in the interface hides a target only from the selector and launch menu",
    "cache/icons/<key>.png",
    "four-square fallback",
    "There is no External tools page or sidebar item",
    "Creating `.desktop` shortcuts (Stage 2)",
    "VFS is the only launch mode",
  ]) {
    assert.ok(prose.includes(text), `docs/BEHAVIOR.md must document ${JSON.stringify(text)}`);
  }
  assert.equal(
    behavior.includes("The top bar has one Run/Stop button"),
    false,
    "stale single Run/Stop topbar description must be removed",
  );
});
