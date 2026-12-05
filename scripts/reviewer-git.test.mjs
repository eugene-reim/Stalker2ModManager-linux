import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const adapter = resolve("scripts/reviewer-git.mjs");

function git(cwd, ...args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim();
}

function fixture(t) {
  const cwd = mkdtempSync(resolve(".reviewer-git-fixture-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  git(cwd, "init", "-q");
  git(cwd, "config", "user.name", "Fixture");
  git(cwd, "config", "user.email", "fixture@example.invalid");
  writeFileSync(join(cwd, "file.txt"), "before\n");
  git(cwd, "add", "file.txt");
  git(cwd, "commit", "-qm", "first");
  const base = git(cwd, "rev-parse", "HEAD");
  writeFileSync(join(cwd, "file.txt"), "after\n");
  git(cwd, "commit", "-qam", "second");
  const head = git(cwd, "rev-parse", "HEAD");
  return { cwd, base, head };
}

function run(cwd, ...args) {
  return spawnSync(process.execPath, [adapter, ...args], { cwd, encoding: "utf8" });
}

test("adapter reads the exact range and committed content without changing the repository", (t) => {
  const { cwd, base, head } = fixture(t);
  const before = git(cwd, "status", "--porcelain");
  for (const [args, expected] of [
    [["diff", base, head], /-before\n\+after/],
    [["files", base, head], /file\.txt/],
    [["log", base, head], /second/],
    [["commit", head], /second/],
    [["file", base, "file.txt"], /^before\n$/],
    [["file", head, "file.txt"], /^after\n$/],
    [["head"], new RegExp(head)],
    [["status"], /^$/],
    [["merge-base", base, head], new RegExp(base)],
    [["contains", head], /\S/],
  ]) {
    const result = run(cwd, ...args);
    assert.equal(result.status, 0, result.stderr);
    assert.match(result.stdout, expected);
  }
  assert.equal(git(cwd, "status", "--porcelain"), before);
  assert.equal(readFileSync(join(cwd, "file.txt"), "utf8"), "after\n");
});

test("adapter ignores inherited Git directory redirection", (t) => {
  const { cwd, head } = fixture(t);
  const result = spawnSync(process.execPath, [adapter, "head"], {
    cwd,
    encoding: "utf8",
    env: { ...process.env, GIT_DIR: "/nonexistent" },
  });
  assert.equal(result.status, 0, result.stderr);
  assert.equal(result.stdout.trim(), head);
});

test("adapter rejects flags, revision expressions, and extra or write-capable requests", (t) => {
  const { cwd, base, head } = fixture(t);
  for (const args of [
    ["diff", base, head, "--output=out"],
    ["diff", base, "--output=out"],
    ["diff", "HEAD", head],
    ["file", head, "../out"],
    ["file", head, "--output=out"],
    ["show", head, "--output=out"],
    ["status", "--ignored"],
    ["config", "core.pager", "malicious"],
  ]) {
    const result = run(cwd, ...args);
    assert.notEqual(result.status, 0, args.join(" "));
  }
  assert.equal(git(cwd, "status", "--porcelain"), "");
  assert.equal(git(cwd, "rev-parse", "HEAD"), head);
  assert.equal(existsSync(join(cwd, "out")), false);
  assert.equal(readFileSync(join(cwd, "file.txt"), "utf8"), "after\n");
});

test("adapter suppresses repository-configured external diff and textconv", (t) => {
  const { cwd, base, head } = fixture(t);
  git(cwd, "config", "diff.external", "false");
  git(cwd, "config", "diff.fixture.textconv", "false");
  writeFileSync(join(cwd, ".gitattributes"), "*.txt diff=fixture\n");
  const result = run(cwd, "diff", base, head);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /-before\n\+after/);
});
