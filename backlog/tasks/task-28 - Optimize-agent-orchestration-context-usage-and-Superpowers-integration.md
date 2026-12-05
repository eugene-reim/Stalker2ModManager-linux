---
id: TASK-28
title: Optimize agent orchestration, context usage and Superpowers integration
status: In Progress
assignee: []
created_date: '2026-12-05T10:09:31Z'
updated_date: '2026-12-05T11:22:21Z'
labels: []
dependencies: []
references:
  - AGENTS.md
  - .opencode/agents/orchestrator.md
  - .opencode/skills/s2mm-task/SKILL.md
  - docs/README.md
  - scripts/workflow-surface.test.mjs
  - decision-15
modified_files:
  - AGENTS.md
  - .opencode/agents/implementer.md
  - .opencode/agents/orchestrator.md
  - .opencode/agents/reviewer.md
  - .opencode/agents/verifier.md
  - .opencode/commands/check.md
  - .opencode/commands/handoff.md
  - .opencode/commands/rebuild.md
  - .opencode/commands/rebuild-status.md
  - .opencode/commands/review.md
  - .opencode/commands/start.md
  - .opencode/skills/s2mm-task/SKILL.md
  - .opencode/skills/s2mm-done/SKILL.md
  - >-
    backlog/decisions/decision-15 -
    Register-delegated-file-changes-at-work-package-boundaries.md
  - docs/README.md
  - opencode.json
  - scripts/workflow-surface.test.mjs
priority: high
type: chore
ordinal: 27000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Two measured OpenCode sessions demonstrated excessive primary-agent context growth, repeated skill loading, frequent compaction and inefficient delegation. Optimize the existing workflow established by TASK-25, TASK-26 and PR #54 without weakening development quality, safety or verification gates. Scope is limited to AI workflow configuration, instructions, documentation and regression tests.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Specialized agents are registered with the intended models, roles and permissions.
- [ ] #2 The orchestrator delegates implementation, independent review and verification without performing source changes inline.
- [ ] #3 Superpowers v7.0.2 methodology and mandatory quality gates are preserved.
- [ ] #4 Backlog remains the canonical source of plans, decisions and durable progress.
- [ ] #5 Groma task links and architecture maintenance remain consistent with delegated execution.
- [ ] #6 Workflow rules have a single canonical owner without contradictory instructions.
- [ ] #7 Compaction and handoff recovery preserve completed packages, pending work and applicable verification evidence.
- [x] #8 Workflow documentation and regression tests cover the updated agent architecture.
- [ ] #9 Required checks pass and the change satisfies the independent PR review gate.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Relevant /check commands pass with quoted result lines
- [x] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
## Goal

Reduce primary-agent context growth, repeated work, compaction
and quota consumption while preserving development quality.

## Constraints

- Workflow configuration, documentation and tests only.
- Preserve TASK-25, TASK-26 and decisions 11-13.
- Keep Superpowers pinned at v7.0.2 (22f0b46).
- No plugin fork or global configuration changes.
- No application changes or AppImage rebuild for this task.
- Preserve all safety, review and verification gates.
- One canonical owner per rule and one PR for this task.

## Implementation packages

### 1. Consolidate role boundaries

- Review the existing orchestrator, implementer, reviewer
  and verifier definitions.
- Remove duplicated workflow instructions.
- Keep AGENTS.md as a compact shared router.
- Keep orchestration rules in the orchestrator definition.
- Validate role-specific permissions and model routing.
- Support model escalation and strong whole-branch review.
- Preserve Build as an explicitly selected fallback.

### 2. Integrate Superpowers

- Extend the existing s2mm-task compatibility table instead
  of introducing a second workflow skill.
- Preserve SDD preflight, scoped assignments, standard
  report statuses, independent spec and quality review,
  fix-loop escalation and whole-branch review.
- Use Backlog as the canonical plan and progress ledger.
- Retain ignored SDD scratch files for briefs, reports
  and review packages when useful.
- Pass artifact paths instead of large inline outputs.
- Reconcile native worktree and session tools with SDD.
- Never fall back silently to editing the primary checkout.

### 3. Integrate Backlog and Groma

- Keep the orchestrator as the sole Backlog writer.
- Record planned references before dispatch.
- Workers report changed paths and affected components.
- Explicitly adapt Groma file registration to integrated
  work-package boundaries; register changes before the
  next package starts.
- Preserve immediate bookkeeping for structural Groma
  operations and all existing modified-file entries.
- Use targeted Groma navigation for architecture research.
- Validate map findings against source code.
- Record the approved registration policy as a durable
  decision through the Backlog CLI.

### 4. Optimize context and recovery

- Reduce startup output and unnecessary skill loading.
- Keep full build logs, diffs and reports outside the
  orchestrator context.
- Record package identity, base, head, worker session ID,
  review status and applicable evidence in Backlog.
