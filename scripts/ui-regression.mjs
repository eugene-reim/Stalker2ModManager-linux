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
  const waitRoleFocus = (role) => page.waitForFunction((role) => document.activeElement?.getAttribute("role") === role, {}, role);
  const focusControl = async (selector) => {
    await page.waitForFunction(
      (selector) => {
        const element = document.querySelector(selector);
        if (!(element instanceof HTMLElement) || element.hasAttribute("disabled")) return false;
        const rect = element.getBoundingClientRect();
        const style = getComputedStyle(element);
        return (
          rect.width > 0 &&
          rect.height > 0 &&
          style.display !== "none" &&
          style.visibility !== "hidden"
        );
      },
      {},
      selector,
    );
    await page.focus(selector);
    await page.waitForFunction(
      (selector) => document.activeElement === document.querySelector(selector),
      {},
      selector,
    );
  };
  const activeMenuItem = () =>
    page.evaluate(() => {
      const menu = document.querySelector('[role="menu"]');
      const id = menu?.getAttribute("aria-activedescendant");
      const row = id ? document.getElementById(id) : null;
      return {
        id,
        label: row?.textContent.trim() ?? null,
        boxShadow: row ? getComputedStyle(row).boxShadow : null,
      };
    });
  const activeListboxOption = () =>
    page.evaluate(() => {
      const menu = document.querySelector('[role="listbox"]');
      const id = menu?.getAttribute("aria-activedescendant");
      const option = id ? document.getElementById(id) : null;
      return {
        id,
        label: option?.textContent.trim() ?? null,
        selected: option?.getAttribute("aria-selected") ?? null,
        boxShadow: option ? getComputedStyle(option).boxShadow : null,
      };
    });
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

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  await page.evaluate(() => [...document.querySelectorAll('[role="menuitem"]')].find((el) => el.textContent.trim() === "Open").click());
  await page.waitForSelector("aside");
  await page.click('aside button[aria-label="Edit"]');
  await page.waitForFunction(() => document.querySelector('[role="dialog"]')?.textContent.includes("Edit mod"));
  const editNameInput = '[role="dialog"] input';
  await page.click(editNameInput, { count: 3 });
  await page.type(editNameInput, "Overhaul Renamed");
  await clickButton("Save");
  await page.waitForSelector('[data-mod-id="Overhaul Renamed"]');
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  const renameState = await page.evaluate(() => {
    const row = document.querySelector('[data-mod-id="Overhaul Renamed"]');
    const aside = document.querySelector("aside");
    return {
      oldRow: Boolean(document.querySelector('[data-mod-id="overhaul"]')),
      selected: Boolean(row?.classList.contains("bg-elevated")),
      asideText: aside?.textContent ?? "",
    };
  });
  assert.equal(renameState.oldRow, false, "renamed mod folder replaces the old row id");
  assert.equal(renameState.selected, true, "renamed mod stays selected in the list");
  assert.ok(renameState.asideText.includes("Overhaul Renamed"), "details panel stays open for the renamed mod");
  console.log("PASS editing a mod name keeps selection and closes the edit dialog");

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
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.focus(moreButton);
  await page.keyboard.down("Shift");
  await page.keyboard.press("F10");
  await page.keyboard.up("Shift");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const keyboardShiftRowMenu = await activeMenuItem();
  assert.notEqual(keyboardShiftRowMenu.boxShadow, "none", "Shift+F10 menu should show the keyboard active ring");
  await page.focus(moreButton);
  await page.keyboard.down("Shift");
  await page.keyboard.press("F10");
  await page.keyboard.up("Shift");
  await menuClosed();
  assert.equal((await readTriggerAria(moreButton)).expanded, "false");
  console.log("PASS Shift+F10 opens and toggles the row menu closed");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await focusControl(moreButton);
  const triggerRect = await page.$eval(moreButton, (el) => {
    const box = el.getBoundingClientRect();
    return { left: box.left, top: box.top, bottom: box.bottom };
  });
  try {
    await page.keyboard.press("ContextMenu");
  } catch (error) {
    if (!String(error).includes('Unknown key: "ContextMenu"')) throw error;
    // puppeteer-core's Firefox BiDi key map has no ContextMenu entry, so fall
    // back to the keydown that the menu trigger consumes.
    await page.$eval(moreButton, (el) =>
      el.dispatchEvent(new KeyboardEvent("keydown", { key: "ContextMenu", bubbles: true, cancelable: true })),
    );
  }
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const anchoredMenu = await page.$eval('[role="menu"]', (el) => {
    const box = el.getBoundingClientRect();
    return {
      left: box.left,
      top: box.top,
      width: box.width,
      height: box.height,
      placement: el.getAttribute("data-placement"),
      viewportWidth: window.innerWidth,
    };
  });
  const expectedMenuLeft = Math.min(
    Math.max(triggerRect.left, 8),
    anchoredMenu.viewportWidth - 8 - anchoredMenu.width,
  );
  const expectedMenuTop = anchoredMenu.placement === "top" ? triggerRect.top - 4 - anchoredMenu.height : triggerRect.bottom + 4;
  assert.ok(
    Math.abs(anchoredMenu.left - expectedMenuLeft) <= 1.5,
    `keyboard ContextMenu must align to the trigger and clamp to the viewport: ${JSON.stringify({ triggerRect, anchoredMenu, expectedMenuLeft })}`,
  );
  assert.ok(
    Math.abs(anchoredMenu.top - expectedMenuTop) <= 1.5,
    `keyboard ContextMenu must anchor vertically to the trigger: ${JSON.stringify({ triggerRect, anchoredMenu })}`,
  );
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), moreButton),
    true,
    "Escape after keyboard ContextMenu must restore focus to the row menu trigger",
  );
  console.log("PASS ContextMenu key anchors to the trigger and restores focus on Escape");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("f");
  const typedContextItem = await activeMenuItem();
  assert.ok(
    typedContextItem.label?.startsWith("Files and exclusions"),
    `context menu typeahead should activate the matching entry, got ${typedContextItem.label}`,
  );
  assert.notEqual(typedContextItem.boxShadow, "none", "context menu typeahead should show the active ring");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("m");
  assert.ok((await activeMenuItem()).label?.startsWith("Move up"), "typeahead should activate the first M entry");
  await page.keyboard.press("m");
  assert.ok(
    (await activeMenuItem()).label?.startsWith("Move to top"),
    "repeating the same character should cycle to the next matching entry",
  );
  await page.keyboard.press("m");
  assert.ok(
    (await activeMenuItem()).label?.startsWith("Move down"),
    "repeating the same character should keep cycling matching entries",
  );
  console.log("PASS context menu typeahead moves and cycles the active row");
  await page.keyboard.press("Escape");
  await menuClosed();

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await realRightClickRow("overhaul");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("f");
  const changedContextItem = await activeMenuItem();
  assert.ok(
    changedContextItem.label?.startsWith("Files and exclusions"),
    "precondition: context menu typeahead moved the active row",
  );
  assert.notEqual(changedContextItem.boxShadow, "none", "precondition: keyboard typeahead shows the active ring");
  await realRightClickRow("ue4ss", true);
  await page.waitForFunction(
    () =>
      document.querySelector('[role="menu"]')?.getAttribute("aria-label") === "UE4SS" &&
      document.activeElement === document.querySelector('[role="menu"]'),
  );
  const reopenedContextItem = await activeMenuItem();
  assert.equal(reopenedContextItem.label, "Open", "right-clicking another row should reset the initial active row");
  assert.equal(reopenedContextItem.boxShadow, "none", "mouse-opened replacement menu must not keep the keyboard ring");
  console.log("PASS right-clicking another row after typeahead opens fresh active state without a ring");
  await page.keyboard.press("Escape");
  await menuClosed();

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="ballistics"]');
  await realRightClickRow("ballistics");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const outsideRightClickPoint = await page.$eval("h1", (el) => {
    const box = el.getBoundingClientRect();
    return { x: box.left + 10, y: box.top + 10 };
  });
  await page.mouse.click(outsideRightClickPoint.x, outsideRightClickPoint.y, { button: "right" });
  await menuClosed();
  console.log("PASS outside right-click closes the context menu");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await clickButton("Select");
  await page.waitForSelector('[data-mod-id="overhaul"] [role="checkbox"]');
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  await page.waitForFunction(
    () => document.querySelector('[data-mod-id="overhaul"] [role="checkbox"]')?.getAttribute("aria-checked") === "true",
  );
  await page.click('[data-mod-id="overhaul"] [role="checkbox"]');
  await menuClosed();
  assert.equal(
    await page.$eval('[data-mod-id="overhaul"] [role="checkbox"]', (el) => el.getAttribute("aria-checked")),
    "false",
    "row checkbox should handle the click after closing the open menu",
  );
  await clickButton("Done");
  console.log("PASS clicking a row checkbox closes an open context menu and toggles once");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="weight"]');
  await rowMenu("weight");
  await page.waitForSelector('[role="menu"]');
  const optionsRowButton = await page.evaluateHandle(() =>
    [...document.querySelectorAll('[data-mod-id="weight"] button')].find((el) => el.textContent.includes("Options")),
  );
  assert.ok(optionsRowButton.asElement(), "weight row should expose an Options control");
  await optionsRowButton.asElement().click();
  await optionsRowButton.dispose();
  await menuClosed();
  await page.waitForSelector('[role="dialog"]');
  await clickButton("Cancel");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  console.log("PASS clicking the row Options control closes an open context menu and opens the dialog");

  // Separator parity: create, collapse summary, filter modes, color, send, remove, settings.
  const sepMenu = (id) =>
    page.evaluate((id) => {
      const row = document.querySelector(`[data-separator-id="${id}"]`);
      const box = row.getBoundingClientRect();
      row.dispatchEvent(
        new MouseEvent("contextmenu", {
          bubbles: true,
          cancelable: true,
          clientX: box.left + 60,
          clientY: box.top + 20,
        }),
      );
    }, id);
  const clickMenuItem = async (label) => {
    const found = await page.evaluate((label) => {
      const el = [...document.querySelectorAll('[role="menuitem"]')].find((node) => node.textContent.trim().startsWith(label));
      if (!el) return false;
      el.click();
      return true;
    }, label);
    assert.ok(found, `menu item not found: ${label}`);
  };
  const clickSubmenu = async (label) => {
    const found = await page.evaluate((label) => {
      const el = [...document.querySelectorAll('[role="menuitem"]')].find(
        (node) => node.textContent.trim().startsWith(label) && node.getAttribute("aria-haspopup") === "menu",
      );
      if (!el) return false;
      el.click();
      return true;
    }, label);
    assert.ok(found, `submenu item not found: ${label}`);
    await page.waitForSelector('[role="menu"][data-parent-item]');
  };
  const entryOrder = () => page.evaluate(() => [...document.querySelectorAll("[data-entry-id]")].map((el) => el.getAttribute("data-entry-id")));
  const parseRgb = (value) => {
    const match = value.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
    return match ? [Number(match[1]), Number(match[2]), Number(match[3])] : null;
  };
  const relativeLuminance = ([red, green, blue]) => {
    const linear = (channel) => {
      const value = channel / 255;
      return value <= 0.03928 ? value / 12.92 : Math.pow((value + 0.055) / 1.055, 2.4);
    };
    return 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
  };
  const contrastRatio = (first, second) => {
    const a = relativeLuminance(parseRgb(first));
    const b = relativeLuminance(parseRgb(second));
    return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
  };

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Create separator above");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
  await page.type('input[placeholder="For example, Gameplay"]', "Gameplay");
  await clickButton("Create");
  await page.waitForSelector('[data-separator-id="Gameplay_separator"]');
  const createdOrder = await entryOrder();
  assert.ok(
    createdOrder.indexOf("Gameplay_separator") < createdOrder.indexOf("overhaul") &&
      createdOrder.indexOf("Gameplay_separator") > createdOrder.indexOf("mcm"),
    "separator should be inserted above the clicked mod",
  );
  const priorityInfo = await page.evaluate(() => {
    const sep = document.querySelector('[data-separator-id="Gameplay_separator"] span.w-7');
    const mod = document.querySelector('[data-mod-id="overhaul"] span.w-7');
    return {
      sepText: sep?.textContent.trim() ?? null,
      modText: mod?.textContent.trim() ?? null,
      sepLeft: sep?.getBoundingClientRect().left ?? null,
      modLeft: mod?.getBoundingClientRect().left ?? null,
    };
  });
  assert.equal(priorityInfo.sepText, "03", "separator shows its sequential entry priority");
  assert.equal(priorityInfo.modText, "04", "following mod advances past the separator priority");
  assert.ok(
    priorityInfo.sepLeft !== null && Math.abs(priorityInfo.sepLeft - priorityInfo.modLeft) <= 1,
    `mod and separator priority columns must align: ${JSON.stringify(priorityInfo)}`,
  );
  await page.click('[data-separator-id="Gameplay_separator"] button[aria-label^="Collapse Gameplay"]');
  await page.waitForFunction(() => !document.querySelector('[data-mod-id="overhaul"]'));
  assert.equal(
    await page.$eval('[data-separator-id="Gameplay_separator"] button[aria-expanded]', (el) => el.getAttribute("aria-expanded")),
    "false",
  );
  assert.equal(
    await page.$eval('[data-separator-id="Gameplay_separator"]', (el) => el.getAttribute("aria-expanded")),
    null,
    "aria-expanded belongs on the chevron button, not the role-less row",
  );
  assert.ok((await page.$eval('[data-separator-id="Gameplay_separator"]', (el) => el.innerText)).includes("6 mods"));
  await page.click('[data-separator-id="Gameplay_separator"] button[aria-label^="Expand Gameplay"]');
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.type('[aria-label="Search mods"]', "hud");
  await page.waitForFunction(() => document.body.innerText.includes("Separators:"));
  assert.equal(await page.$('[data-mod-id="overhaul"]'), null, "filter should hide non-matching mods");
  assert.ok(await page.$('[data-separator-id="Gameplay_separator"]'));
  await sepMenu("Gameplay_separator");
  await page.waitForSelector('[role="menu"]');
  await clickSubmenu("Collapse");
  const collapseItems = await page.$$eval('[role="menu"][data-parent-item] [role="menuitem"]', (nodes) =>
    nodes
      .filter((node) => /collapse|expand/i.test(node.textContent))
      .map((node) => ({ label: node.textContent.trim(), disabled: node.getAttribute("aria-disabled") })),
  );
  assert.ok(collapseItems.length >= 4, `separator submenu should offer collapse actions: ${JSON.stringify(collapseItems)}`);
  assert.ok(
    collapseItems.every((item) => item.disabled === "true"),
    `collapse actions must be disabled while filtering: ${JSON.stringify(collapseItems)}`,
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="menu"][data-parent-item]'));
  assert.ok(await page.$('[role="menu"]'), "Escape first closes the submenu and keeps the parent menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  await clickButton("Hide");
  await page.waitForFunction(() => !document.querySelector('[data-separator-id="Gameplay_separator"]'));
  assert.ok(await page.$('[data-mod-id="hud"]'));
  await page.click('[aria-label="Search mods"]', { count: 3 });
  await page.keyboard.press("Backspace");
  await page.waitForFunction(() => !document.body.innerText.includes("Separators:"));
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await sepMenu("Gameplay_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Color");
  await page.waitForSelector('[role="dialog"]');
  await page.click('[role="dialog"] button[aria-label="Use color #f1c40f"]');
  await clickButton("OK");
  await page.waitForFunction(() => Boolean(document.querySelector('[data-separator-id="Gameplay_separator"]')?.style.backgroundColor));
  await delay(250);
  const brightColors = await page.$eval('[data-separator-id="Gameplay_separator"]', (el) => {
    const rowStyle = getComputedStyle(el);
    const button = el.querySelector("button[aria-expanded]");
    const priority = el.querySelector("span.w-7");
    const count = el.querySelector("span.shrink-0.type-mono-keycap-metadata");
    return {
      background: rowStyle.backgroundColor,
      text: rowStyle.color,
      button: button ? getComputedStyle(button).color : "",
      priorityColor: priority ? getComputedStyle(priority).color : "",
      priorityOpacity: priority ? getComputedStyle(priority).opacity : "",
      countColor: count ? getComputedStyle(count).color : "",
      countOpacity: count ? getComputedStyle(count).opacity : "",
    };
  });
  assert.equal(brightColors.background, "rgb(116, 98, 18)", "separator surface uses the 42% soft tint");
  assert.ok(
    contrastRatio(brightColors.text, brightColors.background) >= 4.5,
    `row text needs readable contrast on bright preset: ${JSON.stringify(brightColors)}`,
  );
  assert.ok(
    contrastRatio(brightColors.button, brightColors.background) >= 4.5,
    `separator icon must inherit readable contrast: ${JSON.stringify(brightColors)}`,
  );
  assert.equal(brightColors.priorityOpacity, "1", "separator priority text must not lower contrast with opacity");
  assert.ok(
    contrastRatio(brightColors.priorityColor, brightColors.background) >= 4.5,
    `separator priority needs readable contrast: ${JSON.stringify(brightColors)}`,
  );
  assert.equal(brightColors.countOpacity, "1", "separator count text must not lower contrast with opacity");
  assert.ok(
    contrastRatio(brightColors.countColor, brightColors.background) >= 4.5,
    `separator count needs readable contrast: ${JSON.stringify(brightColors)}`,
  );
  await page.click('[data-separator-id="Gameplay_separator"] button[aria-label^="Collapse Gameplay"]');
  await page.waitForFunction(() => !document.querySelector('[data-mod-id="overhaul"]'));
  const summaryColors = await page.$$eval('[data-separator-id="Gameplay_separator"] span[title]', (nodes) =>
    nodes
      .filter((node) => /(in group|needs attention)/i.test(node.title))
      .map((node) => {
        const style = getComputedStyle(node);
        return { title: node.title, color: style.color, background: style.backgroundColor };
      }),
  );
  assert.ok(summaryColors.length >= 4, `bright separator should show summary badges: ${JSON.stringify(summaryColors)}`);
  for (const badge of summaryColors) {
    assert.ok(
      contrastRatio(badge.color, badge.background) >= 4.5,
      `summary badge needs readable contrast: ${JSON.stringify(badge)}`,
    );
  }
  await page.click('[data-separator-id="Gameplay_separator"] button[aria-label^="Expand Gameplay"]');
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await sepMenu("Gameplay_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Rename separator");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Rename separator"));
  await page.click('input[placeholder="For example, Gameplay"]', { count: 3 });
  await page.type('input[placeholder="For example, Gameplay"]', "Utilities");
  await clickButton("Rename");
  await page.waitForSelector('[data-separator-id="Utilities_separator"]');
  await clickButton("Select");
  const separatorCheckbox = '[data-separator-id="Utilities_separator"] [role="checkbox"]';
  await page.waitForSelector(separatorCheckbox);
  await delay(200);
  const checkboxContrast = await page.evaluate((selector) => {
    const checkbox = document.querySelector(selector);
    const row = checkbox.closest("[data-separator-id]");
    const checkboxStyle = getComputedStyle(checkbox);
    const rowStyle = getComputedStyle(row);
    return {
      border: checkboxStyle.borderTopColor,
      background: checkboxStyle.backgroundColor,
      rowBackground: rowStyle.backgroundColor,
    };
  }, separatorCheckbox);
  assert.ok(
    contrastRatio(checkboxContrast.border, checkboxContrast.rowBackground) >= 3,
    `separator checkbox border needs contrast: ${JSON.stringify(checkboxContrast)}`,
  );
  await page.click(separatorCheckbox);
  await page.waitForFunction(
    (selector) => getComputedStyle(document.querySelector(selector)).backgroundColor !== "rgba(0, 0, 0, 0)",
    {},
    separatorCheckbox,
  );
  await delay(250);
  const checkedBackground = await page.$eval(separatorCheckbox, (el) => getComputedStyle(el).backgroundColor);
  assert.ok(
    contrastRatio(checkedBackground, checkboxContrast.rowBackground) >= 4.5,
    "checked separator checkbox needs a contrasting surface",
  );
  await page.click(separatorCheckbox);
  await page.click('[data-mod-id="ue4ss"] [role="checkbox"]');
  await clickButton("Send to separator...");
  await page.waitForFunction(() => document.querySelector('[role="dialog"]')?.textContent.includes("Send to separator"));
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('[role="dialog"] button')].find((b) => b.textContent.trim().startsWith("Utilities"));
    button.click();
  });
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  const sentOrder = await entryOrder();
  assert.ok(sentOrder.indexOf("ue4ss") > sentOrder.indexOf("Utilities_separator"), "sent mod should join the separator group");
  await clickButton("Done");
  await sepMenu("Utilities_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Delete separator");
  await page.waitForSelector('[role="alertdialog"]');
  await clickButton("Remove");
  await page.waitForFunction(() => !document.querySelector('[data-separator-id="Utilities_separator"]'));
  await page.evaluate(() => {
    const list = document.querySelector("[data-entry-id]").parentElement;
    list.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 200, clientY: 700 }));
  });
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Create separator");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
  await page.type('input[placeholder="For example, Gameplay"]', "Kept");
  await clickButton("Create");
  await page.waitForSelector('[data-separator-id="Kept_separator"]');
  const keptOrder = await entryOrder();
  assert.equal(keptOrder[keptOrder.length - 1], "Kept_separator", "background create should append at the end");
  await clickNav("Settings");
  await page.waitForFunction(() => document.body.innerText.toLowerCase().includes("mod list"));
  const collapseToggle = 'button[role="switch"][aria-label="Collapse separator groups"]';
  await page.waitForSelector(collapseToggle);
  assert.equal(await page.$eval(collapseToggle, (el) => el.getAttribute("aria-checked")), "true");
  await page.click(collapseToggle);
  await page.waitForFunction((s) => document.querySelector(s)?.getAttribute("aria-checked") === "false", {}, collapseToggle);
  await page.evaluate(() => {
    const button = [...document.querySelectorAll("nav button")].find((b) => b.innerText.trim().startsWith("Mods"));
    button.click();
  });
  await page.waitForSelector('[data-separator-id="Kept_separator"]');
  assert.equal(
    await page.$('[data-separator-id="Kept_separator"] button[aria-label^="Collapse"]'),
    null,
    "turning collapsible separators off should hide the chevron",
  );
  assert.equal(
    await page.$('[aria-label="Separator: Kept"]'),
    null,
    "uncolored separators must not show a gray scrollbar marker",
  );
  console.log("PASS separator create, collapse, filter, color, rename, send, remove and settings flows");

  // Approved separator menu structure, submenus, priority/info/send modals and scrollbar overlay.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  assert.equal(await page.$(".mod-list-scrollbar"), null, "scrollbar overlay is hidden when the list fits");
  const createBackgroundSeparator = async (name) => {
    await page.evaluate(() => {
      const list = document.querySelector("[data-entry-id]").parentElement;
      list.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true, clientX: 200, clientY: 700 }));
    });
    await page.waitForSelector('[role="menu"]');
    await clickMenuItem("Create separator");
    await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
    await page.type('input[placeholder="For example, Gameplay"]', name);
    await clickButton("Create");
    await page.waitForSelector(`[data-separator-id="${name}_separator"]`);
  };
  await createBackgroundSeparator("Alpha");
  await createBackgroundSeparator("Beta");
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  const rootLabels = await page.$$eval('[role="menu"]:not([data-parent-item]) > [role="menuitem"]', (nodes) =>
    nodes.map((node) => ({
      label: node.textContent.trim(),
      hasIcon: Boolean(node.querySelector("svg")),
      popup: node.getAttribute("aria-haspopup"),
    })),
  );
  assert.deepEqual(
    rootLabels.map((item) => item.label),
    ["Rename separator", "Create separator", "Color", "Move", "Collapse", "Information", "Delete separator"],
    `separator menu must match the approved structure: ${JSON.stringify(rootLabels)}`,
  );
  assert.ok(rootLabels.every((item) => item.hasIcon), "separator menu items carry icons");
  assert.ok(rootLabels.every((item) => !item.label.endsWith("...")), "separator menu labels drop ellipses");
  for (const label of ["Create separator", "Move", "Collapse"]) {
    assert.equal(rootLabels.find((item) => item.label === label)?.popup, "menu", `${label} must open a submenu`);
  }
  await clickSubmenu("Create separator");
  const submenuAria = await page.evaluate(() => {
    const root = document.querySelector('[role="menu"]:not([data-parent-item])');
    const trigger = [...(root?.querySelectorAll('[role="menuitem"]') ?? [])].find((node) =>
      node.textContent.trim().startsWith("Create separator"),
    );
    const submenu = document.querySelector('[role="menu"][data-parent-item]');
    return {
      expanded: trigger?.getAttribute("aria-expanded") ?? null,
      controls: trigger?.getAttribute("aria-controls") ?? null,
      submenuId: submenu?.id ?? null,
      submenuLabel: submenu?.getAttribute("aria-label") ?? null,
    };
  });
  assert.equal(submenuAria.expanded, "true");
  assert.equal(submenuAria.controls, submenuAria.submenuId);
  assert.equal(submenuAria.submenuLabel, "Create separator");
  const createLabels = await page.$$eval('[role="menu"][data-parent-item] [role="menuitem"]', (nodes) =>
    nodes.map((node) => node.textContent.trim()),
  );
  assert.deepEqual(createLabels, ["Above", "Below"]);
  await clickMenuItem("Below");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
  await clickButton("Cancel");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));

  // Dropdown uses the ARIA active-descendant pattern: rows stay non-focusable,
  // the menu surface owns focus and the active row shows the visible inset
  // focus ring. "Focus-open" is therefore the keyboard-active item:
  // ArrowRight/Enter/Space opens the submenu; hover also opens it. ArrowLeft
  // and Escape close the submenu and return focus to the parent menu; outside
  // click and selection close it together with the root menu.
  const rootItemPoint = (label) =>
    page.evaluate((label) => {
      const root = document.querySelector('[role="menu"]:not([data-parent-item])');
      const item = [...(root?.querySelectorAll('[role="menuitem"]') ?? [])].find(
        (node) => node.textContent.trim() === label,
      );
      if (!item) return null;
      const box = item.getBoundingClientRect();
      return { x: box.left + box.width / 2, y: box.top + box.height / 2 };
    }, label);
  const rootMenuFocused = () =>
    page.evaluate(
      () =>
        document.activeElement !== null &&
        document.activeElement === document.querySelector('[role="menu"]:not([data-parent-item])'),
    );

  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  const activeBeforeOpen = await activeMenuItem();
  assert.equal(activeBeforeOpen.label, "Create separator");
  assert.notEqual(activeBeforeOpen.boxShadow, "none", "keyboard-active item shows a visible focus state");
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(() => document.activeElement?.getAttribute("role") === "menu" && document.activeElement?.hasAttribute("data-parent-item"));
  const submenuActive = await page.evaluate(() => {
    const menu = document.querySelector('[role="menu"][data-parent-item]');
    const id = menu?.getAttribute("aria-activedescendant");
    const row = id ? document.getElementById(id) : null;
    return { label: row?.textContent.trim() ?? null, boxShadow: row ? getComputedStyle(row).boxShadow : null };
  });
  assert.equal(submenuActive.label, "Above");
  assert.notEqual(submenuActive.boxShadow, "none", "keyboard-opened submenu shows its active item focus ring");
  await page.keyboard.press("ArrowLeft");
  await page.waitForFunction(
    () =>
      !document.querySelector('[role="menu"][data-parent-item]') &&
      document.activeElement === document.querySelector('[role="menu"]:not([data-parent-item])'),
  );
  const parentActive = await activeMenuItem();
  assert.equal(parentActive.label, "Create separator");
  await page.keyboard.press(" ");
  await page.waitForFunction(() => document.activeElement?.getAttribute("role") === "menu" && document.activeElement?.hasAttribute("data-parent-item"));
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      !document.querySelector('[role="menu"][data-parent-item]') &&
      document.activeElement === document.querySelector('[role="menu"]:not([data-parent-item])'),
  );
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => document.activeElement?.getAttribute("role") === "menu" && document.activeElement?.hasAttribute("data-parent-item"));
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      !document.querySelector('[role="menu"][data-parent-item]') &&
      document.activeElement === document.querySelector('[role="menu"]:not([data-parent-item])'),
  );
  await page.keyboard.press("Escape");
  await menuClosed();

  // Outside click closes an open submenu together with the root menu.
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowRight");
  await page.waitForSelector('[role="menu"][data-parent-item]');
  await realLeftClickRow("overhaul", true);
  await menuClosed();

  // Hovering the same submenu trigger returns focus to the root menu without closing the submenu.
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowRight");
  await page.waitForSelector('[role="menu"][data-parent-item]');
  const createPoint = await rootItemPoint("Create separator");
  assert.ok(createPoint, "Create separator trigger should be present");
  await page.mouse.move(createPoint.x, createPoint.y);
  await page.mouse.move(createPoint.x + 1, createPoint.y);
  await page.waitForFunction(
    () =>
      document.activeElement === document.querySelector('[role="menu"]:not([data-parent-item])') &&
      Boolean(document.querySelector('[role="menu"][data-parent-item]')),
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () =>
      !document.querySelector('[role="menu"][data-parent-item]') &&
      document.activeElement === document.querySelector('[role="menu"]:not([data-parent-item])'),
  );
  await page.keyboard.press("Escape");
  await menuClosed();

  // Hover opens the requested submenu; moving to a sibling closes it.
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  const movePoint = await rootItemPoint("Move");
  assert.ok(movePoint, "Move trigger should be present");
  await page.mouse.move(movePoint.x, movePoint.y);
  await page.waitForSelector('[role="menu"][data-parent-item]');
  assert.equal(
    await page.$eval('[role="menu"][data-parent-item]', (el) => el.getAttribute("aria-label")),
    "Move",
    "hover opens the requested submenu",
  );
  const colorPoint = await rootItemPoint("Color");
  await page.mouse.move(colorPoint.x, colorPoint.y);
  await page.mouse.move(colorPoint.x + 2, colorPoint.y);
  await page.waitForFunction(() => !document.querySelector('[role="menu"][data-parent-item]'));
  await page.keyboard.press("Escape");
  await menuClosed();

  // Root arrow navigation closes a hover-opened submenu so active state and submenu stay in sync.
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const movePoint2 = await rootItemPoint("Move");
  await page.mouse.move(movePoint2.x, movePoint2.y);
  await page.waitForSelector('[role="menu"][data-parent-item]');
  await page.keyboard.press("ArrowDown");
  await page.waitForFunction(() => !document.querySelector('[role="menu"][data-parent-item]'));
  const syncedActive = await activeMenuItem();
  assert.equal(syncedActive.label, "Collapse", "root ArrowDown advances past hovered Move and closes its submenu");
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(
    () => document.querySelector('[role="menu"][data-parent-item]')?.getAttribute("aria-label") === "Collapse",
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="menu"][data-parent-item]'));
  assert.equal((await activeMenuItem()).label, "Collapse");
  await page.keyboard.press("Escape");
  await menuClosed();

  // Pointer entering a non-submenu root item closes a focused keyboard-opened submenu and returns focus to the root menu.
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(() => document.activeElement?.getAttribute("role") === "menu" && document.activeElement?.hasAttribute("data-parent-item"));
  const colorPoint2 = await rootItemPoint("Color");
  await page.mouse.move(colorPoint2.x, colorPoint2.y);
  await page.mouse.move(colorPoint2.x + 2, colorPoint2.y);
  await page.waitForFunction(() => !document.querySelector('[role="menu"][data-parent-item]'));
  assert.equal(await rootMenuFocused(), true, "closing a focused submenu with the pointer returns focus to the root menu");
  await page.keyboard.press("ArrowDown");
  assert.equal((await activeMenuItem()).label, "Move", "root arrow keys keep working after pointer returns focus");
  await page.keyboard.press("Escape");
  await menuClosed();

  // Pointer entering another submenu parent replaces the focused submenu without dropping focus to the page.
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(() => document.activeElement?.getAttribute("role") === "menu" && document.activeElement?.hasAttribute("data-parent-item"));
  const movePoint3 = await rootItemPoint("Move");
  await page.mouse.move(movePoint3.x, movePoint3.y);
  await page.waitForFunction(
    () => document.querySelector('[role="menu"][data-parent-item]')?.getAttribute("aria-label") === "Move",
  );
  assert.equal(await rootMenuFocused(), true, "replacing a focused submenu with the pointer keeps focus on the root menu");
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(
    () => document.activeElement?.getAttribute("role") === "menu" && document.activeElement?.getAttribute("aria-label") === "Move",
  );
  await page.keyboard.press("Escape");
  await page.keyboard.press("Escape");
  await menuClosed();

  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickSubmenu("Move");
  const moveLabels = await page.$$eval('[role="menu"][data-parent-item] [role="menuitem"]', (nodes) =>
    nodes.map((node) => node.textContent.trim()),
  );
  assert.deepEqual(moveLabels, [
    "Move up",
    "Move to top",
    "Move down",
    "Move to bottom",
    "Move to priority",
    "Send to separator",
  ]);
  await clickMenuItem("Move to priority");
  await page.waitForFunction(() => document.querySelector('[role="dialog"]')?.textContent.includes("Move to priority"));
  const priorityInput = 'input[inputmode="numeric"]';
  await page.waitForSelector(priorityInput);
  await page.$eval(priorityInput, (el) => el.blur());
  await page.waitForFunction(
    (selector) => {
      const input = document.querySelector(selector);
      return input && !input.matches(":focus-visible") && getComputedStyle(input).borderTopColor === "rgb(138, 140, 119)";
    },
    {},
    priorityInput,
  );
  assert.equal(
    await page.$eval(priorityInput, (el) => getComputedStyle(el).borderTopColor),
    "rgb(138, 140, 119)",
    "unfocused modal Input uses border-control on the overlay surface",
  );
  await page.click(priorityInput, { count: 3 });
  await page.type(priorityInput, "06");
  await clickButton("Move");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  const movedOrder = await entryOrder();
  assert.equal(movedOrder[5], "Alpha_separator", `priority modal reorders entries: ${JSON.stringify(movedOrder)}`);

  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Color");
  await page.waitForSelector('[role="dialog"]');
  await page.click('[role="dialog"] button[aria-label="Use color #2980b9"]');
  const previewBackground = await page.$eval('[role="dialog"] .h-10', (el) => getComputedStyle(el).backgroundColor);
  assert.equal(previewBackground, "rgb(32, 69, 90)", "color preview uses the 42% soft tint");
  await clickButton("OK");
  await page.waitForFunction(() => Boolean(document.querySelector('[data-separator-id="Alpha_separator"]')?.style.backgroundColor));

  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Information");
  await page.waitForFunction(() =>
    document.querySelector('[role="dialog"]')?.textContent.includes("Separator information"),
  );
  const infoText = await page.$eval('[role="dialog"]', (el) => el.innerText);
  assert.ok(infoText.includes("Alpha"), `info modal shows the name: ${infoText}`);
  assert.ok(infoText.includes("mods/Alpha_separator"), `info modal shows the folder: ${infoText}`);
  assert.ok(infoText.includes("#2980b9"), `info modal shows the stored hex: ${infoText}`);
  assert.ok(infoText.includes("3 (2 enabled)"), `info modal shows mod and enabled counts: ${infoText}`);
  const closeButtonState = await page.evaluate(() => {
    const button = [...document.querySelectorAll('[role="dialog"] button')].find((el) => el.textContent.trim() === "Close");
    if (!button) return null;
    return {
      border: getComputedStyle(button).borderTopColor,
      focusVisible: button.matches(":focus-visible"),
    };
  });
  assert.ok(closeButtonState, "info modal must render the Close button");
  assert.equal(closeButtonState.focusVisible, false, "modal secondary Button must not be focus-visible");
  assert.equal(
    closeButtonState.border,
    "rgb(138, 140, 119)",
    "modal secondary Button uses border-control on the overlay surface",
  );
  await clickButton("Close");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));

  // No child highlight: hovered or selected separators outline only their own row.
  await page.mouse.move(10, 10);
  const childIds = ["weight", "lua", "nightvision"];
  const childBackgrounds = () =>
    page.evaluate(
      (ids) => ids.map((id) => getComputedStyle(document.querySelector(`[data-mod-id="${id}"]`)).backgroundColor),
      childIds,
    );
  const normalChildBackgrounds = await childBackgrounds();
  const alphaPoint = await page.$eval('[data-separator-id="Alpha_separator"]', (el) => {
    const box = el.getBoundingClientRect();
    return { x: box.left + 160, y: box.top + box.height / 2 };
  });
  await page.mouse.move(alphaPoint.x, alphaPoint.y);
  await page.waitForFunction(
    (id) =>
      getComputedStyle(document.querySelector(`[data-separator-id="${id}"]`)).borderLeftColor === "rgb(224, 165, 38)",
    {},
    "Alpha_separator",
  );
  await delay(100);
  assert.deepEqual(await childBackgrounds(), normalChildBackgrounds, "hovering a separator must not tint child mod rows");
  const hoveredSeparatorStyle = await page.$eval('[data-separator-id="Alpha_separator"]', (el) => {
    const style = getComputedStyle(el);
    return { shadow: style.boxShadow, border: style.borderLeftColor };
  });
  assert.notEqual(hoveredSeparatorStyle.shadow, "none", "hovered separator outlines only its own row");
  assert.equal(hoveredSeparatorStyle.border, "rgb(224, 165, 38)", "hovered separator uses the accent border");
  await page.mouse.click(alphaPoint.x, alphaPoint.y);
  await delay(100);
  assert.deepEqual(await childBackgrounds(), normalChildBackgrounds, "selecting a separator must not tint child mod rows");
  const selectedSeparatorStyle = await page.evaluate(() => {
    const separator = document.querySelector('[data-separator-id="Alpha_separator"]');
    const child = document.querySelector('[data-mod-id="weight"]');
    const sepStyle = getComputedStyle(separator);
    const childStyle = getComputedStyle(child);
    return {
      shadow: sepStyle.boxShadow,
      border: sepStyle.borderLeftColor,
      childShadow: childStyle.boxShadow,
    };
  });
  assert.notEqual(selectedSeparatorStyle.shadow, "none", "selected separator keeps its own outline");
  assert.equal(selectedSeparatorStyle.border, "rgb(224, 165, 38)", "selected separator uses the accent border");
  assert.equal(selectedSeparatorStyle.childShadow, "none", "child mods do not receive the separator outline");

  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickSubmenu("Collapse");
  const collapseSubmenuLabels = await page.$$eval('[role="menu"][data-parent-item] [role="menuitem"]', (nodes) =>
    nodes.map((node) => node.textContent.trim()),
  );
  assert.deepEqual(collapseSubmenuLabels, ["Collapse", "Collapse others", "Collapse all", "Expand all"]);
  await clickMenuItem("Collapse others");
  await page.waitForFunction(() =>
    document.querySelector('[data-separator-id="Beta_separator"] button[aria-expanded]')?.getAttribute("aria-expanded") === "false",
  );
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickSubmenu("Collapse");
  await clickMenuItem("Expand all");
  await page.waitForFunction(() =>
    document.querySelector('[data-separator-id="Beta_separator"] button[aria-expanded]')?.getAttribute("aria-expanded") === "true",
  );

  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickSubmenu("Move");
  await clickMenuItem("Send to separator");
  await page.waitForFunction(() => document.querySelector('[role="dialog"]')?.textContent.includes("Send to separator"));
  const sendText = await page.$eval('[role="dialog"]', (el) => el.innerText);
  assert.ok(sendText.includes("Alpha"), `separator send modal names the moving separator: ${sendText}`);
  const targetLabels = await page.$$eval('[role="dialog"] button', (nodes) => nodes.map((node) => node.textContent.trim()));
  assert.ok(targetLabels.some((label) => label.startsWith("Beta")), `send modal offers other separators: ${targetLabels}`);
  assert.equal(targetLabels.some((label) => label.startsWith("Alpha")), false, "send modal excludes the current separator");
  await page.evaluate(() => {
    const button = [...document.querySelectorAll('[role="dialog"] button')].find((b) => b.textContent.trim().startsWith("Beta"));
    button.click();
  });
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  const sentSeparatorOrder = await entryOrder();
  assert.ok(
    sentSeparatorOrder.indexOf("Beta_separator") < sentSeparatorOrder.indexOf("Alpha_separator"),
    `sending a separator moves it into the target group end: ${JSON.stringify(sentSeparatorOrder)}`,
  );
  console.log("PASS separator menu submenus, priority, info, collapse and send modals");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="weight"]');
  assert.equal(await page.$(".mod-list-scrollbar"), null, "scrollbar overlay is hidden without overflow");
  await rowMenu("weight");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Create separator above");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
  await page.type('input[placeholder="For example, Gameplay"]', "Bar");
  await clickButton("Create");
  await page.waitForSelector('[data-separator-id="Bar_separator"]');
  await sepMenu("Bar_separator");
  await page.waitForSelector('[role="menu"]');
  await clickSubmenu("Create separator");
  await clickMenuItem("Below");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
  await page.type('input[placeholder="For example, Gameplay"]', "BelowBar");
  await clickButton("Create");
  await page.waitForSelector('[data-separator-id="BelowBar_separator"]');
  const belowOrder = await entryOrder();
  const barIndex = belowOrder.indexOf("Bar_separator");
  assert.equal(belowOrder[barIndex + 1], "BelowBar_separator", "create below inserts before the next entry");
  assert.equal(belowOrder[barIndex + 2], "weight", "create below keeps the following entry in place");
  await sepMenu("Bar_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Color");
  await page.waitForSelector('[role="dialog"]');
  await page.click('[role="dialog"] button[aria-label="Use color #f1c40f"]');
  await clickButton("OK");
  await page.waitForFunction(() => Boolean(document.querySelector('[data-separator-id="Bar_separator"]')?.style.backgroundColor));
  await createBackgroundSeparator("Dark");
  await sepMenu("Dark_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Color");
  await page.waitForSelector('[role="dialog"]');
  await page.click('[role="dialog"] button[aria-label="Use color #2c3e50"]');
  await clickButton("OK");
  await page.waitForFunction(() => Boolean(document.querySelector('[data-separator-id="Dark_separator"]')?.style.backgroundColor));
  await page.setViewport({ width: 1320, height: 520 });
  await page.waitForSelector(".mod-list-scrollbar");
  await page.waitForSelector('[aria-label="Separator: Bar"]');
  await page.waitForSelector('[aria-label="Separator: Dark"]');
  assert.equal(
    await page.$('[aria-label="Separator: BelowBar"]'),
    null,
    "uncolored separator has no gray marker",
  );
  const markerContrast = await page.evaluate(() => {
    const bright = document.querySelector('[aria-label="Separator: Bar"]');
    const dark = document.querySelector('[aria-label="Separator: Dark"]');
    return {
      brightFill: getComputedStyle(bright).backgroundColor,
      brightShadow: getComputedStyle(bright).boxShadow,
      darkFill: getComputedStyle(dark).backgroundColor,
      darkShadow: getComputedStyle(dark).boxShadow,
    };
  });
  assert.equal(markerContrast.darkFill, "rgb(44, 62, 80)", "dark marker keeps the real fill color");
  assert.match(markerContrast.darkShadow, /rgb\(236, 232, 219\)/, "dark marker gets a readable contrast outline");
  assert.equal(markerContrast.brightFill, "rgb(241, 196, 15)", "bright marker keeps the real fill color");
  assert.equal(markerContrast.brightShadow, "none", "bright marker needs no contrast outline");
  assert.ok(await page.$('[aria-label="Mod: Zone Survival Overhaul"]'), "mod status marker is present");
  const scrollbarAlignment = await page.evaluate(() => {
    const container = document.querySelector(".mod-list-scroll");
    const row = document.querySelector('[data-separator-id="Bar_separator"]');
    const marker = document.querySelector('[aria-label="Separator: Bar"]');
    const track = marker.parentElement;
    const thumb = track.querySelector('[aria-hidden="true"]');
    const containerRect = container.getBoundingClientRect();
    const rowRect = row.getBoundingClientRect();
    const trackRect = track.getBoundingClientRect();
    const markerRect = marker.getBoundingClientRect();
    const thumbRect = thumb.getBoundingClientRect();
    const contentHeight = container.scrollHeight;
    const rowCenter = rowRect.top - containerRect.top + container.scrollTop + rowRect.height / 2;
    return {
      overflow: contentHeight > container.clientHeight,
      markerColor: getComputedStyle(marker).backgroundColor,
      expected: (rowCenter / contentHeight) * trackRect.height,
      actual: markerRect.top + markerRect.height / 2 - trackRect.top,
      thumbCenter: thumbRect.top + thumbRect.height / 2 - trackRect.top,
      visibleCenter: ((container.scrollTop + container.clientHeight / 2) / contentHeight) * trackRect.height,
    };
  });
  assert.equal(scrollbarAlignment.overflow, true);
  assert.equal(scrollbarAlignment.markerColor, "rgb(241, 196, 15)", "separator marker keeps the real separator color");
  assert.ok(
    Math.abs(scrollbarAlignment.actual - scrollbarAlignment.expected) <= 1.5,
    `marker must align with the separator row: ${JSON.stringify(scrollbarAlignment)}`,
  );
  assert.ok(
    Math.abs(scrollbarAlignment.thumbCenter - scrollbarAlignment.visibleCenter) <= 1.5,
    `thumb center shares content proportion with markers: ${JSON.stringify(scrollbarAlignment)}`,
  );
  await page.click('[aria-label="Separator: Bar"]');
  await page.waitForFunction(() => {
    const container = document.querySelector(".mod-list-scroll");
    const row = document.querySelector('[data-separator-id="Bar_separator"]');
    const containerRect = container.getBoundingClientRect();
    const rowRect = row.getBoundingClientRect();
    return Math.abs(rowRect.top + rowRect.height / 2 - (containerRect.top + container.clientHeight / 2)) <= 2;
  });
  const markerPosition = (markerLabel, rowId) =>
    page.evaluate(
      ({ markerLabel, rowId }) => {
        const container = document.querySelector(".mod-list-scroll");
        const row = [...container.querySelectorAll("[data-entry-id]")].find(
          (element) => element.getAttribute("data-entry-id") === rowId,
        );
        const marker = document.querySelector(`[aria-label="${markerLabel}"]`);
        if (!container || !row || !marker) return null;
        const track = marker.parentElement;
        const containerRect = container.getBoundingClientRect();
        const rowRect = row.getBoundingClientRect();
        const trackRect = track.getBoundingClientRect();
        const markerRect = marker.getBoundingClientRect();
        const contentHeight = container.scrollHeight;
        const rowCenter = rowRect.top - containerRect.top + container.scrollTop + rowRect.height / 2;
        return {
          contentHeight,
          overflow: contentHeight > container.clientHeight,
          expected: (rowCenter / contentHeight) * trackRect.height,
          actual: markerRect.top + markerRect.height / 2 - trackRect.top,
        };
      },
      { markerLabel, rowId },
    );
  const waitMarkerAligned = (markerLabel, rowId) =>
    page.waitForFunction(
      ({ markerLabel, rowId }) => {
        const container = document.querySelector(".mod-list-scroll");
        const row = [...container.querySelectorAll("[data-entry-id]")].find(
          (element) => element.getAttribute("data-entry-id") === rowId,
        );
        const marker = document.querySelector(`[aria-label="${markerLabel}"]`);
        if (!container || !row || !marker) return false;
        const track = marker.parentElement;
        const containerRect = container.getBoundingClientRect();
        const rowRect = row.getBoundingClientRect();
        const trackRect = track.getBoundingClientRect();
        const markerRect = marker.getBoundingClientRect();
        const contentHeight = container.scrollHeight;
        const rowCenter = rowRect.top - containerRect.top + container.scrollTop + rowRect.height / 2;
        const expected = (rowCenter / contentHeight) * trackRect.height;
        const actual = markerRect.top + markerRect.height / 2 - trackRect.top;
        return Math.abs(actual - expected) <= 1.5;
      },
      {},
      { markerLabel, rowId },
    );

  const beforeCollapse = await markerPosition("Separator: Dark", "Dark_separator");
  assert.ok(beforeCollapse && beforeCollapse.overflow, "scrollbar marker visible before collapse");
  await page.click('[data-separator-id="BelowBar_separator"] button[aria-label^="Collapse BelowBar"]');
  await page.waitForFunction(() => !document.querySelector('[data-mod-id="weight"]'));
  await waitMarkerAligned("Separator: Dark", "Dark_separator");
  const afterCollapse = await markerPosition("Separator: Dark", "Dark_separator");
  assert.ok(afterCollapse, "Dark separator marker remains after collapse");
  assert.ok(afterCollapse.contentHeight < beforeCollapse.contentHeight, "collapse reduces scroll content height");
  assert.equal(afterCollapse.overflow, true, "collapsed list still overflows in the short viewport");
  assert.ok(
    Math.abs(afterCollapse.actual - afterCollapse.expected) <= 1.5,
    `marker realigns after collapse: ${JSON.stringify(afterCollapse)}`,
  );
  assert.ok(
    Math.abs(afterCollapse.actual - beforeCollapse.actual) > 2,
    "collapse updates marker position from the new DOM",
  );
  await page.click('[data-separator-id="BelowBar_separator"] button[aria-label^="Expand BelowBar"]');
  await page.waitForSelector('[data-mod-id="weight"]');
  await waitMarkerAligned("Separator: Dark", "Dark_separator");
  const afterExpand = await markerPosition("Separator: Dark", "Dark_separator");
  assert.ok(afterExpand && afterExpand.overflow, "scrollbar marker visible after expand");
  assert.ok(
    Math.abs(afterExpand.contentHeight - beforeCollapse.contentHeight) <= 1,
    "expand restores scroll content height",
  );
  assert.ok(
    Math.abs(afterExpand.actual - beforeCollapse.actual) <= 1.5,
    `expand restores marker alignment: ${JSON.stringify({ beforeCollapse, afterExpand })}`,
  );
  await page.type('[aria-label="Search mods"]', "hud");
  await page.waitForFunction(() => !document.querySelector(".mod-list-scrollbar"));
  assert.equal(await page.$(".mod-list-scrollbar"), null, "filter change hides overlay when the list no longer overflows");
  await page.click('[aria-label="Search mods"]', { count: 3 });
  await page.keyboard.press("Backspace");
  await page.waitForFunction(() => !document.body.innerText.includes("Separators:"));
  await page.waitForSelector(".mod-list-scrollbar");
  await waitMarkerAligned("Separator: Dark", "Dark_separator");
  const afterFilter = await markerPosition("Separator: Dark", "Dark_separator");
  assert.ok(afterFilter && afterFilter.overflow, "scrollbar overlay returns after clearing the filter");
  assert.ok(
    Math.abs(afterFilter.contentHeight - beforeCollapse.contentHeight) <= 1,
    "clearing the filter restores scroll content height",
  );
  assert.ok(
    Math.abs(afterFilter.actual - afterFilter.expected) <= 1.5,
    `filter clear restores marker alignment: ${JSON.stringify(afterFilter)}`,
  );
  await page.setViewport({ width: 1320, height: 840 });
  await page.waitForFunction(() => !document.querySelector(".mod-list-scrollbar"));
  console.log("PASS scrollbar overlay hidden without overflow, aligned markers and click centering");

  // DnD interactions, separator regrouping, filter modes and summary/mark settings.
  const createSeparatorAbove = async (modId, name) => {
    await rowMenu(modId);
    await page.waitForSelector('[role="menu"]');
    await clickMenuItem("Create separator above");
    await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
    await page.type('input[placeholder="For example, Gameplay"]', name);
    await clickButton("Create");
    await page.waitForSelector(`[data-separator-id="${name}_separator"]`);
  };
  const waitVisibleOrder = (expected) =>
    page.waitForFunction(
      (expected) => {
        const actual = [...document.querySelectorAll("[data-entry-id]")].map((el) => el.getAttribute("data-entry-id"));
        return JSON.stringify(actual) === JSON.stringify(expected);
      },
      {},
      expected,
    );
  const pointerDrag = async (handleSelector, targetSelector) => {
    const handle = await page.waitForSelector(handleSelector);
    const target = await page.waitForSelector(targetSelector);
    const from = await handle.boundingBox();
    const to = await target.boundingBox();
    assert.ok(from && to, `drag geometry missing for ${handleSelector} -> ${targetSelector}`);
    const overId = await target.evaluate((el) => el.getAttribute("data-entry-id"));
    const previousStatus = await page.$eval('[role="status"]', (el) => (el.textContent ?? "").trim());
    await page.mouse.move(from.x + from.width / 2, from.y + from.height / 2);
    await page.mouse.down();
    await page.mouse.move(from.x + from.width / 2 + 8, from.y + from.height / 2 + 8, { steps: 2 });
    await page.waitForFunction(
      (previousStatus) => {
        const text = (document.querySelector('[role="status"]')?.textContent ?? "").trim();
        return text.length > 0 && text !== previousStatus;
      },
      {},
      previousStatus,
    );
    await page.mouse.move(to.x + to.width / 2, to.y + to.height / 2, { steps: 10 });
    await page.waitForFunction(
      (overId) =>
        document
          .querySelector('[role="status"]')
          ?.textContent.includes(`was moved over droppable area ${overId}.`),
      {},
      overId,
    );
    await page.mouse.up();
  };
  const setModSetting = async (label, checked) => {
    const previousViewport = page.viewport();
    await page.setViewport({ width: 1320, height: 840 });
    await clickNav("Settings");
    const selector = `button[role="switch"][aria-label="${label}"]`;
    await page.waitForSelector(selector);
    const current = await page.$eval(selector, (el) => el.getAttribute("aria-checked"));
    if ((current === "true") !== checked) {
      await page.click(selector);
      await page.waitForFunction(
        ({ selector, checked }) =>
          document.querySelector(selector)?.getAttribute("aria-checked") === String(checked),
        {},
        { selector, checked },
      );
    }
    await page.evaluate(() => {
      [...document.querySelectorAll("nav button")].find((b) => b.innerText.trim().startsWith("Mods")).click();
    });
    await page.waitForSelector("[data-entry-id]");
    if (previousViewport) await page.setViewport(previousViewport);
  };

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await createSeparatorAbove("mcm", "Alpha");
  await createSeparatorAbove("hud", "Beta");
  await waitVisibleOrder([
    "ue4ss",
    "Alpha_separator",
    "mcm",
    "overhaul",
    "ballistics",
    "Beta_separator",
    "hud",
    "weight",
    "lua",
    "nightvision",
  ]);
  await page.click('[data-separator-id="Alpha_separator"] button[aria-label^="Collapse Alpha"]');
  await page.waitForFunction(() => !document.querySelector('[data-mod-id="mcm"]'));
  const moveUe4ss = '[data-mod-id="ue4ss"] button[aria-label="Move UE4SS"]';
  await page.waitForSelector(moveUe4ss);
  await page.focus(moveUe4ss);
  await page.keyboard.press(" ");
  await page.waitForFunction(() =>
    document.querySelector('[role="status"]')?.textContent.includes("ue4ss"),
  );
  await page.keyboard.press("ArrowDown");
  await page.waitForFunction(() =>
    document
      .querySelector('[role="status"]')
      ?.textContent.includes("was moved over droppable area Alpha_separator."),
  );
  await page.keyboard.press(" ");
  await waitVisibleOrder([
    "Alpha_separator",
    "Beta_separator",
    "hud",
    "weight",
    "lua",
    "nightvision",
  ]);
  await page.click('[data-separator-id="Alpha_separator"] button[aria-label^="Expand Alpha"]');
  await page.waitForSelector('[data-mod-id="ue4ss"]');
  assert.deepEqual(
    await entryOrder(),
    [
      "Alpha_separator",
      "mcm",
      "overhaul",
      "ballistics",
      "ue4ss",
      "Beta_separator",
      "hud",
      "weight",
      "lua",
      "nightvision",
    ],
    "keyboard drop onto a collapsed separator maps to the end of its group",
  );
  await pointerDrag(
    '[data-mod-id="hud"] button[aria-label="Move Clean PDA HUD"]',
    '[data-separator-id="Beta_separator"]',
  );
  await waitVisibleOrder([
    "Alpha_separator",
    "mcm",
    "overhaul",
    "ballistics",
    "ue4ss",
    "Beta_separator",
    "weight",
    "lua",
    "nightvision",
    "hud",
  ]);
  console.log("PASS pointer and keyboard drag move mods and map separator drops into groups");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await createSeparatorAbove("mcm", "Alpha");
  await createSeparatorAbove("hud", "Beta");
  await pointerDrag(
    '[data-separator-id="Beta_separator"] button[aria-label="Move separator Beta"]',
    '[data-mod-id="weight"]',
  );
  await waitVisibleOrder([
    "ue4ss",
    "Alpha_separator",
    "mcm",
    "overhaul",
    "ballistics",
    "hud",
    "weight",
    "Beta_separator",
    "lua",
    "nightvision",
  ]);
  const regroupedCounts = await page.evaluate(() => ({
    alpha: document.querySelector('[data-separator-id="Alpha_separator"]')?.innerText ?? "",
    beta: document.querySelector('[data-separator-id="Beta_separator"]')?.innerText ?? "",
  }));
  assert.ok(regroupedCounts.alpha.includes("5 mods"), `Alpha must regroup five mods: ${regroupedCounts.alpha}`);
  assert.ok(regroupedCounts.beta.includes("2 mods"), `Beta must regroup two mods: ${regroupedCounts.beta}`);
  console.log("PASS pointer drag reorders a separator and regroups its child mods");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await createSeparatorAbove("mcm", "Alpha");
  await createSeparatorAbove("hud", "Beta");
  await page.type('[aria-label="Search mods"]', "Alpha");
  await page.waitForFunction(() => document.body.innerText.includes("Separators:"));
  await page.waitForSelector('[data-separator-id="Alpha_separator"]');
  assert.equal(
    await page.$('[data-separator-id="Beta_separator"]'),
    null,
    "filter mode matches separator names and hides non-matching separators",
  );
  assert.equal(await page.$$eval("[data-mod-id]", (nodes) => nodes.length), 0, "name match shows no unmatched mods");
  await clickButton("Show all");
  await page.waitForSelector('[data-separator-id="Beta_separator"]');
  assert.ok(await page.$('[data-separator-id="Alpha_separator"]'), "Show all keeps the matching separator visible");
  assert.equal(
    await page.$$eval("[data-mod-id]", (nodes) => nodes.length),
    0,
    "Show all keeps unmatched mods hidden",
  );
  await page.click('[aria-label="Search mods"]', { count: 3 });
  await page.type('[aria-label="Search mods"]', "hud");
  await page.waitForSelector('[data-mod-id="hud"]');
  await page.waitForSelector('[data-separator-id="Alpha_separator"]');
  await page.waitForSelector('[data-separator-id="Beta_separator"]');
  assert.deepEqual(
    await page.$$eval("[data-mod-id]", (nodes) => nodes.map((el) => el.getAttribute("data-mod-id"))),
    ["hud"],
    "Show all keeps only matching mods",
  );
  console.log("PASS filter matches separator names and Show all keeps every separator visible");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.setViewport({ width: 1320, height: 520 });
  await page.waitForSelector(".mod-list-scrollbar");
  for (const label of [
    "Mod: Zone Survival Overhaul",
    "Mod: Realistic Ballistics",
    "Mod: Better Night Vision",
    "Mod: Carry Weight Tweaks",
  ]) {
    await page.waitForSelector(`[aria-label="${label}"]`);
  }
  assert.equal(await page.$('[aria-label="Mod: UE4SS"]'), null, "mods without issues have no status marker");
  await page.evaluate(() => {
    document.querySelector(".mod-list-scroll").scrollTop = 0;
  });
  await page.click('[aria-label="Mod: Better Night Vision"]');
  await page.waitForFunction(() => {
    const container = document.querySelector(".mod-list-scroll");
    const row = document.querySelector('[data-mod-id="nightvision"]');
    if (!container || !row) return false;
    const containerRect = container.getBoundingClientRect();
    const rowRect = row.getBoundingClientRect();
    const rowTop = rowRect.top - containerRect.top + container.scrollTop;
    const maxScrollTop = Math.max(0, container.scrollHeight - container.clientHeight);
    const expected = Math.min(
      Math.max(rowTop + rowRect.height / 2 - container.clientHeight / 2, 0),
      maxScrollTop,
    );
    return container.scrollTop > 0 && Math.abs(container.scrollTop - expected) <= 1;
  });
  console.log("PASS mod status markers expose labels and clicking one centers the row");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await createSeparatorAbove("mcm", "Alpha");
  await createSeparatorAbove("hud", "Beta");
  await sepMenu("Alpha_separator");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Color");
  await page.waitForSelector('[role="dialog"]');
  await page.click('[role="dialog"] button[aria-label="Use color #f1c40f"]');
  await clickButton("OK");
  await page.waitForFunction(() => Boolean(document.querySelector('[data-separator-id="Alpha_separator"]')?.style.backgroundColor));
  await page.click('[data-separator-id="Alpha_separator"] button[aria-label^="Collapse Alpha"]');
  await page.waitForFunction(() => !document.querySelector('[data-mod-id="mcm"]'));
  const summaryTitles = () =>
    page.$$eval('[data-separator-id="Alpha_separator"] span[title]', (nodes) =>
      nodes.map((node) => node.getAttribute("title")),
    );
  const initialSummary = await summaryTitles();
  for (const title of ["1 wins in group", "2 losses in group", "Group needs attention"]) {
    assert.ok(initialSummary.includes(title), `collapsed summary must show "${title}": ${JSON.stringify(initialSummary)}`);
  }
  await setModSetting("Show collapsed separator summary", false);
  assert.equal(
    await page.$('[data-mod-id="mcm"]'),
    null,
    "collapsed state persists after changing the summary setting",
  );
  const withoutSummary = await summaryTitles();
  assert.equal(
    withoutSummary.some((title) => /in group|needs attention/i.test(title ?? "")),
    false,
    `summary badges must hide when the setting is off: ${JSON.stringify(withoutSummary)}`,
  );
  assert.ok(
    (await page.$eval('[data-separator-id="Alpha_separator"]', (el) => el.innerText)).includes("3 mods"),
    "mod count remains without summary badges",
  );
  await page.click('[data-separator-id="Alpha_separator"] button[aria-label^="Expand Alpha"]');
  await page.waitForSelector('[data-mod-id="mcm"]');
  await page.setViewport({ width: 1320, height: 480 });
  await page.waitForSelector('[aria-label="Separator: Alpha"]');
  assert.equal(
    await page.$eval('[aria-label="Separator: Alpha"]', (el) => getComputedStyle(el).backgroundColor),
    "rgb(241, 196, 15)",
    "colored separator mark uses the separator color",
  );
  await setModSetting("Color separator marks in scroll bar", false);
  await page.waitForSelector(".mod-list-scrollbar");
  assert.equal(
    await page.$('[aria-label="Separator: Alpha"]'),
    null,
    "expanded separator mark disappears when scrollbar colors are off",
  );
  assert.ok(
    await page.$('[aria-label="Mod: Zone Survival Overhaul"]'),
    "mod status marks stay visible while only separator colors are off",
  );
  await page.click('[data-separator-id="Alpha_separator"] button[aria-label^="Collapse Alpha"]');
  await page.waitForFunction(() => !document.querySelector('[data-mod-id="mcm"]'));
  await page.waitForSelector('[aria-label="Separator: Alpha"]');
  const fallbackMark = await page.evaluate(() => {
    const separator = document.querySelector('[aria-label="Separator: Alpha"]');
    const mod = document.querySelector('[aria-label="Mod: Carry Weight Tweaks"]');
    return {
      separator: getComputedStyle(separator).backgroundColor,
      mod: getComputedStyle(mod).backgroundColor,
    };
  });
  assert.equal(
    fallbackMark.separator,
    fallbackMark.mod,
    "collapsed separator mark falls back to the group status color when separator colors are off",
  );
  await setModSetting("Show mod status marks in scroll bar", false);
  await page.waitForFunction(() => !document.querySelector('[aria-label^="Mod: "]'));
  assert.equal(
    await page.$('[aria-label="Separator: Alpha"]'),
    null,
    "collapsed fallback mark disappears when mod status marks are off",
  );
  await page.setViewport({ width: 1320, height: 840 });
  console.log("PASS summary and scrollbar mark settings control badges and fallback marks");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await rowMenu("overhaul");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Create separator above");
  await page.waitForFunction(() => document.querySelector("h2")?.textContent.includes("Create separator"));
  await page.type('input[placeholder="For example, Gameplay"]', "Swap Group");
  await clickButton("Create");
  await page.waitForSelector('[data-separator-id="Swap Group_separator"]');
  await page.evaluate(() => {
    [...document.querySelectorAll("nav button")].find((b) => b.innerText.trim().startsWith("Conflicts")).click();
  });
  await page.waitForFunction(() => document.querySelectorAll("main li button").length > 0);
  const clickedSwap = await page.evaluate(() => {
    const row = [...document.querySelectorAll("main li")].find(
      (item) =>
        item.textContent.includes("Zone Survival Overhaul") &&
        item.textContent.includes("Realistic Ballistics"),
    );
    const button = [...(row?.querySelectorAll("button") ?? [])].find((node) => node.textContent.trim() === "Swap");
    if (!button) return false;
    button.click();
    return true;
  });
  assert.ok(clickedSwap, "conflict swap button for the overhaul/ballistics pair not found");
  await page.evaluate(() => {
    [...document.querySelectorAll("nav button")].find((b) => b.innerText.trim().startsWith("Mods")).click();
  });
  await page.waitForFunction(() => {
    const order = [...document.querySelectorAll("[data-entry-id]")].map((el) => el.getAttribute("data-entry-id"));
    return order.indexOf("Swap Group_separator") >= 0 && order.indexOf("overhaul") > order.indexOf("ballistics");
  });
  const conflictOrder = await entryOrder();
  assert.ok(
    conflictOrder.indexOf("Swap Group_separator") < conflictOrder.indexOf("ballistics"),
    `conflict swap moved the separator: ${JSON.stringify(conflictOrder)}`,
  );
  assert.equal(
    conflictOrder.indexOf("overhaul"),
    conflictOrder.indexOf("ballistics") + 1,
    `loser must move immediately after the winner: ${JSON.stringify(conflictOrder)}`,
  );
  console.log("PASS conflict swap preserves separators in the combined entry order");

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

  // Context menu focus policy: capture pre-right-click focus before blur,
  // preserve it when switching rows/menus, and restore it on Escape.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.evaluate(() => {
    const target = document.querySelector("nav button");
    target.setAttribute("data-test-return-focus", "nav");
    target.focus();
  });
  await realRightClickRow("overhaul");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  assert.equal(await page.evaluate(() => document.activeElement?.getAttribute("role")), "menu", "pointer context menu must focus the menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate(() => document.activeElement?.getAttribute("data-test-return-focus")),
    "nav",
    "Escape must restore focus captured before right-click blur",
  );
  console.log("PASS pointer context menu Escape restores pre-right-click focus");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.evaluate(() => {
    const target = document.querySelector("nav button");
    target.setAttribute("data-test-return-focus", "nav");
    target.focus();
  });
  await realRightClickRow("overhaul");
  await page.waitForSelector('[role="menu"]');
  await realRightClickRow("ue4ss", true);
  await page.waitForFunction(() => document.querySelector('[role="menu"]')?.getAttribute("aria-label") === "UE4SS");
  await waitRoleFocus("menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate(() => document.activeElement?.getAttribute("data-test-return-focus")),
    "nav",
    "switching rows must preserve the previous menu return focus",
  );
  console.log("PASS switching context menus preserves pre-menu return focus");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  const rowButtonSelector = '[aria-label="Actions for Zone Survival Overhaul"]';
  await page.click(rowButtonSelector);
  await page.waitForSelector('[role="menu"]');
  await realRightClickRow("ue4ss", true);
  await page.waitForFunction(() => document.querySelector('[role="menu"]')?.getAttribute("aria-label") === "UE4SS");
  await waitRoleFocus("menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate(() => document.activeElement?.getAttribute("aria-label")),
    "Actions for Zone Survival Overhaul",
    "Escape after replacing a button-opened menu must restore the original trigger",
  );
  console.log("PASS Escape after menu replacement restores the original trigger");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  const profileTriggerForContext = 'header button[data-shell-menu="profile"]';
  await page.click(profileTriggerForContext);
  await waitRoleFocus("menu");
  await realRightClickRow("overhaul", true);
  await page.waitForFunction(() => document.querySelector('[role="menu"]')?.getAttribute("aria-label") === "Zone Survival Overhaul");
  await waitRoleFocus("menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), profileTriggerForContext),
    true,
    "switching from a Shell menu to a Mods context menu must restore the Shell trigger on Escape",
  );
  console.log("PASS switching from Shell to Mods menu preserves return focus");

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  const staleProfileTrigger = 'header button[data-shell-menu="profile"]';
  await page.click(staleProfileTrigger);
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  await page.click("h1");
  await realRightClickRow("overhaul");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), staleProfileTrigger),
    false,
    "Escape in a later context menu must not restore an unrelated earlier Shell trigger",
  );

  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.click(staleProfileTrigger);
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.click("h1");
  await menuClosed();
  await realRightClickRow("overhaul");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), staleProfileTrigger),
    false,
    "a later pointer context menu must not restore a trigger remembered by an outside-closed menu",
  );
  console.log("PASS later context menu Escape does not restore a stale profile trigger");

  // Pointer context menu Tab uses the focusable returnFocus, not the row div.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.evaluate(() => {
    const target = document.querySelector("nav button");
    target.setAttribute("data-test-return-focus", "nav");
    target.focus();
  });
  await realRightClickRow("overhaul");
  await waitRoleFocus("menu");
  await page.keyboard.press("Tab");
  await menuClosed();
  const contextTab = await page.evaluate(() => {
    const nav = document.querySelector('[data-test-return-focus="nav"]');
    const el = document.activeElement;
    return {
      body: el === document.body,
      inMenu: !!el?.closest('[role="menu"]'),
      row: el === document.querySelector('[data-mod-id="overhaul"]'),
      afterReference: !!el && !!(nav.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING),
    };
  });
  assert.equal(contextTab.body, false, "context menu Tab must not focus body");
  assert.equal(contextTab.inMenu, false);
  assert.equal(contextTab.row, false, "context menu Tab must prefer the focusable return target over the non-focusable row");
  assert.equal(contextTab.afterReference, true, "context menu Tab must move forward after the return target");
  console.log("PASS pointer context menu Tab uses focusable return target");

  // Scroll listener: unrelated scrollable controls must not dismiss the menu;
  // document/viewport scroll still does.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="overhaul"]');
  await page.click(rowButtonSelector);
  await page.waitForSelector('[role="menu"]');
  await page.evaluate(() => {
    const scroller = document.createElement("div");
    scroller.id = "unrelated-scroller";
    scroller.style.cssText = "position:fixed;left:0;top:0;width:24px;height:24px;overflow:auto;z-index:100;";
    scroller.innerHTML = '<div style="height:400px"></div>';
    document.body.appendChild(scroller);
    scroller.scrollTop = 120;
  });
  await delay(150);
  assert.ok(await page.$('[role="menu"]'), "unrelated scrollable control must not close the menu");
  await page.evaluate(() => {
    document.getElementById("unrelated-scroller")?.remove();
    window.dispatchEvent(new Event("scroll"));
  });
  await menuClosed();
  console.log("PASS unrelated scroll does not close the menu; document scroll does");

  // Viewport flip and capped height with internal scrolling.
  await page.setViewport({ width: 1000, height: 300 });
  await delay(100);
  await rowMenu("overhaul", 150, 280);
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const capped = await page.evaluate(() => {
    const menu = document.querySelector('[role="menu"]');
    const rect = menu.getBoundingClientRect();
    return {
      placement: menu.getAttribute("data-placement"),
      maxHeight: Number.parseFloat(menu.style.maxHeight),
      scrollHeight: menu.scrollHeight,
      clientHeight: menu.clientHeight,
      top: rect.top,
      bottom: rect.bottom,
      left: rect.left,
      right: rect.right,
      innerHeight: window.innerHeight,
      innerWidth: window.innerWidth,
      focused: document.activeElement === menu,
      headingRole: menu.firstElementChild?.getAttribute("role"),
      directItems: [...menu.children].filter((el) => el.getAttribute("role") === "menuitem").length,
      allItems: menu.querySelectorAll('[role="menuitem"]').length,
      directSeparators: [...menu.children].filter((el) => el.getAttribute("role") === "separator").length,
      allSeparators: menu.querySelectorAll('[role="separator"]').length,
    };
  });
  assert.equal(capped.placement, "top", "near-bottom menu must flip above the pointer");
  assert.ok(capped.maxHeight > 0 && capped.maxHeight <= 280 - 8, "max-height must cap to available side space");
  assert.ok(capped.top >= 8 - 0.5 && capped.bottom <= capped.innerHeight - 8 + 0.5, "capped menu escapes viewport vertically");
  assert.ok(capped.left >= 0 && capped.right <= capped.innerWidth, "menu escapes viewport horizontally");
  assert.ok(capped.scrollHeight > capped.clientHeight, "capped menu must scroll internally");
  assert.equal(capped.focused, true, "menu must receive focus once visible");
  assert.equal(capped.headingRole, "presentation", "menu heading must be presentational");
  assert.equal(capped.directItems, capped.allItems, "menu items must be direct children of role=menu");
  assert.equal(capped.directSeparators, capped.allSeparators, "separators must be direct children of role=menu");
  await page.keyboard.press("End");
  await page.waitForFunction(() => {
    const menu = document.querySelector('[role="menu"]');
    const activeId = menu?.getAttribute("aria-activedescendant");
    const row = activeId ? document.getElementById(activeId) : null;
    if (!menu || !row) return false;
    const menuRect = menu.getBoundingClientRect();
    const rowRect = row.getBoundingClientRect();
    return rowRect.top >= menuRect.top - 0.5 && rowRect.bottom <= menuRect.bottom + 0.5;
  });
  const scrolledActive = await page.evaluate(() => {
    const menu = document.querySelector('[role="menu"]');
    const activeId = menu.getAttribute("aria-activedescendant");
    const row = document.getElementById(activeId);
    return { label: row?.textContent.trim() ?? null, scrollTop: menu.scrollTop };
  });
  assert.equal(scrolledActive.label, "Remove", "End must activate the last enabled menu item");
  assert.ok(scrolledActive.scrollTop > 0, "active row scrollIntoView must scroll a capped menu");
  await page.keyboard.press("Escape");
  await menuClosed();
  await page.setViewport({ width: 1320, height: 840 });
  await delay(100);
  console.log("PASS near-bottom menu flips above, caps height with scrolling and keeps direct menu semantics");

  // Select listbox: focus moves to the visible menu, mouse open has no ring,
  // second-click toggle/outside close work, Escape restores trigger focus.
  await open("lang=en");
  await clickNav("Settings");
  const languageSelect = '[aria-haspopup="listbox"][aria-label="Language"]';
  await page.waitForSelector(languageSelect);
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  const selectOpen = await page.evaluate(() => {
    const menu = document.querySelector('[role="listbox"]');
    const trigger = document.querySelector('[aria-haspopup="listbox"][aria-label="Language"]');
    const activeId = menu.getAttribute("aria-activedescendant");
    const options = [...menu.querySelectorAll('[role="option"]')];
    const menuRect = menu.getBoundingClientRect();
    const triggerRect = trigger.getBoundingClientRect();
    return {
      menuFocused: document.activeElement === menu,
      menuId: menu.id,
      activeId,
      activeText: document.getElementById(activeId)?.textContent.trim(),
      activeRing: document.getElementById(activeId)?.className.includes("inset_0_0_0_var(--focus-ring-width)_var(--color-focus-ring)"),
      optionCount: options.length,
      directOptions: [...menu.children].filter((el) => el.getAttribute("role") === "option").length,
      selectedText: options.find((el) => el.getAttribute("aria-selected") === "true")?.textContent.trim(),
      haspopup: trigger.getAttribute("aria-haspopup"),
      expanded: trigger.getAttribute("aria-expanded"),
      controls: trigger.getAttribute("aria-controls"),
      triggerFocusVisible: trigger.matches(":focus-visible"),
      viewportWidth: window.innerWidth,
      menuRect: { left: menuRect.left, width: menuRect.width },
      triggerRect: { left: triggerRect.left, width: triggerRect.width },
    };
  });
  assert.equal(selectOpen.menuFocused, true, "opening Select must focus the visible listbox");
  assert.ok(
    selectOpen.menuRect.width >= selectOpen.triggerRect.width - 0.5,
    `trigger-opened listbox must honor trigger min width: ${JSON.stringify(selectOpen)}`,
  );
  const expectedSelectLeft = Math.min(
    Math.max(selectOpen.triggerRect.left + selectOpen.triggerRect.width - selectOpen.menuRect.width, 8),
    selectOpen.viewportWidth - 8 - selectOpen.menuRect.width,
  );
  assert.ok(
    Math.abs(selectOpen.menuRect.left - expectedSelectLeft) <= 1.5,
    `trigger-opened listbox must align end to its trigger: ${JSON.stringify({ selectOpen, expectedSelectLeft })}`,
  );
  assert.equal(selectOpen.haspopup, "listbox");
  assert.equal(selectOpen.expanded, "true");
  assert.equal(selectOpen.controls, selectOpen.menuId);
  assert.equal(selectOpen.optionCount, 3);
  assert.equal(selectOpen.directOptions, 3, "listbox options must be direct children");
  assert.equal(selectOpen.selectedText, "English");
  assert.equal(selectOpen.activeText, "English", "initial active option must be the selected option");
  assert.ok(selectOpen.activeId, "open listbox must expose aria-activedescendant");
  assert.ok(selectOpen.activeId.endsWith("-item-en"), `active option id must be keyed: ${selectOpen.activeId}`);
  assert.equal(selectOpen.activeRing, false, "mouse open must not draw the keyboard active ring");
  assert.equal(selectOpen.triggerFocusVisible, false, "mouse trigger focus must not be focus-visible");
  await page.keyboard.press("ArrowDown");
  const selectKey = await page.evaluate(() => {
    const menu = document.querySelector('[role="listbox"]');
    const activeId = menu.getAttribute("aria-activedescendant");
    const active = document.getElementById(activeId);
    return { activeId, activeText: active?.textContent.trim(), activeRing: active?.className.includes("inset_0_0_0_var(--focus-ring-width)_var(--color-focus-ring)") };
  });
  assert.equal(selectKey.activeText, "Русский");
  assert.equal(selectKey.activeRing, true, "keyboard navigation must show the active ring");
  await page.click(languageSelect);
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  assert.equal(
    await page.evaluate((selector) => {
      const trigger = document.querySelector(selector);
      return { expanded: trigger.getAttribute("aria-expanded"), controls: trigger.getAttribute("aria-controls"), focusVisible: trigger.matches(":focus-visible") };
    }, languageSelect).then((state) => `${state.expanded}:${state.controls}:${state.focusVisible}`),
    "false:null:false",
    "second mouse click must close and leave no focus-visible ring",
  );
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await page.click("h1");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  assert.equal(
    await page.evaluate(() => document.activeElement?.getAttribute("aria-label")),
    "Language",
    "Escape must return focus to the Select trigger",
  );
  console.log("PASS Select focus, ARIA, toggle/outside/Escape, mouse ring and keyboard-active ring");

  await open("lang=en");
  await clickNav("Settings");
  await page.waitForSelector(languageSelect);
  await focusControl(languageSelect);
  await page.keyboard.press("Enter");
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), languageSelect),
    true,
    "keyboard Enter open and Escape must restore trigger focus",
  );
  console.log("PASS Select Enter opens the listbox from a settled focused trigger");

  // Select keyboard open/navigation/typeahead/Enter with a real value change.
  await open("lang=en");
  await clickNav("Settings");
  const platformSelect = '[aria-haspopup="listbox"][aria-label="Platform"]';
  await page.waitForSelector(platformSelect);
  await focusControl(platformSelect);
  await page.keyboard.press("ArrowDown");
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  const readSelectActive = () =>
    page.evaluate(() => {
      const menu = document.querySelector('[role="listbox"]');
      const activeId = menu.getAttribute("aria-activedescendant");
      const active = document.getElementById(activeId);
      return { menuFocused: document.activeElement === menu, activeText: active?.textContent.trim() };
    });
  assert.deepEqual(await readSelectActive(), { menuFocused: true, activeText: "Steam" });
  await page.keyboard.press("ArrowDown");
  assert.equal((await readSelectActive()).activeText, "Game Pass / Xbox");
  await page.keyboard.press("ArrowUp");
  assert.equal((await readSelectActive()).activeText, "Steam");
  await page.keyboard.press("End");
  assert.equal((await readSelectActive()).activeText, "Automatic");
  await page.keyboard.press("Home");
  assert.equal((await readSelectActive()).activeText, "Steam");
  await page.keyboard.press("g");
  assert.equal((await readSelectActive()).activeText, "Game Pass / Xbox", "typeahead must move the active option");
  await page.keyboard.press("ArrowDown");
  assert.equal((await readSelectActive()).activeText, "GOG");
  await page.keyboard.press("a");
  assert.equal(
    (await readSelectActive()).activeText,
    "Automatic",
    "ArrowDown must clear the typeahead buffer before later typing",
  );
  await delay(1000);
  await page.keyboard.press("g");
  assert.equal(
    (await readSelectActive()).activeText,
    "Game Pass / Xbox",
    "typeahead must reset after the timeout instead of extending the old query",
  );
  await page.keyboard.press("Home");
  assert.equal((await readSelectActive()).activeText, "Steam");
  await page.keyboard.press("g");
  assert.equal((await readSelectActive()).activeText, "Game Pass / Xbox");
  await page.keyboard.press("ArrowDown");
  assert.equal((await readSelectActive()).activeText, "GOG");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  const platformState = await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    return { text: trigger.textContent.trim(), focused: document.activeElement === trigger, expanded: trigger.getAttribute("aria-expanded") };
  }, platformSelect);
  assert.equal(platformState.text, "GOG", "Enter must apply the active option");
  assert.equal(platformState.focused, true, "selection must restore trigger focus");
  assert.equal(platformState.expanded, "false");
  console.log("PASS Select keyboard open/navigation/typeahead/Enter changes the selected value and restores focus");

  await open("lang=en");
  await clickNav("Settings");
  await page.waitForSelector(languageSelect);
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  const russianOption = await page.evaluateHandle(() =>
    [...document.querySelectorAll('[role="option"]')].find((el) => el.textContent.trim() === "Русский"),
  );
  const russianBox = await russianOption.asElement().boundingBox();
  assert.ok(russianBox, "Russian option must be visible for the hover check");
  await page.mouse.move(russianBox.x + russianBox.width / 2, russianBox.y + russianBox.height / 2);
  await delay(80);
  const hoveredOption = await activeListboxOption();
  assert.equal(hoveredOption.label, "Русский", "hovering an option should make it active");
  assert.equal(hoveredOption.boxShadow, "none", "hovering an option must not show the keyboard ring");
  await russianOption.dispose();
  await page.keyboard.press("Home");
  assert.equal((await activeListboxOption()).label, "Automatic");
  await page.keyboard.press(" ");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  await page.waitForFunction(
    (selector) => document.querySelector(selector)?.textContent.trim() === "Automatic",
    {},
    languageSelect,
  );
  assert.equal(await page.$eval(languageSelect, (el) => el.getAttribute("aria-expanded")), "false");
  await delay(100);
  assert.equal(await page.$('[role="listbox"]'), null, "listbox must stay closed after the Space keyup");
  console.log("PASS Select hover has no keyboard ring and Space selects once");

  await open("lang=en");
  await clickNav("Settings");
  await page.waitForSelector(languageSelect);
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  const englishOption = await page.evaluateHandle(() =>
    [...document.querySelectorAll('[role="option"]')].find((el) => el.textContent.trim() === "English"),
  );
  const englishElement = englishOption.asElement();
  assert.ok(englishElement, "English option must exist for the mouse selection check");
  const englishBox = await englishElement.boundingBox();
  assert.ok(englishBox, "English option must be visible for the mouse selection check");
  await page.mouse.click(englishBox.x + englishBox.width / 2, englishBox.y + englishBox.height / 2);
  await englishOption.dispose();
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  await page.waitForFunction(
    (selector) => document.activeElement === document.querySelector(selector),
    {},
    languageSelect,
  );
  const selectionFocus = await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    const style = getComputedStyle(trigger);
    return {
      focused: document.activeElement === trigger,
      focusVisible: trigger.matches(":focus-visible"),
      boxShadow: style.boxShadow,
      expanded: trigger.getAttribute("aria-expanded"),
    };
  }, languageSelect);
  assert.equal(selectionFocus.focused, true, "mouse option selection must return focus to the trigger");
  assert.equal(selectionFocus.expanded, "false");
  assert.equal(selectionFocus.focusVisible, false, "mouse selection focus return must not be focus-visible");
  assert.equal(selectionFocus.boxShadow, "none", "mouse selection focus return must leave no focus ring");
  console.log("PASS mouse option selection restores trigger focus without a ring");

  await open("lang=en");
  await clickNav("Settings");
  await page.waitForSelector(languageSelect);
  await page.setViewport({ width: 1320, height: 220 });
  await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    const scroller = trigger?.closest(".overflow-y-auto");
    if (!trigger || !scroller) return;
    scroller.scrollTop += trigger.getBoundingClientRect().top - 110;
  }, languageSelect);
  await delay(100);
  const anchoredSelect = await page.$eval(languageSelect, (el) => {
    const rect = el.getBoundingClientRect();
    return { top: rect.top, bottom: rect.bottom, viewport: window.innerHeight };
  });
  assert.ok(
    anchoredSelect.top > 60 && anchoredSelect.bottom < anchoredSelect.viewport,
    `Select trigger should sit near the bottom of the short viewport, got ${JSON.stringify(anchoredSelect)}`,
  );
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  const flippedSelect = await page.evaluate((selector) => {
    const menu = document.querySelector('[role="listbox"]');
    const trigger = document.querySelector(selector);
    const menuRect = menu.getBoundingClientRect();
    const triggerRect = trigger.getBoundingClientRect();
    const style = getComputedStyle(menu);
    return {
      menuTop: menuRect.top,
      menuBottom: menuRect.bottom,
      menuHeight: menuRect.height,
      scrollHeight: menu.scrollHeight,
      maxHeight: style.maxHeight,
      overflowY: style.overflowY,
      triggerTop: triggerRect.top,
      viewportHeight: window.innerHeight,
    };
  }, languageSelect);
  assert.ok(
    flippedSelect.menuBottom <= flippedSelect.triggerTop + 0.5,
    `Select menu should flip above the trigger: ${JSON.stringify(flippedSelect)}`,
  );
  assert.ok(
    flippedSelect.menuTop >= 0,
    `flipped Select menu must stay inside the top viewport edge: ${JSON.stringify(flippedSelect)}`,
  );
  assert.ok(
    flippedSelect.menuBottom <= flippedSelect.viewportHeight,
    `flipped Select menu must stay inside the viewport: ${JSON.stringify(flippedSelect)}`,
  );
  assert.notEqual(flippedSelect.maxHeight, "none", "flipped Select menu should cap its max height");
  assert.equal(flippedSelect.overflowY, "auto", "capped Select menu should scroll its options");
  assert.ok(
    flippedSelect.menuHeight < flippedSelect.scrollHeight,
    `capped Select menu should scroll instead of overflowing: ${JSON.stringify(flippedSelect)}`,
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  await page.setViewport({ width: 1320, height: 840 });
  await delay(100);
  console.log("PASS Select flips above near the bottom and caps its height");

  // Select Tab, Shift+Tab and end-of-list fallback focus movement.
  await open("lang=en");
  await clickNav("Settings");
  await page.waitForSelector(languageSelect);
  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  await page.keyboard.down("Shift");
  await page.keyboard.press("Tab");
  await page.keyboard.up("Shift");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  const shiftTab = await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    const el = document.activeElement;
    return {
      body: el === document.body,
      inMenu: !!el?.closest('[role="listbox"]'),
      same: el === trigger,
      before: !!el && !!(trigger.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING),
    };
  }, languageSelect);
  assert.equal(shiftTab.body, false, "Shift+Tab must not drop focus to body");
  assert.equal(shiftTab.inMenu, false);
  assert.equal(shiftTab.same, false);
  assert.equal(shiftTab.before, true, "Shift+Tab must land on the previous focusable before the trigger");

  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  await page.keyboard.press("Tab");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  const forwardTab = await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    const el = document.activeElement;
    return {
      body: el === document.body,
      inMenu: !!el?.closest('[role="listbox"]'),
      same: el === trigger,
      after: !!el && !!(trigger.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING),
    };
  }, languageSelect);
  assert.equal(forwardTab.body, false);
  assert.equal(forwardTab.inMenu, false);
  assert.equal(forwardTab.same, false);
  assert.equal(forwardTab.after, true, "Tab must move to the next focusable after the trigger");

  await page.click(languageSelect);
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  const markedAfter = await page.evaluate(() => {
    const trigger = document.querySelector('[aria-haspopup="listbox"][aria-label="Language"]');
    const menu = document.querySelector('[role="listbox"]');
    const elements = [...document.querySelectorAll("a[href], button, input, select, textarea, [tabindex]")].filter(
      (el) =>
        !menu.contains(el) &&
        el !== trigger &&
        !!(trigger.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING),
    );
    for (const el of elements) el.setAttribute("tabindex", "-1");
    return elements.length;
  });
  assert.ok(markedAfter > 0, "expected focusable controls after the select");
  await page.keyboard.press("Tab");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), languageSelect),
    true,
    "Tab at end of list must fall back to the trigger instead of body",
  );

  await open("lang=en");
  await clickNav("Settings");
  await page.waitForSelector(languageSelect);
  await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    const focusable = [...document.querySelectorAll("a[href], button, input, select, textarea, [tabindex]")].filter(
      (el) => el !== trigger && !trigger.contains(el) && !el.contains(trigger),
    );
    for (const el of focusable) {
      el.setAttribute("data-test-prev-tabindex", el.getAttribute("tabindex") ?? "");
      el.setAttribute("tabindex", "-1");
    }
  }, languageSelect);
  await focusControl(languageSelect);
  await page.keyboard.press("Enter");
  await page.waitForSelector('[role="listbox"]');
  await waitRoleFocus("listbox");
  await page.keyboard.down("Shift");
  await page.keyboard.press("Tab");
  await page.keyboard.up("Shift");
  await page.waitForFunction(() => !document.querySelector('[role="listbox"]'));
  const firstFocusableShiftTab = await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    return {
      body: document.activeElement === document.body,
      inMenu: !!document.activeElement?.closest('[role="listbox"]'),
      trigger: document.activeElement === trigger,
    };
  }, languageSelect);
  assert.equal(firstFocusableShiftTab.body, false, "first-focusable Shift+Tab must not drop focus to body");
  assert.equal(firstFocusableShiftTab.inMenu, false);
  assert.equal(firstFocusableShiftTab.trigger, true, "first-focusable Shift+Tab must fall back to the trigger");
  await page.evaluate(() => {
    for (const el of document.querySelectorAll("[data-test-prev-tabindex]")) {
      const previous = el.getAttribute("data-test-prev-tabindex") ?? "";
      if (previous) el.setAttribute("tabindex", previous);
      else el.removeAttribute("tabindex");
      el.removeAttribute("data-test-prev-tabindex");
    }
  });
  console.log("PASS Select Tab/Shift+Tab move focus and end-of-list falls back safely");

  // Shell profile and launch target menus: ARIA, focus, keyboard open/navigation,
  // typeahead, Enter selection, Escape focus restore and Tab movement.
  await open("lang=en");
  await page.waitForSelector("header");
  const shellTriggers = await page.evaluate(() => {
    const menuTriggers = [...document.querySelectorAll('header button[aria-haspopup="menu"]')];
    const profile = document.querySelector('header button[data-shell-menu="profile"]');
    const run = menuTriggers.find((b) => b.getAttribute("aria-label") === "Run options");
    return {
      count: menuTriggers.length,
      profile: profile && { expanded: profile.getAttribute("aria-expanded"), controls: profile.getAttribute("aria-controls") },
      run: run && {
        expanded: run.getAttribute("aria-expanded"),
        controls: run.getAttribute("aria-controls"),
        hasIcon: !!run.querySelector("svg"),
      },
    };
  });
  assert.equal(shellTriggers.count, 2, "expected profile and launch target menu triggers in the header");
  assert.ok(shellTriggers.profile && shellTriggers.run);
  assert.equal(shellTriggers.profile.expanded, "false");
  assert.equal(shellTriggers.profile.controls, null);
  assert.equal(shellTriggers.run.expanded, "false");
  assert.equal(shellTriggers.run.controls, null);
  assert.equal(shellTriggers.run.hasIcon, true, "launch target trigger must render its icon fallback");
  const profileTrigger = 'header button[data-shell-menu="profile"]';

  await focusControl(profileTrigger);
  await page.keyboard.press("ArrowDown");
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const profileOpen = await page.evaluate(() => {
    const menu = document.querySelector('[role="menu"]');
    const trigger = document.querySelector('header button[data-shell-menu="profile"]');
    const activeId = menu.getAttribute("aria-activedescendant");
    const active = document.getElementById(activeId);
    return {
      menuFocused: document.activeElement === menu,
      activeText: active?.textContent.trim(),
      checkedActive: active?.getAttribute("aria-checked") === "true",
      menuId: menu.id,
      expanded: trigger.getAttribute("aria-expanded"),
      controls: trigger.getAttribute("aria-controls"),
      directItems: [...menu.children].filter((el) => el.getAttribute("role") === "menuitem" || el.getAttribute("role") === "menuitemradio").length,
      allItems: menu.querySelectorAll('[role="menuitem"], [role="menuitemradio"]').length,
      directSeparators: [...menu.children].filter((el) => el.getAttribute("role") === "separator").length,
      allSeparators: menu.querySelectorAll('[role="separator"]').length,
    };
  });
  assert.equal(profileOpen.menuFocused, true);
  assert.equal(profileOpen.expanded, "true");
  assert.equal(profileOpen.controls, profileOpen.menuId);
  assert.equal(profileOpen.activeText, "Default");
  assert.equal(profileOpen.checkedActive, true, "initial active profile must be the checked profile");
  assert.equal(profileOpen.directItems, profileOpen.allItems);
  assert.equal(profileOpen.directSeparators, profileOpen.allSeparators);
  const profileActiveRing = await activeMenuItem();
  assert.equal(profileActiveRing.label, "Default");
  assert.notEqual(profileActiveRing.boxShadow, "none", "keyboard-opened profile menu should show the active row ring");
  await page.keyboard.press("h");
  assert.equal(
    await page.evaluate(() => {
      const menu = document.querySelector('[role="menu"]');
      return document.getElementById(menu.getAttribute("aria-activedescendant"))?.textContent.trim();
    }),
    "Hardcore run",
    "profile menu typeahead must move the active item",
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="menu"]'));
  assert.equal(
    await page.evaluate((selector) => document.activeElement === document.querySelector(selector), profileTrigger),
    true,
    "profile menu Escape must restore trigger focus",
  );

  await page.click(profileTrigger);
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await page.waitForFunction(() => !document.querySelector('[role="menu"]'));
  const profileSelected = await page.evaluate((selector) => {
    const trigger = document.querySelector(selector);
    return { focused: document.activeElement === trigger };
  }, profileTrigger);
  assert.equal(profileSelected.focused, true, "profile Enter selection must close the menu and restore trigger focus");
  console.log("PASS profile menu focus, ARIA, typeahead, Escape and Enter selection");

  await open("lang=en");
  await page.waitForSelector("header");
  await page.waitForSelector('[aria-label="Run options"]');
  await page.click('[aria-label="Run options"]');
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  const runOpen = await page.evaluate(() => {
    const menu = document.querySelector('[role="menu"]');
    const trigger = document.querySelector('header button[aria-label="Run options"]');
    const activeId = menu.getAttribute("aria-activedescendant");
    const active = document.getElementById(activeId);
    const items = [...menu.querySelectorAll('[role="menuitem"], [role="menuitemradio"]')];
    return {
      menuFocused: document.activeElement === menu,
      activeText: active?.textContent.trim(),
      activeChecked: active?.getAttribute("aria-checked") === "true",
      menuId: menu.id,
      expanded: trigger.getAttribute("aria-expanded"),
      controls: trigger.getAttribute("aria-controls"),
      itemLabels: items.map((item) => item.textContent.trim()),
      itemIcons: items.map((item) => !!item.querySelector("svg")),
      separators: [...menu.children].filter((el) => el.getAttribute("role") === "separator").length,
    };
  });
  assert.equal(runOpen.menuFocused, true);
  assert.equal(runOpen.expanded, "true");
  assert.equal(runOpen.controls, runOpen.menuId);
  assert.equal(runOpen.activeText, "S.T.A.L.K.E.R. 2: Heart of Chornobyl");
  assert.equal(runOpen.activeChecked, true, "initial active target must be the selected target");
  assert.deepEqual(runOpen.itemLabels, ["Configure launch…", "S.T.A.L.K.E.R. 2: Heart of Chornobyl", "INI-Editor"]);
  assert.deepEqual(runOpen.itemIcons, [true, true, true], "configure and every target row must render an icon");
  assert.equal(runOpen.separators, 1, "configure item must be separated from the target list");
  await page.keyboard.press("Escape");
  await page.waitForFunction(() => !document.querySelector('[role="menu"]'));
  assert.equal(
    await page.evaluate(() => document.activeElement?.getAttribute("aria-label")),
    "Run options",
    "run menu Escape must restore trigger focus",
  );

  await page.click('[aria-label="Run options"]');
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.press("Tab");
  await page.waitForFunction(() => !document.querySelector('[role="menu"]'));
  const runTab = await page.evaluate(() => {
    const trigger = document.querySelector('header button[aria-label="Run options"]');
    const el = document.activeElement;
    return {
      body: el === document.body,
      inMenu: !!el?.closest('[role="menu"]'),
      same: el === trigger,
      after: !!el && !!(trigger.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING),
    };
  });
  assert.equal(runTab.body, false);
  assert.equal(runTab.inMenu, false);
  assert.equal(runTab.same, false);
  assert.equal(runTab.after, true, "run menu Tab must move to the next focusable control");

  await page.click('[aria-label="Run options"]');
  await page.waitForSelector('[role="menu"]');
  await waitRoleFocus("menu");
  await page.keyboard.down("Shift");
  await page.keyboard.press("Tab");
  await page.keyboard.up("Shift");
  await page.waitForFunction(() => !document.querySelector('[role="menu"]'));
  const runShiftTab = await page.evaluate(() => {
    const trigger = document.querySelector('header button[aria-label="Run options"]');
    const el = document.activeElement;
    return {
      body: el === document.body,
      inMenu: !!el?.closest('[role="menu"]'),
      before: !!el && !!(trigger.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_PRECEDING),
    };
  });
  assert.equal(runShiftTab.body, false);
  assert.equal(runShiftTab.inMenu, false);
  assert.equal(runShiftTab.before, true, "run menu Shift+Tab must move to the previous focusable control");
  console.log("PASS run menu focus, ARIA, Escape restore, Tab and Shift+Tab focus movement");

  // Dropdown listbox initial-active fallback coverage for no checked option and
  // a disabled checked option.
  for (const [mode, checkedCount] of [
    ["unchecked", 0],
    ["checked-disabled", 1],
  ]) {
    const fixtureId = await page.evaluate(async (mode) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      return fixture.mountDropdownFixture(mode);
    }, mode);
    await page.waitForSelector(`#${fixtureId} button`);
    await page.$eval(`#${fixtureId} button`, (el) => el.click());
    await page.waitForSelector(`[role="listbox"][aria-label="Fixture ${mode}"]`);
    await page.waitForFunction(
      (mode) => document.activeElement === document.querySelector(`[role="listbox"][aria-label="Fixture ${mode}"]`),
      {},
      mode,
    );
    const fixtureActive = await page.evaluate((mode) => {
      const menu = document.querySelector(`[role="listbox"][aria-label="Fixture ${mode}"]`);
      const activeId = menu?.getAttribute("aria-activedescendant");
      const row = activeId ? document.getElementById(activeId) : null;
      const options = [...(menu?.querySelectorAll('[role="option"]') ?? [])];
      return {
        activeId,
        label: row?.textContent.trim() ?? null,
        disabled: row?.getAttribute("aria-disabled") ?? null,
        checkedCount: options.filter((el) => el.getAttribute("aria-selected") === "true").length,
      };
    }, mode);
    assert.equal(fixtureActive.checkedCount, checkedCount, `${mode} fixture checked option count`);
    assert.equal(fixtureActive.label, "Alpha", `${mode} listbox must fall back to the first enabled option`);
    assert.equal(fixtureActive.activeId?.endsWith("-item-alpha"), true, `${mode} active row must use a keyed DOM id`);
    assert.equal(fixtureActive.disabled, null, `${mode} active fallback option must be enabled`);
    await page.keyboard.press("Escape");
    await page.waitForFunction(
      (mode) => !document.querySelector(`[role="listbox"][aria-label="Fixture ${mode}"]`),
      {},
      mode,
    );
    await page.evaluate(async (id) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      fixture.unmountDropdownFixture(id);
    }, fixtureId);
  }
  console.log("PASS listbox initial active falls back without an enabled checked option");

  // Submenu item removal or key changes while keyboard focus is inside the
  // submenu must return focus to the root menu instead of document.body.
  for (const variant of ["remove-parent", "rename-parent"]) {
    const fixtureId = await page.evaluate(async (variant) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      return fixture.mountSubmenuFocusFixture(variant);
    }, variant);
    await page.waitForSelector(`#${fixtureId} button`);
    await page.$eval(`#${fixtureId} button`, (el) => el.click());
    await page.waitForSelector('[role="menu"][aria-label="Submenu focus fixture"]');
    await page.waitForFunction(
      () => document.activeElement === document.querySelector('[role="menu"][aria-label="Submenu focus fixture"]'),
    );
    await page.keyboard.press("ArrowRight");
    await page.waitForFunction(
      () =>
        document.activeElement?.getAttribute("role") === "menu" &&
        document.activeElement?.hasAttribute("data-parent-item"),
    );
    await page.evaluate(
      async ({ id, next }) => {
        const fixture = await import("/scripts/ui-regression-fixture.tsx");
        fixture.updateSubmenuFocusFixture(id, next);
      },
      { id: fixtureId, next: variant },
    );
    await page.waitForFunction(
      () =>
        !document.querySelector('[role="menu"][data-parent-item]') &&
        document.activeElement === document.querySelector('[role="menu"][aria-label="Submenu focus fixture"]'),
    );
    await page.keyboard.press("Escape");
    await page.waitForFunction(
      () => !document.querySelector('[role="menu"][aria-label="Submenu focus fixture"]'),
    );
    await page.evaluate(async (id) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      fixture.unmountSubmenuFocusFixture(id);
    }, fixtureId);
  }
  console.log("PASS submenu item removal and key change return focus to the root menu");

  // A real overflowing root menu scroll closes the open submenu instead of
  // leaving it anchored to its previous row.
  const overflowFixtureId = await page.evaluate(async () => {
    const fixture = await import("/scripts/ui-regression-fixture.tsx");
    return fixture.mountOverflowMenuFixture();
  });
  await page.waitForSelector(`#${overflowFixtureId} button`);
  await page.$eval(`#${overflowFixtureId} button`, (el) => el.click());
  await page.waitForSelector('[role="menu"][aria-label="Overflow menu fixture"]');
  await page.waitForFunction(
    () => document.activeElement === document.querySelector('[role="menu"][aria-label="Overflow menu fixture"]'),
  );
  await page.keyboard.press("ArrowRight");
  await page.waitForFunction(
    () =>
      document.activeElement?.getAttribute("role") === "menu" &&
      document.activeElement?.hasAttribute("data-parent-item"),
  );
  const overflowScroll = await page.$eval('[role="menu"][aria-label="Overflow menu fixture"]', (el) => {
    const scrollable = el.scrollHeight > el.clientHeight;
    el.scrollTop = 200;
    return { scrollable, scrollTop: el.scrollTop };
  });
  assert.equal(overflowScroll.scrollable, true, "overflow fixture root menu must scroll");
  assert.ok(overflowScroll.scrollTop > 0, "overflow fixture root menu must accept a real scroll position");
  await page.waitForFunction(
    () =>
      !document.querySelector('[role="menu"][data-parent-item]') &&
      document.activeElement === document.querySelector('[role="menu"][aria-label="Overflow menu fixture"]'),
  );
  await page.keyboard.press("Escape");
  await page.waitForFunction(
    () => !document.querySelector('[role="menu"][aria-label="Overflow menu fixture"]'),
  );
  await page.evaluate(async (id) => {
    const fixture = await import("/scripts/ui-regression-fixture.tsx");
    fixture.unmountDropdownFixture(id);
  }, overflowFixtureId);
  console.log("PASS overflowing root menu scroll closes an open submenu");

  // MangoHudPanel save queue and draft flush coverage with a controlled parent.
  const mountMangoHudFixture = async (initial = null) => {
    const id = await page.evaluate(async (initial) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      return fixture.mountMangoHudFixture(initial ?? undefined);
    }, initial);
    await page.waitForSelector(`#${id} [role="switch"][aria-label="Enable MangoHud overlay"]`);
    return id;
  };
  const unmountMangoHudFixture = async (id) => {
    await page.evaluate(async (id) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      fixture.unmountMangoHudFixture(id);
    }, id);
  };
  const mangoHudSnapshot = (id) =>
    page.evaluate(async (id) => {
      const fixture = await import("/scripts/ui-regression-fixture.tsx");
      return fixture.getMangoHudFixtureSnapshot(id);
    }, id);
  const resolveMangoHudSave = async (id, saveId, saved) => {
    await page.evaluate(
      async ({ id, saveId, saved }) => {
        const fixture = await import("/scripts/ui-regression-fixture.tsx");
        fixture.resolveMangoHudSave(id, saveId, saved);
      },
      { id, saveId, saved },
    );
  };
  const waitForMangoHudSave = (id, count) =>
    page.waitForFunction(
      (id, count) => Number(document.getElementById(id)?.dataset.saveCalls ?? "0") >= count,
      {},
      id,
      count,
    );
  const activateMangoHudButton = async (id, text) => {
    const found = await page.evaluate(
      (id, text) => {
        const host = document.getElementById(id);
        const button = [...(host?.querySelectorAll("button") ?? [])].find(
          (element) => element.textContent?.trim() === text,
        );
        if (!button) return false;
        button.click();
        return true;
      },
      id,
      text,
    );
    assert.ok(found, `MangoHud fixture button not found: ${text}`);
  };
  const clickMangoHudButton = async (id, text) => {
    const handle = await page.evaluateHandle(
      (id, text) => {
        const host = document.getElementById(id);
        return [...(host?.querySelectorAll("button") ?? [])].find(
          (button) => button.textContent?.trim() === text,
        );
      },
      id,
      text,
    );
    const element = handle.asElement();
    assert.ok(element, `MangoHud fixture button not found: ${text}`);
    await element.click();
    await handle.dispose();
  };
  const mangoHudInput = async (id, label) => {
    const handle = await page.evaluateHandle(
      (id, label) => {
        const host = document.getElementById(id);
        const field = [...(host?.querySelectorAll("label") ?? [])].find(
          (node) => node.querySelector("span")?.textContent?.trim() === label,
        );
        return field?.querySelector("input, textarea") ?? null;
      },
      id,
      label,
    );
    const element = handle.asElement();
    assert.ok(element, `MangoHud fixture input not found: ${label}`);
    return { element, dispose: () => handle.dispose() };
  };
  const mangoHudInputValue = (id, label) =>
    page.evaluate(
      (id, label) => {
        const host = document.getElementById(id);
        const field = [...(host?.querySelectorAll("label") ?? [])].find(
          (node) => node.querySelector("span")?.textContent?.trim() === label,
        );
        return field?.querySelector("input, textarea")?.value ?? null;
      },
      id,
      label,
    );

  await open("lang=en");
  {
    const fixtureId = await mountMangoHudFixture();
    const enableSelector = `#${fixtureId} [role="switch"][aria-label="Enable MangoHud overlay"]`;
    await page.click(enableSelector);
    await waitForMangoHudSave(fixtureId, 1);
    await page.click(`#${fixtureId} [role="checkbox"][aria-label="GPU stats"]`);
    const font = await mangoHudInput(fixtureId, "Font size");
    await font.element.click({ count: 3 });
    await font.element.type("22");
    // Programmatic click keeps focus in the draft input, so the preset save
    // must flush the pending draft into its own patch.
    await activateMangoHudButton(fixtureId, "Minimal");
    await font.element.evaluate((el) => el.blur());
    await font.dispose();

    let snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 1, "rapid actions must wait behind the in-flight save");
    assert.equal(snapshot.activeCalls, 1);
    assert.deepEqual(snapshot.calls[0].patch, { enabled: true });
    assert.equal(snapshot.calls[0].status, "pending");

    await resolveMangoHudSave(fixtureId, 0, true);
    await waitForMangoHudSave(fixtureId, 2);
    await resolveMangoHudSave(fixtureId, 1, true);
    await waitForMangoHudSave(fixtureId, 3);
    await resolveMangoHudSave(fixtureId, 2, true);
    await page.waitForFunction(
      (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "false",
      {},
      `#${fixtureId} [role="checkbox"][aria-label="GPU stats"]`,
    );

    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 3, "every rapid action must reach onSave once");
    assert.deepEqual(
      snapshot.calls.map((call) => call.id),
      [0, 1, 2],
    );
    assert.ok(snapshot.calls.every((call) => call.status === "resolved-true"));
    assert.equal(snapshot.maxConcurrent, 1, "MangoHud saves must stay serialized");
    assert.deepEqual(snapshot.calls[1].patch, { gpuStats: false });
    const presetPatch = snapshot.calls[2].patch;
    assert.equal(presetPatch.fps, true);
    assert.equal(presetPatch.frameTiming, false);
    assert.equal(presetPatch.gpuStats, false);
    assert.equal(presetPatch.gpuTemp, false);
    assert.equal(presetPatch.cpuStats, false);
    assert.equal(presetPatch.fontSize, 22, "preset save must flush the pending draft");
    assert.equal("enabled" in presetPatch, false, "preset patch must not resend earlier changes");
    assert.equal("extra" in presetPatch, false);
    assert.equal(snapshot.settings.enabled, true);
    assert.equal(snapshot.settings.gpuStats, false);
    assert.equal(snapshot.settings.fps, true);
    assert.equal(snapshot.settings.frameTiming, false);
    assert.equal(snapshot.settings.fontSize, 22, "drafted fontSize must survive the preset save");
    assert.equal(
      await page.$eval(enableSelector, (el) => el.getAttribute("aria-checked")),
      "true",
    );
    assert.equal(await mangoHudInputValue(fixtureId, "Font size"), "22");
    await unmountMangoHudFixture(fixtureId);
    console.log("PASS MangoHud save queue flushes rapid toggle, preset and draft edits in order");
  }

  await open("lang=en");
  {
    const fixtureId = await mountMangoHudFixture();
    const enableSelector = `#${fixtureId} [role="switch"][aria-label="Enable MangoHud overlay"]`;
    const font = await mangoHudInput(fixtureId, "Font size");
    await font.element.click({ count: 3 });
    await font.element.type("26");
    await page.click(enableSelector);
    await font.dispose();
    await waitForMangoHudSave(fixtureId, 1);

    let snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 1);
    assert.deepEqual(
      snapshot.calls[0].patch,
      { fontSize: 26 },
      "blur must commit the draft save before the toggle",
    );
    // Real pointer input on a preset stays reachable after the blur-saved
    // draft and immediate toggle are queued behind the pending save.
    await clickMangoHudButton(fixtureId, "Minimal");
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 1, "real preset action must queue behind pending saves");
    await resolveMangoHudSave(fixtureId, 0, true);
    await waitForMangoHudSave(fixtureId, 2);
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.deepEqual(
      snapshot.calls[1].patch,
      { enabled: true },
      "toggle right after a blur-saved draft must keep its own change and not resend the draft",
    );
    await resolveMangoHudSave(fixtureId, 1, true);
    await waitForMangoHudSave(fixtureId, 3);
    snapshot = await mangoHudSnapshot(fixtureId);
    const realPresetPatch = snapshot.calls[2].patch;
    assert.equal(realPresetPatch.fps, true);
    assert.equal(realPresetPatch.frameTiming, false);
    assert.equal(realPresetPatch.gpuStats, false);
    assert.equal(realPresetPatch.gpuTemp, false);
    assert.equal(realPresetPatch.cpuStats, false);
    assert.equal("fontSize" in realPresetPatch, false, "real preset must not resend the saved draft");
    assert.equal("enabled" in realPresetPatch, false, "real preset must not resend the toggle");
    await resolveMangoHudSave(fixtureId, 2, true);
    await page.waitForFunction(
      (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "true",
      {},
      enableSelector,
    );
    await page.waitForFunction(
      (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "false",
      {},
      `#${fixtureId} [role="checkbox"][aria-label="GPU stats"]`,
    );
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 3);
    assert.ok(snapshot.calls.every((call) => call.status === "resolved-true"));
    assert.equal(snapshot.maxConcurrent, 1);
    assert.equal(snapshot.settings.fontSize, 26);
    assert.equal(snapshot.settings.enabled, true);
    assert.equal(snapshot.settings.gpuStats, false);
    assert.equal(snapshot.settings.fps, true);
    assert.equal(snapshot.settings.frameTiming, false);
    assert.equal(await mangoHudInputValue(fixtureId, "Font size"), "26");
    await unmountMangoHudFixture(fixtureId);
    console.log("PASS MangoHud blur-saved draft, immediate toggle and real preset reach onSave in order");
  }

  await open("lang=en");
  {
    const fixtureId = await mountMangoHudFixture();
    const enableSelector = `#${fixtureId} [role="switch"][aria-label="Enable MangoHud overlay"]`;
    const compactSelector = `#${fixtureId} [role="checkbox"][aria-label="Compact HUD"]`;
    const horizontalSelector = `#${fixtureId} [role="checkbox"][aria-label="Horizontal layout"]`;
    await page.click(enableSelector);
    await waitForMangoHudSave(fixtureId, 1);
    await page.click(compactSelector);
    let snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 1);
    assert.deepEqual(snapshot.calls[0].patch, { enabled: true });

    await resolveMangoHudSave(fixtureId, 0, false);
    await waitForMangoHudSave(fixtureId, 2);
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls[0].status, "resolved-false");
    assert.deepEqual(
      snapshot.calls[1].patch,
      { compact: true },
      "a failed change must not be re-sent by the queued action",
    );
    await page.click(enableSelector);
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 2, "the next action must queue behind the pending compact save");
    await resolveMangoHudSave(fixtureId, 1, true);
    await waitForMangoHudSave(fixtureId, 3);
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.deepEqual(
      snapshot.calls[2].patch,
      { enabled: true },
      "failed change must not persist in MangoHudPanel pending state",
    );
    await resolveMangoHudSave(fixtureId, 2, true);
    await page.waitForFunction(
      (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "true",
      {},
      enableSelector,
    );
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.settings.enabled, true);
    assert.equal(snapshot.settings.compact, true);

    const font = await mangoHudInput(fixtureId, "Font size");
    await font.element.click({ count: 3 });
    await font.element.type("30");
    await font.element.evaluate((el) => el.blur());
    await font.dispose();
    await waitForMangoHudSave(fixtureId, 4);
    await page.click(horizontalSelector);
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 4);
    assert.deepEqual(snapshot.calls[3].patch, { fontSize: 30 });
    await resolveMangoHudSave(fixtureId, 3, false);
    await waitForMangoHudSave(fixtureId, 5);
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls[3].status, "resolved-false");
    assert.deepEqual(
      snapshot.calls[4].patch,
      { horizontal: true },
      "a failed draft save must not be re-sent by the queued action",
    );
    assert.equal("fontSize" in snapshot.calls[4].patch, false);
    await resolveMangoHudSave(fixtureId, 4, true);
    await page.waitForFunction(
      (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "true",
      {},
      horizontalSelector,
    );
    await page.waitForFunction(
      (id) => {
        const host = document.getElementById(id);
        const field = [...(host?.querySelectorAll("label") ?? [])].find(
          (node) => node.querySelector("span")?.textContent?.trim() === "Font size",
        );
        return field?.querySelector("input")?.value === "10";
      },
      {},
      fixtureId,
    );
    snapshot = await mangoHudSnapshot(fixtureId);
    assert.equal(snapshot.calls.length, 5);
    assert.equal(snapshot.calls[4].status, "resolved-true");
    assert.equal(snapshot.maxConcurrent, 1);
    assert.equal(snapshot.settings.fontSize, 10, "failed draft must not update parent settings");
    assert.equal(snapshot.settings.horizontal, true);
    assert.equal(snapshot.settings.enabled, true);
    assert.equal(snapshot.settings.compact, true);
    assert.equal(await mangoHudInputValue(fixtureId, "Font size"), "10");
    await unmountMangoHudFixture(fixtureId);
    console.log("PASS MangoHud failed saves stay out of later actions and failed drafts restore");
  }

  // Options step headings stay below the modal title; checkbox filters use
  // non-label wrappers with explicit click-to-toggle.
  await open("lang=en");
  await page.waitForSelector('[data-mod-id="hud"]');
  await rowMenu("hud");
  await page.waitForSelector('[role="menu"]');
  await clickMenuItem("Install options");
  await page.waitForSelector('[role="dialog"]');
  const optionHeadings = await page.evaluate(() => {
    const dialog = document.querySelector('[role="dialog"]');
    return {
      h2: [...(dialog?.querySelectorAll("h2") ?? [])].map((node) => node.textContent.trim()),
      h3: [...(dialog?.querySelectorAll("h3") ?? [])].map((node) => node.textContent.trim()),
    };
  });
  assert.equal(optionHeadings.h2.length, 1, "options dialog keeps one modal h2 title");
  assert.ok(
    optionHeadings.h3.some((text) => text.includes("Appearance")),
    `options step heading must use h3: ${JSON.stringify(optionHeadings)}`,
  );
  await clickButton("Cancel");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));

  await open("lang=en");
  await clickNav("Key bindings");
  await page.waitForSelector('[role="checkbox"][aria-label="Enabled mods only"]');
  const keybindCheckbox = await page.evaluate(() => {
    const box = document.querySelector('[role="checkbox"][aria-label="Enabled mods only"]');
    return { wrapped: !!box?.closest("label") };
  });
  assert.equal(keybindCheckbox.wrapped, false, "checkbox filter must not be wrapped in a label element");
  const hasCheckboxLabelSpan = await page.evaluate(() => {
    const box = document.querySelector('[role="checkbox"][aria-label="Enabled mods only"]');
    return [...(box?.parentElement?.querySelectorAll("span") ?? [])].some(
      (node) => node.textContent.trim() === "Enabled mods only",
    );
  });
  assert.ok(hasCheckboxLabelSpan, "checkbox label span must exist");
  await page.evaluate(() => {
    const box = document.querySelector('[role="checkbox"][aria-label="Enabled mods only"]');
    const text = [...(box?.parentElement?.querySelectorAll("span") ?? [])].find(
      (node) => node.textContent.trim() === "Enabled mods only",
    );
    text?.click();
  });
  await page.waitForFunction(
    () => document.querySelector('[role="checkbox"][aria-label="Enabled mods only"]')?.getAttribute("aria-checked") === "false",
  );
  console.log("PASS options step headings and explicit checkbox label toggles");

  // Steam settings, setup panel and launch dialogs.
  const steamOfflineSelector = '[role="switch"][aria-label="Start Steam in offline mode"]';
  const steamMinimizedSelector = '[role="switch"][aria-label="Start Steam minimized"]';
  await open("lang=en&steamClient=stopped");
  await clickNav("Settings");
  await page.waitForFunction(() =>
    [...document.querySelectorAll("main h2")].some((h) => h.textContent.trim() === "Steam"),
  );
  let steamMainText = await page.$eval("main", (el) => el.textContent);
  assert.ok(steamMainText.includes("Steam is needed for add-ons"));
  assert.ok(steamMainText.includes("To keep Steam from updating the game"));
  await page.waitForSelector(steamOfflineSelector);
  assert.equal(await page.$eval(steamOfflineSelector, (el) => el.disabled), false);
  await page.click(steamOfflineSelector);
  await page.waitForFunction(
    (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "true",
    {},
    steamOfflineSelector,
  );
  await page.click(steamMinimizedSelector);
  await page.waitForFunction(
    (selector) => document.querySelector(selector)?.getAttribute("aria-checked") === "true",
    {},
    steamMinimizedSelector,
  );
  console.log("PASS Steam settings section, warning, toggles and instructions");

  await open("lang=en&steamClient=notFound");
  await clickNav("Settings");
  await page.waitForFunction(() => document.body.textContent.includes("Steam not found"));
  assert.deepEqual(
    await page.$$eval('[role="switch"]', (els) =>
      els
        .filter((el) =>
          ["Start Steam in offline mode", "Start Steam minimized"].includes(el.getAttribute("aria-label")),
        )
        .map((el) => el.disabled),
    ),
    [true, true],
    "Steam toggles must be disabled when Steam is not found",
  );
  steamMainText = await page.$eval("main", (el) => el.textContent);
  assert.ok(steamMainText.includes("Unavailable: Steam not found."));
  assert.ok(steamMainText.includes("You can still start the game without add-ons."));
  console.log("PASS Settings shows the missing Steam state with disabled toggles");

  await open("lang=en&lutris");
  await clickNav("Settings");
  assert.equal(
    await page.evaluate(() =>
      [...document.querySelectorAll("main h2")].some((h) => h.textContent.trim() === "Steam"),
    ),
    false,
    "Steam settings section must stay hidden for non-Steam games",
  );
  console.log("PASS Steam settings section stays hidden for non-Steam games");

  const openSetup = async (query) => {
    await page.goto(`http://127.0.0.1:${port}/?${query}`, { waitUntil: "networkidle0" });
    await page.waitForFunction(() => document.body.textContent.includes("Choose language"));
  };
  const selectDetectedSteamGame = async () => {
    await page.waitForFunction(() => document.body.textContent.includes("Game found"));
    await page.evaluate(() =>
      [...document.querySelectorAll("button")]
        .find((button) => button.textContent.includes("S.T.A.L.K.E.R. 2"))
        .click(),
    );
  };
  await openSetup("setup=steam&lang=en&steamClient=stopped");
  await clickButton("English");
  await selectDetectedSteamGame();
  await page.waitForFunction(() => document.body.textContent.includes("Steam is needed for add-ons"));
  assert.ok((await page.$eval("body", (el) => el.textContent)).includes("To keep Steam from updating the game"));
  await page.waitForSelector(steamOfflineSelector);
  assert.equal(await page.$eval(steamOfflineSelector, (el) => el.disabled), false);
  console.log("PASS Steam setup panel appears for a selected Steam install");

  await openSetup("setup=steam&lang=en&steamClient=notFound");
  await clickButton("English");
  await selectDetectedSteamGame();
  await page.waitForFunction(() => document.body.textContent.includes("Steam not found"));
  await page.waitForSelector(steamOfflineSelector);
  assert.equal(await page.$eval(steamOfflineSelector, (el) => el.disabled), true);
  assert.ok((await page.$eval("body", (el) => el.textContent)).includes("You can still start the game without add-ons."));
  console.log("PASS Steam setup panel shows the missing client state");

  await open("lang=en&steamClient=runningOnline&steamOffline=1&steamDownloads=1");
  await clickButton("Run");
  await page.waitForSelector('[role="dialog"]');
  let dialogSnapshot = await page.$eval('[role="dialog"]', (el) => ({
    title: el.querySelector("h2")?.textContent.trim(),
    text: el.textContent,
    buttons: [...el.querySelectorAll("button")].map((button) => button.textContent.trim()),
  }));
  assert.equal(dialogSnapshot.title, "Steam is open in normal mode");
  for (const label of ["Cancel", "Continue in normal mode", "Restart in offline mode"]) {
    assert.ok(dialogSnapshot.buttons.includes(label), `online dialog missing ${label}`);
  }
  assert.ok(dialogSnapshot.text.includes("S2MM will close Steam and open it again in offline mode."));
  await clickButton("Cancel");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  assert.equal(
    await page.evaluate(() =>
      [...document.querySelectorAll("header button")].some((button) => button.textContent.trim() === "Stop"),
    ),
    false,
    "Cancel must stop the launch flow",
  );
  await clickButton("Run");
  await page.waitForSelector('[role="dialog"]');
  await clickButton("Continue in normal mode");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  await page.waitForFunction(() =>
    [...document.querySelectorAll("header button")].some((button) => button.textContent.trim() === "Stop"),
  );
  console.log("PASS online Steam dialog cancel and continue choices");

  await open("lang=en&steamClient=runningOnline&steamOffline=1&steamDownloads=1");
  await clickButton("Run");
  await page.waitForSelector('[role="dialog"]');
  await clickButton("Restart in offline mode");
  await page.waitForFunction(() =>
    document.querySelector('[role="dialog"]')?.textContent.includes("Steam is downloading games right now"),
  );
  dialogSnapshot = await page.$eval('[role="dialog"]', (el) => ({
    title: el.querySelector("h2")?.textContent.trim(),
    text: el.textContent,
    buttons: [...el.querySelectorAll("button")].map((button) => button.textContent.trim()),
  }));
  assert.equal(dialogSnapshot.title, "Steam is downloading games right now");
  assert.ok(dialogSnapshot.text.includes("Steam is downloading or updating other games right now."));
  assert.ok(dialogSnapshot.text.includes("Team Fortress 2"));
  assert.ok(dialogSnapshot.text.includes("Updating, 73%, 1.5 GB of 2.0 GB"));
  assert.ok(dialogSnapshot.text.includes("Counter-Strike 2"));
  assert.ok(dialogSnapshot.text.includes("Queued, 4.0 GB"));
  assert.ok(dialogSnapshot.text.includes("Downloading"));
  assert.ok(dialogSnapshot.text.includes("Queued"));
  assert.ok(dialogSnapshot.buttons.includes("Restart in offline mode"));
  await clickButton("Cancel");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  assert.equal(
    await page.evaluate(() =>
      [...document.querySelectorAll("header button")].some((button) => button.textContent.trim() === "Stop"),
    ),
    false,
    "Cancelling the downloads warning must stop the launch flow",
  );
  await clickButton("Run");
  await page.waitForSelector('[role="dialog"]');
  await clickButton("Restart in offline mode");
  await page.waitForFunction(() =>
    document.querySelector('[role="dialog"]')?.textContent.includes("Steam is downloading games right now"),
  );
  await clickButton("Restart in offline mode");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  await page.waitForFunction(() =>
    [...document.querySelectorAll("header button")].some((button) => button.textContent.trim() === "Stop"),
  );
  console.log("PASS active downloads warning, cancel and restart choices");

  // The Russian three-button online dialog must keep every action visible at
  // the minimum window width (980px).
  await page.setViewport({ width: 980, height: 620 });
  await open("lang=ru&steamClient=runningOnline&steamOffline=1");
  await clickButton("Запустить");
  await page.waitForSelector('[role="dialog"]');
  const russianDialog = await page.$eval('[role="dialog"]', (el) => {
    const dialogRect = el.getBoundingClientRect();
    const labels = ["Отмена", "Продолжить в обычном режиме", "Перезапустить в офлайн-режиме"];
    return {
      dialog: {
        left: dialogRect.left,
        right: dialogRect.right,
        top: dialogRect.top,
        bottom: dialogRect.bottom,
      },
      buttons: labels.map((label) => {
        const button = [...el.querySelectorAll("button")].find(
          (node) => node.textContent.trim() === label,
        );
        if (!button) return { label, missing: true };
        const rect = button.getBoundingClientRect();
        const style = getComputedStyle(button);
        return {
          label,
          left: rect.left,
          right: rect.right,
          top: rect.top,
          bottom: rect.bottom,
          width: rect.width,
          height: rect.height,
          visible:
            style.visibility !== "hidden" &&
            style.display !== "none" &&
            rect.width > 0 &&
            rect.height > 0,
          insideDialog:
            rect.left >= dialogRect.left &&
            rect.right <= dialogRect.right &&
            rect.top >= dialogRect.top &&
            rect.bottom <= dialogRect.bottom,
          insideViewport:
            rect.left >= 0 &&
            rect.right <= window.innerWidth &&
            rect.top >= 0 &&
            rect.bottom <= window.innerHeight,
        };
      }),
    };
  });
  assert.ok(
    russianDialog.buttons.every((button) => !button.missing),
    `Russian dialog buttons missing: ${JSON.stringify(russianDialog.buttons)}`,
  );
  for (const button of russianDialog.buttons) {
    assert.ok(button.visible, `${button.label} must be visible: ${JSON.stringify(button)}`);
    assert.ok(
      button.insideDialog,
      `${button.label} must stay inside the dialog: ${JSON.stringify(button)} vs ${JSON.stringify(russianDialog.dialog)}`,
    );
    assert.ok(
      button.insideViewport,
      `${button.label} must stay inside the viewport: ${JSON.stringify(button)}`,
    );
  }
  await clickButton("Отмена");
  await page.waitForFunction(() => !document.querySelector('[role="dialog"]'));
  await page.setViewport({ width: 1320, height: 840 });
  console.log("PASS Russian online Steam dialog actions stay visible at minimum window width");

  assert.deepEqual(errors, [], "Unexpected page errors");
} finally {
  if (browser) await browser.close();
  server.kill();
}
