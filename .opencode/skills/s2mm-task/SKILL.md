---
name: S2MM task
description: Use for any work on a Backlog.md task or the board — search, activate, plan, refs, notes, acceptance criteria and Definition of Done, finalize — and to resolve conflicts between project instructions and Superpowers skills.
---

# S2MM task

Drive one Backlog.md task from search to Done, and keep the record on the board
instead of in the conversation.

## Precedence

Project instructions override plugin skills. Superpowers supplies the method;
`AGENTS.md` supplies the artifacts, locations, verdicts and gates. When a
Superpowers skill asks for a different location, a different verdict or a merge
step, this skill wins. The table is written against Superpowers v7.0.2
(`22f0b46`), pinned in the global OpenCode config.

## Superpowers compatibility

| Skill                                             | Its default                                                              | In S2MM                                                                                                                                           |
| ------------------------------------------------- | ------------------------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------- |
| `brainstorming`                                   | design doc in `docs/superpowers/specs/`, committed                       | design goes into the task description and `--plan`; new pre-task drafting uses `backlog draft` then `promote`, and `docs/superpowers/` is history |
| `writing-plans`                                   | plan in `docs/superpowers/plans/`, then a Native/SDD menu                | plan of record is `backlog task edit <id> --plan`; default to `subagent-driven-development` for complex tasks with separable implementation units; use `executing-plans` inline for small or tightly coupled tasks                |
| `using-superpowers`                               | asks for a todo per checklist item                                       | the Backlog task plan and its checklist are the tracking surface; no parallel markdown plan                                                       |
| `executing-plans` / `subagent-driven-development` | ledger file, commits per task, one worktree                              | ledger is `--append-notes`; one PR per roadmap item; subagents use isolated worktrees and never merge                                             |
| `requesting-code-review`                          | ends with its own Assessment (the skill example says “Ready to proceed”) | `/review` owns the three `Ready to merge:` verdicts; the Assessment is advisory                                                                   |
| `finishing-a-development-branch`                  | offers a local merge and branch deletion                                 | only PR + review + squash merge; never merge locally or push to `main`                                                                            |
| `using-git-worktrees`                             | asks consent and defaults to `.worktrees/`                               | consent is already given; agents use OpenCode's native worktree tool, the main session works in the repository root                               |

## Execution strategy

- Prefer subagent-driven-development for complex approved
  plans with separable implementation units.
- Use inline execution for small or tightly coupled changes.
- The primary agent owns orchestration, Backlog updates,
  integration, final verification and the PR lifecycle.
- Delegate research to explore agents and implementation
  to general agents.
- Give each subagent only the relevant scope, acceptance
  criteria, files, constraints and required skill names.
- Subagents must load their required skills, not the
  entire project history.
- Use isolated worktrees for implementation subagents.
  Do not modify overlapping files concurrently.
- Return concise summaries, changed files, test results
  and unresolved issues instead of raw tool output.
- Preserve independent specification and code review.
- Record progress in Backlog before switching sessions.
- Do not repeat completed work without evidence that
  its results are stale or invalid.

## Lifecycle

Backlog and groma may live in the user npm prefix; if `command -v backlog` or
`command -v groma` fails, prepend `$HOME/.npm-global/bin` to `PATH`.

1. **Search before creating.** `backlog search "<query>" --plain` and
   `backlog task list --ready --sort priority --plain`. Read a candidate with
   `backlog task view <id> --plain`; do not create a duplicate.
2. **Check eligibility.** Read status, description, acceptance criteria,
   dependencies, references and documentation. A task whose dependency is not
   Done is blocked; stop and report it.
3. **Activate.** `backlog task edit <id> -s "In Progress"` (add `-a @name` when
   the project uses assignees).
4. **Plan before code.** `backlog task edit <id> --plan "<plan>"`; extend with
   `--append-plan`. Do not write a parallel plan file.
