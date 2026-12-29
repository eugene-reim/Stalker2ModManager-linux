---
description: Load live S2MM state and next step
---

Read-only startup. Reconcile current branch, HEAD, working tree and the active
GitHub issue with your per-session state file if present.
Treat a mismatched snapshot as historical.
Run `node scripts/s2mm-claim.mjs status` for active claims and
`node scripts/s2mm-claim.mjs preflight <issue>` (read-only) for the active or
selected issue; show its claim, branch, worktree and PR conflicts.
Never claim or release an issue here.
Do not load `s2mm-task` or implementation skills.

Reuse the collected Git output. Query Project #6 only for current work; when
selecting new work, show at most five Ready/Backlog candidates and check their
dependencies before activation. Do not read unrelated issue histories.

Report branch/PR, active issue, last applicable verification, runtime status
when relevant, blockers and exact next action. Mark unknowns explicitly.
Do not start implementation or modify state.

!`git status --short --branch`
!`git log -1 --oneline`
!`node scripts/s2mm-claim.mjs status`
!`gh project item-list 6 --owner eugene-reim --limit 100 --format json --jq '[.items[] | select(.status=="In Progress" or .status=="Verification") | {number:.content.number,title,status,priority}]'`
