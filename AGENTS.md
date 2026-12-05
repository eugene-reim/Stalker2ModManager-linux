# S2MM — Agent Notes

S2MM is a Stalker 2 mod manager built with Tauri 2, React 18, TypeScript,
Tailwind CSS v4 and Rust. This file is the agent entry point. Product behavior
and data locations live in `docs/BEHAVIOR.md`, durable rationale in
`backlog/decisions/`, and the artifact map in `docs/README.md`.

<!-- BACKLOG.MD GUIDELINES START -->
<!-- backlog.md-instructions-version: 1.57.4 -->

<CRITICAL_INSTRUCTION>

## Backlog.md Workflow

This project uses Backlog.md for task and project management.

**At the beginning of each conversation in this project, run `backlog instructions overview` before answering or taking action. Re-read it only if you have not read it yet in the current conversation.**

Use the overview to decide whether to search, read, create, or update Backlog tasks.

Before task lifecycle actions, read the matching detailed guide:

- `backlog instructions task-creation` before creating or splitting tasks
- `backlog instructions task-execution` before planning, changing status or assignee, adding a plan or implementation notes, or implementing task work
- `backlog instructions task-finalization` before checking acceptance criteria, writing final summaries, or moving tasks to terminal statuses

Use `backlog <command> --help` before running unfamiliar commands. Help shows options, fields, and examples.

Do not edit Backlog task, draft, document, decision, or milestone markdown files directly. Use the `backlog` CLI so metadata, relationships, and history stay consistent.

</CRITICAL_INSTRUCTION>
<!-- BACKLOG.MD GUIDELINES END -->

<!-- groma:start -->

## Groma

This project uses Groma. Before you scan, inspect, or curate architecture, or change files for a Backlog task, run `groma agent-instructions` and read the guide it names for that job. When it reports a first scan, ask the user whether they want you to curate the architecture. Do not edit Groma-owned architecture files directly.
<!-- groma:end -->

Project-specific Groma bookkeeping adaptations for delegated
execution live in the `Groma links` section of `s2mm-task`.

## Precedence and start order

**Project instructions override plugin skills.** Superpowers supplies the
method; this repository supplies the artifacts, locations, verdicts and gates.
The compatibility table is in `.opencode/skills/s2mm-task/SKILL.md`; when a
skill and this file disagree, this file wins.

Primary sessions use `/start` to load STATE and board status.
Read-only startup and status queries do not require `s2mm-task`
or implementation skills. Load task workflow skills when beginning
the corresponding task lifecycle work.
For an active task, read its Backlog record before acting.
Read `docs/README.md`, relevant sections of `docs/BEHAVIOR.md`
and decision records (via `backlog decision`) only when needed. In a fresh clone without
STATE, use README and the board. Subagents load task-specific
context only. Reuse available information and avoid duplicate
reads, skill loads and tool calls.

After compaction, reload STATE only if the current task state or next
action is unclear. Subagents receive scoped context from their parent
and do not load STATE by default.

## Project memory

| Path               | Role                                                           |
| ------------------ | -------------------------------------------------------------- |
| `docs/README.md`   | Artifact map, tracked/local status, lifecycle, language policy |
| `docs/STATE.md`    | Current snapshot (local)                                       |
| `backlog/`         | Tasks, decisions and drafts; the only work queue               |
| `groma/`           | The architecture map (`groma view <file>`, `groma web`)        |
| `docs/BEHAVIOR.md` | Product behavior and data locations                            |

Do not reintroduce filename/`_P` guessing into core logic; the MO2 direction is
in `docs/BEHAVIOR.md`.

## Non-negotiables

- The board is the only backlog: a task exists only in `backlog/`; anything not
  on the board is not work. The primary session owns all Backlog mutations
  and decisions. Subagents receive scoped task context and return evidence;
  they do not mutate the board.
- Do not take the next task until the previous one is verified — in the real
  game for game-affecting changes — and committed. Core before interface.
- One major roadmap item per branch or PR, not per session. Use `/handoff`
  and a fresh session at major phase boundaries or material scope changes.
- Durable spec and plan content lives inside the Backlog task (`--plan`,
  description). New pre-task drafting uses `backlog draft` then `promote`;
  `docs/superpowers/` is history only.
- In Plan mode keep a cumulative checklist; classify each follow-up as a
  clarification, replan or new task and show the retained, changed, added and
  removed items. A task is removed only when the user explicitly asks.
- **Record ≠ authorization.** Recorded decisions — here, in tasks, in the map —
  are context, not permission. The user may revisit any decision, re-weigh
  priorities or cancel work at any time; nothing is implemented without their
  approval regardless of where it is recorded.
- All AI-facing artifacts are English; product UI is English + Russian. The
  full language policy and localization conventions are in `docs/README.md` and
  `docs/BEHAVIOR.md`. Never add a third dictionary without asking.
- Superpowers process skills are mandatory. Load each required skill once
  while its body remains available in context; state which skill you use and why.
  Subagents do not inherit the bootstrap; provide the relevant skill names,
  scoped workflow and constraints in their prompt.

## Safety rules

- Never delete game files without explicit user confirmation. Quarantine them
  into a dated folder in the S2MM data directory first, and back up any config
  file you modify.
