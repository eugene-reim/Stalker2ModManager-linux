---
id: TASK-28
title: Optimize agent orchestration, context usage and Superpowers integration
status: Done
assignee: []
created_date: '2026-12-05T10:09:31Z'
updated_date: '2026-12-05T14:01:56Z'
labels: []
dependencies: []
references:
  - AGENTS.md
  - .opencode/agents/orchestrator.md
  - .opencode/skills/s2mm-task/SKILL.md
  - docs/README.md
  - scripts/workflow-surface.test.mjs
  - decision-15
  - .opencode/agents/reviewer.md
  - .opencode/commands/release.md
  - opencode.json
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
  - .opencode/commands/release.md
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
- [x] #1 Specialized agents are registered with the intended models, roles and permissions.
- [x] #2 The orchestrator delegates implementation, independent review and verification without performing source changes inline.
- [x] #3 Superpowers v7.0.2 methodology and mandatory quality gates are preserved.
- [x] #4 Backlog remains the canonical source of plans, decisions and durable progress.
- [x] #5 Groma task links and architecture maintenance remain consistent with delegated execution.
- [x] #6 Workflow rules have a single canonical owner without contradictory instructions.
- [x] #7 The validated same-parent compaction recovery path with idle workers preserves completed packages, pending work, and applicable verification evidence; the documented handoff procedure identifies the state required for recovery.
- [x] #8 Workflow documentation and regression tests cover the updated agent architecture.
- [x] #9 Required checks pass and the change satisfies the independent PR review gate.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Relevant /check commands pass with quoted result lines
- [x] #2 Tests added or updated for behavior changes
- [x] #3 Change merged through the reviewed PR gate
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

### Task 7: Simplify role permissions under the approved trust model

Ruling: user approved instruction-led separation of duties to favor agent autonomy, context and quota efficiency, minimal routine approvals, and unchanged quality. This supersedes hardening the Git adapter and enforcing role-specific command/skill allowlists. It does not supersede any safety, worktree, review, recovery or quality gate. This is a trusted workflow, not an OS sandbox.

- [ ] In the existing isolated task-28-final-review-fix worktree at clean base d61839b0f922f76304c91d428506914e9d0728e3, inspect role configuration, workflow tests, and exact references. Preserve the old commits; do not rewrite history.
- [ ] Adjust scripts/workflow-surface.test.mjs to verify the new contract (routine Reviewer reads without required confirmation, instruction-led Orchestrator delegation, and retained direct-edit denial and no recursive delegation for specialists); preserve release routing, role/model, recovery, isolation, safety, and other unrelated coverage. Remove assertions exclusive to abandoned restrictions. Run a focused red test where meaningful.
- [ ] Remove scripts/reviewer-git.mjs, scripts/reviewer-git.test.mjs and adapter-only references. Simplify .opencode/agents/reviewer.md and .opencode/agents/orchestrator.md: remove special Reviewer Git allowlists and approval prompts for routine reads; remove Orchestrator npm/npx/cargo and individual skill denials. Keep delegation and read-only review duties in instructions; retain direct-edit deny for Reviewer and Verifier, no specialist recursive delegation, game-file safety/confirmation, and worktree isolation. Do not add a replacement adapter, new security mechanisms, dependencies, app changes, or global config changes. Keep corrected /release verifier-child routing, configured models, Superpowers, Backlog, Groma, recovery and all quality gates.
- [ ] Run node --test scripts/workflow-surface.test.mjs plus any other focused workflow tests directly affected; record exact commands, exit codes, test counts, and diff checks. No full /check, release, push or merge in this package. Return one local commit, path list and affected Groma components, and stop. Independent exact-range review is required before integration; no review dispatch in this implementation turn.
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

