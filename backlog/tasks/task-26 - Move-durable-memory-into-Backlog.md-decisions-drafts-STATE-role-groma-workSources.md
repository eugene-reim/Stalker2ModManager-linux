---
id: TASK-26
title: >-
  Move durable memory into Backlog.md (decisions, drafts, STATE role, groma
  workSources)
status: Done
assignee: []
created_date: '2026-12-03T16:02:38Z'
updated_date: '2026-12-03T17:16:35Z'
labels: []
dependencies:
  - TASK-25
references:
  - stalker-2-mod-manager
modified_files:
  - AGENTS.md
  - docs/BEHAVIOR.md
  - docs/README.md
  - .opencode/skills/s2mm-task/SKILL.md
  - .opencode/commands/start.md
  - .opencode/commands/handoff.md
  - .opencode/commands/worklog.md
  - .gitignore
  - groma/config.json
  - scripts/memory-surface.test.mjs
  - >-
    backlog/decisions/decision-10 -
    Clean-the-game-folder-only-by-classification-and-quarantine.md
  - backlog/decisions/decision-11 - Backlog.md-is-the-only-work-queue.md
  - >-
    backlog/decisions/decision-12 -
    Project-instructions-override-Superpowers-pin-the-plugin.md
  - backlog/decisions/decision-13 - Retire-WORKLOG.md
  - backlog/decisions/decision-1 - Launch-through-the-imported-Lutris-profile.md
  - backlog/decisions/decision-2 - Import-the-game-profile-by-button-only.md
  - >-
    backlog/decisions/decision-3 -
    Remove-the-legacy-Lutris-DLL-overrides-silently.md
  - backlog/decisions/decision-4 - Steam-installs-stay-on-steam-rungameid.md
  - >-
    backlog/decisions/decision-5 -
    Proton-mode-requires-an-executable-runner-proton.md
  - backlog/decisions/decision-6 - Windows-is-out-of-scope.md
  - >-
    backlog/decisions/decision-7 -
    VFS-per-process-LD_PRELOAD-over-Overwrite-merged-farm-real-folder.md
  - >-
    backlog/decisions/decision-8 -
    Localization-English-primary-Russian-no-third-dictionary.md
  - >-
    backlog/decisions/decision-9 -
    Unrecognized-archive-files-install-like-MO2.md
priority: high
type: chore
ordinal: 24000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Backlog.md can hold durable decisions (context, decision, consequences, alternatives, supersede links), pre-task drafts and a work source for the architecture map; none of it is used. Decisions live as prose in STATE.md and AGENTS.md, new drafting still goes to docs/superpowers, groma/config.json has an empty workSources list, and WORKLOG duplicates task summaries while carrying machine-specific detail. This task moves durable memory into the tools, retires WORKLOG and the old drafting flow, and leaves STATE as the only local snapshot.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Durable decisions live in backlog decision records with context, decision, consequences and alternatives; the 2026-11-30 decisions are migrated with their IDs referenced from STATE
- [x] #2 docs/STATE.md keeps only the current snapshot and decision IDs; duplicate decision prose is removed from it and from AGENTS.md
- [x] #3 New pre-task drafting uses backlog draft then promote; docs/superpowers is retired for new work and kept only as history
- [x] #4 groma/config.json names the Backlog board as its work source and one task exercises task-to-component links through references and modified files
- [x] #5 WORKLOG is retired: /worklog and every live reference are removed, docs/WORKLOG.md is deleted, and a decision record documents the role change
- [x] #6 s2mm-task and /handoff reflect the new memory surfaces; npm run check passes; the PR is merged with Ready to merge: Yes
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
# Memory Migration Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Move durable decisions into Backlog.md decision records, retire WORKLOG and `docs/superpowers` for new drafting, wire groma's Backlog work source, and leave STATE as the only local snapshot.

**Architecture:** Atomic decision records become the canonical durable memory; STATE keeps IDs and the current snapshot; AGENTS points to records; new drafts use `backlog draft` then `promote`; groma reads the board through its bundled work source.

**Tech Stack:** Backlog.md CLI (decisions, drafts, work source), groma CLI, Markdown instructions, Node test runner.

