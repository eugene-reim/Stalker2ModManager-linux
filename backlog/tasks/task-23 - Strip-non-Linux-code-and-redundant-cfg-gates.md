---
id: TASK-23
title: Strip non-Linux code and redundant cfg gates
status: Done
assignee: []
created_date: '2026-12-03T14:32:19Z'
updated_date: '2026-12-03T17:59:37Z'
labels: []
milestone: m-0
dependencies: []
references:
  - overlay
  - src-tauri/src/game.rs
  - src-tauri/src/util.rs
  - src-tauri/src/nexus.rs
  - src-tauri/src/lutris.rs
  - src-tauri/src/lib.rs
  - src-tauri/src/tools.rs
  - src-tauri/src/persistence.rs
  - src-tauri/build.rs
  - src-tauri/Cargo.toml
  - scripts/platform-surface.test.mjs
  - docs/BEHAVIOR.md
  - AGENTS.md
modified_files:
  - AGENTS.md
  - docs/BEHAVIOR.md
  - scripts/platform-surface.test.mjs
  - src-tauri/Cargo.lock
  - src-tauri/Cargo.toml
  - src-tauri/build.rs
  - src-tauri/src/game.rs
  - src-tauri/src/lib.rs
  - src-tauri/src/lutris.rs
  - src-tauri/src/main.rs
  - src-tauri/src/nexus.rs
  - src-tauri/src/overlay.rs
  - src-tauri/src/overlay/launch.rs
  - src-tauri/src/persistence.rs
  - src-tauri/src/staging/state.rs
  - src-tauri/src/tools.rs
  - src-tauri/src/util.rs
  - src-tauri/tests/overlay_ns.rs
  - src-tauri/tests/overlay_vfs.rs
  - groma/groups/tauri-backend-overlay-vfs.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/overlay.md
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
- [x] #1 No cfg(...) or cfg!(...) in src-tauri/src or src-tauri/build.rs selects on an OS or platform (windows, unix, macos, target_os) outside cfg(test) / cfg(all(test, ...)) — including the Linux gates in nexus.rs, lib.rs, overlay.rs and build.rs, and the cfg!(windows) branches in game.rs and util.rs
- [x] #2 src-tauri/src/main.rs has no windows_subsystem cfg_attr; src-tauri/Cargo.toml has no [target.'cfg(windows)'] dependency section (winreg dropped)
- [x] #3 Overlay module declarations are unconditional; after a groma scan, groma view resolves src-tauri/src/overlay/vfs.rs, ns.rs and launch.rs to a component
- [x] #4 cargo test --locked and cargo check --locked --features nexus pass; CI check green
- [x] #5 The groma map is updated in the same PR (rescan plus curation; the virtual component shrinks or is removed)
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Relevant /check commands pass with quoted result lines
- [x] #2 Tests added or updated for behavior changes
- [x] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [x] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Baseline: cargo test --locked and cargo check --locked --features nexus; record counts.
2. Remove Windows/macOS code and make Linux bodies unconditional: game.rs, util.rs, nexus.rs, persistence.rs (windows-only test), tools.rs, lutris.rs (44 attrs), lib.rs (not(windows)/target_os gates and Linux stubs), overlay.rs, overlay/launch.rs, staging/state.rs test attr; cargo check after each group.
3. build.rs (drop build_vfs gates), main.rs (windows_subsystem), Cargo.toml (drop [target.cfg(windows)] and winreg; libc into [dependencies]), src-tauri/tests headers.
4. Fix stale Windows wording: comments in game.rs/util.rs; tools.rs tr! messages in en+ru; docs/BEHAVIOR.md tools line.
5. Add scripts/platform-surface.test.mjs: no OS-selector cfg/cfg! in src-tauri/src and build.rs, no [target. in Cargo.toml.
6. groma scan; confirm groma view resolves overlay/vfs.rs, ns.rs, launch.rs; curate: shrink vfs-shim-and-overlay-host to the vfs.c contract, update overlay overview and AGENTS.md known limits.
7. Verify: npm run check, cargo test --locked, cargo check --locked --features nexus; quote result lines.
8. Backlog bookkeeping, PR chore/task-23-strip-non-linux-code, review gate, squash merge, AppImage rebuild, handoff.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Removed the dead Windows/macOS backend and every platform cfg gate: game detection/process control, winreg protocol handler, Lutris and tools bodies, overlay/CLI Linux fallbacks, build.rs, windows_subsystem, winreg dependency; libc moved to [dependencies]. Added scripts/platform-surface.test.mjs (3 tests) so no OS selector or [target.] section can return. groma: scan created vfs/ns/overlay-launch, combined them into overlay, removed the vfs-shim-and-overlay-host virtual component; a rescan reports created 0 and groma view resolves vfs.rs, ns.rs and launch.rs to overlay. Verification so far: cargo test --locked 166 lib + 9 integration + 1 VFS pass / 4 ignored, exit 0; cargo check --locked --features nexus Finished, exit 0; npm run check exit 0 (29 node tests; i18n 695 keys / 2 locales / 0 unused; version 0.3.1); guard grep for platform cfg in src-tauri/src, build.rs and tests returns no matches.

Review fix round (verdict 'Ready to merge: With fixes'): hardened scripts/platform-surface.test.mjs into a balanced-parenthesis matcher so whitespace, multi-line attributes, cfg_attr and cfg! cannot bypass it, with negative unit cases; cfg(test)/cfg(all(test, ...)) remain allowed per AC1. Fixed indentation left by attribute removal in lib.rs run() and two lutris.rs test helpers; dropped the stale #[allow(dead_code)] on hidden_command; moved the atomic-write doc onto write_bytes and corrected the move_path comment (EXDEV). Removed the deleted vfs-shim-and-overlay-host reference from this task. Re-verified: node guard 4/4; npm run check exit 0 (30 node tests; i18n 695 keys / 2 locales / 0 unused; version 0.3.1); cargo test --locked 166 lib + 9 integration + 1 VFS pass / 4 ignored; cargo check --locked --features nexus Finished.

Finalization evidence: AC1 grep over src-tauri/src, src-tauri/tests and build.rs has no platform cfg selector and the guard test fails those forms by construction; AC2 asserted by scripts/platform-surface.test.mjs (main.rs has no windows_subsystem, Cargo.toml has no [target.] and no winreg); AC3 groma view resolves overlay/vfs.rs, ns.rs and launch.rs to the overlay component after a rescan (created 0); AC4 cargo test --locked 166 lib + 9 integration + 1 VFS pass / 4 ignored and cargo check --locked --features nexus Finished, PR #51 CI check pass (3m12s); AC5 the groma map is in this PR and the virtual component is removed. DoD4: scoped re-review verdict Ready to merge: Yes on 1c0643d. Deferred minors from that verdict (Ready to merge: Yes): (1) findPlatformCfgs skips any attribute containing the substring test, so not(test)/any(test, windows) would slip through - no such attribute exists and the guard is a tripwire, not a proof; (2) the Cargo manifest regex requires [target without a space after the bracket - no current violation; (3) the guard scans raw text, so a comment containing test could hide a later attribute; (4) the pre-existing unused variable warning at lutris.rs:1433 is untouched. TASK-24 has an unrelated uncommitted milestone edit in the working tree and is not part of this PR.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Stripped the dead Windows/macOS backend and every platform cfg gate so TASK-1 builds on a Linux-only base. Removed the Windows LOCALAPPDATA probe, Game Pass/GOG/Epic detection, tasklist process control, the winreg nxm handler, the Linux fallback stubs and Windows-only tests; Linux bodies are unconditional and LaunchMethod::Auto keeps its prior always-Steam Linux behavior. Dropped windows_subsystem, winreg and the target-specific dependency sections; libc is a normal dependency. Added scripts/platform-surface.test.mjs (4 tests, balanced-parenthesis matcher) enforcing the rule. groma: overlay/vfs.rs, ns.rs and launch.rs are attributed to the overlay component and the vfs-shim-and-overlay-host virtual component is removed; AGENTS.md and docs/BEHAVIOR.md follow. Verification: npm run check exit 0 (30 node tests; i18n 695 keys / 2 locales / 0 unused; version 0.3.1); cargo test --locked 166 lib + 9 integration + 1 VFS pass / 4 ignored; cargo check --locked --features nexus Finished; CI check pass 3m12s. Review: first verdict With fixes (guard bypass), scoped re-review Ready to merge: Yes; deferred minors are named in the notes. PR #51.
<!-- SECTION:FINAL_SUMMARY:END -->
