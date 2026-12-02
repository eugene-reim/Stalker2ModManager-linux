---
description: Hand off the session with STATE, BACKLOG and WORKLOG up to date
---

Close out the current session.

1. Update `docs/STATE.md` as the current snapshot: branch and HEAD, active
   work, decisions, what was verified, next steps and gotchas. Set its
   `Updated:` line to the current local date and time.
2. In `docs/architecture/05-BACKLOG.md`, mark completed items DONE and move the
   next step to the top of the remaining work. This is the only future-work
   list; do not create another.
3. If work completed, add a dated entry at the top of `docs/WORKLOG.md` with
   what changed, decisions, files touched, verification and follow-ups.
4. Run read-only checks only (`git status`, `git log`, `git diff`, file reads).
   Do not run builds, tests, installs or anything that changes the tree.
5. Do not commit, stage, push or merge anything.
6. Report the exact files changed and the checks you used.
