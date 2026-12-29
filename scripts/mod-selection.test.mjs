import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { renamedModId } from "../src/pages/mod-selection.mjs";

test("renamedModId keeps the existing id when the folder was not renamed", () => {
  assert.equal(renamedModId(["a", "b"], ["a", "b"], "a"), "a");
});

test("renamedModId maps the edited mod to the new folder id", () => {
  assert.equal(renamedModId(["a", "b"], ["b", "renamed-a"], "a"), "renamed-a");
});

test("renamedModId returns null when the new id cannot be identified", () => {
  assert.equal(renamedModId(["a", "b"], ["b"], "a"), null);
  assert.equal(renamedModId(["a", "b"], ["b", "new-1", "new-2"], "a"), null);
});

test("EditDialog reconciles selection and edit state after renaming a mod", () => {
  const detail = readFileSync("src/pages/ModDetail.tsx", "utf8");
  assert.match(detail, /import \{ renamedModId \} from "\.\/mod-selection\.mjs"/);
  const start = detail.indexOf("function EditDialog");
  const end = detail.indexOf("function useDetails");
  assert.notEqual(start, -1, "EditDialog must exist");
  assert.notEqual(end, -1, "useDetails must follow EditDialog");
  const dialog = detail.slice(start, end);
  assert.match(dialog, /const previousIds = state\?\.mods\.map\(\(m\) => m\.id\)/);
  assert.match(dialog, /setSelectedMod\(renamedModId\(previousIds, s\.mods\.map\(\(m\) => m\.id\), mod\.id\)\)/);
  assert.match(dialog, /onClose\(\)/);
});

test("ModsPage clears stale selection and edit targets that no longer exist", () => {
  const page = readFileSync("src/pages/ModsPage.tsx", "utf8");
  assert.match(page, /selectedMod && !modById\.has\(selectedMod\) && !entryById\.has\(selectedMod\)/);
});
