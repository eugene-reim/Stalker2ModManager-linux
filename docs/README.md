# S2MM AI workflow standard

## Purpose

S2MM is developed with AI assistance. This document is the canonical map of
every AI-facing artifact: where it lives, whether it is tracked in Git or local,
how it moves through the workflow, and which language it uses. `AGENTS.md`
remains the entry point for rules and gates; this document is the reference for
artifact locations, tracked/local status and lifecycle.

## Canonical entry points

| Path               | Role                                             | Status  |
| ------------------ | ------------------------------------------------ | ------- |
| `AGENTS.md`        | Project rules and gates for every agent          | Tracked |
| `backlog/`         | Tasks, decisions and drafts; the only work queue | Tracked |
| `groma/`           | The groma.md architecture map                    | Tracked |
| `docs/STATE.md`    | Current local snapshot (branch, work, next step) | Local   |
| `docs/README.md`   | Document map, reading order and this standard    | Tracked |
| `docs/BEHAVIOR.md` | Product behavior and data locations              | Tracked |

`STATE` is now, the `backlog/` board is next, and decision records are durable
history. Start with `STATE` when it exists, then the board, then the decisions
when the board points at them. The groma map reads the board through the
bundled Backlog.md work source (`groma plugin list`).

## Artifact matrix

### Tracked and reviewed in Git

| Path                                 | Purpose                                                                                        |
| ------------------------------------ | ---------------------------------------------------------------------------------------------- |
| `AGENTS.md`                          | Agent rules, planning protocol, review and merge gate                                          |
| `opencode.json`                      | OpenCode project configuration                                                                 |
| `.opencode/commands/*.md`            | Project commands such as `/start`, `/check`, `/review`                                         |
| `.opencode/skills/*/SKILL.md`        | Project skills: `s2mm-task` (task lifecycle), `s2mm-done` (verification), game test, VFS debug |
| `.opencode/plugins/state-context.js` | Project plugin: STATE injection after compaction                                               |
| `backlog/`                           | The Backlog.md board: the only future-work list                                                |
| `groma/`                             | The groma.md architecture map (C4, OKF Markdown)                                               |
| `docs/README.md`                     | AI workflow standard and artifact map                                                          |
| `docs/BEHAVIOR.md`                   | Product behavior and data locations; rationale in `backlog/decisions/`                         |

Tracked files are public, sanitized and reviewed through the normal pull
request gate. They contain no personal absolute paths, process IDs or token
values. Home-relative tool paths such as `~/.config/opencode/` are allowed.

### Local and ignored

| Path                      | Purpose                                              |
| ------------------------- | ---------------------------------------------------- |
| `docs/STATE.md`           | Current snapshot; machine-specific and short-lived   |
| `docs/superpowers/specs/` | Historical pre-task specs (retired for new work)     |
| `docs/superpowers/plans/` | Historical pre-task plans (retired for new work)     |
| `.superpowers/sdd/`       | Subagent task reports and local review evidence      |
| `.opencode/tools/s2mm`    | Optional local agent helper; may be absent           |
| `scripts/s2mm-cli.sh`     | Optional local convenience wrapper; may be absent    |
| `~/.opencode/plan/`       | Draft plans kept across sessions; not project memory |

Local artifacts are not project memory for other checkouts. Never cite them as
current priorities, and never commit them.

## Lifecycle

1. `/start` reads the declared state and work queue: `docs/STATE.md` when
   present, then the `backlog/` board.
2. In Plan mode keep a cumulative checklist. Classify every follow-up as a
   clarification, a replan or a new task, and show retained, changed, added and
   removed items. A task is removed only when the user explicitly asks.
3. New pre-task drafting uses `backlog draft create`, `draft edit` and
   `draft promote`. When work becomes a task, its durable spec and plan content
   **embeds into the task** (tracked, public, sanitized) through `backlog task
edit <id> --plan`; the draft is then promoted or archived. The flow is
   one-directional: draft → task. `docs/superpowers/` is history only. Tasks
   are created only by the main session with the user; subagents never create
   tasks.
4. Board work follows the `s2mm-task` skill: search, activate, plan, refs and
   modified files, notes and comments, acceptance criteria and Definition of
   Done with evidence. Durable decisions become `backlog decision` records.
   Implementation follows `test-driven-development` and `executing-plans`; run
   `/check` before claiming completion.
5. Review and merge follow the gate in `AGENTS.md`: request review on the exact
   `base..head` range with `requesting-code-review`, then run
   `/review <base>..<head>`. No file edits during review.
6. `/handoff` closes the session: follow
   `backlog instructions task-finalization`, check acceptance criteria and
   Definition of Done with evidence, write the final summary and update
   `docs/STATE.md`. There is no second chronology; history lives in PRs, task
   summaries and decision records.
7. One major roadmap item or pull request per session. A material scope change
   ends with `/handoff`, a new session and `/start`.

## Language policy

- All AI-facing documentation, instructions, skills, commands, plans, backlog
  entries, STATE entries and commit messages are English.
- Quoted localized UI strings are the only exception: Russian button labels,
  game menu text and similar user-facing strings may appear verbatim inside
  English prose.
- Product and user-facing localized strings keep their normal localized form;
  this policy governs AI artifacts, not the shipped UI or its dictionaries.
- Code identifiers, file names, folder names and comments remain English.

## Naming and archival

- Historical specs and plans in `docs/superpowers/` use
  `YYYY-MM-DD-<topic>-design.md` and `YYYY-MM-DD-<topic>.md`. New pre-task
  drafting uses `backlog draft` and has no filename convention.
- Keep one canonical source per plan. A local plan archive is marked historical
  and never treated as current project memory.
- Completed tasks are marked done on the `backlog/` board with the pull request
  reference in their final summary; archived tasks keep their IDs and stay
  readable. They are not part of the remaining work order.
- Superseded local research is deleted only with explicit user approval;
  otherwise it is archived with a historical banner.
- The global OpenCode configuration stays generic. Project-specific commands,
  instructions, agents and plugins live in this repository.

## Review rules

The review and merge gate lives in `AGENTS.md` and is not restated here.
