---
id: TASK-25
title: Consolidate the agent workflow and adopt the full Backlog.md/groma.md toolset
status: Done
assignee: []
created_date: '2026-12-03T16:02:29Z'
updated_date: '2026-12-03T16:27:31Z'
labels: []
dependencies: []
modified_files:
  - AGENTS.md
  - docs/BEHAVIOR.md
  - docs/README.md
  - .opencode/skills/s2mm-task/SKILL.md
  - .opencode/skills/s2mm-done/SKILL.md
  - .opencode/commands/start.md
  - .opencode/commands/handoff.md
  - .opencode/commands/review.md
  - .opencode/commands/check.md
  - .opencode/commands/verify.md
  - scripts/workflow-surface.test.mjs
priority: high
type: chore
ordinal: 23000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The 2026-12-03 migration ported the old roadmap document into Backlog.md as text; priorities, dependencies and milestones arrived only later in PR #48, and the workflow still uses a small subset of both tools while duplicating rules across AGENTS.md, docs/README.md, s2mm-done and the commands. This task makes AGENTS.md a router with one owner per rule, adds an s2mm-task skill that drives the full task lifecycle (search, plan, refs, notes, AC/DoD evidence, finalization), aligns /start, /handoff and /review, pins Superpowers and states explicitly that project instructions override plugin skills. Workflow and documentation only; the decisions/drafts/STATE/WORKLOG migration is the follow-up memory task.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 AGENTS.md is a router of at most 200 lines; product behavior, data locations and design rationale live in docs/BEHAVIOR.md and are referenced from AGENTS.md
- [x] #2 A precedence contract exists: project instructions override Superpowers; the one-line rule is in AGENTS.md and the compatibility table in s2mm-task covers brainstorming, writing-plans, using-superpowers, executing-plans/SDD, requesting-code-review, finishing-a-development-branch and using-git-worktrees
- [x] #3 Superpowers is pinned at v7.0.2 (22f0b46) in the global config and the pinned version is recorded in AGENTS.md
- [x] #4 s2mm-task exists, triggers on board work and encodes search, activation, plan, refs and modified files, notes and comments, AC/DoD evidence, final summary and Done, plus backlog doctor
- [x] #5 /start reads unblocked tasks with --ready --sort priority, shows the blocked To Do count and carries the npm-prefix PATH fallback for backlog and groma
- [x] #6 /handoff follows backlog instructions task-finalization, checks AC and DoD with evidence and writes notes and the final summary
- [x] #7 /review keeps the three Ready to merge verdict lines and treats groma lint as advisory
- [x] #8 The redundant verify command is deleted and no live instruction, command, skill or doc references it; the board record is exempt
- [x] #9 Each duplicated rule has one owner: the review gate lives only in AGENTS.md, and s2mm-done, docs/README.md and review.md point to it instead of restating it
- [x] #10 Stale statements are fixed: the PATH claim, the Live Map history entry, lutris-overrides.json marked for TASK-1 and the Windows tool note marked for TASK-23
- [x] #11 scripts/workflow-surface.test.mjs guards the contract and passes in npm test
- [x] #12 npm run check passes with quoted result lines; docs-only, no AppImage rebuild; the PR is merged with Ready to merge: Yes
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Relevant /check commands pass with quoted result lines
- [x] #2 Tests added or updated for behavior changes
- [x] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [x] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
# Agent Workflow Consolidation Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the project instructions a single-owner router that uses the full Backlog.md/groma.md toolset and explicitly overrides conflicting Superpowers behavior.

**Architecture:** `AGENTS.md` shrinks to routing, non-negotiables and pointers; product behavior moves to `docs/BEHAVIOR.md`; a new `s2mm-task` project skill owns the task lifecycle and the Superpowers compatibility table; `/start`, `/handoff` and `/review` are aligned; a node test guards the contract.

**Tech Stack:** Markdown instructions, Backlog.md CLI, groma.md CLI, Node test runner, OpenCode commands/skills.

**Spec:** This plan (the design was agreed in conversation on 2026-12-03; the durable copy is embedded in the Backlog task plan).

## Global Constraints

- All artifacts are English; UI strings keep their localized form.
- Docs/instructions only: no application code, no `src/` or `src-tauri/` changes, no AppImage rebuild.
- One branch and one PR; squash merge only after `Ready to merge: Yes`.
- Superpowers is pinned at v7.0.2, commit 22f0b463e7a5e579904dd6211a520321035526f7.
- Project instructions override plugin skills; the compatibility table is written against the pinned version.
- Tasks are created and edited only by the main session with the user.
- Do not edit Backlog or groma markdown by hand: use their CLIs.

## Review Focus

