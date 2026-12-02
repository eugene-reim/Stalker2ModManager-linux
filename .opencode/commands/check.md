---
description: Run the canonical S2MM verification checks
---

Run these commands from the repository root. This file is the single
verification standard for S2MM; `/verify` reads and delegates to it.

1. `npm run check`
2. `cargo test --locked --manifest-path src-tauri/Cargo.toml`
3. `cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml`

Report the final status/result line of every command, including each
`cargo test` `test result:` line and the `cargo check` `Finished` or error
line. Do not skip a failing check, do not replace a check with a narrower one,
and do not commit as part of this command.
