import { test } from "node:test";
import assert from "node:assert/strict";
import {
  MENU_KEY_BACKGROUND,
  buildChildrenBySeparator,
  buildGroups,
  buildRows,
  dragReorderIds,
  duplicatePair,
  hasIssue,
  matchingModIds,
  modIdFromMenuKey,
  modStatus,
  mostSevereStatus,
  separatorIdFromMenuKey,
  separatorMenuKey,
  statusColor,
  summarizeGroup,
} from "../src/pages/mods-list.mjs";

const mod = (id, overrides = {}) => ({
  id,
  name: overrides.name ?? id,
  enabled: true,
  needsSetup: false,
  plan: { files: 1 },
  conflicts: { wins: 0, loses: 0 },
  update: null,
  author: null,
  category: null,
  generatedFrom: null,
  ...overrides,
});

const modEntry = (id) => ({ kind: "mod", id, priority: 1 });
const sepEntry = (id, overrides = {}) => ({
  kind: "separator",
  id: `${id}_separator`,
  name: id,
  color: null,
  collapsed: false,
  priority: 1,
  ...overrides,
});

test("hasIssue detects setup, empty plans and enabled conflict losses", () => {
  assert.equal(hasIssue(mod("clean")), false);
  assert.equal(hasIssue(mod("setup", { needsSetup: true })), true);
  assert.equal(hasIssue(mod("empty", { plan: { files: 0 } })), true);
  assert.equal(hasIssue(mod("loses", { conflicts: { wins: 0, loses: 1 } })), true);
  assert.equal(
    hasIssue(mod("disabled-loses", { enabled: false, conflicts: { wins: 0, loses: 1 } })),
    false,
  );
});

test("modStatus orders danger, update info and conflict wins", () => {
  assert.equal(modStatus(mod("clean")), null);
  assert.equal(modStatus(mod("loss", { conflicts: { wins: 5, loses: 1 } })), "danger");
  assert.equal(modStatus(mod("setup", { needsSetup: true, update: { available: true } })), "danger");
  assert.equal(modStatus(mod("update", { update: { available: true }, conflicts: { wins: 1, loses: 0 } })), "info");
  assert.equal(modStatus(mod("wins", { conflicts: { wins: 2, loses: 0 } })), "ok");
  assert.equal(statusColor("danger"), "var(--color-danger)");
  assert.equal(statusColor("info"), "var(--color-info)");
  assert.equal(statusColor("ok"), "var(--color-ok)");
  assert.equal(statusColor(null), null);
  assert.equal(mostSevereStatus(["ok", "info", "danger"]), "danger");
  assert.equal(mostSevereStatus(["ok", "info"]), "info");
  assert.equal(mostSevereStatus([]), null);
});

test("summarizeGroup totals conflicts, updates and warnings", () => {
  const summary = summarizeGroup([
    mod("winner", { conflicts: { wins: 2, loses: 0 } }),
    mod("loser", { conflicts: { wins: 1, loses: 3 } }),
    mod("updater", { update: { available: true } }),
    mod("setup", { needsSetup: true, enabled: false }),
    mod("empty", { plan: { files: 0 } }),
  ]);
  assert.deepEqual(summary, {
    mods: 5,
    wins: 3,
    loses: 3,
    updates: 1,
    warning: true,
    childStatus: "danger",
  });
  assert.deepEqual(summarizeGroup([]), {
    mods: 0,
    wins: 0,
    loses: 0,
    updates: 0,
    warning: false,
    childStatus: null,
  });
});

test("matchingModIds filters by search text and status", () => {
  const mods = [
    mod("alpha", { name: "Zone Survival", author: "Loner", category: "Gameplay" }),
    mod("beta", { name: "Clean HUD", enabled: false }),
    mod("gamma", { name: "Update", update: { available: true } }),
    mod("delta", { name: "Empty", plan: { files: 0 } }),
  ];
  assert.deepEqual([...matchingModIds(mods, "lOnEr", "all")], ["alpha"]);
  assert.deepEqual([...matchingModIds(mods, "gameplay", "all")], ["alpha"]);
  assert.deepEqual([...matchingModIds(mods, "", "enabled")], ["alpha", "gamma", "delta"]);
  assert.deepEqual([...matchingModIds(mods, "", "disabled")], ["beta"]);
  assert.deepEqual([...matchingModIds(mods, "", "updates")], ["gamma"]);
  assert.deepEqual([...matchingModIds(mods, "", "issues")], ["delta"]);
  assert.deepEqual([...matchingModIds(mods, "  hud ", "all")], ["beta"]);
});

