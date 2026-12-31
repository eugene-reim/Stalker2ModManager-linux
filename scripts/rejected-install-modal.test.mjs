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
  const approved = {
    en: {
      "mods.install.rejectedTitle": "Archive was not installed",
      "mods.install.rejectedDescription":
        "S2MM cannot safely determine where to place the archive files, so nothing was changed.",
      "mods.install.rejectedNote":
        "Files were not copied into the game folder and the archive was not changed. If the installation was started from Downloads, the archive remains in the list.",
      "mods.install.rejectedClose": "Got it",
    },
    ru: {
      "mods.install.rejectedTitle": "Архив не установлен",
      "mods.install.rejectedDescription":
        "S2MM не может безопасно определить, куда разместить файлы архива, поэтому ничего не изменено.",
      "mods.install.rejectedNote":
        "Файлы не скопированы в папку игры, архив не изменён. Если установка запущена из загрузок, архив остаётся в списке.",
      "mods.install.rejectedClose": "Понятно",
    },
  };
  for (const key of KEYS) {
    assert.equal(en[key], approved.en[key], `en.json ${key} copy differs from the approved prototype`);
    assert.equal(ru[key], approved.ru[key], `ru.json ${key} copy differs from the approved prototype`);
  }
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
  assert.match(modalOpen, /role="alertdialog"/);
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

test("useInstall reports errors, rejections and added mods independently", () => {
  const app = read("src/App.tsx");
  const start = app.indexOf("export function useInstall()");
  const end = app.indexOf("function RejectedInstallDialog");
  assert.ok(start !== -1 && end > start, "App.tsx must define useInstall before RejectedInstallDialog");
  const body = app.slice(start, end);

  assert.match(body, /r\.errors\.forEach\(\(e\) => toast\("error", e\)\);/, "generic errors must still toast");
  assert.equal([...body.matchAll(/toast\("error"/g)].length, 1, "only generic errors toast");
  assert.doesNotMatch(body, /r\.rejected\.forEach/, "rejected entries must not toast individually");
  assert.doesNotMatch(body, /if \(r\.rejected\.length\)/, "rejections must sync on every completed install");
  assert.match(body, /setRejectedInstall\(r\.rejected\);/, "completed install must always replace the rejected list");
  assert.equal([...body.matchAll(/toast\("success"/g)].length, 1, "success toast only appears once");
  assert.match(
    body,
    /r\.errors\.forEach\(\(e\) => toast\("error", e\)\);\s*setRejectedInstall\(r\.rejected\);\s*if \(r\.added\.length\) \{\s*toast\("success",/,
    "combined errors, rejections and added mods must all be reported",
  );
});

test("Modal supports hiding only the dismiss paths for the warning dialog", () => {
  const ui = read("src/components/ui.tsx");
  assert.match(ui, /hideClose = false/);
  assert.match(ui, /dismissible = true/);
  assert.match(ui, /dismissible\?: boolean/);
  assert.match(ui, /role\?: "dialog" \| "alertdialog"/);
  assert.match(ui, /role = "dialog"/);
});