- A safety rule (game folder, Lutris config, DLL renaming) disappears during the move: every old safety bullet must have a new home.
- `s2mm-task` does not trigger because its description is vague: name the board and the task lifecycle in the description.
- Commands fail because `backlog`/`groma` are not on `PATH`: every command must carry the user-prefix fallback.
- The precedence table contradicts itself or the plugin: project wins, artifact locations are explicitly overridden.
- The guard test is too brittle for future wording: assert contracts (files, flags, one-owner phrases), not prose style.
- Scope C leaks into B: no decisions, drafts, STATE/WORKLOG redesign, or groma flows in this PR.

---

### Task 0: Pin Superpowers outside the repository

**Files:**

- Modify: `~/.config/opencode/opencode.json` (user scope, not tracked)

**Interfaces:**

- Produces: a pinned plugin spec that `s2mm-task` can reference by version.

- [ ] **Step 1: Replace the plugin spec**

`"superpowers@git+https://github.com/obra/superpowers.git"` becomes
`"superpowers@git+https://github.com/obra/superpowers.git#22f0b463e7a5e579904dd6211a520321035526f7"`.

- [ ] **Step 2: Verify the resolved commit**

Run: `grep -o '#[0-9a-f]\{40\}' ~/.config/opencode/opencode.json`
Expected: the 22f0b46… hash.

Run: `grep -o 'git+ssh://git@github.com/obra/superpowers.git#[0-9a-f]*' ~/.cache/opencode/npm/git-superpowers-*/[0-9]*/package-lock.json | tail -1`
Expected: the same hash after OpenCode restarts and reinstalls.

If the spec fails to parse, use `superpowers@github:obra/superpowers#22f0b46…` and repeat.

- [ ] **Step 3: Record the pin**

Add the version and short hash to the `Tooling` section of `AGENTS.md` (Task 3) and to the Backlog task notes.

### Task 1: Create the board tasks

**Files:**

- Create: `backlog/tasks/` entries via the CLI

**Interfaces:**

- Produces: task B (this work) and task C (memory migration, depends on B).

- [ ] **Step 1: Create task B**

```bash
export PATH="$HOME/.npm-global/bin:$PATH"
backlog task create "Consolidate the agent workflow and adopt the full Backlog.md/groma.md toolset" \
  --type chore --priority high \
  --description "..." \
  --ac "..." --ac "..." \
  --plan "$(cat ~/.opencode/plan/2026-12-03-workflow-consolidation.md)"
```

Use the 12 acceptance criteria from the plan discussion.

- [ ] **Step 2: Create task C**

```bash
backlog task create "Move durable memory into Backlog.md (decisions, drafts, STATE role, groma workSources)" \
  --type chore --priority high --dep <TASK-B>
```

- [ ] **Step 3: Verify**

Run: `backlog task view <TASK-B> --plain`
Expected: priority High, plan present, 12 acceptance criteria.

Run: `backlog task view <TASK-C> --plain`
Expected: `Depends on: TASK-B`.

### Task 2: Write the guard test first (RED)

**Files:**

- Create: `scripts/workflow-surface.test.mjs`

- [ ] **Step 1: Write the test**

Assertions:

1. Required files exist: `AGENTS.md`, `docs/BEHAVIOR.md`, `docs/README.md`, `.opencode/skills/s2mm-task/SKILL.md`, `.opencode/skills/s2mm-done/SKILL.md`, `.opencode/commands/{start,handoff,check,review}.md`.
2. `.opencode/commands/verify.md` does not exist.
3. `AGENTS.md` has at most 200 lines.
4. `AGENTS.md` contains `s2mm-task`, `Superpowers` and `Project instructions override`.
5. `AGENTS.md` does not contain `Live Map and UE4SS management were removed` or `on PATH after the next shell starts`.
6. `commands/handoff.md` contains `task-finalization` and `--check-ac`.
7. `commands/start.md` contains `--ready`.
8. The phrase `Only \`Ready to merge: Yes\` authorizes`appears in`AGENTS.md`only among`AGENTS.md`, `docs/README.md`, `s2mm-done/SKILL.md`.
9. `s2mm-task/SKILL.md` names `brainstorming`, `writing-plans`, `using-superpowers`, `requesting-code-review`, `finishing-a-development-branch`.
10. `AGENTS.md` mentions `docs/BEHAVIOR.md`.

- [ ] **Step 2: Run it and watch it fail**

Run: `node --test scripts/workflow-surface.test.mjs`
Expected: FAIL because `docs/BEHAVIOR.md` and `s2mm-task` do not exist and `/verify` still exists.

### Task 3: Router AGENTS.md and docs/BEHAVIOR.md

**Files:**

- Create: `docs/BEHAVIOR.md`
- Modify: `AGENTS.md` (full rewrite)
- Modify: `docs/README.md` (artifact matrix, lifecycle pointer)

