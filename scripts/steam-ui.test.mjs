import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const api = readFileSync("src/api.ts", "utf8");
const types = readFileSync("src/types.ts", "utf8");
const setup = readFileSync("src/pages/SetupScreen.tsx", "utf8");
const settings = readFileSync("src/pages/SettingsPage.tsx", "utf8");
const shell = readFileSync("src/components/Shell.tsx", "utf8");
const panel = readFileSync("src/components/SteamPanel.tsx", "utf8");
const dialogs = readFileSync("src/components/SteamDialogs.tsx", "utf8");
const mock = readFileSync("src/devMock.ts", "utf8");
const en = JSON.parse(readFileSync("src/locales/en.json", "utf8"));
const ru = JSON.parse(readFileSync("src/locales/ru.json", "utf8"));
const behaviorText = readFileSync("docs/BEHAVIOR.md", "utf8").replace(/\s+/g, " ");
const steamDecisionText = readFileSync(
  "docs/decisions/decision-27 - Optional Steam client automation for DLC entitlements.md",
  "utf8",
).replace(/\s+/g, " ");

const RU_COPY = {
  "common.action.cancel": "Отмена",
  "settings.section.steam": "Steam",
  "steam.action.continueOnline": "Продолжить в обычном режиме",
  "steam.action.restartOffline": "Перезапустить в офлайн-режиме",
  "steam.downloads.description":
    "Если перезапустить Steam в офлайн-режиме, загрузки и обновления других игр остановятся.",
  "steam.downloads.note": "После игры Steam снова откроется в обычном режиме, и загрузки продолжатся.",
  "steam.downloads.row.downloading": "Обновление, {percent}%, {downloaded} из {total}",
  "steam.downloads.row.queued": "В очереди, {total}",
  "steam.downloads.state.downloading": "Загрузка",
  "steam.downloads.state.queued": "В очереди",
  "steam.downloads.title": "Steam сейчас загружает игры",
  "steam.downloads.warning":
    "Сейчас Steam скачивает или обновляет другие игры. Если закрыть Steam, эти загрузки остановятся.",
  "steam.instructions.text":
    "В Steam откройте «Библиотека», нажмите правой кнопкой мыши на игру и выберите «Свойства» → «Обновления». Там включите «Wait until I launch the game». Для всех игр сразу: «Настройки» → «Загрузки» → «Only update at game launch». S2MM не меняет настройки Steam.",
  "steam.instructions.title": "Чтобы Steam не обновлял игру",
  "steam.missing.body":
    "Игра установлена из Steam, но сам Steam на этом компьютере не найден. Пока Steam не установлен, дополнения будут недоступны. Автозапуск Steam отключён.",
  "steam.missing.footer":
    "Игру можно запустить и без дополнений. Если установите Steam и войдёте в аккаунт, вернитесь на этот экран.",
  "steam.missing.title": "Steam не найден",
  "steam.missing.toggleDisabled": "Недоступно: Steam не найден.",
  "steam.online.bodyKeep":
    "Если оставить всё как есть, дополнения тоже будут работать, но Steam может начать обновлять игру.",
  "steam.online.bodyRestart":
    "S2MM закроет Steam и откроет его снова в офлайн-режиме. Игра запустится как обычно.",
  "steam.online.description":
    "Можно перезапустить Steam в офлайн-режиме, чтобы дополнения остались доступны, а Steam не обновлял игру сам.",
  "steam.online.note":
    "После игры Steam снова откроется в обычном режиме, если до запуска он уже был открыт.",
  "steam.online.title": "Steam открыт в обычном режиме",
  "steam.toggle.autoOffline.desc":
    "Перед запуском игры S2MM откроет Steam в офлайн-режиме. Если Steam уже открыт, S2MM предложит его перезапустить.",
  "steam.toggle.autoOffline.label": "Запускать Steam в офлайн-режиме",
  "steam.toggle.minimized.desc":
    "Окно Steam не будет мешать. Работает, когда Steam запущен через S2MM.",
  "steam.toggle.minimized.label": "Запускать Steam свёрнутым",
  "steam.warning.bodySettings":
    "Для дополнений нужен запущенный Steam. Лучше включить в Steam офлайн-режим: дополнения останутся доступны, а Steam не начнёт обновлять игру сам.",
  "steam.warning.bodySetup":
    "Дополнения работают, только пока Steam запущен. Лучше включить в Steam офлайн-режим: дополнения останутся доступны, а Steam не начнёт обновлять игру сам.",
  "steam.warning.title": "Для дополнений нужен Steam",
};

test("API bindings expose the Steam launch check and choice argument", () => {
  assert.ok(api.includes("SteamLaunchCheck"), "api.ts must type the launch check");
  assert.match(api, /steamLaunchCheck:\s*\(\)\s*=>\s*invoke<SteamLaunchCheck>\("steam_launch_check"\)/);
  assert.match(api, /runGame:\s*\([^)]*steamChoice[^)]*\)\s*=>\s*invoke<AppState>\("run_game",\s*\{\s*steamChoice:/);
  for (const token of ["SteamLaunchChoice", "SteamDownload", "SteamDownloadState", "SteamLaunchCheck"]) {
    assert.ok(types.includes(token), `types.ts must declare ${token}`);
  }
});

