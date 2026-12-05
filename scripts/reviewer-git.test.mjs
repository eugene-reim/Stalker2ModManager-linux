import { test } from "node:test";
import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const adapter = resolve("scripts/reviewer-git.mjs");

function git(cwd, ...args) {
  const result = spawnSync("git", args, { cwd, encoding: "utf8" });
  assert.equal(result.status, 0, result.stderr);
  return result.stdout.trim();
}

function fixture(t, format = "sha1") {
  const cwd = mkdtempSync(resolve(".reviewer-git-fixture-"));
  t.after(() => rmSync(cwd, { recursive: true, force: true }));
  git(cwd, "init", "-q", `--object-format=${format}`);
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
    ["status"],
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

test("adapter rejects non-commit, missing and non-native object IDs before Git reads", (t) => {
  const { cwd, base, head } = fixture(t);
  const blob = git(cwd, "rev-parse", `${head}:file.txt`);
  const tree = git(cwd, "rev-parse", `${head}^{tree}`);
  git(cwd, "tag", "-a", "fixture", "-m", "tag", head);
  const tag = git(cwd, "rev-parse", "fixture");
  const invalid = [blob, tree, tag, "f".repeat(40), base.slice(0, 12),
    `${base}${"0".repeat(24)}`, base.toUpperCase(), "HEAD"];
  for (const id of invalid) {
    for (const args of [["commit", id], ["diff", base, id], ["file", id, "file.txt"], ["contains", id]]) {
      const result = run(cwd, ...args);
      assert.equal(result.status, 2, args.join(" "));
    }
  }
  assert.equal(git(cwd, "status", "--porcelain"), "");
  assert.equal(git(cwd, "rev-parse", "HEAD"), head);
});

test("adapter accepts native complete SHA-256 commit IDs and rejects SHA-1 width", (t) => {
  const { cwd, base, head } = fixture(t, "sha256");
  const valid = run(cwd, "diff", base, head);
  assert.equal(valid.status, 0, valid.stderr);
  assert.match(valid.stdout, /-before\n\+after/);
  assert.equal(run(cwd, "commit", head.slice(0, 40)).status, 2);
  assert.equal(git(cwd, "status", "--porcelain"), "");
});

test("trusted checkout reads a worker commit from their shared object database", (t) => {
  const { cwd, head } = fixture(t);
  const worker = join(cwd, "worker");
  git(cwd, "worktree", "add", "-qb", "worker-fixture", worker, head);
  writeFileSync(join(worker, "file.txt"), "worker change\n");
  git(worker, "commit", "-qam", "worker commit");
  const workerHead = git(worker, "rev-parse", "HEAD");
  const result = run(cwd, "diff", head, workerHead);
  assert.equal(result.status, 0, result.stderr);
  assert.match(result.stdout, /-after\n\+worker change/);
  assert.equal(git(cwd, "rev-parse", "HEAD"), head);
  assert.equal(git(worker, "status", "--porcelain"), "");
  assert.equal(readFileSync(join(cwd, "file.txt"), "utf8"), "after\n");
});

test("missing promisor objects do not launch a lazy fetch", (t) => {
  const { cwd } = fixture(t);
  const helper = join(cwd, "upload-pack");
  const marker = join(cwd, "fetch-attempted");
  writeFileSync(helper, `#!/bin/sh\n: > "${marker}"\nexit 1\n`);
  chmodSync(helper, 0o755);
  git(cwd, "config", "extensions.partialClone", "origin");
  git(cwd, "config", "remote.origin.promisor", "true");
  git(cwd, "config", "remote.origin.url", cwd);
  git(cwd, "config", "remote.origin.uploadpack", helper);
  const env = Object.fromEntries(Object.entries(process.env).filter(([key]) => !key.startsWith("GIT_")));
  spawnSync("git", ["cat-file", "-t", "f".repeat(40)], { cwd, env, encoding: "utf8" });
  assert.equal(existsSync(marker), true, "fixture must detect an actual fetch attempt");
  rmSync(marker);
  const result = run(cwd, "commit", "f".repeat(40));
  assert.equal(result.status, 2);
  assert.equal(existsSync(marker), false);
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
