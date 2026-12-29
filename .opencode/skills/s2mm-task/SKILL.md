---
name: S2MM task
description: Use for GitHub issue lifecycle, approved SDD work and project-specific Superpowers adaptations. Not required for read-only startup.
---

# S2MM task

GitHub Issues own scope, acceptance criteria, approved plans and durable progress.
Project #6 owns delivery Status and Priority; Milestone owns release scope.
Only the primary agent updates issues, board fields and decisions.

## Superpowers compatibility

Use pinned Superpowers v7.0.2 (22f0b46) as written except these project adaptations.

- brainstorming and writing-plans: store the approved design and plan in the
  issue body, with numbered `### Task N: Title` packages; retain history in
  issue comments. Do not create a second canonical plan.
- using-superpowers: load applicable skills for the current phase only.
- using-git-worktrees: use native worktree tools; isolation is required.
- subagent-driven-development: preserve independent specification and quality
  review, fix-loop, worktree confirmation and package evidence. Materialize
  only the approved plan into a temporary projection in ignored
  `.superpowers/sdd/`; for existing plans without Task headings, project
  remaining approved work only. Run SDD scripts against the primary checkout
  and share absolute scratch artifact paths, not full plans or raw reports.
  Replace progress.md ledger operations with GitHub issue comments.
- executing-plans: explicit Build fallback only.
- requesting-code-review and finishing-a-development-branch: use /review for
  whole-branch review and follow the AGENTS.md merge gate.

## Issue lifecycle

1. Search for duplicates with `gh issue list --state all --search "<query>"`.
   View the issue with `gh issue view <number>`. Check native dependencies with
   `gh api repos/eugene-reim/Stalker2ModManager-linux/issues/<number>/dependencies/blocked_by`.
2. Review dependencies, acceptance criteria and status. An unresolved
   prerequisite blocks activation. Only the primary agent creates tasks with
   user approval.
3. After steps 1-2 confirm the issue is eligible and unblocked: before Status
   In Progress, branch or worktree creation, or code, run
   `node scripts/s2mm-claim.mjs preflight <issue>` and
   `node scripts/s2mm-claim.mjs claim <issue> --branch <branch> --worktree
   <path>` with your own `OPENCODE_SESSION_ID`, then post the issue comment
   `claimed locally; branch <branch>`. Stop on preflight or claim conflicts.
   New branches use `feat/<issue>-slug`, `fix/<issue>-slug`,
   `chore/<issue>-slug`, `docs/<issue>-slug` or `release/<issue>-slug`;
   worktree directories contain `<issue>-slug`.
4. Set Project #6 Status to In Progress and preserve Priority/Milestone.
   Use `gh project item-list 6 --owner eugene-reim --limit 100 --format json`,
   `gh project field-list 6 --owner eugene-reim --format json` and
   `gh project item-edit` with the returned IDs when changing fields.
   When creating a new issue, add it with `gh project item-add 6 --owner
   eugene-reim --url <issue-url>`. Never modify Project #4.
5. Save approved scope and plan in the issue body. Preserve existing
   acceptance criteria, metadata and history; record changes in comments.
6. At each package boundary record commit range, changed paths, review
   verdicts, exact test evidence, blockers and next action in an issue comment.
   Keep session IDs, scratch paths and pending operations in per-session state
   at `<git-common-dir>/s2mm/sessions/<sessionId>.md` for same-session
   recovery after compaction or resume; never write a shared snapshot or
   another session's file.
7. Move to Verification after implementation. Check only acceptance criteria
   supported by evidence; reconcile plan deviations. Close the issue and mark
   Done only after applicable /check, runtime checks and reviewed PR merge.
   Add the PR reference and final evidence. On handoff, merge or completion
   post a short release comment and run
   `node scripts/s2mm-claim.mjs release <issue>`. No duplicate progress ledger.

## Recovery

Reconcile live Git, issue progress and worker status before dispatch.
Check `node scripts/s2mm-claim.mjs status` and any claim for the active issue
before resuming; do not claim another session's issue automatically.
Takeover or `node scripts/s2mm-claim.mjs release <issue> --force` is manual
only on explicit maintainer confirmation recorded in the issue; there is no
TTL or auto-expiry. Local claims under `<git-common-dir>/s2mm/` and the
per-session state files `sessions/<sessionId>.md` are local coordination only;
never publish session IDs, personal paths or machine details to GitHub.
Use /handoff if interrupted; preserve unfinished worktrees and the exact next
action. A fresh parent session after handoff recovers from the GitHub issue,
recorded commits, branches/worktrees and reports, not another session's
private state file, whose ID it does not know; a session state file is only
for same-session recovery after compaction or resume. Durable decisions are in
docs/decisions/. A recorded decision is not authorization. Never publish
credentials, personal paths or raw logs.
