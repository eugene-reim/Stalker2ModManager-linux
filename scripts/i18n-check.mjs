#!/usr/bin/env node
// Validates the key-based locale files and reports remaining legacy German keys.
import fs from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const localesDir = path.join(root, "src", "locales");
const locales = ["en", "ru", "de"];
const dicts = Object.fromEntries(
  locales.map((lang) => [lang, JSON.parse(fs.readFileSync(path.join(localesDir, `${lang}.json`), "utf8"))]),
);

const keys = new Set(Object.keys(dicts.en));
let failed = false;
const placeholders = (text) => new Set([...text.matchAll(/\{([a-zA-Z0-9_]+)\}/g)].map((m) => m[1]));

for (const lang of locales.slice(1)) {
  const dict = dicts[lang];
  for (const key of keys) {
    if (!(key in dict)) {
      console.error(`missing key: ${lang}.json -> ${key}`);
      failed = true;
    } else if (!dict[key].trim()) {
      console.error(`empty value: ${lang}.json -> ${key}`);
      failed = true;
    }
  }
  for (const key of Object.keys(dict)) {
    if (!keys.has(key)) {
      console.error(`extra key: ${lang}.json -> ${key}`);
      failed = true;
    }
  }
}

for (const key of keys) {
  const base = placeholders(dicts.en[key] ?? "");
  for (const lang of locales.slice(1)) {
    const value = dicts[lang][key];
    if (value === undefined) continue;
    const other = placeholders(value);
    for (const name of base) if (!other.has(name)) {
      console.error(`placeholder {${name}} missing: ${lang}.json -> ${key}`);
      failed = true;
    }
    for (const name of other) if (!base.has(name)) {
      console.error(`placeholder {${name}} not in en.json -> ${key}`);
      failed = true;
    }
  }
}

const files = [];
function walk(dir) {
  for (const entry of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, entry.name);
    if (entry.isDirectory()) walk(p);
    else if ([".ts", ".tsx"].includes(path.extname(p))) files.push(p);
  }
}
walk(path.join(root, "src"));

const legacy = new Map();
for (const file of files) {
  const text = fs.readFileSync(file, "utf8");
  for (const match of text.matchAll(/\bt\(\s*"([^"]+)"/g)) {
    const key = match[1];
    if (!key.includes(".") || !keys.has(key)) {
      const list = legacy.get(key) ?? [];
      list.push(path.relative(root, file));
      legacy.set(key, list);
    }
  }
}

if (legacy.size) {
  console.log(`legacy German keys still in use: ${legacy.size}`);
  if (process.argv.includes("--verbose")) {
    for (const [key, where] of [...legacy].sort()) console.log(`  ${key}  (${[...new Set(where)].join(", ")})`);
  }
}

if (failed) process.exit(1);
console.log(`i18n ok: ${keys.size} keys, ${locales.length} locales`);
