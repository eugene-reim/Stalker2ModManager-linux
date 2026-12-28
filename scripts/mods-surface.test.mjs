import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync } from "node:fs";

// Contract guard for the Mods surface (issue #71): auto-sort is removed end to
// end and the Add folder button is gone while Add files stays.

const read = (path) => readFileSync(path, "utf8");

const REMOVED_FILES = ["src/pages/AutosortDialog.tsx", "src-tauri/src/autosort.rs", "docs/media/08-autosort.png"];

const CLEAN_FILES = [
  "src/api.ts",
  "src/types.ts",
  "src/devMock.ts",
  "src/pages/ModsPage.tsx",
  "src-tauri/src/lib.rs",
  "README.md",
  "docs/nexus-description.bbcode",
  "docs/nexus-description-v2.bbcode",
  "scripts/screenshots.mjs",
];

const AUTOSORT = /auto-?sort/i;

test("removed auto-sort files are gone", () => {
  for (const path of REMOVED_FILES) {
    assert.equal(existsSync(path), false, `${path} must not exist`);
  }
});

test("no auto-sort references remain in source or docs", () => {
  for (const path of CLEAN_FILES) {
    const content = read(path);
    assert.equal(AUTOSORT.test(content), false, `${path} still references auto-sort`);
  }
});

test("locales drop auto-sort keys and the Add folder label", () => {
  for (const path of ["src/locales/en.json", "src/locales/ru.json"]) {
    const keys = Object.keys(JSON.parse(read(path)));
    assert.deepEqual(
      keys.filter((key) => /^autosort\./.test(key)),
      [],
      `${path} still has autosort keys`,
    );
    assert.equal(keys.includes("mods.action.addModFolder"), false, `${path} still has mods.action.addModFolder`);
    assert.equal(keys.includes("common.label.folder"), true, `${path} must keep common.label.folder`);
  }
});

test("ModsPage keeps Add files and drops the Add folder button", () => {
  const content = read("src/pages/ModsPage.tsx");
  assert.equal(content.includes('t("mods.action.add")'), true, "Add files label must remain");
  assert.equal(content.includes("addFolder"), false, "addFolder handler must be removed");
  assert.equal(content.includes("FolderPlus"), false, "FolderPlus icon must be removed");
});
