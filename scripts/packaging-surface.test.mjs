import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

const read = (path) => readFileSync(path, "utf8");
const readJson = (path) => JSON.parse(read(path));

function jobBlock(workflow, jobName) {
  const lines = read(workflow).split("\n");
  const start = lines.findIndex((line) => line === `  ${jobName}:`);
  assert.notEqual(start, -1, `${workflow} must define a ${jobName} job`);
  const end = lines.findIndex((line, index) => index > start && /^  \S/.test(line));
  return lines.slice(start, end === -1 ? undefined : end).join("\n");
}

test("Tauri configs bundle deb, rpm and appimage targets", () => {
  for (const path of ["src-tauri/tauri.conf.json", "src-tauri/tauri.linux.conf.json"]) {
    const targets = readJson(path).bundle.targets;
    assert.deepEqual([...targets].sort(), ["appimage", "deb", "rpm"], `${path} targets`);
  }
});

test("RPM bundle declares Fedora runtime dependencies", () => {
  const depends = readJson("src-tauri/tauri.conf.json").bundle.linux.rpm.depends;
  assert.ok(Array.isArray(depends), "bundle.linux.rpm.depends must be a list");
  for (const dep of ["webkit2gtk4.1", "gtk3", "libappindicator-gtk3"]) {
    assert.ok(depends.includes(dep), `missing RPM dependency ${dep}`);
  }
});

test("local release build follows host targets and packages the RPM", () => {
  const script = read("scripts/build-release.mjs");
  assert.match(script, /releaseTargets\s*\(/, "build-release must select targets with releaseTargets");
  assert.ok(script.includes("S2MM_${version}_x86_64.rpm"), "build-release must copy the versioned RPM name");
});

test("CI builds an RPM in a Fedora container", () => {
  const ci = read(".github/workflows/ci.yml");
  assert.match(ci, /^\s{2}fedora-rpm:\s*$/m, "ci.yml must define a fedora-rpm job");
  assert.match(ci, /^\s+container:\s*fedora:/m, "fedora-rpm job must run in a Fedora container");
  assert.ok(ci.includes("--bundles rpm"), "ci.yml must build the RPM bundle");
  assert.ok(ci.includes("S2MM_${version}_x86_64.rpm"), "ci.yml must collect S2MM_${version}_x86_64.rpm");
});

test("release workflow builds and publishes the Fedora RPM", () => {
  const release = read(".github/workflows/release.yml");
  assert.match(release, /^\s{2}fedora-rpm:\s*$/m, "release.yml must define a fedora-rpm job");
  assert.match(release, /^\s+container:\s*fedora:/m, "fedora-rpm job must run in a Fedora container");
  assert.ok(release.includes("--bundles rpm"), "release.yml must build the RPM bundle");
  assert.ok(release.includes("S2MM_${version}_x86_64.rpm"), "release.yml must upload S2MM_${version}_x86_64.rpm");
});

test("Fedora RPM jobs install git and build dependencies before checkout", () => {
  for (const workflow of [".github/workflows/ci.yml", ".github/workflows/release.yml"]) {
    const job = jobBlock(workflow, "fedora-rpm");
    const deps = job.search(/dnf install -y[^\n]*\bgit\b/);
    const checkout = job.indexOf("actions/checkout@v4");
    assert.notEqual(deps, -1, `${workflow} fedora-rpm must install git and Fedora build dependencies`);
    assert.notEqual(checkout, -1, `${workflow} fedora-rpm must check out the repository`);
    assert.ok(
      deps < checkout,
      `${workflow} fedora-rpm must install git before actions/checkout@v4 (the fedora:45 base image has no git)`,
    );
  }
});
