import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { test } from "node:test";

const script = "scripts/rebuild-restart-rpm.sh";
const oldScript = "scripts/rebuild-restart-appimage.sh";
const read = (path) => readFileSync(path, "utf8");

test("RPM rebuild script exists and is executable", () => {
  const stats = statSync(script);
  assert.ok(stats.isFile(), `${script} must be a regular file`);
  assert.ok(stats.mode & 0o111, `${script} must be executable`);
});

test("RPM rebuild script passes bash syntax check", () => {
  execFileSync("bash", ["-n", script], { stdio: "pipe" });
});

test("RPM rebuild script --help exits 0 and names all options", () => {
  const result = spawnSync("bash", [script, "--help"], { encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  for (const option of ["--foreground", "--no-build", "--status", "-h"]) {
    assert.ok(result.stdout.includes(option), `--help must name ${option}`);
  }
});

test("RPM rebuild script builds and extracts RPMs without AppImage references", () => {
  const source = read(script);
  assert.ok(source.includes("--features nexus --bundles rpm"), "must build the RPM bundle with Nexus");
  assert.ok(source.includes("rpm2cpio"), "must extract the RPM with rpm2cpio");
  assert.ok(source.includes("cpio"), "must unpack the RPM with cpio");
  assert.ok(source.includes("rpm -qlp"), "must locate the packaged executable with rpm -qlp");
  assert.ok(source.includes("setsid"), "must launch the extracted binary detached with setsid");
  assert.ok(source.includes("s2mm-rebuild.session"), "must track the launched dev session id");
  assert.ok(source.includes("s2mm-rebuild.bin"), "must remember the last extracted binary");
  assert.ok(source.includes("s2mm-rpm.log"), "must log app output to s2mm-rpm.log");
  assert.equal(source.includes(".AppImage"), false, `${script} must not reference .AppImage`);
});

test("old AppImage rebuild script is removed", () => {
  assert.throws(() => statSync(oldScript), /ENOENT/);
});

test("rebuild commands, orchestrator permissions and s2mm-done use the RPM script", () => {
  const rebuild = read(".opencode/commands/rebuild.md");
  const status = read(".opencode/commands/rebuild-status.md");
  const orchestrator = read(".opencode/agents/orchestrator.md");
  const done = read(".opencode/skills/s2mm-done/SKILL.md");

  assert.ok(rebuild.includes(script), "rebuild command must call the RPM script");
  assert.ok(status.includes(`${script} --status`), "rebuild-status must query the RPM script");
  assert.ok(
    orchestrator.includes(`resource: "${script}*"`),
    "orchestrator must deny direct RPM rebuild execution",
  );
  assert.ok(
    orchestrator.includes(`resource: "${script} --status"`),
    "orchestrator must allow RPM rebuild status",
  );
  assert.equal(orchestrator.includes(oldScript), false, "orchestrator must not reference the old script");
  assert.ok(done.includes(script), "s2mm-done must reference the RPM rebuild script");
  assert.equal(done.includes(oldScript), false, "s2mm-done must not reference the old script");
  assert.match(done, /Fedora RPM verification is now active/i);
});

test("RPM rebuild --status reports unknown status without failing", () => {
  const runtimeDir = mkdtempSync(join(tmpdir(), "s2mm-rebuild-status-"));
  try {
    const stdout = execFileSync(resolve(script), ["--status"], {
      env: { ...process.env, XDG_RUNTIME_DIR: runtimeDir },
      encoding: "utf8",
    });
    assert.match(stdout, /^Status:\s*(?:unknown)?\s*$/m);
    assert.match(stdout, /^Log:\s+\S+/m);
  } finally {
    rmSync(runtimeDir, { recursive: true, force: true });
  }
});
