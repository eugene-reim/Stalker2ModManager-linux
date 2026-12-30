import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  launchArgsButtonDisabled,
  syncLaunchArgs,
} from "../src/pages/settings-launch-args.mjs";

test("dialog apply resyncs the Settings launch arguments field and Accept state", () => {
  let args = "-dx12";
  let synced = "-dx12";

  const afterDialogApply = syncLaunchArgs(args, synced, "-dx12 -nosplash");
  args = afterDialogApply.args;
  synced = afterDialogApply.syncedSavedArgs;
  assert.equal(args, "-dx12 -nosplash", "Settings input must show the dialog-saved arguments");
  assert.equal(
    launchArgsButtonDisabled(args, "-dx12 -nosplash"),
    true,
    "Accept must be disabled after the input syncs to the saved value",
  );

  const localEdit = "-dx12 -nosplash -log";
  assert.equal(
    launchArgsButtonDisabled(localEdit, "-dx12 -nosplash"),
    false,
    "a local edit must enable Accept",
  );

  args = localEdit;
  const afterUnrelatedSave = syncLaunchArgs(args, synced, "-dx12 -nosplash");
  assert.equal(afterUnrelatedSave.args, localEdit, "an unrelated settings save must preserve local edits");
  assert.equal(afterUnrelatedSave.syncedSavedArgs, synced);

  const afterSecondApply = syncLaunchArgs(args, afterUnrelatedSave.syncedSavedArgs, "-windowed");
  assert.equal(afterSecondApply.args, "-windowed");
  assert.equal(afterSecondApply.syncedSavedArgs, "-windowed");
});

test("SettingsPage wires the launch arguments input to the shared sync helpers", () => {
  const page = readFileSync("src/pages/SettingsPage.tsx", "utf8");
  assert.match(page, /from "\.\/settings-launch-args\.mjs"/);
  assert.match(page, /syncLaunchArgs/);
  assert.match(page, /launchArgsButtonDisabled/);
  assert.match(page, /value=\{args\} onChange=\{\(e\) => setArgs\(e\.target\.value\)\}/);
  assert.match(page, /disabled=\{launchArgsButtonDisabled\(args, s\.launchArgs\)\}/);
});
