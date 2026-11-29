#!/usr/bin/env node
// Verifies that every file carrying the app version agrees. Runs in CI and locally.
import { readFileSync } from "node:fs";
import { join, resolve } from "node:path";

const root = resolve(import.meta.dirname, "..");
const read = (path) => readFileSync(join(root, path), "utf8");
const die = (message) => {
  console.error(`version check failed: ${message}`);
  process.exit(1);
};

const packageJson = JSON.parse(read("package.json"));
const packageLock = JSON.parse(read("package-lock.json"));
const tauriConf = JSON.parse(read("src-tauri/tauri.conf.json"));

const cargoToml = /^version\s*=\s*"([^"]+)"/m.exec(read("src-tauri/Cargo.toml"));
const cargoLock = /\[\[package\]\]\nname = "stalker2mm"\nversion = "([^"]+)"/.exec(read("src-tauri/Cargo.lock"));

if (!cargoToml) die("cannot read version from src-tauri/Cargo.toml");
if (!cargoLock) die("cannot find the stalker2mm package in src-tauri/Cargo.lock");

const versions = {
  "package.json": packageJson.version,
  "package-lock.json": packageLock.version,
  "package-lock.json packages[\"\"].version": packageLock.packages?.[""]?.version,
  "src-tauri/Cargo.toml": cargoToml[1],
  "src-tauri/Cargo.lock": cargoLock[1],
  "src-tauri/tauri.conf.json": tauriConf.version,
};

const reference = versions["package.json"];
for (const [file, version] of Object.entries(versions)) {
  if (version !== reference) die(`${file} is ${version ?? "missing"}, package.json is ${reference}`);
}

const ref = process.env.GITHUB_REF ?? "";
const tag = ref.startsWith("refs/tags/v") ? ref.slice("refs/tags/v".length) : null;
if (tag && tag !== reference) die(`tag v${tag} does not match the app version ${reference}`);

console.log(`version ${reference} is consistent across ${Object.keys(versions).length} files`);
