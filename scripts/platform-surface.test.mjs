import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, existsSync } from "node:fs";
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

const PLATFORM_CFG = /cfg!?\([^)]*\b(?:windows|unix|macos|target_os|target_family)\b/;

test("no platform selector survives outside cfg(test)", () => {
  const files = [...rustFiles("src-tauri/src"), ...rustFiles("src-tauri/tests"), "src-tauri/build.rs"];
  const hits = files.flatMap((path) =>
    read(path)
      .split("\n")
      .map((line, index) => ({ path, index: index + 1, line }))
      .filter(({ line }) => PLATFORM_CFG.test(line))
      .map(({ path, index, line }) => `${path}:${index}: ${line.trim()}`),
  );
  assert.deepEqual(hits, [], `platform cfg selectors must be removed:\n${hits.join("\n")}`);
});

test("no Windows console attribute and no target-specific dependencies", () => {
  assert.equal(read("src-tauri/src/main.rs").includes("windows_subsystem"), false);
  const manifest = read("src-tauri/Cargo.toml");
  assert.equal(manifest.includes("[target."), false, "Cargo.toml has a platform-gated dependency section");
  assert.equal(manifest.includes("winreg"), false, "winreg must be dropped");
});

test("the overlay host modules are declared unconditionally", () => {
  const overlay = read("src-tauri/src/overlay.rs");
  for (const module of ["launch", "ns", "session", "vfs"]) {
    assert.ok(
      overlay.split("\n").some((line) => line.trim() === `pub mod ${module};`),
      `overlay.rs must declare pub mod ${module}; without a cfg gate`,
    );
  }
  for (const path of ["src-tauri/src/overlay/vfs.rs", "src-tauri/src/overlay/ns.rs", "src-tauri/src/overlay/launch.rs"]) {
    assert.ok(existsSync(path), `missing overlay host module: ${path}`);
  }
});