**Spec:** TASK-26 (its description and six acceptance criteria).

## Global Constraints

- Docs/instructions and board records only: no `src/` or `src-tauri/` changes, no rebuild.
- English artifacts; decisions are tracked/public and sanitized.
- One branch and one PR; squash merge only after `Ready to merge: Yes`.
- Project instructions override plugin skills.
- Do not edit Backlog or groma markdown by hand: use their CLIs.
- WORKLOG is deleted in this task, as the user decided.

## Review Focus

- A decision loses its reason or alternatives in migration, or contradicts the current behavior.
- STATE still duplicates decision prose or keeps a second chronology.
- A live file still reads or writes WORKLOG after retirement.
- The work source is configured but not actually installed or visible on the map.
- The guard is too brittle and encodes prose instead of contracts.

---

### Task 1: Write the memory guard first (RED)

**Files:**

- Create: `scripts/memory-surface.test.mjs`

- [ ] **Step 1: Write the test**

Assertions:

1. `backlog/decisions/` has at least 12 `decision-*.md` files.
2. `docs/STATE.md` mentions at least 10 distinct `decision-N` IDs.
3. `groma/config.json` has a non-empty `workSources` array whose entry has `id: "backlog"` and an exact `x.y.z` version.
4. `docs/WORKLOG.md` does not exist; `.opencode/commands/worklog.md` does not exist.
5. No tracked live file (excluding `backlog/` and the test) contains `WORKLOG` or `/worklog`.
6. `AGENTS.md` mentions `backlog decision`; `s2mm-task` mentions `backlog draft` and `backlog decision`.
7. `docs/README.md` no longer lists WORKLOG as an artifact.

- [ ] **Step 2: Run it and watch it fail**

Run: `node --test scripts/memory-surface.test.mjs`
Expected: FAIL (no decisions, WORKLOG still present, no work source).

### Task 2: Create the decision records

**Files:**

- Create: `backlog/decisions/decision-*.md` through the CLI

- [ ] **Step 1: Create 13 accepted decisions**

Titles, in order:

1. Launch through the imported Lutris profile
2. Import the game profile by button only
3. Remove the legacy Lutris DLL overrides silently
4. Steam installs stay on `steam://rungameid`
5. Proton mode requires an executable `<runner>/proton`
6. Windows is out of scope
7. VFS: per-process LD_PRELOAD over Overwrite > merged farm > real folder
8. Localization: English primary, Russian, no third dictionary
9. Unrecognized archive files install like MO2
10. Clean the game folder only by classification and quarantine
11. Backlog.md is the only work queue
12. Project instructions override Superpowers; pin the plugin
13. Retire WORKLOG

Each record uses `-s accepted` with `--context`, `--decision`, `--consequences`, `--alternatives`. No machine paths.

- [ ] **Step 2: Verify**

Run: `backlog decision list --plain`
Expected: 13 accepted records.

Run: `backlog decision view decision-7 --plain`
Expected: four populated sections.

### Task 3: Rewrite the memory surfaces

**Files:**

- Modify: `docs/STATE.md` (Decisions → IDs; trim Verified; remove WORKLOG reading)
- Modify: `AGENTS.md` (start order, project memory, Design rationale pointer; no WORKLOG)
- Modify: `docs/README.md` (artifact matrix, lifecycle, WORKLOG removal, decisions/drafts/work source)
- Modify: `.opencode/skills/s2mm-task/SKILL.md` (decisions, drafts, WORKLOG retirement)
- Modify: `.opencode/commands/handoff.md` (no WORKLOG; decisions)
- Modify: `.opencode/commands/start.md` (no WORKLOG)
- Delete: `.opencode/commands/worklog.md`
- Delete: `docs/WORKLOG.md`

- [ ] **Step 1: STATE**

Replace the Decisions prose with `decision-N — title` lines; keep only the current verification baseline; update `Updated:`.

- [ ] **Step 2: AGENTS and README**

Remove WORKLOG from the reading order, memory table, artifact matrix and lifecycle. Replace the Design rationale section with a pointer to `backlog decision list` and `decision-7`. Document drafts (`backlog draft` → `promote`), decision records and the work source.

- [ ] **Step 3: Skills and commands**

