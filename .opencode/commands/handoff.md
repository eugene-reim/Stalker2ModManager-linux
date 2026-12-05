---
description: Persist progress and hand off the current session
---

Prepare a compact handoff for a fresh session.

A handoff does not imply task completion.
Do not start new work or repeat successful verification.

Collect available specialist reports and reconcile worker status.
Preserve durable package progress, commit ranges and evidence in
Backlog. Keep session IDs, absolute worktree paths, pending file
lists and background operation details in local STATE.
Do not report pending results as verified.

Do not spawn new specialists during handoff. Preserve unfinished
work and its exact continuation instructions.

Load the `s2mm-task` skill if its body is not already
available in context.

1. Inspect the current Git state and active Backlog task.
   Reuse existing observations when they are still valid.

2. For unfinished tasks:
   - follow `backlog instructions task-execution`;
   - preserve the approved plan and current status;
   - append concise implementation notes;
   - record completed work, changed files, verification
     evidence, pending acceptance criteria and blockers;
   - record the exact next action;
   - keep the task open.

3. For completed tasks:
   - follow `backlog instructions task-finalization`;
   - check only proven items:
     `backlog task edit <id> --check-ac <n> --check-dod <n>`;
   - confirm the recorded plan matches the solution;
   - append missing verification evidence;
   - write `--final-summary` with the PR reference and result;
   - run `backlog doctor`;
   - move to Done only when all completion and review
     gates are satisfied.

4. Record durable decisions as `backlog decision` records
   with context, decision, consequences and alternatives.
   Reference their IDs from STATE.
   Supersede changed records with `--superseded-by`.

5. Update `docs/STATE.md` as a compact current snapshot:
   - current local date and time;
   - branch, HEAD, PR and working tree state;
   - active task, current phase and package;
   - unfinished worker session IDs, worktrees, pending paths
     and background operations when present;
   - relevant runtime state and decisions;
   - latest applicable verification evidence;
   - remaining work, blockers and exact next action;
   - relevant gotchas.

   Preserve the `## Decisions` section with only relevant
   decision IDs, formatted as `- decision-N — summary`.
   Include `backlog decision list --plain` and
   `backlog decision view decision-N --plain` for full records.

   STATE is not a chronology. Remove obsolete history
   already recorded in PRs, tasks and decision records.
   Preserve unresolved findings before removing old notes.
   Aim for 40-60 lines without losing essential information.

6. Update `AGENTS.md` only if durable conventions,
   commands or architecture changed.
   Preserve its existing size constraint.

7. Run only read-only verification commands.
   Do not run builds, tests or installs.
   Only the documentation and Backlog updates described
   above are permitted. Do not modify implementation files.

8. Do not stage, commit, push or merge anything.

If `command -v backlog` fails, prepend
`$HOME/.npm-global/bin` to PATH.

Report changed files, active task status, remaining
blockers and the exact instruction for the next session.
