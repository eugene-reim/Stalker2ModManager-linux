---
description: Run the canonical S2MM verification checks
---

Run these commands from the repository root. This file is the single
verification standard for S2MM; `/verify` reads and delegates to it.

1. `npm run check`
2. `cargo test --locked --manifest-path src-tauri/Cargo.toml`
3. If any Rust file changed in the working tree or in the `base..head` range
   under review:
   `cargo check --locked --features nexus --manifest-path src-tauri/Cargo.toml`

Quote the exact result lines for every command that ran: the `npm run check`
summary and every `cargo test` `test result:` line. Do not skip a failing check,
do not replace a check with a narrower one, and do not commit while any check
fails.
