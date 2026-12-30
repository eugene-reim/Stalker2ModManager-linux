import { test } from "node:test";
import assert from "node:assert/strict";
import {
  addToolDraft,
  cleanDraft,
  emptyToolDraft,
  initialDraft,
  isDraftDirty,
  moveToolDraft,
  removeToolDraft,
  saveFailureNotice,
  toolLabel,
  updateGameDraft,
  updateToolDraft,
} from "../src/components/launch-settings-draft.mjs";

function makeState(overrides = {}) {
  return {
    game: { path: "/games/stalker2", exe: "/games/stalker2/Stalker2.exe" },
    settings: {
      launchArgs: "-dx12",
      gameProfile: {
        root: "/games/stalker2",
        exe: "/games/stalker2/Stalker2.exe",
        title: "Zone run",
        workDir: "/games/stalker2/Binaries/Win64",
        hidden: true,
        prefix: "/prefix",
        runner: "/proton",
        lutrisId: null,
      },
    },
    externalTools: [
      { id: "ini", name: "INI editor", path: "/tools/ini.exe", args: "-multi", workDir: "/tools", hidden: false },
      { id: "mcm", name: "MCM", path: "/tools/mcm.exe", args: "", workDir: null, hidden: true },
    ],
    ...overrides,
  };
}

test("initialDraft copies the matching profile, launch arguments and tools", () => {
  const draft = initialDraft(makeState());
  assert.deepEqual(draft, {
    game: {
      name: "Zone run",
      exe: "/games/stalker2/Stalker2.exe",
      workDir: "/games/stalker2/Binaries/Win64",
      args: "-dx12",
      hidden: true,
    },
    tools: [
      { id: "ini", name: "INI editor", path: "/tools/ini.exe", args: "-multi", workDir: "/tools", hidden: false },
      { id: "mcm", name: "MCM", path: "/tools/mcm.exe", args: "", workDir: null, hidden: true },
    ],
  });
});

test("initialDraft ignores a profile for another game and shows the game executable default", () => {
  const state = makeState({
    settings: {
      launchArgs: "",
      gameProfile: {
        root: "/games/other",
        exe: "/games/other/Stalker2.exe",
        title: "Other",
        workDir: null,
        hidden: true,
        prefix: "/prefix",
        runner: "/proton",
        lutrisId: null,
      },
    },
    game: { path: "/games/stalker2", exe: null },
    externalTools: [],
  });
  const draft = initialDraft(state);
  assert.deepEqual(draft.game, {
    name: "",
    exe: "Stalker2.exe",
    workDir: null,
    args: "",
    hidden: false,
  });
  assert.deepEqual(draft.tools, []);
});

test("dirty tracking normalizes empty work directories and detects field or order changes", () => {
  const draft = initialDraft(makeState());
  const saved = initialDraft(makeState());
  assert.equal(isDraftDirty(draft, saved), false);

  const savedWithNullWorkDir = {
    ...saved,
    game: { ...saved.game, workDir: null },
    tools: saved.tools.map((tool, index) => (index === 1 ? { ...tool, workDir: null } : tool)),
  };
  const emptyWorkDir = {
    ...draft,
    game: { ...draft.game, workDir: "" },
    tools: draft.tools.map((tool, index) => (index === 1 ? { ...tool, workDir: "" } : tool)),
  };
  assert.equal(isDraftDirty(emptyWorkDir, savedWithNullWorkDir), false, "null and empty work folders compare equal");

  assert.equal(isDraftDirty(updateGameDraft(draft, { name: "Renamed" }), saved), true);
  assert.equal(isDraftDirty(updateGameDraft(draft, { hidden: false }), saved), true);
  assert.equal(isDraftDirty(updateToolDraft(draft, "ini", { args: "-other" }), saved), true);
  assert.equal(
    isDraftDirty({ ...draft, tools: [draft.tools[1], draft.tools[0]] }, saved),
    true,
    "tool order is part of the saved draft",
  );
  assert.equal(isDraftDirty({ ...draft, tools: draft.tools.slice(0, 1) }, saved), true);
});

test("tool helpers keep the game fixed and reorder only among tools", () => {
  const draft = initialDraft(makeState());
  const added = addToolDraft(draft, emptyToolDraft("new"));
  assert.equal(added.tools.length, 3);
  assert.equal(added.tools[2].id, "new");
  assert.equal(added.game.name, draft.game.name, "adding a tool never touches the game row");

  const movedUp = moveToolDraft(added, "new", -1);
  assert.deepEqual(
    movedUp.tools.map((tool) => tool.id),
    ["ini", "new", "mcm"],
  );
  assert.equal(moveToolDraft(movedUp, "ini", -1), movedUp, "first tool cannot move above itself");
  assert.equal(moveToolDraft(movedUp, "mcm", 1), movedUp, "last tool cannot move below itself");

  const removed = removeToolDraft(movedUp, "new");
  assert.deepEqual(
    removed.tools.map((tool) => tool.id),
    ["ini", "mcm"],
  );
  assert.equal(removed.game.name, draft.game.name);
});

test("cleanDraft trims values and converts empty work folders to null", () => {
  const draft = {
    game: { name: "  Zone run  ", exe: " /games/stalker2/Stalker2.exe ", workDir: "  ", args: " -dx12 ", hidden: false },
    tools: [
      { id: " new ", name: " Tool ", path: " /tools/tool.exe ", args: " -a ", workDir: " /tools ", hidden: true },
    ],
  };
  assert.deepEqual(cleanDraft(draft), {
    game: {
      name: "Zone run",
      exe: "/games/stalker2/Stalker2.exe",
      workDir: null,
      args: "-dx12",
      hidden: false,
    },
    tools: [
      { id: "new", name: "Tool", path: "/tools/tool.exe", args: "-a", workDir: "/tools", hidden: true },
    ],
  });
});

test("save failures show the profile action only when no matching profile exists", () => {
  const toolMessage = "Only .exe, .bat, .cmd and .sh files are supported.";
  assert.deepEqual(saveFailureNotice(makeState(), toolMessage), {
    message: toolMessage,
    showProfileAction: false,
  });

  const missingMessage = "Set up a Proton profile in Launch settings.";
  assert.deepEqual(
    saveFailureNotice(
      makeState({ settings: { launchArgs: "", gameProfile: null } }),
      missingMessage,
    ),
    { message: missingMessage, showProfileAction: true },
  );

  const mismatched = makeState({
    settings: {
      launchArgs: "",
      gameProfile: {
        root: "/games/other",
        exe: "/games/other/Stalker2.exe",
        title: null,
        workDir: null,
        hidden: false,
        prefix: "/prefix",
        runner: "/proton",
        lutrisId: null,
      },
    },
  });
  assert.equal(saveFailureNotice(mismatched, missingMessage).showProfileAction, true);
});

test("toolLabel falls back to the executable file name", () => {
  assert.equal(toolLabel({ name: " INI editor ", path: "/tools/ini.exe" }), "INI editor");
  assert.equal(toolLabel({ name: "", path: "/tools/My Tool.exe" }), "My Tool");
  assert.equal(toolLabel({ name: "", path: "C:\\Tools\\helper.bat" }), "helper");
  assert.equal(toolLabel({ name: "", path: "" }), "");
});