5. **Link before editing.** `backlog task edit <id> --add-ref <element-id or
repo-relative path>` for planned scope. After each file change, record every
   changed path with `--modified-file`, preserving the existing entries (the
   flag replaces the whole list, so pass all of them).
6. **Record progress.** `--append-notes` for what changed and how it was
   verified; `--comment` for review questions. Do not wait until the end.
7. **Finalize.** Read `backlog instructions task-finalization`. Check only
   proven items with `--check-ac <n>` and `--check-dod <n>`, write
   `--final-summary`, run `backlog doctor`, then move to Done.
8. **Hand off.** `/handoff` updates STATE; there is no second chronology. Do not
   create follow-up tasks without user approval.

## Memory surfaces

- **Decisions.** A durable product, architecture or workflow decision becomes a
  record: `backlog decision create "Title" -s accepted --context "..." --decision
"..." --consequences "..." --alternatives "..."`. Reference the ID
  (`decision-N`) from STATE and from tasks. Change one with `backlog decision
edit`; replace it with `--superseded-by decision-N`.
- **Drafts.** New pre-task work starts as `backlog draft create`, is refined
  with `draft edit`, and becomes a task with `draft promote`. Do not create
  `docs/superpowers` files; that directory is history only.
- **STATE.** `docs/STATE.md` is the only local snapshot: branch, active work,
  decision IDs, current verification and next step. It is not a chronology.
- **WORKLOG is retired.** Do not write it; history lives in PRs, task final
  summaries and decision records.

## Command reference

| Need           | Command                                                              |
| -------------- | -------------------------------------------------------------------- |
| Find work      | `backlog search "query" --plain`                                     |
| Unblocked work | `backlog task list --ready --sort priority --plain`                  |
| Read a task    | `backlog task view TASK-123 --plain`                                 |
| Activate       | `backlog task edit TASK-123 -s "In Progress"`                        |
| Plan of record | `backlog task edit TASK-123 --plan "..."`                            |
| Progress       | `backlog task edit TASK-123 --append-notes "..."`                    |
| Discussion     | `backlog task edit TASK-123 --comment "..." --comment-author @name`  |
| Links          | `backlog task edit TASK-123 --add-ref <id>`                          |
| Changed files  | `backlog task edit TASK-123 --modified-file <path>` (repeat all)     |
| Prove criteria | `backlog task edit TASK-123 --check-ac 1 --check-dod 1`              |
| Summary        | `backlog task edit TASK-123 --final-summary "..."`                   |
| Decisions      | `backlog decision create "Title" -s accepted --context "..."`        |
| Read decisions | `backlog decision list --plain` / `decision view decision-1 --plain` |
| Drafts         | `backlog draft create "Title"` / `backlog draft promote TASK-123`    |
| Health         | `backlog doctor`                                                     |
| Machine output | `backlog task list --json` / `backlog task view TASK-123 --json`     |

## Groma links

For architecture-affecting work, follow `groma agent-instructions backlog`.
Record planned element IDs or exact source files with `--add-ref`, and actual
changed files with `--modified-file`; `groma view <file>` resolves a file to its
component. A file only links once the map records its owner. The map reads the
board through the bundled Backlog.md work source.

## Completion gate

- Every acceptance criterion and Definition of Done item requires
  objective evidence applicable to the current revision, not inferred
  from the diff. Reuse recorded evidence from previous sessions when
  relevant changes have not invalidated it.
- `npm run check` (or the checks `/check` names) passed and the result lines are
  quoted in the final summary or notes.
- A canceled review is not a passing review; `/review` must end with
  `Ready to merge: Yes` before a merge.
- The plan in the task matches the final solution; deviations are recorded in
  notes.

## Anti-patterns

- Marking Done with unchecked acceptance criteria or DoD.
- Keeping the plan only in the conversation or in a second markdown file.
- Editing `backlog/` or `groma/` markdown by hand instead of the CLI.
- Merging locally, pushing to `main`, or treating the review skill's own
  Assessment wording as the merge verdict.
- Creating or rewriting tasks from a subagent.
