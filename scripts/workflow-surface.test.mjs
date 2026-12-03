import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

// Contract guard for the agent workflow surface. These assertions encode the
// single-owner rules agreed in TASK-25: when a rule moves, the old copy must
// disappear, and the commands must keep driving the Backlog.md lifecycle.

const read = (path) => readFileSync(path, "utf8");
const lines = (path) => read(path).trimEnd().split("\n").length;
const has = (path, text) => read(path).includes(text);

const AGENTS = "AGENTS.md";
const README = "docs/README.md";
const BEHAVIOR = "docs/BEHAVIOR.md";
const REVIEW = ".opencode/commands/review.md";
const TASK_SKILL = ".opencode/skills/s2mm-task/SKILL.md";
const DONE_SKILL = ".opencode/skills/s2mm-done/SKILL.md";

test("required workflow artifacts exist", () => {
  for (const path of [
    AGENTS,
    "docs/BEHAVIOR.md",
    README,
    TASK_SKILL,
    DONE_SKILL,
    ".opencode/commands/start.md",
    ".opencode/commands/handoff.md",
    ".opencode/commands/check.md",
    ".opencode/commands/review.md",
  ]) {
    assert.ok(existsSync(path), `missing workflow artifact: ${path}`);
  }
});

test("/verify is retired", () => {
  assert.equal(existsSync(".opencode/commands/verify.md"), false);
  const tracked = execFileSync("git", ["ls-files"], { encoding: "utf8" }).split("\n").filter(Boolean);
  // The board is the historical record: its plan and notes name the command
  // they removed. Every live instruction, command, skill and doc must be clean.
  const hits = tracked.filter(
    (path) =>
      path !== "scripts/workflow-surface.test.mjs" && !path.startsWith("backlog/") && existsSync(path) && read(path).includes("/verify"),
  );
  assert.deepEqual(hits, [], `tracked files still reference /verify: ${hits.join(", ")}`);
});

test("AGENTS.md is a router", () => {
  assert.ok(lines(AGENTS) <= 200, `AGENTS.md is ${lines(AGENTS)} lines; the ceiling is 200`);
  assert.ok(has(AGENTS, "docs/BEHAVIOR.md"), "AGENTS.md must point to docs/BEHAVIOR.md");
  assert.ok(has(AGENTS, "s2mm-task"), "AGENTS.md must point to the s2mm-task skill");
  assert.ok(has(AGENTS, "Project instructions override"), "AGENTS.md must state the precedence rule");
});

test("stale statements are gone", () => {
  for (const text of ["Live Map and UE4SS management were removed", "on PATH after the next shell starts"]) {
    for (const path of [AGENTS, BEHAVIOR]) {
      assert.equal(read(path).includes(text), false, `stale statement in ${path}: ${text}`);
    }
  }
});

test("commands drive the Backlog.md lifecycle", () => {
  assert.ok(has(".opencode/commands/start.md", "--ready"), "/start must list unblocked tasks with --ready");
  const handoff = read(".opencode/commands/handoff.md");
  assert.ok(handoff.includes("task-finalization"), "/handoff must follow the finalization guide");
  assert.ok(handoff.includes("--check-ac"), "/handoff must check acceptance criteria with evidence");
});

test("the review gate has one owner", () => {
  const gate = "Only `Ready to merge: Yes` authorizes";
  assert.ok(has(AGENTS, gate), "AGENTS.md must own the review gate");
  for (const path of [README, REVIEW, DONE_SKILL]) {
    assert.equal(read(path).includes(gate), false, `${path} restates the review gate`);
  }
});

test("s2mm-task covers the conflicting Superpowers skills", () => {
  for (const skill of [
    "brainstorming",
    "writing-plans",
    "using-superpowers",
    "executing-plans",
    "requesting-code-review",
    "finishing-a-development-branch",
    "using-git-worktrees",
  ]) {
    assert.ok(has(TASK_SKILL, skill), `s2mm-task must resolve the ${skill} conflict`);
  }
});
