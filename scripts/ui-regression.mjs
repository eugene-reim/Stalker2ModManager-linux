// Exercises real React interactions against the browser preview's IPC boundary.
// Does not launch the installed application or touch game/user data.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync } from "node:fs";
import { resolve, join } from "node:path";
import puppeteer from "puppeteer-core";
import { findBrowser } from "./ui-regression-browser.mjs";

const root = resolve(import.meta.dirname, "..");
const found = findBrowser();
assert.ok(
  found,
  "No supported browser found: set CHROME_PATH to a Chrome/Chromium executable, or install Chrome/Chromium or Firefox",
);
const { browser: browserKind, executablePath } = found;
console.log(`Using ${browserKind} browser: ${executablePath}`);
const port = 1431;
const server = spawn(
  process.execPath,
  [join(root, "node_modules/vite/bin/vite.js"), "--host", "127.0.0.1", "--port", String(port), "--strictPort"],
  {
    cwd: root,
    stdio: ["ignore", "pipe", "pipe"],
    windowsHide: true,
  },
);
let serverLog = "";
server.stdout.on("data", (chunk) => {
  serverLog = (serverLog + chunk).slice(-2000);
});
server.stderr.on("data", (chunk) => {
  serverLog = (serverLog + chunk).slice(-2000);
});
const delay = (ms) => new Promise((r) => setTimeout(r, ms));
let browser;
try {
  let ready = false;
  for (let i = 0; i < 80; i++) {
    if (server.exitCode !== null) throw new Error(`Preview server exited: ${server.exitCode}\n${serverLog}`);
    try {
      if ((await fetch(`http://127.0.0.1:${port}`)).ok) {
        ready = true;
        break;
      }
    } catch {}
    await delay(200);
  }
  assert.ok(ready, `Preview server did not start\n${serverLog}`);
  browser = await puppeteer.launch({ browser: browserKind, executablePath, headless: true });
  const page = await browser.newPage();
  await page.setViewport({ width: 1320, height: 840 });
  const errors = [];
  page.on("pageerror", (error) => errors.push(error.message));
  const open = async (query) => {
    await page.goto(`http://127.0.0.1:${port}/?${query}`, { waitUntil: "networkidle0" });
    await page.waitForSelector("nav button");
  };
  const clickNav = async (label) => {
    const button = await page.evaluateHandle(
      (label) => [...document.querySelectorAll("nav button")].find((b) => b.innerText.trim() === label),
      label,
    );
    assert.ok(button.asElement(), `Navigation item not found: ${label}`);
    await button.asElement().click();
    await button.dispose();
  };
  const out = join(root, ".local/ui-qa");
  mkdirSync(out, { recursive: true });
  for (const [lang, nav, label] of [
    ["en", "Game tweaks", "Protect Engine.ini from being overwritten"],
    ["ru", "Твики игры", "Защитить Engine.ini от перезаписи"],
  ]) {
    await open(`lang=${lang}`);
    await clickNav(nav);
    const selector = `[role="switch"][aria-label="${label}"]`;
    await page.waitForSelector(selector);
    const number = await page.$("main input:not([type])");
    assert.ok(number, "Expected an editable active tweak");
    await number.click({ count: 3 });
    await number.type("1.3");
    assert.equal(await number.evaluate((e) => e.value), "1.3");
    await page.click(selector);
    await page.waitForFunction(
      (s) => document.querySelector(s)?.getAttribute("aria-checked") === "false" && !document.querySelector(s)?.disabled,
      {},
      selector,
    );
    assert.equal(await number.evaluate((e) => e.value), "1.3", "Protection change discarded the unsaved draft");
    await page.click(selector);
    await page.waitForFunction(
      (s) => document.querySelector(s)?.getAttribute("aria-checked") === "true" && !document.querySelector(s)?.disabled,
      {},
      selector,
    );
    assert.equal(await number.evaluate((e) => e.value), "1.3");
    await page.screenshot({ path: join(out, `tweaks-${lang}.png`) });
    console.log(`PASS ${lang}: protection toggle, settings refresh and draft preservation`);
  }
  await open("lang=en&failProtection=1");
  await clickNav("Game tweaks");
  const protection = '[role="switch"][aria-label="Protect Engine.ini from being overwritten"]';
  await page.waitForSelector(protection);
  await page.click(protection);
  await page.waitForFunction(() => document.body.innerText.includes("Could not change file permissions"));
  assert.equal(
    await page.$eval(protection, (e) => e.getAttribute("aria-checked")),
    "true",
    "Failed operation changed the displayed setting",
  );
  console.log("PASS failed permission change leaves the setting unchanged and reports the error");
  await open("lang=en&failProtectionSave=1");
  await clickNav("Game tweaks");
  await page.waitForSelector(protection);
  await page.click(protection);
  await page.waitForFunction(() => document.body.innerText.includes("Could not save state"));
  await page.waitForFunction((s) => document.querySelector(s)?.getAttribute("aria-checked") === "false", {}, protection);
  assert.ok((await page.$eval("body", (e) => e.innerText)).includes("Could not save state"));
  console.log("PASS partial save failure refreshes the actual protection state while retaining the error");

  // Context menu on a mod row: cursor anchor, disabled hints, keyboard access,
  // Escape handling, viewport clamping and the multi-selection variant.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  const rowMenu = (id, x, y) =>
    page.evaluate(
      ({ id, x, y }) => {
        const row = document.querySelector(`[data-mod-id="${id}"]`);
        const box = row.getBoundingClientRect();
        row.dispatchEvent(
          new MouseEvent("contextmenu", {
            bubbles: true,
            cancelable: true,
            clientX: x ?? box.left + 60,
            clientY: y ?? box.top + 20,
          }),
        );
      },
      { id, x, y },
    );
  const menuLabels = () => page.evaluate(() => [...document.querySelectorAll('[role="menuitem"]')].map((el) => el.textContent.trim()));
  const menuClosed = () => page.waitForFunction(() => !document.querySelector('[role="menu"]'));
  const rowPoint = async (id, avoidMenu) =>
    page.evaluate(
      ({ id, avoidMenu }) => {
        const row = document.querySelector(`[data-mod-id="${id}"]`);
        const rowBox = row.getBoundingClientRect();
        const menu = avoidMenu ? document.querySelector('[role="menu"]') : null;
        const menuBox = menu?.getBoundingClientRect();
        const y = rowBox.top + rowBox.height / 2;
        for (const ratio of [0.25, 0.35, 0.45, 0.55, 0.65, 0.75, 0.15, 0.85]) {
          const x = rowBox.left + rowBox.width * ratio;
          if (menuBox && x >= menuBox.left - 8 && x <= menuBox.right + 8) continue;
          const target = document.elementFromPoint(x, y);
          if (!target || !row.contains(target)) continue;
          if (target.closest("button, input, textarea, select, a, [role='switch'], [role='checkbox']")) continue;
          return { x, y };
        }
        return { x: rowBox.left + 12, y };
      },
      { id, avoidMenu: !!avoidMenu },
    );
  const realRightClickRow = async (id, avoidMenu = false) => {
    const point = await rowPoint(id, avoidMenu);
    await page.mouse.click(point.x, point.y, { button: "right" });
  };
  const realLeftClickRow = async (id, avoidMenu = false) => {
    const point = await rowPoint(id, avoidMenu);
    await page.mouse.click(point.x, point.y);
  };

  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  const items = await menuLabels();
  for (const label of [
    "Open",
    "Disable",
    "Files and exclusions",
    "Configs",
    "Move up",
    "Move to top",
    "Move down",
    "Move to bottom",
    "Reinstall from archive",
    "Reinstall from download",
    "Open folder",
    "Open Nexus page",
    "Edit mod",
    "Remove",
  ]) {
    assert.ok(
      items.some((item) => item.startsWith(label)),
      `context menu is missing “${label}”: ${items.join(", ")}`,
    );
  }
  for (const label of ["Install options", "Check for updates", "Install new version"]) {
    assert.ok(!items.some((item) => item.startsWith(label)), `context menu should hide “${label}”: ${items.join(", ")}`);
  }
  assert.equal(
    await page.$$eval('[role="menuitem"][aria-disabled="true"]', (nodes) => nodes.length),
    0,
    "inapplicable entries must be hidden instead of shown grayed out",
  );
  const clampedBox = await page.$eval('[role="menu"]', (el) => {
    const b = el.getBoundingClientRect();
    return { left: b.left, top: b.top };
  });
  assert.ok(clampedBox.left >= 0 && clampedBox.top >= 0, "menu escaped the top/left viewport edge");
  console.log("PASS context menu lists applicable actions and hides inapplicable ones");
  await page.screenshot({ path: join(out, "mods-context-menu.png") });
  await page.keyboard.press("Escape");
  await menuClosed();
  console.log("PASS Escape closes the context menu");

  await rowMenu("ue4ss");
  await page.waitForSelector('[role="menu"]');
  const firstModItems = await menuLabels();
  assert.ok(
    !firstModItems.some((item) => item.startsWith("Move up") || item.startsWith("Move to top")),
    "the first mod must not offer upward moves",
  );
  assert.ok(
    firstModItems.some((item) => item.startsWith("Move down")),
    "the first mod should still offer downward moves",
  );
  await page.keyboard.press("Escape");
  await menuClosed();
  console.log("PASS load-order entries disappear at the list boundary");

  await rowMenu("overhaul", 1300, 800);
  await page.waitForSelector('[role="menu"]');
  const clamp = await page.$eval('[role="menu"]', (el) => {
    const b = el.getBoundingClientRect();
    return { right: b.right, bottom: b.bottom, width: window.innerWidth, height: window.innerHeight };
  });
  assert.ok(clamp.right <= clamp.width && clamp.bottom <= clamp.height, "menu was not clamped into the viewport");
  await page.keyboard.press("Escape");
  await menuClosed();
  console.log("PASS context menu stays inside the viewport");

  const more = '[aria-label="Actions for Zone Survival Overhaul"]';
  await page.click(more);
  await page.waitForSelector('[role="menu"]');
  await page.keyboard.press("Escape");
  await menuClosed();
  await page.focus(more);
  await page.keyboard.down("Shift");
  await page.keyboard.press("F10");
  await page.keyboard.up("Shift");
  await page.waitForSelector('[role="menu"]');
  await page.screenshot({ path: join(out, "mods-context-menu-keyboard.png") });
  await page.keyboard.press("Escape");
  await menuClosed();
  console.log("PASS row actions button and Shift+F10 open the menu");

  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  await page.evaluate(() =>
    [...document.querySelectorAll('[role="menuitem"]')].find((el) => el.textContent.includes("Files and exclusions")).click(),
  );
  await page.waitForFunction(() => document.querySelector('[role="tab"][aria-selected="true"]')?.textContent.trim() === "Files");
  console.log("PASS menu action opens the requested detail tab");

  const clickButton = (label) =>
    page.evaluate((label) => [...document.querySelectorAll("button")].find((b) => b.textContent.trim() === label).click(), label);
  await clickButton("Select");
  await rowMenu("ue4ss");
  await page.waitForSelector('[role="menu"]');
  await page.keyboard.press("Escape");
  await menuClosed();
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  assert.equal(await page.$eval('[role="menu"]', (el) => el.getAttribute("aria-label")), "2 mods selected");
  assert.deepEqual(await menuLabels(), ["Enable", "Disable", "Remove"]);
  await page.keyboard.press("Escape");
  await menuClosed();
  await clickButton("Done");
  console.log("PASS multi-selection menu reflects the whole selection");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  assert.equal(await page.$("aside"), null, "no details panel should be open initially");
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  assert.equal(await page.$("aside"), null, "right-click must not open the details panel");
  await page.evaluate(() => [...document.querySelectorAll('[role="menuitem"]')].find((el) => el.textContent.trim() === "Open").click());
  await page.waitForSelector("aside");
  assert.ok(
    (await page.$eval("aside", (el) => el.innerText)).includes("Zone Survival Overhaul"),
    "Open should show the details panel for the clicked mod",
  );
  console.log("PASS right-click keeps the details panel closed; Open opens it");

  // Shared row trigger/context behavior with real pointerdown + contextmenu events.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  const moreButton = '[aria-label="Actions for Zone Survival Overhaul"]';
  const readTriggerAria = (selector) =>
    page.$eval(selector, (el) => ({
      haspopup: el.getAttribute("aria-haspopup"),
      expanded: el.getAttribute("aria-expanded"),
      controls: el.getAttribute("aria-controls"),
    }));

  await page.click(moreButton);
  await page.waitForSelector('[role="menu"]');
  let triggerAria = await readTriggerAria(moreButton);
  const openMenuId = await page.$eval('[role="menu"]', (el) => el.id);
  assert.ok(openMenuId, "open menu must expose an id for aria-controls");
  assert.equal(triggerAria.haspopup, "menu");
  assert.equal(triggerAria.expanded, "true");
  assert.equal(triggerAria.controls, openMenuId);
  await page.click(moreButton);
  await menuClosed();
  triggerAria = await readTriggerAria(moreButton);
  assert.equal(triggerAria.expanded, "false");
  assert.equal(triggerAria.controls, null);
  console.log("PASS row actions trigger toggles on re-click and wires ARIA state");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.click(moreButton);
  await page.waitForSelector('[role="menu"]');
  await realRightClickRow("overhaul", true);
  await menuClosed();
  await delay(100);
  assert.equal(await page.$('[role="menu"]'), null, "same-row right-click must not reopen a button-opened menu");
  assert.equal((await readTriggerAria(moreButton)).expanded, "false");
  console.log("PASS same-row right-click closes a menu opened from the row button");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.focus(moreButton);
  await page.keyboard.down("Shift");
  await page.keyboard.press("F10");
  await page.keyboard.up("Shift");
  await page.waitForSelector('[role="menu"]');
  assert.equal((await readTriggerAria(moreButton)).expanded, "true");
  await realRightClickRow("overhaul", true);
  await menuClosed();
  await delay(100);
  assert.equal(await page.$('[role="menu"]'), null, "same-row right-click must not reopen a keyboard-opened menu");
  console.log("PASS same-row right-click closes a menu opened with Shift+F10");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await realRightClickRow("overhaul");
  await page.waitForSelector('[role="menu"]');
  await realRightClickRow("overhaul", true);
  await menuClosed();
  await delay(100);
  assert.equal(await page.$('[role="menu"]'), null, "same-row right-click must toggle a pointer-opened menu closed");
  console.log("PASS same-row right-click toggles a pointer-opened context menu closed");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.click(moreButton);
  await page.waitForSelector('[role="menu"]');
  await realLeftClickRow("overhaul", true);
  await menuClosed();
  console.log("PASS left click outside closes the row menu");

  await open("lang=en");
  await clickNav("Settings");
  const language = '[aria-haspopup="listbox"]';
  await page.waitForSelector(language);
  await page.click(language);
  await page.waitForSelector('[role="listbox"]');
  assert.equal(await page.$$eval('[role="option"]', (nodes) => nodes.length), 3, "language select should list three choices");
  await page.evaluate(() => [...document.querySelectorAll('[role="option"]')].find((el) => el.textContent.trim() === "Русский").click());
  await page.waitForFunction(() => document.querySelector("h1")?.textContent.trim() === "Настройки");
  console.log("PASS custom select applies the chosen language");

  assert.deepEqual(errors, [], "Unexpected page errors");
} finally {
  if (browser) await browser.close();
  server.kill();
}
