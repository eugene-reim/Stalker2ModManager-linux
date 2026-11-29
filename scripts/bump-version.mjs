#!/usr/bin/env node
// Bumps the app version in every file that carries it.
//   node scripts/bump-version.mjs 0.3.0
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
  console.error("usage: node scripts/bump-version.mjs <major.minor.patch>");
  process.exit(1);
}

const read = (path) => readFileSync(join(root, path), "utf8");
const write = (path, text) => writeFileSync(join(root, path), text);
const replaceOnce = (path, pattern, replacement) => {
  const text = read(path);
  const next = text.replace(pattern, replacement);
  if (next === text) throw new Error(`cannot update ${path}: pattern not found`);
  write(path, next);
};

const packageJson = JSON.parse(read("package.json"));
packageJson.version = version;
write("package.json", `${JSON.stringify(packageJson, null, 2)}\n`);

const packageLock = JSON.parse(read("package-lock.json"));
packageLock.version = version;
if (packageLock.packages?.[""]) packageLock.packages[""].version = version;
write("package-lock.json", `${JSON.stringify(packageLock, null, 2)}\n`);

replaceOnce("src-tauri/Cargo.toml", /^version\s*=\s*"[^"]+"/m, `version = "${version}"`);
replaceOnce("src-tauri/tauri.conf.json", /"version":\s*"[^"]+"/, `"version": "${version}"`);
replaceOnce(
  "src-tauri/Cargo.lock",
  /(\[\[package\]\]\nname = "stalker2mm"\nversion = ")[^"]+(")/,
  `$1${version}$2`,
);

console.log(`bumped to ${version}; run npm run check:version to verify`);
