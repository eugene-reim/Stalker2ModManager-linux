---
updated_date: '2026-12-26T12:00:00Z'
id: decision-7
title: 'VFS: per-process LD_PRELOAD over Overwrite > merged farm > real folder'
date: '2026-12-03T16:53:28Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30; amended 2026-12-26 for issue #69 (Steam VFS and MO2-compatible writes) and again 2026-12-26 for issue #81 (subsystem renamed to VFS, old paths and commands removed). Mods must resolve as an overlay while the real game folder stays untouched and the GOG DLC ownership check keeps passing. Steam installations must use the same S2MM-owned launch and VFS instead of Steam-client dispatch. Builds on #57 (unified S2MM umu launch) and decisions 14 and 17.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Run with a per-process LD_PRELOAD shim implemented in `src-tauri/src/overlay/vfs.c`, built and embedded by `build.rs`: every path below the game root resolves as Overwrite > merged mod layer > real game folder. Nothing is mounted and no mod files are copied into the game folder. Steam installations always use this VFS; other installations use it when Overlay mode is enabled. Overwrite lives at `<data>/overwrite`.

Amendment #69 supersedes the original write semantics:
- Write routing follows MO2/USVFS: existing Overwrite files update in place; existing active mod-layer files write in place to the winning mod source in the library through hard-linked layer entries; base-game-only files copy up to Overwrite; new files, including logs, dumps and `vkd3d-proton.cache.write`, go to Overwrite. The earlier "writes copy up into Overwrite" rule and `*.log`/`*.dmp` pass-through are superseded.
- Deletions create whiteouts under `<overwrite>/.s2mm-whiteout`; recreating a deleted path creates a new Overwrite object and clears its whiteout. Failed read-write (`r+`) opens preserve whiteouts and create no Overwrite parents.
- `S2MM_VFS_PASSTHROUGH` is removed; stale values have no effect.
- `S2MM_VFS_ALIAS` covers `dosdevices/c:` and `z:` prefixes for Wine and Steam compatdata prefixes; drive symlinks created later (for example Proton's `pfx/dosdevices/s:`) are resolved at call time. `fopen`, `fopen64`, `freopen`, `creat` and the standard file/directory hooks are intercepted.
- The merged layer must hard-link mod sources; failure is an explicit layer-build error, never a silent copy.
- Steam installs launch through S2MM-owned umu/Proton with a saved profile (mandatory valid profile, `GAMEID=umu-1643320`, `STEAM_COMPAT_CLIENT_INSTALL_PATH` when discoverable, compatdata `drive_c`/`pfx/drive_c` prefix validation) and mandatory VFS; Steam-client dispatch is removed. Stored legacy `launchMethod=steam` reads as `Auto` without rewriting `state.json` on load.

Amendment #81 (2026-12-26) renames the subsystem to VFS and removes the old names without migration:
- Backend paths are `src-tauri/src/vfs/{mod,shim,exec,session}.rs`, the shim is `src-tauri/src/vfs/shim.c`, and the farm is `src-tauri/src/staging/farm.rs`.
- Runtime state lives under `<data>/vfs/`: `layers/`, `work/`, `session.json` and `s2mm-vfs.so`.
- The CLI exposes `s2mm vfs farm|launch|session|finish`; the old `s2mm overlay` commands and `overlay run` are removed.
- The setting is `vfsStaging` and the UI label is "VFS mode"; no compatibility alias or state migration is added.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
The DLC check passes; the shim is `overlay/vfs.c`, built and embedded; no mod files are copied into the game folder on VFS runs. VFS writes mutate the winning mod source in the mod library and keep logs, dumps and shader cache in Overwrite, so `S2MM_VFS_PASSTHROUGH` is gone. Hard-link support is required to build layers; filesystems without it fail explicitly. Steam runs require VFS and a valid launch profile independent of `overlayStaging`. Stop terminates the scope without a graceful game shutdown, so buffered edits not yet written to disk are lost. Legacy stored Steam launch method migrates to `Auto`; earlier #57 delivered the unified launcher and #69 adds Steam VFS and MO2-compatible writes. The #81 amendment supersedes the historical `overlay/vfs.c` path, `overlayStaging` name and old commands with `vfs/shim.c`, `vfsStaging` and `s2mm vfs ...`; no migration is provided.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
FUSE/kernel overlayfs (rejected: replacing Binaries/Win64 breaks the DLC check); per-mod lowerdir stacks (rejected: mount page limit); copy into the game folder (rejected: mutates the install); Steam-client launch through `steam://` or `xdg-open` (rejected: no VFS, Steam VFS is mandatory); copy-up-only writes (rejected: breaks MO2 in-place mod edits and duplicates data).
<!-- SECTION:ALTERNATIVES:END -->

