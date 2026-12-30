import { test } from "node:test";
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";

// Contract guard for the agent workflow surface. These assertions encode the
// single-owner rules agreed in TASK-25: when a rule moves, the old copy must
// disappear, and the commands must keep driving the GitHub issue lifecycle.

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
      path !== "scripts/workflow-surface.test.mjs" && !path.startsWith("docs/decisions/") && existsSync(path) && read(path).includes("/verify"),
  );
  assert.deepEqual(hits, [], `tracked files still reference /verify: ${hits.join(", ")}`);
});

test("AGENTS.md is a router", () => {
  assert.ok(lines(AGENTS) <= 250, `AGENTS.md is ${lines(AGENTS)} lines; the ceiling is 250`);
  assert.ok(has(AGENTS, "docs/BEHAVIOR.md"), "AGENTS.md must point to docs/BEHAVIOR.md");
  assert.ok(has(AGENTS, "s2mm-task"), "AGENTS.md must point to the s2mm-task skill");
  assert.ok(has(AGENTS, "Project instructions override"), "AGENTS.md must state the precedence rule");
  assert.ok(
    has(AGENTS, "Keep task prototypes on a dedicated Doop page named for the current task"),
    "AGENTS.md must require a dedicated Doop page for task prototypes",
  );
  assert.match(
    read(AGENTS),
    /move the approved screens and components to their\s+main Doop pages and delete the task page/,
    "AGENTS.md must retire approved task prototype pages",
  );
});

test("stale statements are gone", () => {
  for (const text of ["Live Map and UE4SS management were removed", "on PATH after the next shell starts"]) {
    for (const path of [AGENTS, BEHAVIOR]) {
      assert.equal(read(path).includes(text), false, `stale statement in ${path}: ${text}`);
    }
  }
});

