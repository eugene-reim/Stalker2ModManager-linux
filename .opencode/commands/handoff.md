---
description: Hand off the session with STATE and BACKLOG up to date
---

Close out the current session.

1. Update `docs/STATE.md` as the current snapshot: branch and HEAD, active
   work, decisions, what was verified, next steps and gotchas. Set its
   `Updated:` line to the current local date and time.
2. Mark completed tasks done on the `backlog/` board:
   `backlog task edit <id> -s Done --final-summary "<PR reference and
result>"`. The board is the only future-work list; do not create another.
3. If work completed, add a dated entry at the top of `docs/WORKLOG.md` with
   what changed, decisions, files touched, verification and follow-ups.
4. Update `AGENTS.md` if conventions, commands or architecture changed.
5. Run only read-only checks (`git status`, `git log`, `git diff`, file reads);
   do not run builds, tests or installs. The edits in steps 1–4 are the only
   allowed writes.
6. Do not commit, stage, push or merge anything.
7. Report the exact files changed and the checks you used.
