import { test } from "node:test";
import assert from "node:assert/strict";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";

// Contract guard for the Linux-only backend (TASK-23, decision-6). A platform
// selector that can never be false only hides code from the compiler and from
// the deterministic groma scanner; cfg(test) and cfg(feature) stay allowed.

const read = (path) => readFileSync(path, "utf8");

const rustFiles = (dir) =>
  readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const path = join(dir, entry.name);
    return entry.isDirectory() ? rustFiles(path) : entry.name.endsWith(".rs") ? [path] : [];
  });

const PLATFORM = /\b(?:windows|unix|macos|target_os|target_family)\b/;

// Finds every cfg/cfg!/cfg_attr attribute in a source text and returns the ones
// that select a platform while not being test-gated. Balanced parentheses keep
// multi-line attributes and nested all(...)/any(...) predicates in one match.
export function findPlatformCfgs(text) {
  const hits = [];
  const attribute = /\bcfg(_attr)?\s*!?\s*\(/g;
  for (let match = attribute.exec(text); match; match = attribute.exec(text)) {
    let depth = 1;
    let index = match.index + match[0].length;
    while (index < text.length && depth > 0) {
      if (text[index] === "(") depth += 1;
      else if (text[index] === ")") depth -= 1;
      index += 1;
    }
    const body = text.slice(match.index, index);
    if (/\btest\b/.test(body) || !PLATFORM.test(body)) continue;
    hits.push({ line: text.slice(0, match.index).split("\n").length, text: body.replace(/\s+/g, " ") });
  }
  return hits;
}

test("matcher catches every platform attribute form", () => {
  for (const source of [
    "#[cfg(windows)]",
    "#[cfg (windows)]",
    '#[cfg(\n    all(unix, target_os = "linux")\n)]',
    '#[cfg_attr(windows, windows_subsystem = "windows")]',
    '#[cfg!(target_os = "linux")]',
    '#[cfg(all(unix, target_family = "unix"))]',
  ]) {
    assert.equal(findPlatformCfgs(source).length, 1, `not caught: ${source}`);
  }
  for (const allowed of [
    "#[cfg(test)]",
    "#[cfg(all(test, unix))]",
    '#[cfg(feature = "nexus")]',
    "#[cfg_attr(mobile, tauri::mobile_entry_point)]",
  ]) {
    assert.deepEqual(findPlatformCfgs(allowed), [], `wrongly rejected: ${allowed}`);
  }
});

test("no platform selector survives outside cfg(test)", () => {
  const files = [...rustFiles("src-tauri/src"), ...rustFiles("src-tauri/tests"), "src-tauri/build.rs"];
  const hits = files.flatMap((path) => findPlatformCfgs(read(path)).map(({ line, text }) => `${path}:${line}: ${text}`));
  assert.deepEqual(hits, [], `platform cfg selectors must be removed:\n${hits.join("\n")}`);
});

test("no Windows console attribute and no target-specific dependencies", () => {
  assert.equal(read("src-tauri/src/main.rs").includes("windows_subsystem"), false);
  const manifest = read("src-tauri/Cargo.toml");
  assert.equal(/\[target\s*\./.test(manifest), false, "Cargo.toml has a platform-gated dependency section");
  assert.equal(manifest.includes("winreg"), false, "winreg must be dropped");
});

test("the VFS host modules are declared unconditionally", () => {
  const vfs = read("src-tauri/src/vfs/mod.rs");
  for (const module of ["exec", "session", "shim"]) {
    assert.ok(
      vfs.split("\n").some((line) => line.trim() === `pub mod ${module};`),
      `vfs/mod.rs must declare pub mod ${module}; without a cfg gate`,
    );
  }
  for (const path of [
    "src-tauri/src/vfs/shim.rs",
    "src-tauri/src/vfs/exec.rs",
    "src-tauri/src/vfs/session.rs",
    "src-tauri/src/vfs/shim.c",
    "src-tauri/src/staging/farm.rs",
  ]) {
    assert.ok(existsSync(path), `missing VFS host file: ${path}`);
  }
});