Independent whole-branch review 13155f5..043ded8: Ready to merge: With fixes. Approved single final-review fix wave, base 043ded8: restrict reviewer Git permissions with behavioral read/deny checks, and restore /release routing without broad npm access or a real release. Compaction recovery (Important #3) stays open for a separate live experiment. Minor finding (decision-15 line 30 blank EOF line, generated by Backlog CLI) remains open for explicit pre-merge disposition; no manual edit. Independent scoped re-review required before integration.

Final-review fix wave at base 043ded8: BLOCKED, no commit and no changed paths to register. Implementer identified OpenCode v2.4.4; version-matched behavioral fixtures for reviewer Git permissions and release routing were not established. Temporary source-text-only routing probe exited 1 (# pass 0, # fail 1) and was removed; it does not satisfy behavioral coverage. Both findings remain open, no fix range exists for scoped re-review, and nothing was integrated.

Approved continuation of the same final-review fix wave at 043ded8: use a narrow validated read-only Git adapter and automated behavior tests in temporary Git repositories; prefer native /release verifier child routing and test its configuration without running a release. The implementer need not establish live OpenCode fixtures. Live permission and safe temporary command routing checks remain pending until after independent scoped re-review. No integration before review.

Final-review fix wave continuation produced isolated commit range 043ded8..4d02674 (DONE_WITH_CONCERNS, pending independent scoped re-review; not integrated). Targeted node --test scripts/reviewer-git.test.mjs scripts/workflow-surface.test.mjs: exit 0, # tests 26, # pass 26, # fail 0. Changed paths pending integration registration: .opencode/agents/reviewer.md, .opencode/commands/release.md, scripts/workflow-surface.test.mjs, scripts/reviewer-git.mjs, scripts/reviewer-git.test.mjs. No mapped Groma components identified. Live OpenCode permissions and safe release routing checks remain pending after review; no release was run.

Independent scoped re-review 043ded8..4d02674: release routing ADDRESSED in configuration (live smoke pending); reviewer permissions NOT ADDRESSED (trusted execution and Git side effects); new Important finding: exact repo-native commit OID validation incomplete. Approved same-wave correction based on 4d02674: reviewer and adapter only, including ask for wildcard shell commands, shared-object inspection from trusted primary checkout, no lazy fetch or status, native-width existing commit IDs and behavioral regressions. Do not reopen release implementation or integrate before independent re-review.

Scoped reviewer/adapter correction produced isolated range 4d02674..d61839b (DONE_WITH_CONCERNS, independent re-review pending). Targeted node --test scripts/reviewer-git.test.mjs scripts/workflow-surface.test.mjs: exit 0, # tests 30, # pass 30, # fail 0; diff checks exit 0. Changed .opencode/agents/reviewer.md and the adapter and two test files already in the pending fix-wave path list. Release untouched; no mapped Groma components identified. Live OpenCode approval behavior and release routing are pending; neither commit integrated.

Live same-parent compaction recovery passed for idle workers: reconciled completed packages, child sessions, worktrees, applicable verification evidence and next action against STATE, Backlog, Git and OpenCode without repeating delegation. Context decreased from 89.5k to 54.5k (user-observed measurement). Compaction with an active worker was not tested. Starting independent scoped re-review of 4d02674..d61839b on GPT-6.2 Sol High (user-authorized override for permission and Git trust-boundary changes); unchanged release routing remains out of scope. No integration before review.

Independent scoped re-review 4d02674..d61839b (GPT-6.2 Sol High): trusted execution/Reviewer permissions ADDRESSED under the approved procedural, non-sandbox boundary; exact commit identity ADDRESSED; Git side effects NOT ADDRESSED. Reviewer identified missing lazy-fetch protection before Git 2.45 and a remaining diff-prefetch path in 2.45.0; the existing fixture on Git 2.56.1 covers missing commits, not missing blobs during diff. New Important: regression test assumes compatible Git with no CI minimum enforced; hosted version not verified. New Minor, open: promisor fixture does not handle checkout paths with spaces. Fix round: Findings remain open. No tests rerun, no integration; unchanged /release not re-reviewed. Live OpenCode approval and routing checks still pending. Stop after the verdict; no additional fix dispatch authorized.

User-approved architecture change: replace command/skill permission micromanagement with trusted instruction-led role separation, preserving named safety and quality controls. Cancel further Git adapter work; existing implementer delivered and is idle, base d61839b preserved. The previous trusted-copy/OID/lazy-fetch/test compatibility and fixture path findings belong to the superseded adapter approach; do not treat them as fixed or authorize integration until the removal/simplification is independently reviewed. Release routing stays intact; its live smoke and the decision-15 finding remain open. Same-parent compaction evidence remains applicable to the observed idle-worker recovery only.

Task 7 implementation DONE; isolated clean range d61839b..da11a3f, pending independent exact-range review, not integrated. Modified .opencode/agents/orchestrator.md, .opencode/agents/reviewer.md and scripts/workflow-surface.test.mjs; removed scripts/reviewer-git.mjs and scripts/reviewer-git.test.mjs. No mapped Groma owners; defer modified-file registration to integration and use net branch changes. node --test scripts/workflow-surface.test.mjs RED exit 1 (# pass 20, # fail 2), GREEN exit 0 (# tests 22, # pass 22, # fail 0); node --test scripts/memory-surface.test.mjs exit 0 (# tests 7, # pass 5, # fail 0, # skipped 2); committed diff check exit 0. No live permission verification, full check, release or review in this package. Trust model is procedural, not an OS sandbox.

User authorized independent net-state review of 043ded8..da11a3f by configured Reviewer GPT-6.1 Terra Medium, against the instruction-led trust model (supersedes adapter). If positive, integrate, register net files and delegate canonical /check of integrated HEAD. No PR, release or merge. Existing successful smoke tests will not be repeated.

Independent Terra Medium review of exact net range 043ded8..da11a3f: Spec compliant; Task quality: Approved; Exact-range package verdict: Positive. Critical/Important/Minor: none. This is not a PR merge-readiness verdict. Proceed only with authorized local integration and canonical /check; no PR, release or merge.

Net package 043ded8..da11a3f integrated locally without merge; exact HEAD da11a3f194ab479e1343867f8af06f01d9fe7cee. Registered four net workflow paths while preserving earlier modified-file entries. Adapter-only paths have no net change. Canonical /check pending on integrated HEAD.

Canonical /check passed on integrated da11a3f194ab479e1343867f8af06f01d9fe7cee (verifier report, all three commands exit 0). npm run check: ✓ built in 1.74s; version 0.3.1 is consistent across 6 files. cargo test --locked --manifest-path src-tauri/Cargo.toml: test result: ok. 166 passed; 0 failed; 4 ignored; 0 measured; 0 filtered out; finished in 0.01s; other groups 0, 9, 1, 0 passed, all 0 failed. cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml: Finished `dev` profile [unoptimized + debuginfo] target(s) in 0.18s. Non-blocking unused-variable warning for path in cargo test. No smoke reruns, PR, release or merge. Positive exact-range package review is not the final PR merge gate; task remains In Progress.

Pre-final-review acceptance audit: AC1 is evidenced at the configured model/role/permission contract level by resolved registrations, workflow regressions and approved net review 043ded8..da11a3f; final live permission behavior was not exercised. AC2 is evidenced by the isolated Implementer deliveries, independent Reviewer reports and integrated Verifier report. AC3 is evidenced by pinned SDD artifact smoke, canonical /check and retained gate coverage. AC4 is evidenced by this task ledger and the Backlog CLI record; AC5 by decision-15, package-boundary modified-file registration and prior Backlog doctor. AC6 is evidenced by workflow ownership consolidation, routing regressions and scoped net review; AC8 was already checked. AC7 remains open for the full recovery criterion: same-parent recovery with idle workers passed (89.5k to 54.5k); recovery with an active worker and fresh-parent handoff were not exercised end-to-end. AC9 remains open pending whole-branch /review. DoD3 is not applicable (no UI/i18n change), DoD4 is unmet (no PR or merge authorized). Safe live /release routing has not been exercised; do not run a real release. Previous decision-15 line 30 blank EOF finding is Backlog CLI-generated formatting only; proposed non-blocking disposition: leave generated file intact, subject to independent review. Previous adapter-only findings are obsolete under the approved instruction-led trust model (not a system sandbox).

User-approved acceptance clarification: role separation is instruction-led, not a technical sandbox. Same-parent compaction with idle workers was validated (89.5k to 54.5k); the fresh-parent/automatic handoff procedure is documented, not exercised end to end. Active-worker recovery, automatic/fresh-parent handoff, final live OpenCode permissions and live Verifier-child /release routing are not verified; practical V2 use is the venue for those checks. No real release was run. Accepted nonblocking findings: Backlog CLI-generated blank EOF line at decision-15:30 and existing Rust unused-variable warning for path. The i18n DoD item is not applicable: workflow-only change, no locale keys changed.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
TASK-28 delivered trusted, instruction-led agent orchestration with independent review, required checks, game-file safety, worktree isolation, Backlog/Groma and documented recovery. PR #55 was squash-merged as 6226d1fc9cf7399010738174c615598a161c6889. Independent review of 13155f5..b43c811 on GPT-6.2 Sol High: Ready to merge: Yes. Required GitHub check: pass (2m4s). Canonical /check at da11a3f: all three commands exited 0; npm built in 1.74s and version 0.3.1 was consistent across 6 files, Rust had 176 passed / 0 failed / 4 ignored, and Nexus check finished in 0.18s. Untested live scenarios and accepted findings are documented in the implementation notes.
<!-- SECTION:FINAL_SUMMARY:END -->
