---
id: TASK-24
title: Rename the overlay subsystem to VFS and remove the dead mount path
status: To Do
assignee: []
created_date: '2026-12-03T15:05:37Z'
updated_date: '2026-12-03T15:06:04Z'
labels: []
dependencies:
  - TASK-23
  - TASK-1
priority: medium
type: chore
ordinal: 2100
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The kernel overlayfs mount path is dead in production: new_overlay_session and direct_spec always set mounts to an empty vector, the mount branch in ns.rs is unreachable from any production path, plan_layout has one call site that discards its result, ensure_prefix_command is test-only, and overlay-session-exec is manually reachable only. What actually runs is the LD_PRELOAD VFS (direct_spec sets LD_PRELOAD and S2MM_VFS_*). The "overlay" name therefore evokes a rejected mechanism. Scope: split the overlay facade by responsibility - farm building (build_layers, specs_from_plan) moves to staging/farm.rs; the VFS contract (env, ExecSpec, describe) moves to vfs/mod.rs; overlay/vfs.rs becomes vfs/shim.rs; overlay/ns.rs becomes vfs/exec.rs without the mount branch (keep AppImage env stripping and exec); overlay/launch.rs is deleted (prefix_command creation and the overlay-session-exec entry; the one-time old-wrapper cleanup moves into TASK-1 YAML cleanup); drop session.mounts and the vfs flag; remove ExecSpec.mounts and plan_layout; rename LaunchKind::Direct to Vfs. Data and settings migration: <data>/overlay/ becomes <data>/vfs/ via a one-time fs::rename on startup when the old path exists; settings.overlay_staging becomes vfs_staging with a serde alias for old state files. CLI: s2mm overlay farm|run|launch|session|finish becomes s2mm vfs ..., the broken run subcommand is removed (tools-through-VFS is TASK-3), an optional deprecated alias may remain for one release. UI: "Overlay mode (experimental)" becomes "VFS mode" in en and ru; drop "experimental" (the path is verified in the real game). Docs and map in the same PR: AGENTS behavior notes, STATE key paths, groma rescan plus curation (the session description still mentions the dead mounts). Sequencing: lands after TASK-23 and TASK-1.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 No overlayfs/mount code remains: the ns.rs mount branch, plan_layout, ExecSpec.mounts, session.mounts and overlay/launch.rs are gone; the exec helper only strips the AppImage environment and execs with the VFS environment
- [ ] #2 Module layout matches responsibilities: staging/farm.rs builds the farm; vfs/mod.rs, vfs/shim.rs, vfs/exec.rs and vfs/session.rs hold the VFS contract; LaunchKind is Vfs
- [ ] #3 A state.json with overlay_staging loads as vfs_staging (serde alias); <data>/overlay/ is renamed to <data>/vfs/ once on startup when present
- [ ] #4 CLI is s2mm vfs ...; the broken run subcommand is removed; scripts and docs reference the new name
- [ ] #5 UI shows VFS mode in en and ru without experimental; npm run i18n:check is green
- [ ] #6 cargo test --locked, cargo check --locked --features nexus and npm run check pass; the groma map is rescanned and curated in the same PR
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
