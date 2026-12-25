---
description: Persist progress for a fresh session
---

Reconcile existing worker reports, Git and the active issue. Do not dispatch
new workers or repeat successful checks.

- Record durable package progress, review verdicts, relevant test evidence,
  remaining criteria, blockers and exact next action in the GitHub issue.
  Keep unfinished work open. Follow s2mm-task for lifecycle changes.
- Update ignored docs/STATE.md with branch/HEAD, issue, phase, pending worker
  IDs, worktree paths, scratch artifacts and relevant decision IDs only.
  Keep it compact, not a chronology; do not publish machine-specific details.
- Preserve unfinished work and unresolved findings. Do not claim completion
  unless all applicable gates passed. Do not stage, commit, push or merge.

Report current status and exact continuation instructions.