`s2mm-task`: add decisions (create, reference IDs), drafts (create, promote), and the WORKLOG retirement. `/handoff`: no WORKLOG entry; reference decision IDs. `/start`: no WORKLOG.

- [ ] **Step 4: Delete**

Remove `.opencode/commands/worklog.md` and `docs/WORKLOG.md`.

- [ ] **Step 5: Verify**

Run: `grep -rn "WORKLOG\|/worklog" AGENTS.md docs/README.md .opencode` (excluding the test)
Expected: no matches.

### Task 4: groma work source and task links

**Files:**

- Modify: `groma/config.json` through the CLI

- [ ] **Step 1: Add the bundled work source**

Run: `groma plugin add backlog`
Expected: `ok`, the id, and the config write.

- [ ] **Step 2: Verify**

Run: `groma plugin list`
Expected: the backlog work source is `found`.

Run: `cat groma/config.json`
Expected: `workSources` contains `{ "id": "backlog", "version": "…" }`.

- [ ] **Step 3: Link a task**

Run: `backlog task edit TASK-26 --add-ref stalker-2-mod-manager --modified-file <changed paths>`.
Expected: the task appears on the map through the work source.

### Task 5: Verification and PR

- [ ] **Step 1: Run checks**

`npm run check`; `/check` Rust commands; quote result lines.

- [ ] **Step 2: Finalize and review**

Finalize TASK-26 with AC/DoD evidence and the final summary; `/review` the exact range; merge only on `Ready to merge: Yes`.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Migrated 13 accepted decision records (launch/import/YAML/Steam/Proton/Windows, VFS, localization, unrecognized files, quarantine, work queue, precedence/pin, WORKLOG retirement). STATE now indexes decision IDs and holds only the snapshot; AGENTS and BEHAVIOR point to the records; new drafting uses backlog draft then promote and docs/superpowers is history; WORKLOG and /worklog are deleted with every live reference removed; groma workSources names the board (backlog 1.57.4) and TASK-26 is linked to stalker-2-mod-manager with its changed files. Verification: npm run check exit 0 (25 node tests incl. the 6-test memory guard; i18n 695/2/0; version 0.3.1); cargo test 166 lib + 9 integration + 1 VFS pass / 4 ignored; cargo check --features nexus Finished.

Review fixes: the memory guard skips the local-only STATE assertions in a fresh checkout (verified 5 pass / 2 skipped with STATE moved away) and rejects decision prose in STATE; decision-11 records Backlog drafts, decision-1/5 qualify the TASK-1 work, decision-7 records Stop as a kill, and contexts carry the original decision dates; s2mm-task drops the TASK-26 future tense; BEHAVIOR records the Stop limitation and points rationale to decisions; README documents the work source; STATE is trimmed to a snapshot; .local/ENVIRONMENT no longer lists /worklog. AC #4 is exercised as a task-to-system link: a memory-only change has no scanned component.

Finalization: the suite is 26 node tests, the memory guard is 7 tests (5 pass / 2 skipped in a fresh checkout without STATE). Deferred non-blocking minors: the CLI writes a trailing blank line at EOF in all 13 decision records; the WORKLOG allowlist covers the whole s2mm-task file rather than only the retirement sentence; the STATE prose parser checks bullet lines only.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Moved durable memory into Backlog.md: 13 accepted decision records with context, decision, consequences, alternatives and original dates; STATE is a 100-line snapshot indexing decision IDs; AGENTS/BEHAVIOR point to the records; new drafting uses backlog draft then promote (docs/superpowers is history); WORKLOG and /worklog are deleted; groma workSources names the board (backlog 1.57.4) and TASK-26 is linked to stalker-2-mod-manager; scripts/memory-surface.test.mjs guards the surfaces. Verification: npm run check exit 0 (26 node tests; memory guard 7, fresh clone 5 pass / 2 skipped; i18n 695/2/0; version 0.3.1); cargo test 166 + 9 + 1 pass / 4 ignored; cargo check --features nexus Finished; groma work source found. Review: With fixes -> scoped re-review Ready to merge: Yes. Deferred minors are named in the notes. PR #50.
<!-- SECTION:FINAL_SUMMARY:END -->
