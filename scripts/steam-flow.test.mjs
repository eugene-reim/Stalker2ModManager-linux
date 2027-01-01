import { test } from "node:test";
import assert from "node:assert/strict";
import {
  steamDownloadPercent,
  steamLaunchStep,
  steamPreflightNeeded,
} from "../src/components/steam-flow.mjs";

const downloads = [
  {
    appId: 440,
    name: "Team Fortress 2",
    state: "downloading",
    downloadedBytes: 500,
    totalBytes: 1000,
  },
];

function step(overrides = {}) {
  return steamLaunchStep({
    platform: "steam",
    autoStartOffline: true,
    check: { client: "runningOnline", downloads: [] },
    ...overrides,
  });
}

test("Steam preflight runs only for the Steam platform with automatic offline mode on", () => {
  assert.equal(steamPreflightNeeded("steam", true), true);
  assert.equal(steamPreflightNeeded("steam", false), false);
  assert.equal(steamPreflightNeeded("gog", true), false);
  assert.equal(steamPreflightNeeded(undefined, true), false);
});

test("non-online Steam states launch directly with the automatic choice", () => {
  for (const client of ["notFound", "stopped", "runningOffline"]) {
    assert.deepEqual(step({ check: { client, downloads } }), { kind: "launch", choice: "auto" });
  }
  assert.deepEqual(step({ autoStartOffline: false }), { kind: "launch", choice: "auto" });
  assert.deepEqual(step({ platform: "gog" }), { kind: "launch", choice: "auto" });
});

test("online Steam asks for a choice and Cancel stops the launch", () => {
  assert.deepEqual(step(), { kind: "askOnline" });
  assert.deepEqual(step({ onlineChoice: "cancel" }), { kind: "cancel" });
});

test("Continue in normal mode launches without the downloads warning", () => {
  assert.deepEqual(step({ check: { client: "runningOnline", downloads }, onlineChoice: "continueOnline" }), {
    kind: "launch",
    choice: "continueOnline",
  });
});

test("Restart offline with downloads asks for confirmation before launching", () => {
  const check = { client: "runningOnline", downloads };
  assert.deepEqual(step({ check, onlineChoice: "restartOffline" }), { kind: "askDownloads" });
  assert.deepEqual(step({ check, onlineChoice: "restartOffline", downloadsChoice: "cancel" }), {
    kind: "cancel",
  });
  assert.deepEqual(
    step({ check, onlineChoice: "restartOffline", downloadsChoice: "confirm" }),
    { kind: "launch", choice: "restartOffline" },
  );
});

test("Restart offline without downloads launches directly", () => {
  assert.deepEqual(step({ onlineChoice: "restartOffline" }), {
    kind: "launch",
    choice: "restartOffline",
  });
});

test("download helpers round and clamp the progress percentage", () => {
  assert.equal(steamDownloadPercent({ downloadedBytes: 1, totalBytes: 3 }), 33);
  assert.equal(steamDownloadPercent({ downloadedBytes: 2000, totalBytes: 1000 }), 100);
  assert.equal(steamDownloadPercent({ downloadedBytes: 100, totalBytes: 0 }), 0);
  assert.equal(steamDownloadPercent({ downloadedBytes: 0, totalBytes: 1000 }), 0);
});