test("Steam locales carry the approved Russian copy and matching English keys", () => {
  for (const [key, expected] of Object.entries(RU_COPY)) {
    assert.equal(ru[key], expected, `ru.json ${key} must match the approved copy`);
  }
  const geometricDashes = /[\u2013\u2014]/;
  const forbiddenTechnicalCopy = /VFS|Proton|-silent|loginusers|Offline Mode/;
  for (const [lang, dict] of Object.entries({ en, ru })) {
    for (const key of Object.keys(RU_COPY)) {
      const value = dict[key];
      assert.equal(typeof value, "string", `${lang}.json ${key} must exist`);
      assert.ok(value.trim().length > 0, `${lang}.json ${key} must not be empty`);
      assert.doesNotMatch(value, geometricDashes, `${lang}.json ${key} must not use em or en dashes`);
      assert.doesNotMatch(value, forbiddenTechnicalCopy, `${lang}.json ${key} must keep player-friendly wording`);
    }
  }
  for (const label of ["Wait until I launch the game", "Only update at game launch"]) {
    assert.ok(en["steam.instructions.text"].includes(label), `en instructions must keep Steam label ${label}`);
    assert.ok(ru["steam.instructions.text"].includes(label), `ru instructions must keep Steam label ${label}`);
  }
});

test("English Steam copy uses add-ons for DLC and never calls them mods", () => {
  const addonKeys = Object.keys(RU_COPY).filter((key) => RU_COPY[key].includes("дополнени"));
  assert.ok(addonKeys.length > 0, "approved Russian copy must mention add-ons");
  for (const key of addonKeys) {
    assert.match(en[key], /\badd-ons?\b/i, `en.json ${key} must refer to add-ons`);
  }
  for (const key of Object.keys(RU_COPY)) {
    assert.doesNotMatch(en[key], /\bmods?\b/i, `en.json ${key} must not call DLC mods`);
  }
});

test("Steam docs keep add-on terminology and current settings order", () => {
  assert.doesNotMatch(behaviorText, /without mods/i);
  assert.match(behaviorText, /without add-ons/i);
  assert.doesNotMatch(steamDecisionText, /\bmods\b/i);
  assert.match(steamDecisionText, /without add-ons/i);
  assert.match(steamDecisionText, /add-ons need native Steam running/);
  assert.match(
    behaviorText,
    /shows a warning listing active or queued Steam downloads only when such downloads exist/,
  );
  assert.match(
    behaviorText,
    /Settings -> MangoHud \(follows Launch, or Settings -> Steam when that section is shown\)/,
  );
  assert.match(behaviorText, /Settings -> Steam follows Launch and is visible only when/);
  assert.match(
    behaviorText,
    /Post-game restore is attempted only after the game process is confirmed stopped and the VFS run finishes under the staging operation lock/,
  );
  assert.match(behaviorText, /Steam is left as it is \(not restored\)/);
  assert.match(behaviorText, /the localized message says Steam was not restored without hiding the original error/);
  assert.match(
    steamDecisionText,
    /Restore is attempted only after the game process is confirmed stopped and the VFS run finishes under the staging operation lock/,
  );
  assert.match(steamDecisionText, /Steam is left as-is/);
  assert.match(
    steamDecisionText,
    /Where an error is reported, the localized message says "Steam was not restored" and preserves the original cause/,
  );
  assert.match(
    steamDecisionText,
    /GUI watchers whose watched run was already replaced stay silent, while the CLI reports the error/,
  );
  assert.match(steamDecisionText, /S2MM never closes a Steam client it did not start or modify/);
});

