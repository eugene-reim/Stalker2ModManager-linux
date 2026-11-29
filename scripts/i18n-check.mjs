#!/usr/bin/env node
// Validates the key-based locale files, rejects unknown t()/tp() keys and
// reports keys that are no longer referenced anywhere in src/.
import fs from "node:fs";
import path from "node:path";

const root = path.resolve(import.meta.dirname, "..");
const localesDir = path.join(root, "src", "locales");
const locales = ["en", "ru", "de"];
const dicts = Object.fromEntries(locales.map((lang) => [lang, JSON.parse(fs.readFileSync(path.join(localesDir, `${lang}.json`), "utf8"))]));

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
    for (const name of base)
      if (!other.has(name)) {
        console.error(`placeholder {${name}} missing: ${lang}.json -> ${key}`);
        failed = true;
      }
    for (const name of other)
      if (!base.has(name)) {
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

const pluralForms = ["one", "few", "many", "other"];
const used = new Set();
let legacy = 0;

for (const file of files) {
  const text = fs.readFileSync(file, "utf8");
  const rel = path.relative(root, file);

  for (const match of text.matchAll(/\b(t|tp)\(\s*"([^"]+)"/g)) {
    const [, fn, key] = match;
    if (fn === "t") {
      if (keys.has(key)) used.add(key);
      else {
        if (!key.includes(".")) legacy += 1;
        console.error(`unknown key: ${rel} -> t("${key}")`);
        failed = true;
      }
      continue;
    }
    if (keys.has(key)) {
      used.add(key);
      continue;
    }
    if (keys.has(`${key}.other`)) {
      for (const form of pluralForms) if (keys.has(`${key}.${form}`)) used.add(`${key}.${form}`);
      continue;
    }
    console.error(`unknown plural key: ${rel} -> tp("${key}")`);
    failed = true;
  }

  // Helper maps and other literals reference keys directly. Counting every
  // known key literal keeps CREDITS, option lists, filters and label maps
  // covered without a second parser.
  for (const match of text.matchAll(/"([^"\n]+)"/g)) {
    if (keys.has(match[1])) used.add(match[1]);
  }
}

const unused = [...keys].filter((key) => !used.has(key)).sort();
if (unused.length) {
  console.error(`unused keys: ${unused.length}`);
  for (const key of unused) console.error(`  ${key}`);
  failed = true;
}

console.log(`legacy German keys still in use: ${legacy}`);
if (failed) process.exit(1);
console.log(`i18n ok: ${keys.size} keys, ${locales.length} locales, ${unused.length} unused`);
