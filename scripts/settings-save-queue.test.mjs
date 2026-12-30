import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { createSettingsSaveQueue } from "../src/pages/settings-save-queue.mjs";

function deferred() {
  let resolve;
  let reject;
  const promise = new Promise((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function makeSettings(overrides = {}) {
  return {
    language: "en",
    launchArgs: "",
    mangohud: { enabled: false, fps: false },
    ...overrides,
  };
}

test("rapid consecutive edits stay ordered and keep every queued change", async () => {
  const initial = makeSettings();
  const calls = [];
  const started = [deferred(), deferred(), deferred()];
  const gates = [deferred(), deferred(), deferred()];
  const saved = [];
  const queue = createSettingsSaveQueue({
    initialSettings: initial,
    save: (nextSettings) => {
      const index = calls.length;
      calls.push(nextSettings);
      started[index].resolve(nextSettings);
      return gates[index].promise;
    },
    onSaved: (state) => saved.push(state),
  });

  const first = queue.save({ language: "ru" }, initial);
  const second = queue.save((base) => ({ ...base, mangohud: { ...base.mangohud, fps: true } }), initial);
  const third = queue.save({ launchArgs: "-nolog" }, initial);

  await started[0].promise;
  assert.equal(calls.length, 1, "later saves wait for the in-flight save");
  assert.equal(calls[0].language, "ru");

  gates[0].resolve({ settings: calls[0] });
  assert.equal(await first, true);
  const secondInput = await started[1].promise;
  assert.equal(secondInput.language, "ru");
  assert.equal(secondInput.mangohud.fps, true);

  gates[1].resolve({ settings: calls[1] });
  assert.equal(await second, true);
  const thirdInput = await started[2].promise;
  assert.equal(thirdInput.language, "ru");
  assert.equal(thirdInput.mangohud.fps, true);
  assert.equal(thirdInput.launchArgs, "-nolog");

  gates[2].resolve({ settings: calls[2] });
  assert.equal(await third, true);

  assert.deepEqual(queue.getLatest(), makeSettings({ language: "ru", launchArgs: "-nolog", mangohud: { enabled: false, fps: true } }));
  assert.deepEqual(
    saved.map((state) => ({
      language: state.settings.language,
      fps: state.settings.mangohud.fps,
      launchArgs: state.settings.launchArgs,
    })),
    [
      { language: "ru", fps: false, launchArgs: "" },
      { language: "ru", fps: true, launchArgs: "" },
      { language: "ru", fps: true, launchArgs: "-nolog" },
    ],
  );
});

test("a failed save neither persists its change nor blocks the next action", async () => {
  const initial = makeSettings();
  const received = [];
  const gate = deferred();
  const saved = [];
  const queue = createSettingsSaveQueue({
    initialSettings: initial,
    save: (nextSettings) => {
      received.push(nextSettings);
      if (received.length === 1) return gate.promise;
      return Promise.resolve({ settings: nextSettings });
    },
    onSaved: (state) => saved.push(state),
  });

  const first = queue.save({ language: "ru" }, initial);
  const second = queue.save({ launchArgs: "-foo" }, initial);

  gate.resolve(undefined);
  assert.equal(await first, false);
  assert.equal(await second, true);

  assert.equal(received.length, 2);
  assert.equal(received[1].language, "en", "the later action must not inherit the failed change");
  assert.equal(received[1].launchArgs, "-foo");
  assert.equal(queue.getLatest().language, "en");
  assert.equal(queue.getLatest().launchArgs, "-foo");
  assert.equal(saved.length, 1);
});

test("a rejected save resolves false and the queue keeps processing", async () => {
  const initial = makeSettings();
  const received = [];
  const queue = createSettingsSaveQueue({
    initialSettings: initial,
    save: (nextSettings) => {
      received.push(nextSettings);
      if (received.length === 1) return Promise.reject(new Error("disk full"));
      return Promise.resolve({ settings: nextSettings });
    },
  });

  const first = queue.save({ language: "ru" }, initial);
  const second = queue.save({ launchArgs: "-bar" }, initial);

  assert.equal(await first, false);
  assert.equal(await second, true);
  assert.equal(received[1].language, "en");
  assert.equal(queue.getLatest().language, "en");
  assert.equal(queue.getLatest().launchArgs, "-bar");
});

test("each queued update builds from the latest saved settings", async () => {
  const initial = makeSettings();
  const received = [];
  const queue = createSettingsSaveQueue({
    initialSettings: initial,
    save: async (nextSettings) => {
      received.push(nextSettings);
      return { settings: { ...nextSettings, launchArgs: nextSettings.launchArgs.trim() } };
    },
  });

  assert.equal(await queue.save({ launchArgs: "  a  " }, initial), true);
  assert.equal(await queue.save((base) => ({ ...base, mangohud: { ...base.mangohud, enabled: true } }), initial), true);

  assert.equal(received[0].launchArgs, "  a  ");
  assert.equal(received[1].launchArgs, "a", "next update uses the server-returned settings");
  assert.equal(received[1].mangohud.enabled, true);
  assert.equal(queue.getLatest().launchArgs, "a");
});

test("setLatest syncs external state before the next save", async () => {
  const initial = makeSettings();
  const external = makeSettings({ language: "de", launchArgs: "ext" });
  const received = [];
  const queue = createSettingsSaveQueue({
    initialSettings: initial,
    save: async (nextSettings) => {
      received.push(nextSettings);
      return { settings: nextSettings };
    },
  });

  queue.setLatest(external);
  await queue.save({ launchArgs: "local" }, initial);

  assert.equal(received[0].language, "de");
  assert.equal(received[0].launchArgs, "local");
});

test("save falls back to the supplied settings when no latest exists", async () => {
  const fallback = makeSettings({ launchArgs: "fallback" });
  const received = [];
  const queue = createSettingsSaveQueue({
    save: async (nextSettings) => {
      received.push(nextSettings);
      return { settings: nextSettings };
    },
  });

  assert.equal(queue.getLatest(), null);
  assert.equal(await queue.save({ language: "fr" }, fallback), true);

  assert.equal(received[0].language, "fr");
  assert.equal(received[0].launchArgs, "fallback");
  assert.equal(queue.getLatest().language, "fr");
});

test("settings-save-queue module is plain ESM with declarations", () => {
  const logic = readFileSync(new URL("../src/pages/settings-save-queue.mjs", import.meta.url), "utf8");
  const declarations = readFileSync(new URL("../src/pages/settings-save-queue.d.mts", import.meta.url), "utf8");
  assert.doesNotMatch(logic, /^\s*(export\s+)?(interface|type)\s/m);
  assert.match(logic, /export function createSettingsSaveQueue\b/);
  assert.ok(declarations.includes("createSettingsSaveQueue"));
  assert.ok(declarations.includes("SettingsSaveQueue"));
});

test("SettingsPage uses the extracted serialized save queue", () => {
  const page = readFileSync(new URL("../src/pages/SettingsPage.tsx", import.meta.url), "utf8");
  assert.match(page, /from "\.\/settings-save-queue\.mjs"/);
  assert.match(page, /createSettingsSaveQueue/);
  assert.doesNotMatch(page, /saveQueueRef/);
});
