# S2MM — Agent Notes

Persistent context for coding agents. Read this before starting work.
Chronological history lives in `docs/WORKLOG.md` when present in a local
checkout.

S2MM is a Stalker 2 mod manager built with Tauri 2, React 18, TypeScript,
Tailwind CSS v4 and Rust.

## Start here

- `docs/STATE.md` — current branch/PR, active work, next steps. Read it first
  when present (local checkout).
- `docs/WORKLOG.md` — chronological history (read the top two entries) when
  present (local checkout).
- `docs/README.md` — document map, reading order and the AI artifact standard:
  tracked vs local files, lifecycle, naming and language policy.
- `backlog/` — the Backlog.md board, the only list of future work
  (`backlog board`, `backlog task list`).
- In a fresh public clone `STATE.md` and `WORKLOG.md` do not exist: start from
  `docs/README.md` and the `backlog/` board instead.
- Project commands: use `/start` to bootstrap and `/check`/`/verify` before
  done. The full canonical list is in
  [OpenCode tooling](#opencode-tooling).
- Agent helper: `.opencode/tools/s2mm` (local-only, may be absent; `state`,
  `logs`, `vfs resolve`, `vfs ls`).
- Do not ask where the project lives; read these files.
- Superpowers process skills are mandatory; the global
  `~/.config/opencode/AGENTS.md` lists the workflow.

## Project memory

Tracked and canonical:

- [`docs/README.md`](docs/README.md) — document map, reading order and the AI
  artifact standard: where every AI-facing file lives, tracked vs local, and
  lifecycle;
- [`backlog/`](backlog/) — the Backlog.md board, the only list of future work
  and priorities;
- [`groma/`](groma/) — the groma.md architecture map, the live source of how
  the code is structured (`groma view <file>`, `groma web`).

The long-term direction is MO2 parity on Linux: staging stays outside the game,
an overlay resolves priorities, Overwrite captures runtime/tool writes, and
generated output is attributed by paths/receipts, never by mod-name heuristics.
Do not reintroduce filename/`_P` guessing into core logic.

## Planning and session lifecycle

- The `backlog/` board is the only backlog: **a task exists only in
  `backlog/`; anything not on the board is not work.** `docs/STATE.md` is the
  current snapshot; `docs/WORKLOG.md` is history.
- Standing discipline: do not take the next task until the previous one is
  verified — in the real game for game-affecting changes — and committed.
  Core before interface.
- Tasks are created, edited and reordered only by the main session with the
  user; implementer subagents read tasks and update status/notes as
  instructed, but never create or rewrite task content.
- Durable spec and plan content for accepted work lives **inside the
  Backlog.md task** (embedded, tracked, sanitized). `docs/superpowers/` is
  pre-task drafting only; the flow is one-directional: draft → task.
- In Plan mode keep a cumulative checklist. Classify each follow-up as
  clarification, replan or new task, and show retained/changed/added/removed
  items. A task is removed only when the user explicitly asks.
- Draft plans kept across sessions live in `~/.opencode/plan/`; they are not
  project memory. Accepted local plans live in `docs/superpowers/plans/`; they
  are not canonical project memory.
- One major roadmap item or PR per session. Material scope changes end with
  `/handoff`, a new session and `/start`.
- `/handoff` updates STATE, marks completed tasks done on the board (status
  done with a PR reference in the final summary), and WORKLOG when work is
  complete.
- **Record ≠ authorization.** Recorded decisions — here, in tasks, in the map —
  are context, not permission. The user may revisit any decision, re-weigh
  priorities or cancel work at any time; nothing is implemented without
  their approval regardless of where it is recorded.

## Language policy

- All AI-facing artifacts are English: documentation, instructions, skills,
  commands, specs, plans, backlog entries, STATE and WORKLOG entries, and
  commit messages. Quoted localized UI strings (Russian labels, game menu text)
  are the only exception.
- Product and user-facing localized strings keep their normal localized form;
  this rule governs AI artifacts, not the shipped UI or its dictionaries.
- Two languages: **English (primary)** and **Russian**. German was removed on
  2026-11-30; do not add a third dictionary without asking the user first.
- UI strings use explicit dotted keys stored in `src/locales/en.json` and
  `src/locales/ru.json`: `t("mods.title")`.
- Every key must exist in both JSON files with identical placeholders
  (`{name}`, `{count}`, ...). `npm run i18n:check` enforces parity.
- Backend messages use `tr!("English", "Русский")`.
- Plurals use `tp()` with `.one/.few/.many/.other` forms.
- The user prefers the Russian UI. Check Russian translations, not only English.
- Display typography uses `Barlow Condensed` for Latin and `Roboto Condensed`
  (Cyrillic subset) for Cyrillic headings; body text uses system UI fonts.
- Fallback order in `src/i18n.ts`: selected language → English → key.
- Code identifiers, file names, folder names and comments are English.

## Build and checks

Run from the repository root unless noted otherwise.

Orientation only: `/check` (`.opencode/commands/check.md`) is the single
verification standard. This section is a map of the commands, not a competing
checklist; if they differ, `/check` wins.

```bash
npm run check                    # tsc, build, i18n, node tests, version check
npm run dev                      # Vite preview with dev mock data

cd src-tauri
cargo check --locked --features nexus
cargo test --locked              # full Rust test suite (some tests are ignored/network-gated)
```

Full desktop builds:

```bash
npx tauri build
npx tauri build --features nexus
```

Always run `npx tsc --noEmit` and `npm run build` after frontend changes.
Run `cargo test --locked` after Rust changes. Do not claim a change is
verified unless the relevant command was actually run.

PR/main CI runs `check` only. Deb and AppImage packages are built by the
release workflow on `v*` tags (or a manual `workflow_dispatch`), not on every
branch.

## Git workflow

`main` is protected and CI runs there. Never push directly to `main`.

- Work in a branch: `feat/…`, `fix/…`, `chore/…`, `docs/…`, `release/…`.
- Push the branch, open a PR, wait for `check` to pass, then squash merge with
  branch deletion:
  ```bash
  git push -u origin feat/<topic>
  gh pr create --fill --base main
  gh pr merge --squash --delete-branch
  ```
- PR title is the squash commit message: use conventional commits.
- Releases: branch `release/<version>`, `node scripts/bump-version.mjs <version>`,
  update `CHANGELOG.md`, merge, then annotated tag `v<version>` and push the tag.
  The release workflow builds `.deb` + AppImage and creates a draft release.
- Linux only: Steam and Lutris. No Windows packaging, no `nsis`.
- Local commit identity: `eugene-reim <eugene.reim@gmail.com>`.
- Tracked stable workflow files: `AGENTS.md`, `.opencode/commands/*.md`,
  `.opencode/skills/*/SKILL.md`, `.opencode/plugins/state-context.js`,
  `opencode.json`, `docs/README.md`, `backlog/` and `groma/`.
- Local and ignored: `docs/STATE.md`, `docs/WORKLOG.md`, `docs/superpowers/`,
  `.superpowers/`, `.opencode/tools/`, `scripts/s2mm-cli.sh`,
  `~/.opencode/plan/`, and machine paths or environment notes. Never commit
  machine-specific state.

## Review and merge gate

- Never merge a PR without `requesting-code-review` on the exact `base..head`
  range, and quote the verdict in the PR or WORKLOG.
- Only `Ready to merge: Yes` authorizes a merge. `With fixes` requires a scoped
  re-review of the fix commit and a new verdict; `No` blocks the merge.
- Workflow, instruction and documentation changes follow the same gate.
- Name every deferred finding and why. Silent drops are forbidden.
- A canceled review is not a passing review. Record what remains unchecked.

## Delegation

- Prefer parallel subagents when a task has at least two independent
  workstreams with disjoint files and clear interfaces.
- Keep shared-file integration, dependency installs, builds and final
  verification in the main session.
- Never let two agents edit the same file concurrently.
- Agents work in isolated worktrees created with OpenCode's native worktree
  tool, push their branch and open a draft PR. The main session reviews and
  merges; agents never merge or push to `main`.
- Before starting, briefly state the split or why the task is not split.

## Rebuild and restart the AppImage

After any change that affects the application (frontend, Rust, Tauri config),
start a fresh development AppImage build:

```bash
scripts/rebuild-restart-appimage.sh
```

- Builds with `npx tauri build --features nexus --bundles appimage`.
- Runs in a detached worker by default and returns immediately. Do not wait
  for it; continue the conversation and check progress with
  `scripts/rebuild-restart-appimage.sh --status`.
- Log: `$XDG_RUNTIME_DIR/s2mm-rebuild.log`
- Status: `$XDG_RUNTIME_DIR/s2mm-rebuild.status` (`running` / `done` / `failed`)
- Use `--foreground` only when synchronous output is needed.
- If an S2MM AppImage from this checkout is running, the worker stops the app
  and all WebKit processes from the AppImage mount first, waits for them, and
  only then stops the AppImage runtime. This prevents WebKit `SIGBUS` crashes
  from an early unmount.
- On build failure the running app is left untouched.
- `--no-build` restarts without rebuilding.

While a background build is running, avoid editing app code that should be
part of that build; queue another rebuild after it finishes. Documentation-only
work is safe. Skip rebuilding entirely for docs-only changes (`AGENTS.md`,
`docs/WORKLOG.md`, README, comments). For full release packages
(deb + AppImage + `release/`), use `npm run release` instead.

## OpenCode tooling

Project commands live in `.opencode/commands/`:
`/start`, `/check`, `/verify`, `/rebuild`, `/rebuild-status`, `/release`,
`/review`, `/worklog`, `/handoff`, `/audit`, `/mcp-status`.

- `/start` — load STATE, WORKLOG and the `backlog/` board, then show the next step;
- `/check` — canonical checks: `npm run check`, Rust tests, `cargo check`;
- `/verify` — the same checks, delegated to `/check` (do not duplicate them);
- `/rebuild` — background Nexus AppImage rebuild + restart;
- `/rebuild-status` — worker status and log tail;
- `/release` — full public release packages;
- `/review` — Superpowers code review;
- `/worklog` — add a dated worklog entry;
- `/handoff` — close the session: update STATE, mark completed tasks done on
  the board, and update WORKLOG;
- `/audit` — `cargo audit` + production `npm audit`;
- `/mcp-status` — MCP and plugin status.

Use `/start` at session start and `/handoff` at session end. Do not keep a
second command list elsewhere in this file.

`opencode.json` enables built-in formatters and ignores build output in the
watcher. Prettier settings are in `.prettierrc.json`; Rust uses `rustfmt`.
Do not reformat unrelated files just to satisfy a formatter.

The project-local plugin `.opencode/plugins/state-context.js` injects
`docs/STATE.md` (or a root `STATE.md`) into `context`, `compaction` and
`generate` requests, with a small cache and a no-op when the file is absent.
It replaces the removed global `project-state` plugin and keeps the current
state available after compaction. It is tracked; do not add a global copy.

Global MCP servers: `mcpmarket` (Context7) and `github` (GitHub API). The
GitHub token is stored separately in `~/.config/opencode/github-token` with
mode 600, derived from `gh auth token`; never commit it or put it in project
configuration. The project-local `playwright` MCP uses headless Firefox for
browser/UI checks.

Not enabled by default: LSP servers and `sccache`/`mold`. The project already
uses fast `tsc`/`cargo` checks, and those additions have a higher resource or
system-package cost. `cargo-audit` is installed at
`~/.cargo/bin/cargo-audit` (not in the default PATH).

Backlog.md (tasks) and groma.md (architecture map) are environment
prerequisites for the tracked AI workflow (`backlog/`, `groma/`, the
AGENTS.md instruction blocks): install both with
`npm i -g backlog.md groma.md`. On this machine the binaries live at
`~/.npm-global/bin` (user npm prefix, on `PATH` after the next shell
starts).

## Architecture map

The live architecture map is the groma.md bundle in `groma/` (tracked):
`groma view <file>` resolves any source file to its component, `groma web`
renders the map on `http://127.0.0.1:4747`, and the map is curated only
through the `groma` CLI (see the managed block at the end of this file).
Scanners: TypeScript, React, Rust.

Known attribution limits, stated honestly:

- `src-tauri/src/overlay/vfs.c` is not scanned — the experimental C scanner
  is deliberately disabled; its Rust wrapper is documented below.
- The cfg-gated wrapper modules (`overlay/vfs.rs`, `ns.rs`, `launch.rs`) are
  documented in the overlay component overview and the
  `vfs-shim-and-overlay-host` virtual component: no groma CLI route can
  attribute files the Rust scanner does not select behind
  `#[cfg(target_os = "linux")]` (verified: draft-match, accept and combine
  all refuse).

### Design rationale (context, not authorization)

These facts explain why the overlay is built the way it is. They are
context, not standing decisions: the user may revisit any of them at any
time (see Record ≠ authorization under Planning).

- FUSE/kernel overlayfs was rejected: replacing `Binaries/Win64` breaks the
  GOG DLC ownership check (the menu shows the DLC as not purchased). The
  per-process `LD_PRELOAD` shim is the chosen approach.
- Per-mod lowerdir stacks do not fit the `mount(2)` one-page limit — hence
  the single merged farm layer built from the already-resolved plan.

## Data locations (Linux)

S2MM data directory:

```text
~/.local/share/de.s2mm.stalker2modmanager/
  state.json              # mods, profiles, settings
  deployment.json         # deployed files, backups, fingerprint
  downloads.json          # persistent download history
  downloads/              # downloaded archives
  vfs/s2mm-vfs.so         # extracted LD_PRELOAD shim
  lutris-overrides.json   # DLL overrides added by S2MM (managed keys)
  mods/<id>/files/        # extracted mod library
  vanilla-sicherung/      # vanilla/restore backups
```

Lutris game configs live under `~/.local/share/lutris/games/*.yml`.
Do not hardcode the user's game path; use detection/settings.

Machine-specific state (game path, active profile, local Lutris config) is
recorded in `.local/ENVIRONMENT.md` when present. It is gitignored and may be
stale; treat it as local context, not as repository documentation.

## Safety rules

- Never delete game files without explicit user confirmation.
  Quarantine them into a dated folder in the S2MM data directory first,
  and back up any config file you modify.
- The OpenCode `edit` guard does not cover shell mutations (`rm`, `cp`,
  `sed -i`, ...). Never edit the game folder or the Lutris config through the
  shell either.
- Lutris DLL overrides (legacy path): the YAML override path described here is
  removed by 0.4.0-b PR2. When that code lands, update or delete this section
  in the same PR; do not preserve stale instructions. Until then:
  - only manage them when the launch method is Lutris and
    `manage_lutris_overrides` is enabled;
  - only add missing `n,b` values, never overwrite a different existing value;
  - remove only keys recorded in `lutris-overrides.json` as added by S2MM;
  - keep `dwmapi` for UE4SS.
- File exclusions are stored as **logical** mod paths, not install targets.
- DLL renaming:
  - only root `Stalker2/Binaries/Win64/*.dll` files;
  - only names from `plan::INJECTION_NAMES`;
  - always user-selected and confirmed, never automatic;
  - renaming cannot change a DLL's exports; proxy compatibility cannot be
    verified by S2MM.

## Current behavior notes

- Run uses a per-process `LD_PRELOAD` VFS (MO2 model): every path below the
  game folder resolves as Overwrite > merged mod layer > real game folder.
  Nothing is mounted over the game and no mod files are copied into it. The
  shim is `src-tauri/src/overlay/vfs.c`, built by `build.rs`, embedded in the
  binary and written to `<data>/vfs/s2mm-vfs.so` on demand.
- VFS writes are copied up into Overwrite; deletions become whiteouts under
  `<overwrite>/.s2mm-whiteout` (hidden from the plan); `*.log` and `*.dmp`
  bypass the overlay and stay in the real game folder. Changed mod configs stay
  in Overwrite (no write-back into the mod library).
- Overlay runs start GE-Proton with `proton run` from the Lutris runner, not
  through `umu-run`/pressure-vessel, so the shim is inherited by Wine. Any old
  S2MM `system.prefix_command` wrapper is removed and plain Lutris launches
  stay vanilla. `s2mm overlay launch` uses the VFS. `s2mm overlay run` currently
  passes no mounts and no environment, so it applies nothing; treat it as
  broken until the backlog item lands.
- The top bar has one Run/Stop button. Run game and Run tool both perform the
  full staging lifecycle (recover -> apply -> launch -> watch -> finish).
  Stop terminates the S2MM-owned process tree after confirmation.
- Only one run (game or tool) per app instance. An external game is detected
  but not owned: Run is disabled and there is no Stop.
- After a successful finish, `deployment.json` and the in-memory deployment are
  cleared; `pending` becomes true and the next Run deploys again. Do not mark a
  finished run as applied.
- Overwrite (`<data>/overwrite`) is the highest-priority pseudo-mod
  (`__overwrite__`) and is applied on every Run. Runtime changes to mod configs
  (`.ini/.cfg/.json/.yaml/.yml/.xml`) and to Overwrite-owned files are copied
  into Overwrite on finish; logs are never captured and stay in the game
  folder. Manual/baseline files are preserved, never deleted by S2MM.
- Live Map and UE4SS management were removed. UE4SS is still a deployment
  target for Lua mods, but must be installed manually.

- After changing exclusions or DLL target names the user must click Apply
  (Russian UI: «Применить»). Previously deployed files are removed on the next
  apply.
- The `nxm://` handler preference is persistent. A build without the Nexus
  feature unregisters the OS association but keeps the setting; a Nexus build
  re-registers it on startup and refreshes the AppImage path in the desktop file.
- Download history is stored in `downloads.json`. If the file does not exist,
  the first start rebuilds history from archives already in `downloads/` and
  marks entries installed when their archive name or Nexus file id matches a
  library mod.
- External tools are stored in `Db.tools` (`state.json`). They launch with the
  game's Lutris Wine prefix on Linux, or directly on Windows. `.exe`, `.bat`
  and `.cmd` are supported; `.sh` runs natively on Linux. Steam Proton tool
  launching is not implemented yet. Arguments are parsed into argv without a
  shell.
- Unclassified files can be force-installed through `ModEntry.forced_files`
  (logical path -> target). An empty value means “derive the target”: from the
  closest selected ancestor folder, otherwise `Stalker2/<logical>`.
- Unclassified folders can be selected independently through
  `ModEntry.forced_dirs` (logical folder -> game-relative target). A selected
  folder is created even when no file inside it is selected; selecting a folder
  never selects its children.
- Folder and file targets must be relative and may not contain `..`, absolute
  paths or drive prefixes. Loose `.cfg`/`.ini` files may still require a `.pak`
  to load.
- `Deployment.dirs` tracks folders created by S2MM so they can be removed when
  deselected or purged. Only empty folders are removed, and folders that
  existed before S2MM are never tracked.
- Archive extraction normalizes Windows `\` entry names into real nested
  folders on Linux; some Nexus ZIPs store FOMOD and pak paths that way.
- When a freshly installed or reinstalled mod has FOMOD/option groups, the
  options dialog opens automatically (`mod-needs-setup` event). Mods with a
  download archive can be reinstalled from it via `reinstall_from_download`
  (English UI: “Reinstall from download”, Russian UI: «Переустановить из
  загрузки»).
- Root DLLs provided by multiple mods are reported as `dllConflicts` in
  `StateView`; the mod lower in load order wins.
- Update checks only report a version when it is actually newer than the
  installed one; stale/reversed Nexus `file_updates` chains are ignored, and
  persisted updates that are not newer are cleared on startup.
- Applying with DLL conflicts asks for confirmation, including TopBar
  auto-apply when launching the game.
- `deploy::unmanaged()` scans only the game's `~mods` folder, not `Binaries`.
- Public AppImage/deb builds may lag the source tree; rebuild to test new code.
- Mods with FOMOD/variant groups use `effective_selection`; excluded files are
  filtered in `layout::resolve`, while `resolve_selected` keeps them for the
  file list.

## When you finish a change

1. Run the relevant checks above.
2. Add or update tests for backend logic when behavior changes.
3. Add a dated entry at the top of `docs/WORKLOG.md` (newest first) with:
   - what changed;
   - important decisions;
   - files touched;
   - verification performed;
   - open follow-ups.
4. Update `docs/STATE.md` (current snapshot) and mark the completed task done
   on the `backlog/` board (status done, PR reference in the final summary).
5. Update this file if conventions, commands or architecture changed.
6. For app-affecting changes, run `scripts/rebuild-restart-appimage.sh` and
   confirm the AppImage restarted if it was open.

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
