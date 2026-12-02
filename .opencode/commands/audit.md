---
description: Audit Rust and frontend dependencies
---

Run the dependency audits and summarize actionable findings. Do not run `npm audit fix --force`.

!`cd src-tauri && "$HOME/.cargo/bin/cargo-audit"`
!`npm audit --omit=dev`