- [ ] **Step 1: Move product detail**

Move `Current behavior notes`, `Data locations (Linux)` and `Design rationale (context, not authorization)` into `docs/BEHAVIOR.md` verbatim, with a heading per section. Keep the `lutris-overrides.json` line but mark it `removed by TASK-1`. Keep the Windows tool note but mark it `removed by TASK-23`.

- [ ] **Step 2: Rewrite AGENTS.md**

Sections in order:

1. Title, one-paragraph purpose, stack.
2. `## Precedence and start order`: project instructions override plugin skills; read STATE, WORKLOG top two, then the board; `docs/BEHAVIOR.md` for product behavior.
3. `## Project memory`: table pointing to `docs/README.md`, `docs/STATE.md`, `docs/WORKLOG.md`, `backlog/`, `groma/`, `docs/BEHAVIOR.md`.
4. `## Non-negotiables`: Record ≠ authorization; one roadmap item/PR; tasks created only by the main session; language policy summary; review gate (single copy).
5. `## Safety rules`: keep every existing bullet (game folder, shell mutations, DLL renaming, Lutris legacy note).
6. `## Build and checks`: three lines; `/check` is canonical; the non-check commands.
7. `## Git and delegation`: branch naming, PR flow, squash merge, worktrees for subagents.
8. `## Tooling`: commands table, plugin pin, MCP servers, PATH fallback for `backlog`/`groma`.
9. `## Architecture map`: groma pointer and known attribution limits.
10. Managed blocks: Backlog and groma at the top of the file, not the end.
11. `## When you finish`: pointer to `/handoff`, no restatement.

- [ ] **Step 3: Update docs/README.md**

Add `docs/BEHAVIOR.md` and `.opencode/skills/s2mm-task/SKILL.md` to the artifact matrix; replace the review-gate copy with a pointer to `AGENTS.md`; keep the lifecycle.

- [ ] **Step 4: Verify**

Run: `wc -l AGENTS.md`
Expected: ≤ 200.

Run: `node --test scripts/workflow-surface.test.mjs`
Expected: still FAIL, now only on the missing `s2mm-task` and command contracts.

### Task 4: The s2mm-task skill

**Files:**

- Create: `.opencode/skills/s2mm-task/SKILL.md`

- [ ] **Step 1: Write the skill**

Frontmatter:

```yaml
---
name: S2MM task
description: Use for any work on a Backlog.md task or the board — search, activate, plan, refs, notes, AC/DoD, finalize — and to resolve conflicts with Superpowers skills.
---
```

Body sections: Precedence (one paragraph), Compatibility table (7 rows from the design), Lifecycle (commands with exact flags), Groma links, Completion gate (evidence, finalization guide), Anti-patterns.

- [ ] **Step 2: Verify it loads**

Run: `test -f .opencode/skills/s2mm-task/SKILL.md && head -4 .opencode/skills/s2mm-task/SKILL.md`
Expected: valid frontmatter with a description naming Backlog tasks.

- [ ] **Step 3: Guard**

Run: `node --test scripts/workflow-surface.test.mjs`
Expected: the `s2mm-task` assertions pass; command assertions may still fail until Task 5.

### Task 5: Commands

**Files:**

- Modify: `.opencode/commands/start.md`
- Modify: `.opencode/commands/handoff.md`
- Modify: `.opencode/commands/review.md`
- Delete: `.opencode/commands/verify.md`
- Modify: `AGENTS.md` (command list), `docs/README.md` (if it names `/verify`), `s2mm-done` (if it names `/verify`)

- [ ] **Step 1: /start**

Add the PATH fallback and `backlog task list --ready --sort priority --plain` plus `--count` for blocked work; instruct loading `s2mm-task`.

- [ ] **Step 2: /handoff**

Follow `backlog instructions task-finalization`: `--append-notes`, `--check-ac`/`--check-dod` with evidence, `--final-summary`, `backlog doctor`, then Done; keep STATE and WORKLOG updates; no task creation.

- [ ] **Step 3: /review**

Keep the three verdict lines; state that the verdict outranks `requesting-code-review`'s `Assessment`; add `groma lint` as advisory.

- [ ] **Step 4: Remove /verify**

Delete the file; remove every reference.

- [ ] **Step 5: Verify**

Run: `grep -rn "/verify\|verify.md" AGENTS.md docs .opencode`
Expected: no matches.

Run: `node --test scripts/workflow-surface.test.mjs`
Expected: PASS.

### Task 6: De-duplicate s2mm-done

**Files:**

- Modify: `.opencode/skills/s2mm-done/SKILL.md`

- [ ] **Step 1: Keep only verification specifics**

Keep Rust/frontend/AppImage/overlay sections and a pointer to `/check`; remove the Git list, tracked/local lists, review gate and documentation handoff copies, replacing them with pointers.

