import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

// Surface guard for issue #66: rejected archives show a warning modal with the
// approved copy, a file/reason card per item and no secondary close control.

const read = (path) => readFileSync(path, "utf8");

const KEYS = [
  "mods.install.rejectedTitle",
  "mods.install.rejectedDescription",
  "mods.install.rejectedNote",
  "mods.install.rejectedClose",
];

const placeholders = (text) => [...text.matchAll(/\{([a-zA-Z0-9_]+)\}/g)].map((m) => m[1]).sort();

test("rejected install locale keys exist in both locales with identical placeholders", () => {
  const en = JSON.parse(read("src/locales/en.json"));
  const ru = JSON.parse(read("src/locales/ru.json"));
  for (const key of KEYS) {
    assert.equal(typeof en[key], "string", `en.json missing ${key}`);
    assert.equal(typeof ru[key], "string", `ru.json missing ${key}`);
    assert.ok(en[key].trim(), `en.json ${key} must not be empty`);
    assert.ok(ru[key].trim(), `ru.json ${key} must not be empty`);
    assert.deepEqual(placeholders(en[key]), placeholders(ru[key]), `${key} placeholders differ`);
  }
  assert.equal(en["mods.install.rejectedTitle"], "Archive was not installed");
  assert.equal(ru["mods.install.rejectedTitle"], "Архив не установлен");
  assert.equal(en["mods.install.rejectedClose"], "Got it");
  assert.equal(ru["mods.install.rejectedClose"], "Понятно");
});

test("rejected install warning renders the approved modal over the app shell", () => {
  const app = read("src/App.tsx");
  assert.match(app, /import\s*\{[^}]*\bModal\b[^}]*\}\s*from\s*"\.\/components\/ui"/s);
  for (const key of KEYS) {
    assert.ok(app.includes(`t("${key}")`), `App.tsx must use ${key}`);
  }
  const modalStart = app.indexOf("<Modal");
  assert.notEqual(modalStart, -1, "App.tsx must render the warning Modal");
  const modalOpen = app.slice(modalStart, app.indexOf(">", modalStart) + 1);
  assert.match(modalOpen, /width="max-w-md"/);
  assert.match(modalOpen, /hideClose/);
  assert.match(modalOpen, /dismissible=\{false\}/);
  assert.match(app, /rejected\.map\(/);
  assert.match(app, /\{item\.file\}/);
  assert.match(app, /\{item\.reason\}/);
  assert.match(app, /type-mono-code-path/);
  assert.match(app, /rejectedInstall\.length > 0/);
  assert.match(app, /setRejectedInstall\(\[\]\)/);
});

test("AddResult carries rejected entries and useInstall routes them to the warning", () => {
  const api = read("src/api.ts");
  assert.match(api, /export interface AddRejection\s*\{[\s\S]*?file:\s*string;[\s\S]*?reason:\s*string;/);
  assert.match(api, /export interface AddResult\s*\{[\s\S]*?rejected:\s*AddRejection\[\];/);
  const app = read("src/App.tsx");
  assert.match(app, /setRejectedInstall\(r\.rejected\)/);
  assert.doesNotMatch(app, /r\.rejected\.forEach\([^)]*toast/, "rejected archives must not toast");
});

test("Modal supports hiding only the dismiss paths for the warning dialog", () => {
  const ui = read("src/components/ui.tsx");
  assert.match(ui, /hideClose = false/);
  assert.match(ui, /dismissible = true/);
  assert.match(ui, /dismissible\?: boolean/);
});
