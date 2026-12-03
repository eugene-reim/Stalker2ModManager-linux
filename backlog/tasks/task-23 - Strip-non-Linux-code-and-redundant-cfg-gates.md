---
id: TASK-23
title: Strip non-Linux code and redundant cfg gates
status: To Do
assignee: []
created_date: '2026-12-03T14:32:19Z'
updated_date: '2026-12-03T15:05:56Z'
labels: []
dependencies: []
priority: high
type: chore
ordinal: 500
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The 2026-11-30 decision "Windows is out of scope" was implemented for packaging and launch methods only; removing the dead platform code itself was never tasked (gap identified 2026-12-03 during the Backlog/groma migration). Scope: remove the Windows and macOS branches that can never be exercised - game.rs (LOCALAPPDATA probe, C:\XboxGames scan, cfg!(windows) branches), util.rs (windows x2, macos, all(unix, not(macos)), cfg!(windows)), nexus.rs (windows branch), persistence.rs (windows), tools.rs (windows and its not(windows) wrappers), lib.rs (1 windows, 10 not(windows), 5 not(target_os = "linux") fallbacks), src-tauri/src/main.rs (windows_subsystem cfg_attr), and src-tauri/Cargo.toml (the Windows-only winreg target dependency); make the lutris.rs / tools.rs / lib.rs not(windows) bodies unconditional. Then drop the now-redundant cfg(target_os = "linux") / cfg(not(...)) / cfg(unix) gates in overlay.rs, nexus.rs, game.rs, lib.rs and src-tauri/build.rs (the gates around build_vfs): on a Linux-only product they gate nothing, and unconditional mod declarations let the deterministic groma scanner attribute the cfg-gated overlay modules, closing the documented map blind spot (the vfs-shim-and-overlay-host virtual component can then shrink to the vfs.c contract only). Keep cfg(test). Sequencing: lands before TASK-1 so the launcher work builds on a Linux-only base.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 No cfg(...) or cfg!(...) in src-tauri/src or src-tauri/build.rs selects on an OS or platform (windows, unix, macos, target_os) outside cfg(test) / cfg(all(test, ...)) — including the Linux gates in nexus.rs, lib.rs, overlay.rs and build.rs, and the cfg!(windows) branches in game.rs and util.rs
- [ ] #2 src-tauri/src/main.rs has no windows_subsystem cfg_attr; src-tauri/Cargo.toml has no [target.'cfg(windows)'] dependency section (winreg dropped)
- [ ] #3 Overlay module declarations are unconditional; after a groma scan, groma view resolves src-tauri/src/overlay/vfs.rs, ns.rs and launch.rs to a component
- [ ] #4 cargo test --locked and cargo check --locked --features nexus pass; CI check green
- [ ] #5 The groma map is updated in the same PR (rescan plus curation; the virtual component shrinks or is removed)
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
