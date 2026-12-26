import assert from "node:assert/strict";
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import test from "node:test";

import { findBrowser } from "./ui-regression-browser.mjs";

function tempHome(t) {
  const dir = mkdtempSync(join(tmpdir(), "s2mm-browser-"));
  t.after(() => rmSync(dir, { recursive: true, force: true }));
  return dir;
}

function existsOnly(...paths) {
  const allowed = new Set(paths);
  return (candidate) => allowed.has(candidate);
}

function exeUnder(root, relativePath) {
  const path = join(root, relativePath);
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, "");
  return path;
}

test("CHROME_PATH overrides discovered system browsers", (t) => {
  const home = tempHome(t);
  const override = join(home, "custom-chrome");
  const exists = existsOnly("/usr/bin/google-chrome", "/usr/bin/firefox");
  assert.deepEqual(
    findBrowser({ env: { CHROME_PATH: override }, home, platform: "linux", exists }),
    { browser: "chrome", executablePath: override },
  );
});

test("system Chrome is preferred over system Firefox", (t) => {
  const home = tempHome(t);
  const exists = existsOnly("/usr/bin/google-chrome", "/usr/bin/chromium", "/usr/bin/firefox");
  assert.deepEqual(
    findBrowser({ env: {}, home, platform: "linux", exists }),
    { browser: "chrome", executablePath: "/usr/bin/google-chrome" },
  );
});

test("system Firefox is used when no Chrome is found", (t) => {
  const home = tempHome(t);
  const exists = existsOnly("/usr/bin/firefox");
  assert.deepEqual(
    findBrowser({ env: {}, home, platform: "linux", exists }),
    { browser: "firefox", executablePath: "/usr/bin/firefox" },
  );
});

test("Windows Chrome path is discovered on win32", (t) => {
  const home = tempHome(t);
  const winChrome = "C:/Program Files/Google/Chrome/Application/chrome.exe";
  assert.deepEqual(
    findBrowser({ env: {}, home, platform: "win32", exists: existsOnly(winChrome) }),
    { browser: "chrome", executablePath: winChrome },
  );
});

test("Puppeteer cache discovery picks the newest version numerically", (t) => {
  const home = tempHome(t);
  const older = exeUnder(home, ".cache/puppeteer/chrome/linux-99.0.4844.51/chrome-linux64/chrome");
  const newer = exeUnder(home, ".cache/puppeteer/chrome/linux-120.0.6099.109/chrome-linux/chrome");
  assert.ok(existsSync(older) && existsSync(newer));
  const exists = (candidate) => candidate.startsWith(home) && existsSync(candidate);
  assert.deepEqual(
    findBrowser({ env: {}, home, platform: "linux", exists }),
    { browser: "chrome", executablePath: newer },
  );
});

test("Playwright cache Chromium is used as a fallback and picks the newest", (t) => {
  const home = tempHome(t);
  const older = exeUnder(home, ".cache/ms-playwright/chromium-999/chrome-linux64/chrome");
  const newer = exeUnder(home, ".cache/ms-playwright/chromium-1255/chrome-linux64/chrome");
  assert.ok(existsSync(older) && existsSync(newer));
  const exists = (candidate) => candidate.startsWith(home) && existsSync(candidate);
  assert.deepEqual(
    findBrowser({ env: {}, home, platform: "linux", exists }),
    { browser: "chrome", executablePath: newer },
  );
});

test("returns undefined when no browser exists", (t) => {
  const home = tempHome(t);
  assert.equal(findBrowser({ env: {}, home, platform: "linux", exists: () => false }), undefined);
});
