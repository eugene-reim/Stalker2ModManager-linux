---
name: S2MM definition of done
description: Use before claiming an S2MM change is complete, before a commit or PR, and when deciding which checks a Rust, frontend, RPM or VFS change needs.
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
follow its routing and execute the commands it defines for the change type. Do
not add, skip or replace a check outside the `/check` docs-only exception.
Report the exact result lines. If any section below and `check.md` differ,
`check.md` wins.

Docs-only changes (Markdown/instructions only, no code, config or build/runtime
input) use the `/check` docs-only exception: relevant Node doc/workflow tests
and changed-path verification, with no Cargo, no release package builds and no
game tests. Full `/check` is mandatory for app-affecting changes; if unsure
whether a code, config or build/runtime input is affected, use full `/check`.

## Rust / backend

`/check` is authoritative for Rust: it runs the Nexus `cargo check` and
`cargo test`.

- Add or update tests when behavior changes.
- Do not leave new warnings in touched code.
- For VFS changes also run the real-game smoke check; unit tests alone
  are not enough.

## Frontend

`/check` is authoritative for the frontend through `npm run check`, which covers
typecheck, build, i18n, node tests and the version check.

- Every UI key exists in `en.json` and `ru.json` with identical placeholders.
- Check the Russian text, not only English.
- Use explicit dotted keys; no new German fallback strings.

## App-affecting changes

Full `/check` is mandatory for app-affecting changes; if unsure whether a code,
config or build/runtime input is affected, use full `/check`. The verifier
executes `/rebuild` only when runtime, UI or packaging verification of S2MM
itself is required or the maintainer explicitly asks:

```sh
scripts/rebuild-restart-rpm.sh
```

Check `--status` and confirm the app restarted if it was running. Docs-only
changes do not need `/rebuild`; they use the `/check` docs-only exception
instead of full `/check`. Fedora RPM verification is now active: the local
rebuild builds the RPM, extracts it into a per-run staging directory and
launches the packaged binary.

- Do not edit app code that should be part of the running build; wait for
  `--status` to leave `running`.
- The worker stops only the processes in the recorded dev session (SIGTERM
  then SIGKILL after 5 seconds) before launching the new extracted binary; do
  not bypass it.
- `--foreground` only when synchronous output is needed; `--no-build` restarts
  the last staged binary without rebuilding.

## VFS

- VFS layer build, session state and finish cleanup unchanged unless intended.
- Real game folder unchanged; VFS logs, dumps and shader cache are captured
  in Overwrite root storage (`~mods/`, `Win64/`, `GameRoot/`).
- Overwrite and root-layout mod files use the shared root layout
  (`overwrite/<root>/<rel>`, `mods/<id>/files/<root>/<rel>` with
  `rootLayout: true`); old logical-layout mods and Overwrite migration
  (`.s2mm-layout` marker `v2`, collision refusal, no game-folder migration)
  behave as expected. Whiteout keys stay game-relative under
  `<overwrite>/.s2mm-whiteout/<full game-relative path>`; plan targets and
  Overwrite CLI paths stay logical game-relative, while mod config/keybinding
  labels remain relative to `files/` and root-prefixed for root-layout mods.
- DLC menu, DLC save, UE4SS and native DLLs verified in the real game.
- Whiteouts and Overwrite writes behave as expected; both 64-bit and 32-bit
  shims map upper paths through `S2MM_VFS_UPPER_ROOTS`.
- `cargo test --locked` includes the VFS integration test.

## Architecture changes

Update durable decision records only when rationale or constraints change. Verify changed interfaces and dependencies against source and tests.

## Git, review and handoff

The branch, review and merge gate lives in `AGENTS.md`. The artifact map and
the tracked/local lists live in `docs/README.md`. Close the session with
`/handoff`, which records evidence and acceptance in the GitHub issue.
