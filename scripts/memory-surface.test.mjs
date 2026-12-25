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
  for (let i = 1; i <= 18; i++) assert.ok(ids.has(i), `missing decision-${i}`);
  for (const n of [4, 11, 15]) {
    const file = readdirSync(decisions).find((name) => name.startsWith(`decision-${n} -`));
    assert.match(read(`${decisions}/${file}`), /status: superseded/);
  }
});

test("old task and architecture stores are not active", () => {
  assert.equal(existsSync("backlog"), false);
  assert.equal(existsSync("groma"), false);
  assert.equal(existsSync("docs/WORKLOG.md"), false);
  assert.equal(existsSync(".opencode/commands/worklog.md"), false);
});

test("live instructions contain no stale tooling or model references", () => {
  const pattern = /backlog\.md|backlog\/(?:tasks|decisions)|backlog (?:task|draft|decision|instructions)|\bgroma\b|openai\/gpt|\/worklog/i;
  const hits = live().filter(path => pattern.test(read(path)));
  assert.deepEqual(hits, []);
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
  assert.match(agents, /Fedora native RPM/);
  assert.match(agents, /AppImage stays portable/);
});
