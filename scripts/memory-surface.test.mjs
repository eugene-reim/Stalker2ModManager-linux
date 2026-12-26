import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";

const read = (path) => readFileSync(path, "utf8");
const decisions = "docs/decisions";
const tracked = () => execFileSync("git", ["ls-files"], { encoding: "utf8" }).split("\n").filter(Boolean);
const live = () => tracked().filter((path) =>
  (path === "AGENTS.md" || path === "opencode.json" || path.startsWith(".opencode/") ||
   ["docs/README.md", "docs/BEHAVIOR.md"].includes(path)) && existsSync(path));

test("all historical decision records and new decisions exist", () => {
  const ids = new Set(readdirSync(decisions).map((name) => Number(name.match(/^decision-(\d+)/)?.[1])));
  for (let i = 1; i <= 19; i++) assert.ok(ids.has(i), `missing decision-${i}`);
  for (const n of [4, 11, 15]) {
    const file = readdirSync(decisions).find((name) => name.startsWith(`decision-${n} -`));
    assert.match(read(`${decisions}/${file}`), /status: superseded/);
  }

  const d19File = "decision-19 - DeepSeek-only project roles and active tooling.md";
  assert.ok(ids.has(19), "missing decision-19");
  const d19 = read(`${decisions}/${d19File}`);
  assert.match(d19, /^id: decision-19$/m);
  assert.match(d19, /^date: '?2026-12-25'?$/m);
  assert.match(d19, /^status: accepted$/m);
  assert.match(d19, /supersedes only the model-effort and Patchloom clauses of\s+decision-16/);
  assert.match(d19, /GitHub Issues and S2MM Project #6 workflow from decision-16 remains in\s+force/);

  const d16 = read(`${decisions}/decision-16 - GitHub Issues and simplified harness.md`);
  assert.match(d16, /decision-19 supersedes the model-effort and Patchloom clauses/);
  assert.match(d16, /GitHub Issues and Project #6 workflow remains in force/);
});

test("old task and architecture stores are not active", () => {
  assert.equal(existsSync("backlog"), false);
  assert.equal(existsSync("groma"), false);
  assert.equal(existsSync("docs/WORKLOG.md"), false);
  assert.equal(existsSync(".opencode/commands/worklog.md"), false);
});

test("live instructions contain no stale tooling or model references", () => {
  const pattern = /backlog\.md|backlog\/(?:tasks|decisions)|backlog (?:task|draft|decision|instructions)|\bgroma\b|openai\/gpt|\/worklog|Patchloom/i;
  const hits = live().filter(path => pattern.test(read(path)));
  assert.deepEqual(hits, []);
});

test("live instructions follow DeepSeek-only effort policy and active tooling guidance", () => {
  const agents = read("AGENTS.md");
  assert.match(agents, /DeepSeek V4\.1 Flash only/);
  assert.match(agents, /plan and orchestrator use\s+`max`/);
  assert.match(agents, /working roles use\s+`high`/);
  assert.match(agents, /No automatic\s+provider or model substitution/);
  assert.match(agents, /no quota-based routing/);
  assert.match(agents, /Keep global OpenCode\s+configuration unchanged/);
  assert.doesNotMatch(agents, /All project agents use DeepSeek V4\.1 Flash High/i);

  assert.match(agents, /`rg` for literal and source lookup/);
  assert.match(agents, /`mcpls` where structural\s+navigation is useful/);
  assert.match(agents, /Context Mode for large output/);
  assert.ok(agents.includes("verify results against source"));

  const reviewer = read(".opencode/agents/reviewer.md");
  assert.match(reviewer, /`rg` for literal lookup/);
  assert.match(reviewer, /`mcpls`/);
  assert.match(reviewer, /Context Mode for large output/);
  assert.ok(reviewer.includes("verify against source"));

  const mcpStatus = read(".opencode/commands/mcp-status.md");
  assert.match(mcpStatus, /`mcpls`/);
  assert.match(mcpStatus, /Playwright/);
  assert.match(mcpStatus, /Superpowers/);
});

test("one task ledger and one local recovery surface", () => {
  const agents = read("AGENTS.md");
  const task = read(".opencode/skills/s2mm-task/SKILL.md");
  assert.match(agents, /single task queue/);
  assert.match(task, /GitHub Issues own scope/);
  assert.match(task, /Only the primary agent updates issues/);
  assert.match(task, /Do not create a second canonical plan/);
  assert.match(read("docs/README.md"), /only durable task ledger/);
  assert.match(read(".gitignore"), /^docs\/STATE\.md$/m);
});

test("Steam and Fedora direction preserves existing compatibility and safety", () => {
  const agents = read("AGENTS.md");
  assert.match(agents, /GOG and Lutris remain supported/);
  assert.match(agents, /Never modify original game files/);
  assert.match(agents, /Fedora native RPM is the primary local build/);
  assert.match(agents, /AppImage\s+is release-only/);
  assert.match(agents, /full `\/check` is mandatory for app-affecting changes/i);
  assert.match(
    agents,
    /`\/rebuild`[\s\S]{0,160}runtime, UI or packaging\s+verification of S2MM\s+itself/i,
  );
});
