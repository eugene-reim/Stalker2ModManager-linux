import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";

// Contract guard for the durable memory surfaces agreed in TASK-26: decisions
// are records, STATE references their IDs, groma reads the board, and WORKLOG
// is retired with no live references left behind.

const read = (path) => readFileSync(path, "utf8");
const DECISIONS_DIR = "backlog/decisions";
const AGENTS = "AGENTS.md";
const README = "docs/README.md";
const STATE = "docs/STATE.md";
const TASK_SKILL = ".opencode/skills/s2mm-task/SKILL.md";

function decisionFiles() {
  if (!existsSync(DECISIONS_DIR)) return [];
  return readdirSync(DECISIONS_DIR).filter((name) => /^decision-\d+.*\.md$/.test(name));
}

test("decision records exist", () => {
  assert.ok(decisionFiles().length >= 12, `expected at least 12 decision records, found ${decisionFiles().length}`);
});

test("STATE points to durable decision records", { skip: !existsSync(STATE) }, () => {
  const state = read(STATE);
  assert.ok(state.includes("backlog decision list"), "STATE must point to the full decision list");
  assert.ok(state.includes("backlog decision view"), "STATE must explain how to read decision records");
});

test("STATE keeps a selective decision index, not prose", { skip: !existsSync(STATE) }, () => {
  const section = read(STATE).split(/^## Decisions[ \t]*$/m)[1]?.split(/^## /m)[0];
  assert.ok(section !== undefined, "STATE must have a Decisions section");
  const bullets = section.split("\n").filter((line) => line.startsWith("- "));
  const ids = new Set();
  for (const bullet of bullets) {
    assert.match(bullet, /^- decision-\d+ — /, `decision prose returned to STATE: ${bullet}`);
    const id = bullet.match(/decision-\d+/)[0];
    assert.ok(!ids.has(id), `duplicate decision in STATE: ${id}`);
    ids.add(id);
  }
});

test("groma names the backlog work source", () => {
  const config = JSON.parse(read("groma/config.json"));
  const sources = Array.isArray(config.workSources) ? config.workSources : [];
  const backlog = sources.find((source) => source.id === "backlog");
  assert.ok(backlog, "groma/config.json has no backlog work source");
  assert.match(String(backlog.version), /^\d+\.\d+\.\d+$/, "the work source needs an exact version");
});

test("WORKLOG is retired", () => {
  assert.equal(existsSync("docs/WORKLOG.md"), false, "docs/WORKLOG.md still exists");
  assert.equal(existsSync(".opencode/commands/worklog.md"), false, ".opencode/commands/worklog.md still exists");
});

test("no live file references WORKLOG", () => {
  const tracked = execFileSync("git", ["ls-files"], { encoding: "utf8" }).split("\n").filter(Boolean);
  // The skill carries the intentional retirement note; every other live file
  // must be free of both the artifact path and the command.
  const allow = new Set([TASK_SKILL]);
  const hits = tracked.filter(
    (path) =>
      path !== "scripts/memory-surface.test.mjs" &&
      !path.startsWith("backlog/") &&
      !allow.has(path) &&
      existsSync(path) &&
      (read(path).includes("WORKLOG") || read(path).includes("/worklog")),
  );
  assert.deepEqual(hits, [], `live files still reference WORKLOG: ${hits.join(", ")}`);
  assert.equal(read(TASK_SKILL).includes("docs/WORKLOG.md"), false);
  assert.equal(read(TASK_SKILL).includes("/worklog"), false);
});

test("instructions document the new memory surfaces", () => {
  assert.ok(read(AGENTS).includes("backlog decision"), "AGENTS.md must point to decision records");
  assert.ok(read(TASK_SKILL).includes("backlog draft"), "s2mm-task must document drafts");
  assert.ok(read(TASK_SKILL).includes("backlog decision"), "s2mm-task must document decisions");
  assert.equal(read(README).includes("WORKLOG"), false, "docs/README.md still lists WORKLOG");
});