- Reconcile recorded and live worker state after compaction.
- Resume existing workers for related review fixes.
- Do not redispatch completed or still-running work.
- Preserve unfinished work through handoff.

### 5. Documentation and regression tests

- Update docs/README.md and the artifact matrix.
- Extend existing workflow and memory contract tests.
- Test role routing, permission configuration, rule
  ownership, recovery and preservation of quality gates.
- Do not weaken existing regression assertions.

### 6. Verification and integration

- Validate resolved agent configuration without LLM calls.
- Perform a bounded live delegation and worktree smoke test
  before claiming runtime behavior is verified.
- Verify report delivery, worker continuation and isolation.
- Run the canonical /check commands.
- Review the exact final commit range independently.
- Resolve blocking findings and obtain a passing verdict.
- Merge through the existing reviewed PR gate.

## Post-merge validation

Return to TASK-1, restore its preserved handoff state and
measure the next controlled session using the new workflow.

Compare primary-agent context, model distribution, tool
calls, skill reloads, compaction, quota usage and verified
work completed against both previous experiments.

Do not claim quota savings without measured evidence.

Clarification to package 4: durable package identities, commit ranges, review status and verification evidence belong in Backlog. Machine-specific worker session IDs and absolute worktree paths belong in local recovery state.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Initial V2 changes completed through step 41. Four custom agents registered successfully. Command routing and intermediate verification responsibilities updated. All 14 workflow and memory tests passed. Reviewed TASK-25, TASK-26, decisions 11-13, installed Superpowers skills and Groma guides. Further consolidation and runtime validation pending.

Consolidated role boundaries and Superpowers compatibility. Retained SDD scratch artifacts and original quality gates. Adapted Groma file registration to integrated worker-package boundaries while preserving immediate registration for direct and structural changes. Machine-specific session IDs and worktree paths belong in local recovery state, not public Backlog records.

Correction: the initial Groma adaptation attempt failed before writing files. The corrected patch was applied and all 14 workflow and memory tests passed.

Accepted decision-15 records the delegated Groma registration policy. Created through the Backlog CLI in a temporary detached worktree to avoid collision with decision-14 on the TASK-1 branch. Backlog doctor passed and the temporary worktree was removed.

Updated startup and recovery instructions. Startup checks STATE against the current branch and loads a bounded ready-task shortlist only when selecting new work. Recovery separates durable Backlog progress from machine-local worker state. SDD scratch editing is permitted for the orchestrator. All 14 existing workflow and memory tests passed; live recovery validation is pending.

Configured the orchestrator as the project default agent and documented authorized model escalation. Resolved agent registration and model availability verified. Recovery instructions account for parent-session ownership of child sessions. All 14 existing workflow and memory tests passed. Live delegation remains unverified.

Pinned SDD workspace, task-brief and exact-range review-package smoke tests passed. Git state remained unchanged. Added 12 V2 regression tests; all 26 workflow and memory tests passed. Legacy approved plans can be projected into numbered scratch packages without restarting planning. Canonical project checks passed. Live agent delegation and recovery validation remain pending.

Canonical verification: npm run check passed with 42 tests, 0 failures; version 0.3.1 consistent across 6 files. Rust: 166 unit tests passed, 4 ignored, 9 integration tests passed, 1 overlay VFS test passed, 0 failures. Nexus cargo check finished successfully. Bounded Backlog query and backlog doctor passed. No application or localization changes; AppImage rebuild is not applicable.

Initial V2 startup smoke test confirmed automatic orchestrator selection with GPT-6.2 Sol Medium. Startup consumed 11 model steps, 10 tool calls, 55701 uncached input tokens and 185856 cache-read tokens. Three shell permission prompts and unnecessary task skill loading were observed. Relaxed orchestrator shell defaults while retaining explicit deny rules, narrowed task skill activation and added a regression test. Runtime retest pending.

Startup retest on e94b890 succeeded in 20.1 seconds with 5 model steps, 4 tool calls, zero skill loads and zero permission prompts. Stats delta: 20109 uncached input and 65792 cache-read tokens. Total input volume decreased by 16.8% relative to V1. Startup correctly rejected stale STATE from another branch. Fixed ambiguous unlabeled ready-task counts. Delegation and recovery smoke tests remain pending.

Live delegation smoke on 409df61 confirmed native worktree isolation, Terra Medium implementer routing, asynchronous result delivery, ignored SDD reports and continuation of the same child session. Two isolated commits were independently verified; primary checkout remained unchanged. Combined delegation and continuation: Sol 13 steps, 391588 total input tokens; Terra 13 steps, 266610 total input tokens. Mean Sol input per step: 30122 tokens. Reviewer successfully accessed all three shared SDD artifacts but independent Git verification was blocked by shell permissions. Extended the read-only command allowlist and added a regression test. Reviewer retest, verifier, model escalation and recovery validation remain pending.
<!-- SECTION:NOTES:END -->