test("buildChildrenBySeparator groups mods until the next separator", () => {
  const mods = [mod("lead"), mod("one"), mod("two"), mod("other")];
  const byId = new Map(mods.map((m) => [m.id, m]));
  const children = buildChildrenBySeparator(
    [
      modEntry("lead"),
      sepEntry("First"),
      modEntry("one"),
      modEntry("two"),
      sepEntry("Second"),
      modEntry("other"),
      modEntry("missing"),
    ],
    byId,
  );
  assert.deepEqual(
    [...children.entries()].map(([id, list]) => [id, list.map((m) => m.id)]),
    [
      ["First_separator", ["one", "two"]],
      ["Second_separator", ["other"]],
    ],
  );
});

test("buildGroups keeps leading mods and drops empty unlabelled groups", () => {
  const mods = [mod("lead"), mod("one"), mod("two")];
  const byId = new Map(mods.map((m) => [m.id, m]));
  const groups = buildGroups(
    [modEntry("lead"), sepEntry("First"), modEntry("one"), sepEntry("Empty"), sepEntry("Second"), modEntry("two")],
    byId,
  );
  assert.equal(groups.length, 4);
  assert.equal(groups[0].separator, null);
  assert.deepEqual(groups[0].mods.map((m) => m.id), ["lead"]);
  assert.equal(groups[1].separator.id, "First_separator");
  assert.deepEqual(groups[1].mods.map((m) => m.id), ["one"]);
  assert.equal(groups[2].separator.id, "Empty_separator");
  assert.deepEqual(groups[2].mods, []);
  assert.equal(groups[3].separator.id, "Second_separator");
  assert.deepEqual(groups[3].mods.map((m) => m.id), ["two"]);
  assert.deepEqual(buildGroups([sepEntry("Empty")], byId).map((g) => g.separator?.id ?? null), ["Empty_separator"]);
  assert.deepEqual(buildGroups([modEntry("missing")], byId), []);
});

test("buildRows hides mods under collapsed separators but keeps group counts", () => {
  const mods = [mod("one"), mod("two")];
  const byId = new Map(mods.map((m) => [m.id, m]));
  const groups = buildGroups([sepEntry("Group"), modEntry("one"), modEntry("two")], byId);
  const matching = new Set(["one", "two"]);
  const expandedRows = buildRows({
    groups,
    filtering: false,
    sepMode: "filter",
    collapsible: true,
    matchingModIds: matching,
    query: "",
  });
  assert.deepEqual(
    expandedRows.map((row) => (row.kind === "mod" ? row.mod.id : `${row.separator.id}:${row.count}`)),
    ["Group_separator:2", "one", "two"],
  );
  const collapsedGroups = buildGroups(
    [sepEntry("Group", { collapsed: true }), modEntry("one"), modEntry("two")],
    byId,
  );
  assert.deepEqual(
    buildRows({
      groups: collapsedGroups,
      filtering: false,
      sepMode: "filter",
      collapsible: true,
      matchingModIds: matching,
      query: "",
    }).map((row) => row.kind),
    ["separator"],
  );
  const flat = buildRows({
    groups: collapsedGroups,
    filtering: false,
    sepMode: "filter",
    collapsible: false,
    matchingModIds: matching,
    query: "",
  });
  assert.deepEqual(flat.map((row) => row.kind), ["separator", "mod", "mod"]);
  assert.equal(flat[0].count, 2);
});

test("buildRows filters mods and separators by mode and separator name", () => {
  const mods = [mod("one"), mod("two")];
  const byId = new Map(mods.map((m) => [m.id, m]));
  const groups = buildGroups(
    [sepEntry("Alpha"), modEntry("one"), sepEntry("Beta"), modEntry("two")],
    byId,
  );
  const matching = new Set(["one"]);

  assert.deepEqual(
    buildRows({
      groups,
      filtering: true,
      sepMode: "hide",
      collapsible: true,
      matchingModIds: matching,
      query: "one",
    }).map((row) => (row.kind === "mod" ? row.mod.id : row.separator.id)),
    ["one"],
  );

  assert.deepEqual(
    buildRows({
      groups,
      filtering: true,
      sepMode: "filter",
      collapsible: true,
      matchingModIds: matching,
      query: "one",
    }).map((row) => (row.kind === "mod" ? row.mod.id : `${row.separator.id}:${row.count}`)),
    ["Alpha_separator:1", "one"],
  );

  const collapsedGroups = buildGroups(
    [sepEntry("Alpha", { collapsed: true }), modEntry("one"), sepEntry("Beta", { collapsed: true }), modEntry("two")],
    byId,
  );
  assert.deepEqual(
    buildRows({
      groups: collapsedGroups,
      filtering: true,
      sepMode: "filter",
      collapsible: true,
      matchingModIds: matching,
      query: "one",
    }).map((row) => (row.kind === "mod" ? row.mod.id : `${row.separator.id}:${row.count}`)),
    ["Alpha_separator:1", "one"],
    "filtering shows matching mods even when their separator is collapsed",
  );

  assert.deepEqual(
    buildRows({
      groups,
      filtering: true,
      sepMode: "filter",
      collapsible: true,
      matchingModIds: new Set(),
      query: "beta",
    }).map((row) => (row.kind === "mod" ? row.mod.id : `${row.separator.id}:${row.count}`)),
    ["Beta_separator:1"],
  );

  assert.deepEqual(
    buildRows({
      groups,
      filtering: true,
      sepMode: "showAll",
      collapsible: true,
      matchingModIds: matching,
      query: "one",
    }).map((row) => (row.kind === "mod" ? row.mod.id : `${row.separator.id}:${row.count}`)),
    ["Alpha_separator:1", "one", "Beta_separator:1"],
  );
});

