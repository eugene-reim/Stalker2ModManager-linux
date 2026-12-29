import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { conflictSwapOrder } from "../src/pages/conflict-swap.mjs";

const mod = (id) => ({ kind: "mod", id });
const sep = (id) => ({ kind: "separator", id, name: id.replace(/_separator$/, ""), color: null, collapsed: false });

test("conflict swap keeps separators in the combined entry order", () => {
  const entries = [
    mod("Mod A"),
    sep("Group_separator"),
    mod("Mod B"),
    mod("Mod C"),
  ];
  assert.deepEqual(conflictSwapOrder(entries, "Mod C", "Mod B"), [
    "Mod A",
    "Group_separator",
    "Mod C",
    "Mod B",
  ]);
  assert.deepEqual(conflictSwapOrder(entries, "Mod B", "Mod A"), [
    "Group_separator",
    "Mod B",
    "Mod A",
    "Mod C",
  ]);
  const swapped = conflictSwapOrder(entries, "Mod C", "Mod B");
  assert.equal(swapped[swapped.length - 1], "Mod B", "separator must not be appended to the end");
});

test("conflict swap across groups places the loser immediately after the winner", () => {
  const entries = [
    mod("Mod A"),
    sep("First_separator"),
    mod("Mod B"),
    sep("Second_separator"),
    mod("Mod C"),
  ];
  assert.deepEqual(conflictSwapOrder(entries, "Mod C", "Mod A"), [
    "First_separator",
    "Mod B",
    "Second_separator",
    "Mod C",
    "Mod A",
  ]);
  assert.deepEqual(conflictSwapOrder(entries, "Mod C", "Mod B"), [
    "Mod A",
    "First_separator",
    "Second_separator",
    "Mod C",
    "Mod B",
  ]);
});

test("conflict swap leaves the full order untouched for unknown ids", () => {
  const entries = [mod("Mod A"), sep("Group_separator"), mod("Mod B")];
  assert.deepEqual(conflictSwapOrder(entries, "Missing", "Mod A"), [
    "Mod A",
    "Group_separator",
    "Mod B",
  ]);
});

test("ConflictsPage swaps entries through reorderEntries without the mod-only wrapper", () => {
  const page = readFileSync("src/pages/ConflictsPage.tsx", "utf8");
  const api = readFileSync("src/api.ts", "utf8");
  assert.match(page, /conflictSwapOrder\(state\.entries,/);
  assert.match(page, /api\.reorderEntries\(/);
  assert.doesNotMatch(page, /api\.reorderMods\b/);
  assert.doesNotMatch(api, /reorderMods/);
});