test("Setup and Settings render the shared Steam panel only for Steam games", () => {
  assert.match(panel, /client === "notFound"/);
  for (const token of [
    "steam.warning.title",
    "steam.warning.bodySetup",
    "steam.warning.bodySettings",
    "steam.toggle.autoOffline.label",
    "steam.toggle.autoOffline.desc",
    "steam.toggle.minimized.label",
    "steam.toggle.minimized.desc",
    "steam.missing.title",
    "steam.missing.body",
    "steam.missing.toggleDisabled",
    "steam.missing.footer",
    "steam.instructions.title",
    "steam.instructions.text",
  ]) {
    assert.ok(panel.includes(token), `SteamPanel.tsx must use ${token}`);
  }
  assert.ok(panel.includes("disabled={missing}"), "toggles must disable when Steam is missing");
  assert.ok(panel.includes('field: "steamAutoStartOffline"') && panel.includes('field: "steamStartMinimized"'));
  assert.ok(panel.includes("variant"), "SteamPanel must vary the warning body by screen");

  assert.match(setup, /selectedPlatform === "steam"/);
  assert.match(setup, /\{selectedPlatform === "steam" && \([\s\S]*<SteamPanel/);
  assert.ok(setup.includes('variant="setup"'));
  assert.ok(setup.includes("client={state.steamClient}"));
  assert.ok(setup.includes("onToggle="));

  assert.ok(settings.includes("settings.section.steam"));
  assert.match(settings, /game\?\.platform === "steam"/);
  assert.match(settings, /game\?\.platform === "steam"[\s\S]*<SteamPanel[\s\S]*variant="settings"/);
  assert.ok(settings.includes("client={state.steamClient}"));
  assert.ok(settings.includes("onToggle="));
  const launchIndex = settings.indexOf('t("settings.section.launch")');
  const steamIndex = settings.indexOf('t("settings.section.steam")');
  const mangohudIndex = settings.indexOf('t("settings.section.mangohud")');
  assert.ok(launchIndex >= 0 && launchIndex < steamIndex && steamIndex < mangohudIndex, "Steam section must follow Launch and precede MangoHud");
});

test("SetupScreen serializes settings saves and waits before Continue", () => {
  assert.ok(setup.includes('from "./settings-save-queue.mjs"'), "SetupScreen must use the shared settings save queue");
  assert.ok(setup.includes("createSettingsSaveQueue"), "SetupScreen must create a serialized settings save queue");
  assert.ok(setup.includes("queue.setLatest(state.settings)"), "external state updates must sync into the queue");
  assert.ok(setup.includes("pendingSettings"), "SetupScreen must track pending settings saves");
  assert.match(setup, /await pendingSettings\.current/, "Continue must wait for pending settings saves");
  assert.match(
    setup,
    /const saved = await pendingSettings\.current;\s*if \(!saved\) \{\s*setError\(t\("common\.state\.error"\)\);\s*return;\s*\}\s*if \(selectedPlatform === "steam"\)/,
    "Continue must abort when the pending settings save failed",
  );
  assert.match(setup, /queue\.save\(/, "settings changes must go through the serialized queue");
  assert.equal(
    (setup.match(/api\.saveSettings/g) ?? []).length,
    1,
    "only the settings queue may call api.saveSettings directly in SetupScreen",
  );
  assert.ok(
    !setup.includes("{ ...state.settings,"),
    "SetupScreen must not save stale render-time full settings snapshots",
  );
  assert.match(setup, /saveSettings\(\s*\{\s*language\b/, "language choice must use the serialized queue helper");
  const pendingIndex = setup.indexOf("await pendingSettings.current");
  assert.ok(pendingIndex >= 0, "Continue must wait for pending settings saves");
  assert.ok(
    pendingIndex < setup.indexOf("api.setupSteamProfile"),
    "Continue must wait for settings saves before setup_steam_profile",
  );
  assert.ok(
    pendingIndex < setup.indexOf("api.setGamePath"),
    "Continue must wait for settings saves before set_game_path",
  );
});

test("Shell runs the Steam preflight, prompts, and passes the chosen mode to run_game", () => {
  for (const token of [
    "confirmConflicts",
    "api.steamLaunchCheck",
    "api.runGame",
    "steamLaunchStep",
    "SteamOnlineDialog",
    "SteamDownloadsDialog",
  ]) {
    assert.ok(shell.includes(token), `Shell.tsx must preserve/use ${token}`);
  }
  assert.match(shell, /api\.runGame\(steamChoice\)/);
  assert.match(shell, /askOnline|steamDialog/, "Shell must render the online Steam dialog flow");
  assert.match(shell, /askDownloads|downloads/, "Shell must render the downloads warning flow");
});

test("Steam dialogs use shared primitives and localized row formatting", () => {
  assert.equal((dialogs.match(/<Modal\b/g) ?? []).length, 2, "both Steam dialogs must use the shared Modal");
  for (const key of [
    "steam.online.title",
    "steam.online.description",
    "steam.online.bodyRestart",
    "steam.online.bodyKeep",
    "steam.online.note",
    "steam.downloads.title",
    "steam.downloads.description",
    "steam.downloads.warning",
    "steam.downloads.note",
  ]) {
    assert.ok(dialogs.includes(key), `SteamDialogs.tsx must use ${key}`);
  }
  for (const token of [
    "steam.action.continueOnline",
    "steam.action.restartOffline",
    "common.action.cancel",
    "steamDownloadPercent",
    "steam.downloads.row.downloading",
    "steam.downloads.row.queued",
    "steam.downloads.state.downloading",
    "steam.downloads.state.queued",
    "formatBytes",
    "Progress",
    "download.name",
  ]) {
    assert.ok(dialogs.includes(token), `SteamDialogs.tsx must include ${token}`);
  }
});

test("devMock exposes Steam client and download fixtures and handles steam_launch_check", () => {
  assert.ok(mock.includes('"steam_launch_check"'), "devMock must handle steam_launch_check");
  assert.match(mock, /params\.get\("steamClient"\)/);
  assert.match(mock, /params\.has\("steamDownloads"\)/);
  assert.match(mock, /steamClient:\s*mockSteamClient/);
  assert.match(mock, /state:\s*"downloading"/);
  assert.match(mock, /state:\s*"queued"/);
});
