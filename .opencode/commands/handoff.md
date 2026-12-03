---
description: Hand off the session with STATE and the board up to date
---

Close out the current session. Load the `s2mm-task` skill and follow
`backlog instructions task-finalization`.

1. Update `docs/STATE.md` as the current snapshot: branch and HEAD, active
   work, decision IDs, what was verified, next steps and gotchas. Set its
   `Updated:` line to the current local date and time.
2. For every completed task, finish it on the board with evidence:
   - check only proven items: `backlog task edit <id> --check-ac <n> --check-dod <n>`;
   - append what changed and how it was verified: `--append-notes`;
   - confirm the recorded plan matches the solution;
   - write `--final-summary` with the PR reference and result;
   - run `backlog doctor`, then `backlog task edit <id> -s Done`.
     If `command -v backlog` fails, prepend `$HOME/.npm-global/bin` to `PATH`.
3. Record durable decisions made this session as `backlog decision` records
   (context, decision, consequences, alternatives) and reference their IDs from
   STATE. Supersede a changed record with `--superseded-by`. Do not write a
   separate chronology; history lives in PRs, task summaries and decisions.
4. Update `AGENTS.md` if conventions, commands or architecture changed.
5. Run only read-only checks (`git status`, `git log`, `git diff`, file reads);
   do not run builds, tests or installs. The edits in steps 1–4 are the only
   allowed writes.
6. Do not commit, stage, push or merge anything.
7. Report the exact files changed and the checks you used.
