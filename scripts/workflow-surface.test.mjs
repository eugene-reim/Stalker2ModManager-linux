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
  assert.ok(lines(AGENTS) <= 250, `AGENTS.md is ${lines(AGENTS)} lines; the ceiling is 250`);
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

import { test as v2Test } from "node:test";
import v2Assert from "node:assert/strict";
import { readFileSync as v2Read } from "node:fs";

const v2File = (path) =>
  v2Read(new URL(`../${path}`, import.meta.url), "utf8");

const v2Agent = (name) =>
  v2File(`.opencode/agents/${name}.md`);

v2Test("V2: project selects orchestrator", () => {
  const config = JSON.parse(v2File("opencode.json"));
  v2Assert.equal(config.default_agent, "orchestrator");
});

v2Test("V2: specialist roles and models", () => {
  const expected = [
    ["orchestrator", "primary", "openai/gpt-6.2-sol#medium"],
    ["implementer", "subagent", "openai/gpt-6.1-terra#medium"],
    ["reviewer", "subagent", "openai/gpt-6.1-terra#medium"],
    ["verifier", "subagent", "openai/gpt-6-luna"],
  ];

  for (const [name, mode, model] of expected) {
    const agent = v2Agent(name);
    v2Assert.ok(agent.includes(`mode: ${mode}\n`), name);
    v2Assert.ok(agent.includes(`model: ${model}\n`), name);
  }
});

v2Test("V2: orchestrator delegates implementation", () => {
  const agent = v2Agent("orchestrator");

  v2Assert.match(agent, /Never implement source changes yourself/);
  v2Assert.match(agent, /Never silently switch to inline implementation/);
  v2Assert.match(agent, /subagent-driven-development/);
  v2Assert.match(agent, /resource: "\.superpowers\/sdd\/\*\*"/);

  for (const role of ["explore", "implementer", "reviewer", "verifier"]) {
    v2Assert.ok(agent.includes(`resource: "${role}"`));
  }
});

v2Test("V2: specialists cannot recursively delegate", () => {
  for (const role of ["implementer", "reviewer", "verifier"]) {
    v2Assert.match(
      v2Agent(role),
      /action: subagent\s+resource: "\*"\s+effect: deny/
    );
  }
});

v2Test("V2: implementation requires worktree isolation", () => {
  const agent = v2Agent("implementer");
  v2Assert.match(agent, /worktree and base revision/);
  v2Assert.match(agent, /Never edit the primary checkout/);
  v2Assert.match(agent, /Report BLOCKED/);
  v2Assert.match(agent, /DONE_WITH_CONCERNS/);
  v2Assert.match(agent, /NEEDS_CONTEXT/);
});

v2Test("V2: reviewer and verifier deny direct editing", () => {
  for (const role of ["reviewer", "verifier"]) {
    v2Assert.match(
      v2Agent(role),
      /action: edit\s+resource: "\*"\s+effect: deny/
    );
  }
});

v2Test("V2: review contracts distinguish review phases", () => {
  const agent = v2Agent("reviewer");
  v2Assert.match(agent, /specification compliance/);
  v2Assert.match(agent, /code quality verdicts/);
  v2Assert.match(agent, /ADDRESSED or NOT ADDRESSED/);

  for (const verdict of ["Yes", "With fixes", "No"]) {
    v2Assert.ok(agent.includes(`Ready to merge: ${verdict}`));
  }
});

v2Test("V2: Backlog remains the canonical SDD ledger", () => {
  const skill = v2File(".opencode/skills/s2mm-task/SKILL.md");
  v2Assert.match(skill, /Do not maintain a second canonical ledger/);
  v2Assert.match(skill, /progress\.md ledger operations with Backlog notes/);
  v2Assert.match(skill, /temporary projection/);
  v2Assert.match(skill, /existing plans without Task headings/);
  v2Assert.match(skill, /remaining approved work/);
});

v2Test("V2: delegated Groma registration preserves ownership", () => {
  const skill = v2File(".opencode/skills/s2mm-task/SKILL.md");
  v2Assert.match(skill, /sole Backlog writer/);
  v2Assert.match(skill, /Before dispatch, register planned/);
  v2Assert.match(skill, /After integration and before dispatching/);
  v2Assert.match(skill, /Preserve every existing entry/);
  v2Assert.match(skill, /per-file registration requirement/);
  v2Assert.match(skill, /immediately records their changed paths/);
});

v2Test("V2: recovery avoids duplicate work", () => {
  const agent = v2Agent("orchestrator");
  v2Assert.match(agent, /After compaction or session interruption/);
  v2Assert.match(agent, /sessionID/);
  v2Assert.match(agent, /fresh parent session cannot/);
  v2Assert.match(agent, /previous worker is confirmed idle or stopped/);
});

v2Test("V2: startup bounds ready-task context", () => {
  const start = v2File(".opencode/commands/start.md");
  v2Assert.match(start, /mismatched snapshot as historical/);
  v2Assert.match(start, /--max-count 5/);
  v2Assert.doesNotMatch(
    start,
    /!`[^`\n]*backlog task list --ready --sort priority --plain/
  );
});

v2Test("V2: canonical checks remain intact", () => {
  const check = v2File(".opencode/commands/check.md");

  for (const command of [
    "npm run check",
    "cargo test --locked --manifest-path src-tauri/Cargo.toml",
    "cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml",
  ]) {
    v2Assert.ok(check.includes(command), command);
  }
});


v2Test("V2: read-only startup avoids task lifecycle skills", () => {
  const agent = v2Agent("orchestrator");
  const task = v2File(".opencode/skills/s2mm-task/SKILL.md");
  const start = v2File(".opencode/commands/start.md");
  const router = v2File("AGENTS.md");

  v2Assert.match(
    agent,
    /action: shell\s+resource: "\*"\s+effect: allow/
  );

  for (const command of ["npm", "npx", "cargo"]) {
    v2Assert.ok(
      agent.includes(`resource: "${command} *"\n    effect: deny`)
    );
  }

  v2Assert.match(task, /Not required for read-only startup/);
  v2Assert.match(start, /Do not load `s2mm-task`/);
  v2Assert.match(router, /Read-only startup and status queries/);
  v2Assert.match(start, /Backlog overview requirement still applies/);
});


v2Test("V2: reviewer routes Git inspection through the restricted adapter", () => {
  const agent = v2Agent("reviewer");

  v2Assert.match(
    agent,
    /action: shell\s+resource: "\*"\s+effect: deny/
  );

  v2Assert.match(agent, /resource: "node scripts\/reviewer-git\.mjs \*"\s+effect: ask/);
  v2Assert.doesNotMatch(agent, /resource: "git [^"]*\*"\s+effect: allow/);
  v2Assert.doesNotMatch(agent, /action: shell\s+resource: "[^"]+\*"\s+effect: allow/);
});

v2Test("V2: release routes to a verifier child without relaxing npm restrictions", () => {
  const release = v2File(".opencode/commands/release.md");
  const agent = v2Agent("orchestrator");
  v2Assert.match(release, /^agent: verifier$/m);
  v2Assert.match(release, /^subagent: true$/m);
  v2Assert.match(release, /npm run release/);
  v2Assert.match(agent, /resource: "npm \*"\s+effect: deny/);
});