test("dragReorderIds maps a mod dropped on a separator to the end of its group", () => {
  const entries = [
    sepEntry("Alpha"),
    modEntry("one"),
    modEntry("two"),
    sepEntry("Beta"),
    modEntry("three"),
    sepEntry("Gamma"),
    modEntry("four"),
  ];
  assert.deepEqual(dragReorderIds(entries, "four", "Alpha_separator"), [
    "Alpha_separator",
    "one",
    "two",
    "four",
    "Beta_separator",
    "three",
    "Gamma_separator",
  ]);
  assert.deepEqual(dragReorderIds(entries, "one", "Gamma_separator"), [
    "Alpha_separator",
    "two",
    "Beta_separator",
    "three",
    "Gamma_separator",
    "four",
    "one",
  ]);
  const collapsed = entries.map((entry) =>
    entry.kind === "separator" && entry.id === "Alpha_separator" ? { ...entry, collapsed: true } : entry,
  );
  assert.deepEqual(
    dragReorderIds(collapsed, "three", "Alpha_separator"),
    ["Alpha_separator", "one", "two", "three", "Beta_separator", "Gamma_separator", "four"],
  );
});

test("dragReorderIds moves separators and mods to exact drop positions", () => {
  const entries = [
    modEntry("one"),
    sepEntry("Alpha"),
    modEntry("two"),
    sepEntry("Beta"),
    modEntry("three"),
  ];
  assert.deepEqual(dragReorderIds(entries, "Beta_separator", "Alpha_separator"), [
    "one",
    "Beta_separator",
    "Alpha_separator",
    "two",
    "three",
  ]);
  assert.deepEqual(dragReorderIds(entries, "three", "one"), [
    "three",
    "one",
    "Alpha_separator",
    "two",
    "Beta_separator",
  ]);
  assert.equal(dragReorderIds(entries, "one", "one"), null);
  assert.equal(dragReorderIds(entries, "missing", "two"), null);
  assert.equal(dragReorderIds(entries, "one", "missing"), null);
});

test("duplicatePair finds enabled normalized duplicate mod names", () => {
  assert.equal(duplicatePair([mod("a", { name: "Zone Survival" })]), null);
  const plain = duplicatePair([
    mod("a", { name: "Zone Survival" }),
    mod("b", { name: "Zone Survival" }),
  ]);
  assert.deepEqual(plain?.map((m) => m.id), ["a", "b"]);
  assert.equal(
    duplicatePair([
      mod("a", { name: "Zone Survival", enabled: false }),
      mod("b", { name: "Zone Survival" }),
    ]),
    null,
  );
  const suffix = duplicatePair([
    mod("a", { name: "HUD" }),
    mod("b", { name: "HUD P" }),
  ]);
  assert.deepEqual(suffix?.map((m) => m.id), ["a", "b"]);
  assert.equal(
    duplicatePair([
      mod("a", { name: "HUD", generatedFrom: "other" }),
      mod("b", { name: "HUD" }),
    ]),
    null,
  );
});

test("menu key helpers separate mod, separator and background keys", () => {
  assert.equal(separatorMenuKey("Alpha_separator"), "menu:separator:Alpha_separator");
  assert.equal(separatorIdFromMenuKey("menu:separator:Alpha_separator"), "Alpha_separator");
  assert.equal(separatorIdFromMenuKey("overhaul"), null);
  assert.equal(separatorIdFromMenuKey(null), null);
  assert.equal(modIdFromMenuKey("overhaul"), "overhaul");
  assert.equal(modIdFromMenuKey(MENU_KEY_BACKGROUND), null);
  assert.equal(modIdFromMenuKey("menu:separator:Alpha_separator"), null);
  assert.equal(modIdFromMenuKey(null), null);
});
