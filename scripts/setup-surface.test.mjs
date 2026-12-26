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

test("first-run Steam setup API wrapper and backend commands are wired", () => {
  const api = readFileSync("src/api.ts", "utf8");
  const types = readFileSync("src/types.ts", "utf8");
  const lib = readFileSync("src-tauri/src/lib.rs", "utf8");
  assert.ok(!api.includes("suggest" + "SteamSetup"), "api.ts must drop the unused suggestSteamSetup preview wrapper");
  assert.ok(!api.includes('"suggest_' + 'steam_setup"'), "api.ts must not invoke suggest_steam_setup");
  assert.ok(api.includes("setup" + "SteamProfile"), "api.ts must expose setupSteamProfile");
  assert.ok(api.includes('"setup_' + 'steam_profile"'), "api.ts must invoke setup_steam_profile");
  assert.ok(types.includes("Steam" + "SetupSuggestion"), "types.ts must keep SteamSetupSuggestion");
  assert.ok(lib.includes("Steam" + "SetupSuggestion"), "lib.rs must use SteamSetupSuggestion");
  assert.ok(lib.includes("suggest_" + "steam_setup"), "backend must keep the suggest_steam_setup command");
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

const SETUP_SCREEN_KEYS = [
  "setup.found.title",
  "setup.gameName",
  "setup.continue",
  "setup.browse",
  "setup.noneFound",
  "setup.manualFolder",
  "setup.pathInvalid",
  "setup.selectError",
  "setup.steam.error",
];

const REMOVED_SETUP_KEYS = [
  "setup.title",
  "setup.intro.before",
  "setup.intro.after",
  "setup.detected.title",
  "setup.steam.title",
  "setup.steam.preview",
  "setup.steam.exe",
  "setup.steam.prefix",
  "setup.steam.runner",
  "setup.steam.start",
  "setup.steam.back",
];

function readLocale(lang) {
  return JSON.parse(readFileSync(`src/locales/${lang}.json`, "utf8"));
}

test("SetupScreen shows a simplified game confirmation screen", () => {
  const screen = readFileSync("src/pages/SetupScreen.tsx", "utf8");
  assert.ok(!screen.includes("suggest" + "SteamSetup"), "SetupScreen must not request a technical Steam suggestion preview");
  assert.ok(screen.includes("api.set" + "upSteamProfile"), "Continue must save the Steam launch profile");
  assert.ok(screen.includes("api.set" + "GamePath"), "non-Steam selection must call set_game_path");
  assert.ok(screen.includes("looksLikeSteam"), "manual Steam library folders must use Steam setup");
  assert.ok(!screen.includes("errorText"), "first-run errors must use plain localized copy, not raw backend text");
  assert.ok(screen.includes("setError"), "SetupScreen must keep setup errors in local state");
  assert.ok(screen.includes('role="alert"'), "SetupScreen must render errors inline");
  assert.ok(!/catch\s*\([^)]*\)\s*\{[^}]*setState/s.test(screen), "setup errors must not replace state or close setup");
  assert.ok(screen.includes("aria-pressed"), "detected install rows must show a clear selection state");
  assert.ok(/disabled=\{\s*!selected\s*\}/.test(screen), "Continue must be disabled until a selection exists");
  assert.ok(screen.includes("platformLabel"), "detected install cards must show the platform label");
  assert.ok(screen.includes("folderName") && screen.includes("setup.manualFolder"), "manual selections must show the folder name and selected-folder label");
  assert.ok(!screen.includes('"unknown"'), "manual selections must not show an Unknown platform before validation");
  assert.ok(screen.includes('setError(t("setup.selectError"))'), "non-Steam selection failures must use setup.selectError");
  assert.ok(!/catch\s*\{[^}]*setup\.pathInvalid/s.test(screen), "setup.pathInvalid must stay limited to the persisted invalid game path");
  assert.ok(!screen.includes("suggestion."), "SetupScreen must not render executable/prefix/runner suggestions");
  assert.ok(!screen.includes("setup.intro") && !screen.includes("Paks"), "SetupScreen must not show the VFS/backup intro");
  assert.ok(!screen.includes("ArrowLeft") && !screen.includes("setup.steam.back"), "SetupScreen must not have a back/preview flow");
  assert.ok(!screen.includes("font-mono"), "SetupScreen must not render raw technical paths");
  for (const key of SETUP_SCREEN_KEYS) {
    assert.ok(screen.includes(`"${key}"`), `SetupScreen must use ${key}`);
  }
  assert.ok(!/setup\.pathInvalid["']\s*,/.test(screen), "setup.pathInvalid must not pass a path placeholder");
});

const SETUP_LANGUAGE_KEYS = {
  "setup.language.title": {
    en: "Choose language",
    ru: "Выберите язык",
  },
  "setup.language.hint": {
    en: "You can change the language later in Settings.",
    ru: "Язык можно изменить позже в настройках.",
  },
};

const SETUP_COPY = {
  "setup.found.title": { en: "Game found", ru: "Найдена игра" },
  "setup.gameName": { en: "S.T.A.L.K.E.R. 2: Heart of Chornobyl", ru: "S.T.A.L.K.E.R. 2: Heart of Chornobyl" },
  "setup.continue": { en: "Continue", ru: "Продолжить" },
  "setup.browse": { en: "Choose another folder…", ru: "Выбрать другую папку…" },
  "setup.noneFound": { en: "No game found. Choose the game folder manually.", ru: "Игра не найдена. Выберите папку вручную." },
  "setup.manualFolder": { en: "Selected folder", ru: "Выбранная папка" },
  "setup.pathInvalid": { en: "No Stalker 2 found in that folder.", ru: "В этой папке нет Stalker 2." },
  "setup.selectError": {
    en: "Could not use that folder. Make sure it contains Stalker 2.",
    ru: "Не удалось использовать эту папку. Убедитесь, что в ней есть Stalker 2.",
  },
  "setup.steam.error": {
    en: "Could not prepare the Steam launch. Check Steam and Proton or choose another folder.",
    ru: "Не удалось подготовить запуск через Steam. Проверьте Steam и Proton или выберите другую папку.",
  },
};

test("SetupScreen asks for interface language before the game screen when language is auto", () => {
  const screen = readFileSync("src/pages/SetupScreen.tsx", "utf8");
  assert.match(
    screen,
    /state\.settings\.language\s*===\s*"auto"/,
    "SetupScreen must detect the auto language setting",
  );
  assert.ok(screen.includes("LANGUAGES"), "SetupScreen must render choices from LANGUAGES");
  assert.ok(screen.includes("api." + "saveSettings"), "language choice must persist through api.saveSettings");
  assert.ok(
    /saveSettings\(\s*\{\s*\.\.\.state\.settings,\s*language\b/.test(screen),
    "language choice must save the current settings with the chosen language",
  );
  assert.ok(
    screen.includes("setup.language.title") && screen.includes("setup.language.hint"),
    "SetupScreen must use the setup.language title and hint keys",
  );
  assert.ok(
    !screen.includes('"English"') && !screen.includes('"Русский"'),
    "language buttons must use native labels from LANGUAGES",
  );
  const languageStep = screen.indexOf("setup.language.title");
  const detection = screen.indexOf("setup.found.title");
  assert.ok(
    languageStep >= 0 && detection >= 0 && languageStep < detection,
    "language step must render before the game screen",
  );
});

test("setup language locales contain the pinned English and Russian prompt strings", () => {
  for (const lang of ["en", "ru"]) {
    const dict = readLocale(lang);
    for (const [key, expected] of Object.entries(SETUP_LANGUAGE_KEYS)) {
      assert.equal(dict[key], expected[lang], `${lang}.json ${key} must match the pinned value`);
    }
  }
});

test("setup locales carry the simplified first-run copy and drop removed preview keys", () => {
  for (const lang of ["en", "ru"]) {
    const dict = readLocale(lang);
    for (const [key, expected] of Object.entries(SETUP_COPY)) {
      assert.equal(dict[key], expected[lang], `${lang}.json ${key} must match the pinned value`);
    }
    for (const key of REMOVED_SETUP_KEYS) {
      assert.ok(!(key in dict), `${lang}.json must drop removed key ${key}`);
    }
    assert.ok(!/\{\w+\}/.test(dict["setup.pathInvalid"]), `${lang}.json setup.pathInvalid must not keep placeholders`);
  }
});

test("devMock setup fixtures start with auto language and save_settings updates it", () => {
  const mock = readFileSync("src/devMock.ts", "utf8");
  assert.ok(mock.includes('"save_' + 'settings"'), "devMock must handle save_settings");
  assert.match(
    mock,
    /const mockLanguage\s*=[^;]*setupFixture[^;]*"auto"[^;]*"en"/,
    "setup fixtures must start with language auto while the default main shell stays English",
  );
  assert.match(
    mock,
    /language:\s*mockLanguage,\s*\.\.\.settingsOverride/,
    "saved settings must override the fixture language",
  );
  const saveStart = mock.indexOf('case "save_' + 'settings":');
  assert.ok(saveStart >= 0, "devMock must handle save_settings");
  const saveEnd = mock.indexOf("case ", saveStart + 1);
  const saveBody = mock.slice(saveStart, saveEnd > saveStart ? saveEnd : undefined);
  assert.ok(saveBody.includes("a.settings"), "save_settings must read submitted settings");
  assert.ok(saveBody.includes("settingsOverride"), "save_settings must persist settings overrides");
  assert.ok(saveBody.includes("return state()"), "save_settings must return the updated state");
});

test("devMock provides setup fixtures, handlers and a valid default main-shell state", () => {
  const mock = readFileSync("src/devMock.ts", "utf8");
  for (const handler of [
    '"detect_' + 'games"',
    '"setup_' + 'steam_profile"',
    '"set_' + 'game_path"',
  ]) {
    assert.ok(mock.includes(handler), `devMock missing handler ${handler}`);
  }
  assert.ok(!mock.includes('"suggest_' + 'steam_setup"'), "devMock must drop the unused suggest_steam_setup preview handler");
  assert.ok(mock.includes("setup=") && mock.includes('"steam"') && mock.includes('"fail"'), "devMock must expose setup fixtures");
  assert.match(
    mock,
    /detected:\s*waiting\s*\?\s*\[\{\s*path:\s*mockSteamPath,\s*platform:\s*"steam"\s*\}\]/,
    "setup fixtures must supply a detected Steam install",
  );
  const setupStart = mock.indexOf('case "setup_' + 'steam_profile":');
  assert.ok(setupStart >= 0, "devMock must handle setup_steam_profile");
  const setupEnd = mock.indexOf("case ", setupStart + 1);
  const setupBody = mock.slice(setupStart, setupEnd > setupStart ? setupEnd : undefined);
  assert.match(setupBody, /setupFixture\s*===\s*"fail"/, "setup_steam_profile failure must follow the fail fixture");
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
