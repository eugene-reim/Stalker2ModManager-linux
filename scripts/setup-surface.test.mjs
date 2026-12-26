import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

// Guard for the first-run setup surface (issue #97): the vanilla restore flow
// and the built-in read-only Vanilla profile are gone. Patterns are assembled
// by concatenation so the literal strings never appear in this file.
const REMOVED_PATTERNS = [
  "Vanilla" + "Dialog",
  "restore_" + "vanilla",
  "restore" + "Vanilla",
  "finish_" + "first_run",
  "finish" + "FirstRun",
  "firstRun" + "Done",
  "VANILLA" + "_ID",
  "leave_" + "vanilla",
  "vanilla" + "_active",
  "setup." + "vanilla",
  "restoring" + "Vanilla",
  "mods.action." + "switchProfile",
  "profile" + "Switched",
  "mods.banner." + "vanilla",
];

const SOURCE_DIRS = ["src", "src-tauri/src", "src-tauri/tests", "scripts"];
const SOURCE_EXTENSIONS = new Set([".rs", ".ts", ".tsx", ".mjs", ".json"]);
const DEFAULT_ID_KEY = '"' + "def" + "ault" + '"';
const STANDARD_NAME_KEY = '"' + "Stan" + "dard" + '"';

function sourceFiles() {
  const files = [];
  const walk = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true })) {
      const path = join(dir, entry.name);
      if (entry.isDirectory()) walk(path);
      else if ([...SOURCE_EXTENSIONS].some((ext) => entry.name.endsWith(ext))) files.push(path);
    }
  };
  for (const dir of SOURCE_DIRS) walk(dir);
  return files;
}

export function findForbiddenRefs(contentByFile, patterns) {
  const violations = [];
  for (const [file, content] of contentByFile) {
    const lines = String(content).split("\n");
    lines.forEach((line, i) => {
      for (const pattern of patterns) {
        if (line.includes(pattern)) {
          violations.push({ file, line: i + 1, match: pattern });
        }
      }
    });
  }
  return violations;
}

export function findStandardDefaultLabel(contentByFile) {
  const violations = [];
  for (const [file, content] of contentByFile) {
    const lines = String(content).split("\n");
    lines.forEach((line, i) => {
      if (line.includes(DEFAULT_ID_KEY) && line.includes(STANDARD_NAME_KEY)) {
        violations.push({ file, line: i + 1 });
      }
    });
  }
  return violations;
}

test("matcher flags lines containing removed vanilla-restore references", () => {
  const content = new Map([
    ["x.tsx", "import { " + "Vanilla" + "Dialog } from './" + "restore_" + "vanilla';"],
    ["y.rs", "const " + "VANILLA" + '_ID: &str = "vanilla";'],
    ["en.json", '  "setup.' + 'vanilla.title": "Restore"'],
  ]);
  const violations = findForbiddenRefs(content, REMOVED_PATTERNS);
  assert.equal(violations.length, 4);
  assert.deepEqual(
    violations.map((v) => v.file),
    ["x.tsx", "x.tsx", "y.rs", "en.json"],
  );
});

test("matcher treats Default as an ordinary profile label", () => {
  const content = new Map([["ok.ts", 'const profile = { id: "default", name: "Default" };']]);
  assert.deepEqual(findForbiddenRefs(content, REMOVED_PATTERNS), []);
  assert.deepEqual(findStandardDefaultLabel(content), []);
});

test("old Standard default label is flagged", () => {
  const id = "def" + "ault";
  const name = "Stan" + "dard";
  const content = new Map([["old.ts", `const profile = { id: "${id}", name: "${name}" };`]]);
  assert.equal(findStandardDefaultLabel(content).length, 1);
});

test("live source and locales contain no removed vanilla-restore or Standard references", () => {
  const contentByFile = new Map(sourceFiles().map((file) => [file, readFileSync(file, "utf8")]));
  assert.deepEqual(findForbiddenRefs(contentByFile, REMOVED_PATTERNS), [], "removed vanilla-restore references remain");
  assert.deepEqual(findStandardDefaultLabel(contentByFile), [], "the default profile must be labelled Default, not Standard");
});
