---
description: Run the canonical S2MM verification checks
---

This file is the single verification standard for S2MM.

## Routing

The orchestrator delegates this check to `verifier` with the exact
integrated revision and repository location. Wait for its report.
Do not rerun successful checks or inspect raw logs without cause.

The verifier executes the commands below directly.
Do not delegate recursively. When explicitly using Build as a
fallback, the primary agent may execute them directly.

## Commands

Run these commands from the repository root.

1. `npm run check`
2. `cargo test --locked --manifest-path src-tauri/Cargo.toml`
3. `cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml`

Report the final status/result line of every command, including each
`cargo test` `test result:` line and the `cargo check` `Finished` or error
line. For app-affecting changes, do not skip a failing check or replace a full
check with a narrower one; the docs-only exception below applies only to
docs-only changes. Do not commit as part of this command.

Keep full output in scratch log files. Return only the revision,
commands, exit codes, exact result lines and actionable failures.
A canceled, unfinished or failed check is not a passing check.
Evidence must apply to the assigned revision.

## Docs-only changes

Docs-only changes are Markdown/instructions only, with no code, config or
build/runtime input. They use the reduced `/check` docs-only rule instead of the
full commands above:

1. Run only relevant Node doc/workflow tests, for example `npm test` or a
   focused `node --test scripts/*.test.mjs`.
2. Verify the changed paths and report exact result lines.

Do not run Cargo tests/checks, full `/check`, `/rebuild`, release package builds
or game tests for docs-only changes. Full `/check` is mandatory for
app-affecting changes. `/rebuild` runs only when runtime, UI or packaging
verification of S2MM itself is required or the maintainer explicitly asks. If
unsure whether a code, config or build/runtime input is affected, use full
`/check`.