test("commands drive the GitHub issue lifecycle", () => {
  assert.ok(has(".opencode/commands/start.md", "Project #6"), "/start must use the S2MM board");
  const handoff = read(".opencode/commands/handoff.md");
  assert.ok(handoff.includes("s2mm-task"), "/handoff must follow the task lifecycle");
  assert.ok(handoff.includes("remaining criteria"), "/handoff must retain acceptance evidence");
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

const v2Body = (text) => text.replace(/^---\n[\s\S]*?\n---\n/, "");

const v2PermissionsBody = (role) => {
  const body = v2Body(v2Agent(role));
  const heading = body.search(/^## Permissions\s*$/m);
  v2Assert.ok(heading >= 0, `${role} must document Permissions`);
  return body.slice(heading);
};

const v2Permissions = (text) => {
  const match = text.match(/^---\n([\s\S]*?)\n---\n/);
  v2Assert.ok(match, "agent must declare YAML frontmatter");
  const frontmatter = match[1].split("\n");
  const start = frontmatter.findIndex((line) => line === "permissions:");
  v2Assert.ok(start >= 0, "agent frontmatter must declare permissions");
  const rules = [];
  let current = null;
  for (let i = start + 1; i < frontmatter.length; i++) {
    const line = frontmatter[i];
    if (line.trim() === "") continue;
    if (!line.startsWith("  ")) break;
    const action = line.match(/^  - action:\s*(.+)$/);
    if (action) {
      current = { action: action[1].replace(/^"|"$/g, "") };
      rules.push(current);
      continue;
    }
    const field = line.match(/^    (resource|effect):\s*(.+)$/);
    v2Assert.ok(field, `unexpected permission rule line: ${line}`);
    v2Assert.ok(current, "permission rule field before action");
    current[field[1]] = field[2].replace(/^"|"$/g, "");
  }
  return rules;
};

const V2_CTX_MCPLS_RULES = [
  { action: "ctx_*", resource: "*", effect: "deny" },
  { action: "ctx_doctor", resource: "*", effect: "allow" },
  { action: "ctx_search", resource: "*", effect: "allow" },
  { action: "ctx_index", resource: "*", effect: "allow" },
  { action: "ctx_resume", resource: "*", effect: "allow" },
  { action: "ctx_stats", resource: "*", effect: "allow" },
  { action: "ctx_batch", resource: "*", effect: "allow" },
  { action: "ctx_execute", resource: "shell", effect: "allow" },
  { action: "mcpls_*", resource: "*", effect: "deny" },
  { action: "mcpls_get_hover", resource: "*", effect: "allow" },
  { action: "mcpls_get_definition", resource: "*", effect: "allow" },
  { action: "mcpls_get_references", resource: "*", effect: "allow" },
  { action: "mcpls_get_document_symbols", resource: "*", effect: "allow" },
  { action: "mcpls_workspace_symbol_search", resource: "*", effect: "allow" },
  { action: "mcpls_get_diagnostics", resource: "*", effect: "allow" },
];

v2Test("V3: project selects orchestrator", () => {
  const config = JSON.parse(v2File("opencode.json"));
  v2Assert.equal(config.default_agent, "orchestrator");
  v2Assert.equal(config.model, "opencode-go/deepseek-v4.1-flash#high");
  v2Assert.equal(config.agents.plan.model, "opencode-go/deepseek-v4.1-flash#max");
  for (const role of ["build", "general", "explore", "compaction", "summary", "title"]) {
    v2Assert.equal(config.agents[role].model, config.model, role);
  }
});

v2Test("V3: specialist roles and models", () => {
  const expected = [
    ["orchestrator", "primary", "opencode-go/deepseek-v4.1-flash#max"],
    ["implementer", "subagent", "opencode-go/deepseek-v4.1-flash#high"],
    ["reviewer", "subagent", "opencode-go/deepseek-v4.1-flash#high"],
    ["verifier", "subagent", "opencode-go/deepseek-v4.1-flash#high"],
  ];

  for (const [name, mode, model] of expected) {
    const agent = v2Agent(name);
    v2Assert.ok(agent.includes(`mode: ${mode}\n`), name);
    v2Assert.ok(agent.includes(`model: ${model}\n`), name);
  }
});

v2Test("V3: orchestrator delegates implementation", () => {
  const agent = v2Agent("orchestrator");

  v2Assert.match(agent, /Never implement source changes yourself/);
  v2Assert.match(agent, /Never silently switch to inline implementation/);
  v2Assert.match(agent, /subagent-driven-development/);
  v2Assert.match(agent, /resource: "\.superpowers\/sdd\/\*\*"/);

  for (const role of ["explore", "implementer", "reviewer", "verifier"]) {
    v2Assert.ok(agent.includes(`resource: "${role}"`));
  }
});

v2Test("V3: specialists cannot recursively delegate", () => {
  for (const role of ["implementer", "reviewer", "verifier"]) {
    v2Assert.match(
      v2Agent(role),
      /action: subagent\s+resource: "\*"\s+effect: deny/
    );
  }
});

v2Test("V3: implementation requires worktree isolation", () => {
  const agent = v2Agent("implementer");
  v2Assert.match(agent, /worktree and base revision/);
  v2Assert.match(agent, /Never edit the primary checkout/);
  v2Assert.match(agent, /Report BLOCKED/);
  v2Assert.match(agent, /DONE_WITH_CONCERNS/);
  v2Assert.match(agent, /NEEDS_CONTEXT/);
});

v2Test("V3: reviewer and verifier deny direct editing", () => {
  for (const role of ["reviewer", "verifier"]) {
    v2Assert.match(
      v2Agent(role),
      /action: edit\s+resource: "\*"\s+effect: deny/
    );
  }
});

v2Test("V3: review contracts distinguish review phases", () => {
  const agent = v2Agent("reviewer");
  v2Assert.match(agent, /specification compliance/);
  v2Assert.match(agent, /code quality verdicts/);
  v2Assert.match(agent, /ADDRESSED or NOT ADDRESSED/);

  for (const verdict of ["Yes", "With fixes", "No"]) {
    v2Assert.ok(agent.includes(`Ready to merge: ${verdict}`));
  }
});

v2Test("V3: GitHub Issues remain the canonical SDD ledger", () => {
  const skill = v2File(".opencode/skills/s2mm-task/SKILL.md");
  v2Assert.match(skill, /Do not create a second canonical plan/);
  v2Assert.match(skill, /progress\.md ledger operations with GitHub issue comments/);
  v2Assert.match(skill, /temporary projection/);
  v2Assert.match(skill, /existing plans without Task headings/);
  v2Assert.match(skill, /remaining approved work/);
});

v2Test("V3: GitHub issue ownership and package evidence", () => {
  const skill = v2File(".opencode/skills/s2mm-task/SKILL.md");
  v2Assert.match(skill, /Only the primary agent updates issues/);
  v2Assert.match(skill, /At each package boundary record commit range, changed paths/);
  v2Assert.match(skill, /Preserve existing/);
  v2Assert.match(skill, /pending operations in per-session state/);
  v2Assert.match(skill, /Close the issue and mark/);
});

v2Test("V3: recovery avoids duplicate work", () => {
  const agent = v2Agent("orchestrator");
  v2Assert.match(agent, /After compaction or session interruption/);
  v2Assert.match(agent, /sessionID/);
  v2Assert.match(agent, /fresh parent session cannot/);
  v2Assert.match(agent, /previous worker is confirmed idle or stopped/);
});

v2Test("V3: startup bounds ready-task context", () => {
  const start = v2File(".opencode/commands/start.md");
  v2Assert.match(start, /mismatched snapshot/);
  v2Assert.match(start, /at most five/);
  v2Assert.doesNotMatch(
    start,
    /!`[^`\n]*backlog task list --ready --sort priority --plain/
  );
});

v2Test("V3: canonical checks remain intact", () => {
  const check = v2File(".opencode/commands/check.md");

  for (const command of [
    "npm run check",
    "cargo test --locked --manifest-path src-tauri/Cargo.toml",
    "cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml",
  ]) {
    v2Assert.ok(check.includes(command), command);
  }
});


v2Test("V3: read-only startup avoids task lifecycle skills", () => {
  const agent = v2Agent("orchestrator");
  const task = v2File(".opencode/skills/s2mm-task/SKILL.md");
  const start = v2File(".opencode/commands/start.md");
  const router = v2File("AGENTS.md");

  v2Assert.match(
    agent,
    /action: shell\s+resource: "\*"\s+effect: allow/
  );

  for (const command of ["npm", "npx", "cargo"]) {
    v2Assert.doesNotMatch(agent, new RegExp(`resource: "${command} \\*"\\s+effect: deny`));
  }
  v2Assert.doesNotMatch(agent, /action: skill\s+resource: "[^"]+"\s+effect: deny/);

  v2Assert.match(task, /Not required for read-only startup/);
  v2Assert.match(start, /Do not load `s2mm-task`/);
  v2Assert.match(router, /read-only startup and status queries/);
  v2Assert.match(start, /Do not load/);
});


v2Test("V3: reviewer can inspect Git directly without routine approval", () => {
  const agent = v2Agent("reviewer");

  v2Assert.match(
    agent,
    /action: shell\s+resource: "\*"\s+effect: allow/
  );
  v2Assert.doesNotMatch(agent, /resource: "git [^"]*"\s+effect: (?:ask|deny)/);
  v2Assert.match(agent, /Do not implement fixes or modify the repository/);
});

v2Test("V3: release routes to a verifier child", () => {
  const release = v2File(".opencode/commands/release.md");
  v2Assert.match(release, /^agent: verifier$/m);
  v2Assert.match(release, /^subagent: true$/m);
  v2Assert.match(release, /npm run release/);
});

v2Test("V3: decisions are editable by the owning primary agent", () => {
  v2Assert.match(v2Agent("orchestrator"), /action: edit\s+resource: "docs\/decisions\/\*\*"\s+effect: allow/);
});

v2Test("V3: Project item lookup covers the migrated board", () => {
  v2Assert.match(v2File(TASK_SKILL), /gh project item-list 6 --owner eugene-reim --limit 100 --format json/);
});

v2Test("V3: rebuild gate is conditional while /check stays mandatory", () => {
  const check = v2File(".opencode/commands/check.md");
  const rebuild = v2File(".opencode/commands/rebuild.md");
  const verifier = v2File(".opencode/agents/verifier.md");

  for (const [name, text] of [["check.md", check], ["rebuild.md", rebuild], ["verifier.md", verifier]]) {
    v2Assert.match(text, /runtime, UI or packaging\s+verification of S2MM\s+itself/i, name);
    v2Assert.match(text, /maintainer explicitly asks/i, name);
    v2Assert.match(
      text,
      /full `\/check` is mandatory|full `\/check` remains mandatory/i,
      name,
    );
  }
  for (const [name, text] of [["check.md", check], ["verifier.md", verifier]]) {
    v2Assert.doesNotMatch(text, /AppImage/i, `${name} must not mention AppImage builds`);
  }
  v2Assert.match(rebuild, /scripts\/rebuild-restart-rpm\.sh/);
});

v2Test("V3: legacy launcher guidance is retired after #57", () => {
  const agent = v2File(AGENTS);
  for (const text of [
    "Legacy Lutris DLL overrides",
    "manage_lutris_overrides",
    "never overwrite a different value",
    "lutris-overrides.json",
    "keep `dwmapi` for UE4SS",
  ]) {
    v2Assert.equal(agent.includes(text), false, `retired legacy guidance still in AGENTS.md: ${text}`);
  }
  v2Assert.match(agent, /Shell commands must not bypass edit restrictions or touch Lutris configuration/);
  v2Assert.match(agent, /GOG and Lutris remain supported/);
  v2Assert.match(agent, /Steam-first independent launch must respect normal ownership and DRM/);
  const game = v2File(".opencode/skills/s2mm-game-test/SKILL.md");
  v2Assert.match(game, /Steam fallback/);
  v2Assert.match(game, /Lutris VFS acceptance path/);
});

v2Test("V3: project agents own the ctx and mcpls permission rules", () => {
  for (const role of ["orchestrator", "implementer", "reviewer", "verifier"]) {
    const rules = v2Permissions(v2Agent(role));
    v2Assert.deepEqual(rules.slice(-V2_CTX_MCPLS_RULES.length), V2_CTX_MCPLS_RULES, role);
    const protocolRules = rules.filter(
      (rule) => rule.action.startsWith("ctx_") || rule.action.startsWith("mcpls_")
    );
    v2Assert.equal(protocolRules.length, V2_CTX_MCPLS_RULES.length, `${role} duplicate or missing ctx/mcpls rules`);
  }
});

v2Test("V3: project agents document runtime and instruction permissions", () => {
  for (const role of ["orchestrator", "implementer", "reviewer", "verifier"]) {
    const permissions = v2PermissionsBody(role);
    v2Assert.match(permissions, /^## Permissions$/m, `${role} must document Permissions`);
    v2Assert.match(permissions, /permission denial is final/i, `${role} must state denial is final`);
    v2Assert.match(
      permissions,
      /do not retry it or\s+bypass it/i,
      `${role} must forbid bypassing denials`,
    );
  }

  const orchestrator = v2PermissionsBody("orchestrator");
  for (const path of ["AGENTS.md", "docs/decisions/**", ".superpowers/sdd/**", ".git/s2mm/**"]) {
    v2Assert.ok(orchestrator.includes(path), `orchestrator Permissions must name ${path}`);
  }
  v2Assert.doesNotMatch(
    v2Agent("orchestrator"),
    /action: edit\s+resource: "docs\/STATE\.md"\s+effect: allow/,
  );
  v2Assert.match(orchestrator, /primary checkout/);
  v2Assert.match(orchestrator, /all other edits are denied/i);
  v2Assert.match(
    orchestrator,
    /subagents are allowed only for `explore`, `implementer`, `reviewer`\s+and\s+`verifier`/i,
  );
  v2Assert.match(orchestrator, /scripts\/rebuild-restart-rpm\.sh\*/);
  v2Assert.match(
    orchestrator,
    /only\s+`scripts\/rebuild-restart-rpm\.sh --status`\s+is allowed/i,
  );

  const implementer = v2PermissionsBody("implementer");
  v2Assert.match(implementer, /subagents are denied/i);
  v2Assert.match(
    implementer,
    /Instruction-only boundaries:[\s\S]*instruction-bound to the assigned\s+worktree, never the primary checkout/i,
  );
  v2Assert.match(
    implementer,
    /Instruction-only boundaries:[\s\S]*No GitHub issue mutation, push or merge\./,
  );

  const reviewer = v2PermissionsBody("reviewer");
  v2Assert.match(reviewer, /edits are denied/i);
  v2Assert.match(reviewer, /subagents are denied/i);
  v2Assert.match(reviewer, /shell is allowed/i);
  v2Assert.match(
    reviewer,
    /Instruction-only boundaries:[\s\S]*read-only review duty/i,
  );

  const verifier = v2PermissionsBody("verifier");
  v2Assert.match(verifier, /edits are denied/i);
  v2Assert.match(verifier, /subagents are denied/i);
  v2Assert.match(verifier, /shell is allowed/i);
  v2Assert.match(
    verifier,
    /Instruction-only boundaries:[\s\S]*Never modify implementation files/i,
  );
  v2Assert.match(
    verifier,
    /Instruction-only boundaries:[\s\S]*Do not update GitHub issue, commit, push or merge\./,
  );
});

const DECISION_24 = "docs/decisions/decision-24 - Local task claims and per-session state.md";

v2Test("V4: concurrent sessions claim tasks before activation", () => {
  const agents = v2File(AGENTS);
  const start = v2File(".opencode/commands/start.md");
  const handoff = v2File(".opencode/commands/handoff.md");
  const skill = v2File(".opencode/skills/s2mm-task/SKILL.md");
  const orchestrator = v2Agent("orchestrator");
  const readme = v2File(README);
  v2Assert.match(agents, /node scripts\/s2mm-claim\.mjs/);
  v2Assert.match(agents, /preflight/);
  v2Assert.match(agents, /claimed locally; branch <branch>/);
  v2Assert.match(agents, /release <issue> --force/);
  v2Assert.match(agents, /no TTL/i);
  v2Assert.match(agents, /feat\/<issue>-slug/);
  v2Assert.match(agents, /sessions\/<sessionId>\.md/);
  v2Assert.match(agents, /\.lock-<issue>/);
  v2Assert.match(agents, /S2MM_CLAIM_LOCK_TIMEOUT_MS/);
  v2Assert.match(start, /node scripts\/s2mm-claim\.mjs status/);
  v2Assert.match(start, /preflight <issue>/);
  v2Assert.match(start, /never claim/i);
  v2Assert.match(handoff, /sessions\/<sessionId>\.md/);
  v2Assert.match(handoff, /fresh parent session/);
  v2Assert.match(handoff, /release comment/);
  v2Assert.match(handoff, /node scripts\/s2mm-claim\.mjs release <issue>/);
  v2Assert.match(handoff, /own session ID/);
  v2Assert.match(skill, /preflight <issue>/);
  v2Assert.match(skill, /claim <issue>/);
  v2Assert.match(skill, /claimed locally; branch <branch>/);
  v2Assert.match(skill, /sessions\/<sessionId>\.md/);
  v2Assert.match(skill, /release <issue> --force/);
  v2Assert.match(skill, /explicit maintainer confirmation/);
  v2Assert.match(orchestrator, /claim.*before dispatch/i);
  v2Assert.match(orchestrator, /Implementers never change local claims/i);
  v2Assert.match(orchestrator, /resource: "\.git\/s2mm\/\*\*"\s+effect: allow/);
  v2Assert.match(orchestrator, /per-session state/);
  v2Assert.match(readme, /sessions\/<sessionId>\.md/);
  v2Assert.match(readme, /\.lock-<issue>/);
  v2Assert.match(readme, /docs\/STATE\.md[\s\S]*[Ll]egacy/);
  v2Assert.ok(existsSync(DECISION_24), `missing decision record: ${DECISION_24}`);
  const decision = v2File(DECISION_24);
  v2Assert.match(decision, /^id: decision-24$/m);
  v2Assert.match(decision, /^status: accepted$/m);
  v2Assert.match(decision, /<git-common-dir>\/s2mm/);
  v2Assert.match(decision, /S2MM_CLAIM_DIR/);
  v2Assert.match(decision, /\.lock-<issue>/);
  v2Assert.match(decision, /S2MM_CLAIM_LOCK_TIMEOUT_MS/);
  v2Assert.match(decision, /5000/);
  v2Assert.match(decision, /stale lock/i);
  v2Assert.match(decision, /claimed locally; branch <branch>/);
  v2Assert.match(decision, /no TTL/i);
  v2Assert.match(decision, /release <issue> --force/);
  v2Assert.match(decision, /feat\/<issue>-slug/);
  v2Assert.match(decision, /sessions\/<sessionId>\.md/);
  v2Assert.match(decision, /duplicate search and\s+dependency review first;[\s\S]*preflight, claim/);
  v2Assert.match(decision, /explicit maintainer confirmation/);
  v2Assert.match(decision, /fresh parent session/);
  v2Assert.match(decision, /does not read (?:issue )?comments/i);
  const lifecycle = skill.slice(skill.indexOf("## Issue lifecycle"), skill.indexOf("## Recovery"));
  const duplicate = lifecycle.indexOf("Search for duplicates");
  const dependencies = lifecycle.indexOf("Review dependencies");
  const preflight = lifecycle.indexOf("preflight <issue>");
  const claim = lifecycle.indexOf("claim <issue>");
  const comment = lifecycle.indexOf("claimed locally; branch <branch>");
  const status = lifecycle.indexOf("Set Project #6 Status to In Progress");
  for (const [name, index] of [
    ["duplicate search", duplicate],
    ["dependency review", dependencies],
    ["preflight", preflight],
    ["claim", claim],
    ["claim comment", comment],
    ["Status In Progress", status],
  ]) {
    v2Assert.ok(index >= 0, `skill lifecycle must contain ${name}`);
  }
  v2Assert.ok(duplicate < dependencies, "duplicate search must precede dependency review");
  v2Assert.ok(dependencies < preflight, "dependency review must precede preflight");
  v2Assert.ok(preflight < claim, "preflight must precede claim");
  v2Assert.ok(claim < comment, "claim must precede the claim comment");
  v2Assert.ok(comment < status, "claim comment must precede Status In Progress");
});

v2Test("V4: shared mutable STATE instruction is gone", () => {
  const stale = [
    "Update ignored docs/STATE.md",
    "Local, ignored recovery snapshot: `docs/STATE.md`",
    "pending operations in local STATE",
    "local STATE snapshot",
  ];
  for (const path of [
    AGENTS,
    ".opencode/commands/start.md",
    ".opencode/commands/handoff.md",
    ".opencode/skills/s2mm-task/SKILL.md",
    ".opencode/agents/orchestrator.md",
    README,
  ]) {
    const text = v2File(path);
    for (const phrase of stale) {
      v2Assert.equal(text.includes(phrase), false, `${path} still has stale STATE instruction: ${phrase}`);
    }
  }
});
