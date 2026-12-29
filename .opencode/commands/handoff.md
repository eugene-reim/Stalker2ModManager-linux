---
description: Persist progress for a fresh session
---

Reconcile existing worker reports, Git and the active issue. Do not dispatch
new workers or repeat successful checks.

- Record durable package progress, review verdicts, relevant test evidence,
  remaining criteria, blockers and exact next action in the GitHub issue.
  Keep unfinished work open. Follow s2mm-task for lifecycle changes.
- Update only your own per-session state file at
  `<git-common-dir>/s2mm/sessions/<sessionId>.md` with branch/HEAD, issue,
  phase, pending worker IDs, worktree paths, scratch artifacts and relevant
  decision IDs. Keep it compact, not a chronology; never overwrite another
  session's file and do not publish machine-specific details. This file is
  for same-session recovery after compaction or resume. A fresh parent session
  after handoff cannot rely on it; it recovers from GitHub issue progress,
  recorded commits, branches/worktrees and reports.
- Preserve unfinished work and unresolved findings. Do not claim completion
  unless all applicable gates passed. Do not stage, commit, push or merge.
- Post a short release comment on the issue, then release the local claim with
  `node scripts/s2mm-claim.mjs release <issue>` using your own session ID.
  Preserve the branch and worktree when work is unfinished.

Report current status and exact continuation instructions.