- The OpenCode `edit` guard does not cover shell mutations (`rm`, `cp`,
  `sed -i`, ...). Never edit the game folder or the Lutris config through the
  shell either.
- Lutris DLL overrides (legacy path, removed by TASK-1): only when the launch
  method is Lutris and `manage_lutris_overrides` is enabled; only add missing
  `n,b` values, never overwrite a different value; remove only keys recorded in
  `lutris-overrides.json`; keep `dwmapi` for UE4SS. When TASK-1 lands, delete
  this section in the same PR.
- File exclusions are stored as **logical** mod paths, not install targets.
- DLL renaming: only root `Stalker2/Binaries/Win64/*.dll` files; only names from
  `plan::INJECTION_NAMES`; always user-selected and confirmed, never automatic.
  Renaming cannot change a DLL's exports, so proxy compatibility cannot be
  verified by S2MM.

## Build and checks

`/check` (`.opencode/commands/check.md`) is the single verification standard.
This section is a map of the commands, not a competing checklist; if they
differ, `check.md` wins.

```bash
npm run check                    # tsc, build, i18n, node tests, version check
npm run dev                      # Vite preview with dev mock data
cd src-tauri
cargo check --locked --features nexus
cargo test --locked              # some tests are ignored/network-gated
```

Full builds: `npx tauri build` and `npx tauri build --features nexus`. PR/main
CI runs `check` only; `.deb` and AppImage packages are built by the release
workflow on `v*` tags or a manual dispatch. Never claim a change is verified
unless the relevant command ran and its result line is quoted.

After integrating app-affecting changes (frontend, Rust, Tauri config),
delegate the AppImage rebuild to `verifier` using `/rebuild`.
Check `/rebuild-status` before runtime verification.
Docs-only changes do not need a rebuild. Intermediate worker commits
do not require an AppImage rebuild.

## Git, review and delegation

- `main` is protected. Work on `feat/…`, `fix/…`, `chore/…`, `docs/…` or
  `release/…`; never push to `main`. PR title is the squash commit message
  (conventional commits). Local identity: `eugene-reim <eugene.reim@gmail.com>`.
- Flow: `git push -u origin <branch>`, `gh pr create --fill --base main`, wait
  for `check`, then `gh pr merge --squash --delete-branch`.
- Releases: branch `release/<version>`, run
  `node scripts/bump-version.mjs <version>`, update `CHANGELOG.md`, merge, then
  tag `v<version>`.
- Linux only: Steam and Lutris. No Windows packaging, no `nsis`. Tracked and
  local artifact lists are owned by `docs/README.md`; do not copy them here.
- **Review gate.** Never merge without `requesting-code-review` on the exact
  `base..head` range. Only `Ready to merge: Yes` authorizes a merge;
  `With fixes` requires a scoped re-review and a new verdict; `No` blocks.
  Workflow, instruction and documentation changes follow the same gate. Name
  every deferred finding and the verdict line it came from; a canceled review
  is not a passing review.
- Approved implementation uses the `orchestrator` agent.
  Role routing and coordination live in `.opencode/agents/orchestrator.md`.
  Specialists follow their own role instructions and assigned scope.
- The built-in Build agent is an explicitly selected fallback.
  All project safety, isolation and quality gates still apply.

## Tooling

Project commands live in `.opencode/commands/`: `/start`, `/check`, `/rebuild`,
`/rebuild-status`, `/release`, `/review`, `/handoff`, `/audit`,
`/mcp-status`; each carries its own instructions. Use `/start` at session start
and `/handoff` at session end.

Backlog.md and groma.md are environment prerequisites: `npm i -g backlog.md
groma.md`. The binaries may live in `$HOME/.npm-global/bin`; if `command -v
backlog` or `command -v groma` fails, prepend that directory to `PATH`.

Superpowers is pinned at v7.0.2 (`22f0b46`) in
`~/.config/opencode/opencode.json`. The compatibility table in `s2mm-task` is
written against that version; after a deliberate plugin update, re-read it.

MCP: `mcpmarket`, `github` (token `~/.config/opencode/github-token`, mode 600)
and `backlog` are global; `playwright` is project-local. Built-in formatters
are on (Prettier in `.prettierrc.json`, `rustfmt` for Rust); do not reformat
unrelated files. LSP, `sccache` and `mold` are off; `cargo-audit` is at
`~/.cargo/bin/cargo-audit`.

## Architecture map

The map is the tracked groma.md bundle in `groma/`: `groma view <file>` resolves
a file to its component, `groma web` renders it on `http://127.0.0.1:4747`, and
it is curated only through the CLI. Scanners: TypeScript, React, Rust. Known
limits: `src-tauri/src/overlay/vfs.c` is not scanned (C scanner off), so its
contract lives in the `overlay` component. React derived-relationship rows are
partial: some plain callback props are skipped, so `select.md` and `ui.md`
under-report. Overlay host modules are declared unconditionally, so the Rust
scanner attributes `overlay/vfs.rs`, `ns.rs` and `launch.rs` directly.

## When you finish

Rebuild the integrated application before normal handoff when changes
affect the app. If interrupted by quota, failure or user request,
record pending rebuilds and verification without claiming completion.
Run `/handoff` to persist progress before ending a session.
Finalize tasks only when all completion gates are satisfied.
Update this file if conventions changed.
