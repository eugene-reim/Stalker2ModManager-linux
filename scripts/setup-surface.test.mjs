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

test("first-run Steam setup API wrappers and commands are wired", () => {
  const api = readFileSync("src/api.ts", "utf8");
  const types = readFileSync("src/types.ts", "utf8");
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.ok(api.includes("suggest" + "SteamSetup"), "api.ts must expose suggestSteamSetup");
  assert.ok(api.includes('"suggest_' + 'steam_setup"'), "api.ts must invoke suggest_steam_setup");
  assert.ok(api.includes("setup" + "SteamProfile"), "api.ts must expose setupSteamProfile");
  assert.ok(api.includes('"setup_' + 'steam_profile"'), "api.ts must invoke setup_steam_profile");
  assert.ok(types.includes("Steam" + "SetupSuggestion"), "types.ts must declare SteamSetupSuggestion");
  assert.ok(lib.includes("Steam" + "SetupSuggestion"), "lib.rs must use SteamSetupSuggestion");
  assert.ok(lib.includes("suggest_" + "steam_setup"), "lib.rs must provide and register suggest_steam_setup");
  assert.ok(lib.includes("setup_" + "steam_profile"), "lib.rs must provide and register setup_steam_profile");
});

test("startup never auto-selects the first detected installation", () => {
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  const patterns = [
    "detected" + ".first()",
    "detected" + "[0]",
    "detect_installs()" + ".first()",
    "detect_installs().into_iter()" + ".next()",
  ];
  assert.deepEqual(
    findForbiddenRefs(new Map([["src-tauri/src/lib.rs", lib]]), patterns),
    [],
    "setup must not silently select the first detected install",
  );
});

const STEAM_SETUP_KEYS = [
  "setup.steam.title",
  "setup.steam.exe",
  "setup.steam.prefix",
  "setup.steam.runner",
  "setup.steam.start",
  "setup.steam.back",
  "setup.steam.error",
];

function readLocale(lang) {
  return JSON.parse(readFileSync(`src/locales/${lang}.json`, "utf8"));
}

test("SetupScreen drives confirmable Steam first-run setup with inline errors", () => {
  const screen = readFileSync("src/pages/SetupScreen.tsx", "utf8");
  assert.ok(screen.includes("suggest" + "SteamSetup"), "SetupScreen must request a Steam suggestion");
  assert.ok(screen.includes("setup" + "SteamProfile"), "SetupScreen must confirm the Steam launch profile");
  assert.ok(screen.includes("api.set" + "GamePath"), "non-Steam and manual selection must keep set_game_path");
  assert.ok(screen.includes("errorText"), "SetupScreen must render backend errors locally");
  assert.ok(screen.includes("setError"), "SetupScreen must keep setup errors in local state");
  assert.ok(screen.includes('role="alert"'), "SetupScreen must render errors inline");
  assert.ok(!/catch\s*\([^)]*\)\s*\{[^}]*setState/s.test(screen), "setup errors must not replace state or close setup");
  for (const field of ["exe", "prefix", "runner"]) {
    assert.ok(screen.includes(`suggestion.${field}`), `SetupScreen must show the ${field} suggestion`);
  }
  for (const key of STEAM_SETUP_KEYS) {
    assert.ok(screen.includes(`"${key}"`), `SetupScreen must use ${key}`);
  }
});

test("setup locales name only Steam and Lutris detection and include Steam setup keys", () => {
  for (const lang of ["en", "ru"]) {
    const dict = readLocale(lang);
    const none = dict["setup.noneFound"];
    assert.ok(/steam/i.test(none) && /lutris/i.test(none), `${lang}.json setup.noneFound must name Steam and Lutris`);
    for (const stale of ["Game Pass", "Xbox", "GOG", "Epic"]) {
      assert.ok(!none.includes(stale), `${lang}.json setup.noneFound must not claim ${stale} detection`);
    }
    const intro = `${dict["setup.intro.before"]} ${dict["setup.intro.after"]}`;
    const scoped = lang === "en"
      ? [/steam/i, /overlay/i, /virtual filesystem/i, /untouched/i, /backups/i]
      : [/steam/i, /overlay/i, /виртуальную файловую систему/i, /нетронутыми/i, /резервн/i];
    for (const pattern of scoped) {
      assert.ok(pattern.test(intro), `${lang}.json setup intro must scope VFS to Steam and Overlay and mention backups`);
    }
    for (const key of STEAM_SETUP_KEYS) {
      assert.equal(typeof dict[key], "string", `${lang}.json missing ${key}`);
      assert.ok(dict[key].trim().length > 0, `${lang}.json has empty ${key}`);
    }
  }
});

test("devMock provides setup fixtures, handlers and a valid default main-shell state", () => {
  const mock = readFileSync("src/devMock.ts", "utf8");
  for (const handler of [
    '"detect_' + 'games"',
    '"suggest_' + 'steam_setup"',
    '"setup_' + 'steam_profile"',
    '"set_' + 'game_path"',
  ]) {
    assert.ok(mock.includes(handler), `devMock missing handler ${handler}`);
  }
  assert.ok(mock.includes("setup=") && mock.includes('"steam"') && mock.includes('"fail"'), "devMock must expose setup fixtures");
  assert.ok(mock.includes("gameProfile:"), "devMock default state must include a ready gameProfile");
  assert.ok(!mock.includes('"restore_' + 'vanilla"'), "devMock must not keep the removed restore handler");
});

test("screenshots and locales no longer offer a welcome restore flow", () => {
  const shots = readFileSync("scripts/screenshots.mjs", "utf8");
  assert.ok(!shots.includes("welcome=1"), "welcome screenshot fixture must be removed");
  assert.ok(!shots.includes("09-restore"), "restore screenshot must be removed");
  const en = readLocale("en");
  assert.ok(
    !Object.values(en).some((value) => typeof value === "string" && /restore vanilla/i.test(value)),
    "locales must not offer restore vanilla",
  );
});
