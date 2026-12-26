import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const locales = Object.fromEntries(
  ["en", "ru"].map((lang) => [lang, JSON.parse(read(`src/locales/${lang}.json`))]),
);

test("launch method types and settings UI only offer auto and proton", () => {
  const types = read("src/types.ts");
  assert.match(types, /export type LaunchMethod = "auto" \| "proton";/);
  const page = read("src/pages/SettingsPage.tsx");
  assert.equal(page.includes('value: "steam"'), false, "Steam launch option must be removed");
  assert.equal(page.includes("settings.launch.steam"), false, "Steam launch label must be removed");
  assert.equal(page.includes("useSteam"), false, "Steam launch dispatch branch must be removed");
  assert.equal(read("src/devMock.ts").includes('launchMethod !== "steam"'), false);
});

test("launch locales do not expose or describe Steam-client dispatch", () => {
  for (const [lang, dict] of Object.entries(locales)) {
    assert.equal("settings.launch.steam" in dict, false, `${lang} still has settings.launch.steam`);
    for (const [key, value] of Object.entries(dict)) {
      if (!key.startsWith("settings.launch.") || typeof value !== "string") continue;
      assert.doesNotMatch(
        value,
        /(?:via|through|через)\s+Steam\b|uses Steam\b|launches? Steam\b|outside Steam\b|вне Steam\b/i,
        `${lang} ${key} still implies Steam-client launch: ${value}`,
      );
    }
  }
});
