# S2MM plan / architecture docs

This is the project's external memory. Two kinds of documents must be kept
apart.

## Tracked (in Git) — canonical project memory

- `README.md` — this file: document map and reading order.
- `05-BACKLOG.md` — the only list of future work and priorities.

Only these two documents are canonical architectural project memory in the
public repository. The tracked workflow baseline (`AGENTS.md`,
`.opencode/commands/`, `.opencode/skills/`, `opencode.json`) is canonical too,
but it is working rules, not architectural memory.

The AI workflow standard is `docs/ai-workflow/README.md`: it maps every
AI-facing artifact, the tracked/local split, lifecycle, naming and language
policy.

## Local (not in Git) — state and research

- `docs/STATE.md` — current snapshot: branch, HEAD, active work, next step.
- `docs/WORKLOG.md` — chronological record of completed work.
- `00-CONTEXT.md`, `01-MO2-ARCHITECTURE.md`, `02-TARGET-ARCHITECTURE.md`,
  `03-DEBUG-VERIFICATION.md`, `04-GIT-WORKFLOW.md`, `06-HANDOFF.md`,
  `07-FORK-I18N-RELEASES.md`, `08-OTA-UPDATES.md` — historical research and
  snapshots of earlier decisions.

These files exist only on the developer's machine. They are not a guide to
action until they are separately sanitized and moved into Git.

## Reading order when resuming work

In a local checkout:

1. `docs/STATE.md` — where we are now.
2. The top two `docs/WORKLOG.md` entries — what just happened.
3. `docs/architecture/05-BACKLOG.md` — what to do next.

In a fresh public clone `STATE.md` and `WORKLOG.md` do not exist: start with
this `README.md`, then read `05-BACKLOG.md`.

`STATE` is "now", `BACKLOG` is "next", `WORKLOG` is "history".
