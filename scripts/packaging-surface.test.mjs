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

test("CI builds no packages", () => {
  const ci = read(".github/workflows/ci.yml");
  assert.match(ci, /^\s{2}check:\s*$/m, "ci.yml must define a check job");
  assert.doesNotMatch(ci, /^\s{2}fedora-rpm:\s*$/m, "ci.yml must not define a fedora-rpm job");
  assert.doesNotMatch(ci, /^\s+container:\s*fedora:/m, "ci.yml must not run a Fedora container job");
  assert.doesNotMatch(ci, /--bundles\s/, "ci.yml must not build packages");
  assert.doesNotMatch(ci, /package-fedora-rpm/, "ci.yml must not upload a package artifact");
});

test("release workflow builds and publishes the Fedora RPM", () => {
  const release = read(".github/workflows/release.yml");
  assert.match(release, /^\s{2}fedora-rpm:\s*$/m, "release.yml must define a fedora-rpm job");
  assert.match(release, /^\s+container:\s*fedora:/m, "fedora-rpm job must run in a Fedora container");
  assert.ok(release.includes("--bundles rpm"), "release.yml must build the RPM bundle");
  assert.ok(release.includes("S2MM_${version}_x86_64.rpm"), "release.yml must upload S2MM_${version}_x86_64.rpm");
});

test("README lists the Fedora RPM package, build prerequisites and release-only AppImage", () => {
  const readme = read("README.md");
  assert.ok(readme.includes("S2MM_<version>_x86_64.rpm"), "README must list the versioned RPM package");
  assert.match(
    readme,
    /dnf install gcc gcc-c\+\+ glibc-devel\.i686 make pkgconf-pkg-config webkit2gtk4\.1-devel gtk3-devel librsvg2-devel libappindicator-gtk3-devel openssl-devel nodejs npm rust cargo/,
    "README must document the Fedora build dependencies",
  );
  assert.match(
    readme,
    /apt-get install gcc-multilib libwebkit2gtk-4\.1-dev libappindicator3-dev librsvg2-dev patchelf/,
    "README must document the Debian/Ubuntu 32-bit build dependency",
  );
  assert.match(readme, /AppImage is release-only/i, "README must state AppImage is release-only");
  assert.match(readme, /local[\s\S]{0,80}rebuild[\s\S]{0,80}RPM/i, "README must state local rebuild uses RPM");
  assert.match(readme, /rpm,appimage/, "README must document host release targets on Fedora");
  assert.match(readme, /deb,appimage/, "README must document host release targets elsewhere");
});

test("decision-18 records the 2026-12-26 Fedora RPM amendment", () => {
  const decision = read("docs/decisions/decision-18 - Fedora-first packaging.md");
  assert.match(decision, /Amendment \(2026-12-26\)/, "decision-18 must record the dated amendment");
  assert.match(decision, /primary local build/i, "amendment must make RPM the primary local artifact");
  assert.match(decision, /release-only/i, "amendment must record release-only AppImage");
  assert.match(decision, /\/rebuild/, "amendment must record the conditional rebuild gate");
});

test("game test skill launches an installed or extracted RPM, not a local AppImage", () => {
  const game = read(".opencode/skills/s2mm-game-test/SKILL.md");
  assert.equal(game.includes(".AppImage"), false, "s2mm-game-test must not instruct launching a local AppImage");
  assert.ok(game.includes("s2mm-rebuild.bin"), "s2mm-game-test must reference the extracted RPM binary");
  assert.ok(game.includes("stalker2mm"), "s2mm-game-test must reference the installed stalker2mm binary");
  assert.equal(
    /^\s*s2mm vfs launch\s*$/m.test(game),
    false,
    "s2mm-game-test must not document a bare s2mm vfs launch command",
  );
  assert.ok(
    game.includes("scripts/s2mm-cli.sh vfs launch"),
    "s2mm-game-test must document the CLI launcher with vfs launch",
  );
  assert.ok(
    game.includes("src-tauri/target/debug/stalker2mm vfs launch"),
    "s2mm-game-test must document the built binary with vfs launch",
  );
  assert.ok(
    game.includes("/usr/bin/stalker2mm vfs launch"),
    "s2mm-game-test must document the installed RPM binary with vfs launch",
  );
  assert.ok(game.includes("vfs/session.json"), "s2mm-game-test must use the VFS session path");
});

test("verifier and check instructions no longer mention local AppImage builds", () => {
  for (const path of [".opencode/agents/verifier.md", ".opencode/commands/check.md"]) {
    assert.equal(read(path).includes("AppImage"), false, `${path} must not mention AppImage builds`);
  }
});

test("packaging and verification instructions keep /check mandatory and /rebuild conditional", () => {
  const agents = read("AGENTS.md");
  const done = read(".opencode/skills/s2mm-done/SKILL.md");
  for (const [name, text] of [["AGENTS.md", agents], ["s2mm-done", done]]) {
    assert.match(text, /full `\/check` is mandatory for app-affecting changes/i, name);
    assert.match(
      text,
      /`\/rebuild`[\s\S]{0,160}runtime, UI or packaging\s+verification of S2MM\s+itself/i,
      name,
    );
    assert.match(text, /maintainer explicitly asks/i, name);
    assert.match(text, /release package builds/, `${name} must name release package builds in the docs-only rule`);
    assert.doesNotMatch(
      text,
      /full `\/check` and `\/rebuild` apply to\s+app-affecting changes/i,
      `${name} still has the blanket /check and /rebuild rule`,
    );
    assert.doesNotMatch(
      text,
      /app-affecting changes need[\s\S]{0,120}`\/rebuild`/i,
      `${name} still requires /rebuild for all app-affecting changes`,
    );
    assert.equal(text.includes("AppImage builds"), false, `${name} still mentions AppImage builds`);
  }
});

test("Fedora RPM job installs git and build dependencies before checkout", () => {
  const workflow = ".github/workflows/release.yml";
  const job = jobBlock(workflow, "fedora-rpm");
  const deps = job.search(/dnf install -y[^\n]*\bgit\b/);
  const checkout = job.indexOf("actions/checkout@v4");
  assert.notEqual(deps, -1, `${workflow} fedora-rpm must install git and Fedora build dependencies`);
  assert.notEqual(checkout, -1, `${workflow} fedora-rpm must check out the repository`);
  assert.ok(
    deps < checkout,
    `${workflow} fedora-rpm must install git before actions/checkout@v4 (the fedora:45 base image has no git)`,
  );
  assert.match(
    job,
    /dnf install -y[^\n]*\bglibc-devel\.i686\b/,
    `${workflow} fedora-rpm must install 32-bit glibc development headers`,
  );
});

test("Ubuntu build jobs install 32-bit C development libraries", () => {
  for (const [workflow, jobs] of [
    [".github/workflows/ci.yml", ["check"]],
    [".github/workflows/release.yml", ["check", "build"]],
  ]) {
    for (const name of jobs) {
      const job = jobBlock(workflow, name);
      assert.match(
        job,
        /apt-get install -y[^\n]*\bgcc-multilib\b/,
        `${workflow} ${name} must install gcc-multilib for the 32-bit VFS shim`,
      );
    }
  }
});

test("ci.yml keeps only the check job and no Fedora package dependencies", () => {
  const ci = read(".github/workflows/ci.yml");
  assert.doesNotMatch(ci, /glibc-devel\.i686/, "ci.yml must not install Fedora RPM-only build dependencies");
});
