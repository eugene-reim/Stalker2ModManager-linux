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

Only the project-specific adaptations below override the pinned
Superpowers workflow. All other applicable skill requirements remain.

| Skill | S2MM adaptation |
| --- | --- |
| `brainstorming` | Design belongs in the Backlog task description and plan; new pre-task work uses `backlog draft` then `promote`. |
| `writing-plans` | Store the approved plan through `backlog task edit <id> --plan`; use `### Task N: Title` headings for SDD packages. |
| `using-superpowers` | Load applicable skills for the assigned role and current phase. Reuse skill bodies already in context. The Backlog plan owns the checklist; read-only startup does not require implementation skills. |
| `executing-plans` | Reserved for the explicitly selected Build fallback. |
| `subagent-driven-development` | Follow the SDD process with the adaptations below. |
| `requesting-code-review` | Use `/review` for the whole-branch merge gate and its scoped follow-ups. SDD package reviews retain their native review contracts. |
| `finishing-a-development-branch` | Use the project PR and squash-merge workflow in AGENTS.md. |
| `using-git-worktrees` | Consent is already given. Prefer native OpenCode worktree tools. Delegate setup and baseline checks. Failed isolation blocks implementation; no silent fallback to the primary checkout. |

### SDD adaptations

- Backlog owns the approved specification, plan and durable
  progress ledger. Do not maintain a second canonical ledger.
- Keep ignored `.superpowers/sdd/` scratch artifacts for task
  briefs, reports and review packages.
- Materialize only the approved plan into a temporary projection
  with a stable task-specific filename. Preserve exact requirements
  and Task headings; exclude Backlog metadata, notes and unrelated
  post-implementation sections.
- For existing plans without Task headings, project only the
  remaining approved work into numbered scratch packages.
  Preserve requirements and existing evidence. Do not restart
  planning, reopen completed packages or expand scope merely
  to satisfy the SDD script format.
- Run the pinned SDD scripts with `-C` pointing to the primary
  checkout so all workers share the same artifact workspace.
  Pass absolute artifact paths and the assigned worker worktree.
- Replace SDD progress.md ledger operations with Backlog notes,
  including preflight, resuming, fix rounds and final rulings.
  Preserve local recovery details in STATE.
- Pass artifact paths instead of full plans, reports and diffs
  in dispatch prompts. Preserve exact requirements and values.
- Preserve preflight, batching, report handling, independent
  specification and quality review, fix-loop escalation and
  whole-branch review from the pinned SDD skill.
- Use the specialist roles defined by the project.
  Preserve DONE, DONE_WITH_CONCERNS, NEEDS_CONTEXT and BLOCKED.
- Record package identity, commit range, review status, rulings
  and applicable evidence in Backlog. Keep machine-specific
  session IDs and worktree paths in local recovery state.
- Reconcile durable progress with Git and live worker state
  before dispatching after compaction.
- Pending or parked blocking findings cannot authorize merge.
  The project review gate remains authoritative.

## Execution strategy

The orchestrator owns delegated execution as defined in
`.opencode/agents/orchestrator.md`.

This skill governs Backlog lifecycle and project adaptations
of Superpowers. Board mutations belong to the primary session;
specialists receive scoped assignments and return evidence.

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
5. **Link planned and actual work.** Follow the Groma links section
   below for references, modified files and delegated registration.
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

Follow `groma agent-instructions backlog` with the project-specific
delegation adaptation below.

### Architecture navigation

For architecture research, prefer targeted read-only map navigation:

- `groma view --plain`
- `groma view <component-id> --plain`
- `groma view <source-file>`

Use paging to bound large outputs. Pass this guidance to explore
when relevant. Verify map findings against source code; the map
may be incomplete or stale. Routine navigation does not require
a scan or curation cycle.

### Delegated file registration

The primary session is the sole Backlog writer.

- Before dispatch, register planned element IDs or exact source
  paths using `--add-ref`.
- Implementers track changed, added, renamed and removed paths
  in their reports without mutating Backlog.
- For isolated worker changes, registration at the integrated
  work-package boundary explicitly replaces Groma's per-file
  registration timing.
- After integration and before dispatching the next package,
  register all changed paths using `--modified-file`.
- Preserve every existing entry: this flag replaces the full list.
- Preserve pending file lists during blocked work and handoff.
- For direct primary-session changes, retain the original
  per-file registration requirement.

### Structural architecture changes

The primary session owns Groma structural operations and
immediately records their changed paths, affected IDs and
replacement IDs before another structural change.

Specialists may propose architecture updates with evidence.
Do not hand-edit Groma-owned Markdown files.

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