- [ ] **Step 2: Verify**

Run: `grep -c 'Only `Ready to merge: Yes` authorizes' .opencode/skills/s2mm-done/SKILL.md`
Expected: `0`.

Run: `node --test scripts/workflow-surface.test.mjs`
Expected: PASS.

### Task 7: Fix stale statements

**Files:**

- Modify: `AGENTS.md`, `docs/BEHAVIOR.md`

- [ ] **Step 1: Fix the PATH claim**

Replace the false claim with: binaries may be in `$HOME/.npm-global/bin`; if `command -v backlog` fails, prepend it.

- [ ] **Step 2: Remove history**

Delete `Live Map and UE4SS management were removed` from behavior notes (it belongs to history, not current behavior).

- [ ] **Step 3: Mark the dying paths**

`lutris-overrides.json` → `removed by TASK-1`; Windows tool launch → `removed by TASK-23`.

- [ ] **Step 4: Fix STATE at handoff**

Remove the stale claim about the global AGENTS `todo tool` line.

- [ ] **Step 5: Verify**

Run: `node --test scripts/workflow-surface.test.mjs`
Expected: PASS.

### Task 8: Full verification and PR

**Files:**

- Review the whole branch

- [ ] **Step 1: Run the canonical checks**

Run: `npm run check`
Expected: exit 0; quote the node test count, i18n keys and version line.

Run: `cargo test --locked --manifest-path src-tauri/Cargo.toml` and `cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml` only if `/check` requires them; no Rust code changed.

- [ ] **Step 2: Task bookkeeping**

Record modified files with `--modified-file`, append notes, check AC/DoD with evidence, write the final summary.

- [ ] **Step 3: Review and merge**

Run `/review <base>..<head>`; only `Ready to merge: Yes` authorizes the PR merge. Quote the verdict in the PR. No rebuild.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Consolidated the agent workflow surface. AGENTS.md is now a 200-line router (managed Backlog/groma blocks at the top, precedence rule, one review gate); product behavior moved to docs/BEHAVIOR.md; a new s2mm-task skill owns the task lifecycle and the Superpowers compatibility table; /start, /handoff and /review now drive the Backlog.md lifecycle; /verify is removed; scripts/workflow-surface.test.mjs guards the contract. Superpowers pinned at v7.0.2 (22f0b463e7a5e579904dd6211a520321035526f7) in ~/.config/opencode/opencode.json (verified: the installed package-lock resolves the same commit). Verification: npm run check exit 0 (19 node tests pass, i18n 695 keys / 2 locales / 0 unused, version 0.3.1); cargo test 166 lib + 9 integration + 1 VFS pass, 4 ignored; cargo check --features nexus Finished.

Review fixes (fix commit): /start now reports ready vs total To Do and carries the groma PATH fallback; the review gate has one owner (review.md and docs/README.md point to AGENTS.md); the Superpowers compatibility rows describe the pinned behavior; the guard covers all 7 skills, scans tracked live files for the removed verify command (board record exempt) and scans docs/BEHAVIOR.md for stale statements; the artifact matrix names s2mm-task; the rebuild cautions moved to s2mm-done; the stale STATE line was removed. npm run check exit 0 (19 tests).

Deferred review minors (verdict Ready to merge: Yes, scoped re-review 315c61e..a06823c): (1) /start injects two unlabeled counts — the brief names their order; (2) the guard asserts the gate phrase is absent but not that README/review.md keep their pointers; (3) the removed-command scan exempts all of backlog/, broader than the task/archive record; (4) the s2mm-task anti-pattern still quotes the old Assessment wording; (5) the rebuild caution lost the 'queue another rebuild after it finishes' remedy. AC #5/#8/#9 wording was clarified during the fix (blocked count, board exemption, review.md in the one-owner list); the final checks use the new wording.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Consolidated the agent workflow: AGENTS.md is a 200-line router with the managed Backlog/groma blocks at the top and the precedence rule; product behavior moved to docs/BEHAVIOR.md; the new s2mm-task skill owns the Backlog lifecycle and the 7-row Superpowers compatibility table; /start, /handoff and /review drive the lifecycle; /verify was removed; scripts/workflow-surface.test.mjs guards the contract. Superpowers is pinned at v7.0.2 (22f0b463e7a5e579904dd6211a520321035526f7). Verification: npm run check exit 0 (19 node tests; i18n 695 keys / 2 locales / 0 unused; version 0.3.1); cargo test 166 lib + 9 integration + 1 VFS pass / 4 ignored; cargo check --features nexus Finished. Review: first verdict With fixes, scoped re-review 315c61e..a06823c Ready to merge: Yes; deferred minors are named in the notes. PR #49.
<!-- SECTION:FINAL_SUMMARY:END -->
