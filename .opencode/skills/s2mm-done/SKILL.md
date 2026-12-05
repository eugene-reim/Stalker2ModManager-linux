---
name: S2MM definition of done
description: Use before claiming an S2MM change is complete, before a commit or PR, and when deciding which checks a Rust, frontend, AppImage or overlay change needs.
---

# S2MM definition of done

Do not claim done without applicable verification evidence and exact
result lines.

## Role boundaries

- Implementers run targeted regression tests before worker commits.
- Worker commits are intermediate artifacts, not task completion.
- The verifier runs canonical checks and required runtime verification
  on the integrated revision.
- The orchestrator delegates verification and checks the evidence.
- Build may execute verification directly when explicitly selected.
- Never repeat valid verification solely because the agent changed.

## Verification standard

`.opencode/commands/check.md` (`/check`) is the single verification standard:
follow its routing and execute exactly the commands it defines. Do not add, skip or replace a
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

Integrated changes to frontend, Rust or Tauri config need a fresh AppImage.
The verifier executes the rebuild:

```sh
scripts/rebuild-restart-appimage.sh
```

Check `--status` and confirm the app restarted if it was running. Docs-only
changes do not need a rebuild.

- Do not edit app code that should be part of the running build; wait for
  `--status` to leave `running`.
- The worker stops the app and its WebKit processes before the AppImage runtime
  to avoid a SIGBUS crash from an early unmount; do not bypass it.
- `--foreground` only when synchronous output is needed; `--no-build` restarts
  without rebuilding.

## Overlay / VFS

- `plan_layout`/session behavior unchanged unless intended.
- Real game folder unchanged except passthrough logs.
- DLC menu, DLC save, UE4SS and native DLLs verified in the real game.
- Whiteouts and Overwrite writes behave as expected.
- `cargo test --locked` includes the VFS integration test.

## Architecture map (groma)

An architecture-affecting change — a module added or removed, component
boundaries moved, a new container — requires a `groma scan`, curation of
names, descriptions and relationships through the groma CLI, and the
`groma/` diff committed in the same PR. Hand-editing groma markdown
outside the CLI is forbidden. When a Backlog.md task changes repository
files, follow `groma agent-instructions backlog` to pin the task to the
components it touches.

## Git, review and handoff

The branch, review and merge gate lives in `AGENTS.md`. The artifact map and
the tracked/local lists live in `docs/README.md`. Close the session with
`/handoff`, which follows `backlog instructions task-finalization` and checks
the acceptance criteria and Definition of Done with evidence.
