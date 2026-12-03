---
name: S2MM definition of done
description: Use before claiming an S2MM change is complete, before a commit or PR, and when deciding which checks a Rust, frontend, AppImage or overlay change needs.
---

# S2MM definition of done

Do not claim done without running the checks and quoting the result lines.

## Verification standard

`.opencode/commands/check.md` (`/check`) is the single verification standard:
read it and run exactly the commands it defines. Do not add, skip or replace a
check. Report the exact result lines. If any section below and `check.md`
differ, `check.md` wins.

## Rust / backend

`/check` is authoritative for Rust: it runs the Nexus `cargo check` and
`cargo test`.

- Add or update tests when behavior changes.
- Do not leave new warnings in touched code.
- For overlay/VFS changes also run the real-game smoke check; unit tests alone
  are not enough.

## Frontend

`/check` is authoritative for the frontend through `npm run check`, which covers
typecheck, build, i18n, node tests and the version check.

- Every UI key exists in `en.json` and `ru.json` with identical placeholders.
- Check the Russian text, not only English.
- Use explicit dotted keys; no new German fallback strings.

## App-affecting changes

Any change to frontend, Rust or Tauri config needs a fresh AppImage:

```sh
scripts/rebuild-restart-appimage.sh
```

Check `--status` and confirm the app restarted if it was running. Docs-only
changes do not need a rebuild.

## Overlay / VFS

- `plan_layout`/session behavior unchanged unless intended.
- Real game folder unchanged except passthrough logs.
- DLC menu, DLC save, UE4SS and native DLLs verified in the real game.
- Whiteouts and Overwrite writes behave as expected.
- `cargo test --locked` includes the VFS integration test.

## Git

- Work in a `feat/…`, `fix/…`, `chore/…`, `docs/…` or `release/…` branch.
- Conventional commit message; PR title is the squash message.
- Never push to `main`; open a PR and wait for `check` before squash merge.
- Tracked stable workflow files:
  - `AGENTS.md` — agent rules, planning protocol, review and merge gate;
  - `opencode.json` — OpenCode project configuration;
  - `.opencode/commands/*.md` — project commands;
  - `.opencode/skills/*/SKILL.md` — project skills, including this one;
  - `.opencode/plugins/state-context.js` — project-local STATE injection;
  - `docs/README.md` — document map and AI workflow standard (artifact map and
    lifecycle);
  - `backlog/` — the Backlog.md board, the only list of future work;
  - `groma/` — the groma.md architecture map;
- Local and ignored: `docs/STATE.md`, `docs/WORKLOG.md`,
  `docs/superpowers/`, `.superpowers/`,
  `.opencode/tools/`, `scripts/s2mm-cli.sh`, `~/.opencode/plan/` (draft plans
  kept across sessions, not project memory), and machine paths or environment
  notes. Never commit machine-specific state.

## Review and merge gate

- Never merge a PR without `requesting-code-review` on the exact `base..head`
  range, and quote the verdict in the PR or WORKLOG.
- Only `Ready to merge: Yes` authorizes a merge. `With fixes` requires a scoped
  re-review of the fix commit and a new verdict; `No` blocks the merge.
- Workflow, instruction and documentation changes follow the same gate.
- Name the line from the verdict you deferred and why. Silent drops are
  forbidden.
- A canceled review is not a passing review. Record what remains unchecked.
- A small, mechanical or docs-only change is not an exemption from the gate.

## Architecture map (groma)

An architecture-affecting change — a module added or removed, component
boundaries moved, a new container — requires a `groma scan`, curation of
names, descriptions and relationships through the groma CLI, and the
`groma/` diff committed in the same PR. Hand-editing groma markdown
outside the CLI is forbidden. When a Backlog.md task changes repository
files, follow `groma agent-instructions backlog` to pin the task to the
components it touches.

## Documentation

- Add a dated entry at the top of `docs/WORKLOG.md` when work completed.
- Hand off: update `docs/STATE.md` (snapshot) and mark completed tasks done
  on the `backlog/` board (PR reference in the final summary). Include the
  `Updated:` timestamp in STATE.
- Update `AGENTS.md` if conventions, commands or architecture changed.
