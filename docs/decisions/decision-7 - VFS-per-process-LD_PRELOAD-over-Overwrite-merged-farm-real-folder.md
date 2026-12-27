---
updated_date: '2026-12-27T00:00:00Z'
id: decision-7
title: 'VFS: per-process LD_PRELOAD over Overwrite > merged farm > real folder'
date: '2026-12-03T16:53:28Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30; amended 2026-12-26 for issue #69 (Steam VFS and MO2-compatible writes), again 2026-12-26 for issue #81 (subsystem renamed to VFS, old paths and commands removed), 2026-12-27 for issue #59 (external tools and native CLI commands through the VFS), 2026-12-27 for issue #112 (in-place replacement of active mod-layer files), 2026-12-27 for issue #113 (mod-library external tool path mapping), and 2026-12-27 for issue #105 (VFS is the only launch mode). Mods must resolve as an overlay while the real game folder stays untouched and the GOG DLC ownership check keeps passing. Steam installations must use the same S2MM-owned launch and VFS instead of Steam-client dispatch. Builds on #57 (unified S2MM umu launch) and decisions 14 and 17.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Run with a per-process LD_PRELOAD shim implemented in `src-tauri/src/overlay/vfs.c`, built and embedded by `build.rs`: every path below the game root resolves as Overwrite > merged mod layer > real game folder. Nothing is mounted and no mod files are copied into the game folder. Steam installations always use this VFS; other installations use it when Overlay mode is enabled. Overwrite lives at `<data>/overwrite`.

Amendment #69 supersedes the original write semantics:
- Write routing follows MO2/USVFS: existing Overwrite files update in place; existing active mod-layer files write in place to the winning mod source in the library through hard-linked layer entries, including replacement via temp+rename, rename-over or delete+recreate; base-game-only files copy up to Overwrite; new files, including logs, dumps and `vkd3d-proton.cache.write`, go to Overwrite. The earlier "writes copy up into Overwrite" rule and `*.log`/`*.dmp` pass-through are superseded.
- Deletions create whiteouts under `<overwrite>/.s2mm-whiteout`; delete-only stays a whiteout, recreating a deleted active mod-layer path updates the winning mod source in place and clears its whiteout, and recreating a deleted base-only or new path creates a new Overwrite object and clears its whiteout. Failed read-write (`r+`) opens preserve whiteouts, leave the mod source untouched and create no Overwrite parents.
- `S2MM_VFS_PASSTHROUGH` is removed; stale values have no effect.
- `S2MM_VFS_ALIAS` covers `dosdevices/c:` and `z:` prefixes for Wine and Steam compatdata prefixes; drive symlinks created later (for example Proton's `pfx/dosdevices/s:`) are resolved at call time. `fopen`, `fopen64`, `freopen`, `creat` and the standard file/directory hooks are intercepted.
- The merged layer must hard-link mod sources; failure is an explicit layer-build error, never a silent copy.
- Steam installs launch through S2MM-owned umu/Proton with a saved profile (mandatory valid profile, `GAMEID=umu-1643320`, `STEAM_COMPAT_CLIENT_INSTALL_PATH` when discoverable, compatdata `drive_c`/`pfx/drive_c` prefix validation) and mandatory VFS; Steam-client dispatch is removed. Stored legacy `launchMethod=steam` reads as `Auto` without rewriting `state.json` on load.

Amendment #81 (2026-12-26) renames the subsystem to VFS and removes the old names without migration:
- Backend paths are `src-tauri/src/vfs/{mod,shim,exec,session}.rs`, the shim is `src-tauri/src/vfs/shim.c`, and the farm is `src-tauri/src/staging/farm.rs`.
- Runtime state lives under `<data>/vfs/`: `layers/`, `work/`, `session.json` and `s2mm-vfs.so`.
- The CLI exposes `s2mm vfs farm|launch|session|finish`; the old `s2mm overlay` commands and `overlay run` are removed.
- The setting is `vfsStaging` and the UI label is "VFS mode"; no compatibility alias or state migration is added.

Amendment #59 (2026-12-27) adds external tools and native CLI commands to the VFS:
- External tools (`Db.tools`) launch through the VFS with the saved launch profile and the full VFS run lifecycle. `.exe`, `.bat` and `.cmd` use the profile's Proton/umu runtime, `.sh` runs natively, and writes follow the same Overwrite and winning-mod-source rules so the real game folder stays unchanged.
- The shim builds and embeds both ELF classes (`s2mm-vfs.so` and `s2mm-vfs32.so`). Wine/Proton launches and `.sh` external tools preload both paths so each process loads its matching class; `s2mm vfs run` preloads only the 64-bit host shim.
- The CLI exposes `s2mm vfs farm|launch|run|session|finish`, extending the #81 list with `run`. `s2mm vfs run [--dry-run] -- <program> [args...]` runs a native command with `LD_PRELOAD` set to the host shim and `S2MM_VFS_ROOT/UPPER/LAYER/ALIAS` against the current farm and Overwrite. Stdio stays visible, the exit status propagates, and the staging lock and VFS session are begun and cleaned up on success and error. It requires no launch profile or umu; `--dry-run` prints argv, cwd and env JSON without staging.

Amendment #113 (2026-12-27) maps external-tool paths that physically live inside the S2MM mod library:
- A tool program or working-directory path inside the mod library resolves to the winning active VFS plan target instead of the physical library path. Program paths require an active winning plan file for that source; working directories require every active planned file under the directory to agree on the virtual target prefix.
- Disabled, excluded, unmapped or whiteouted library paths are rejected with a localized error and never launch the physical library file. Host paths outside the game folder and mod library keep the #59 physical behavior.

Amendment #105 (2026-12-27) makes VFS the only launch mode and supersedes the original conditional VFS rule and the #81 `vfsStaging` setting clause:
- Game and tool launches use the mandatory VFS on Steam, GOG and Lutris; there is no non-VFS launch path. The #81 `vfsStaging` setting and its "VFS mode" UI toggle are removed; stale `vfsStaging` and `useHardlinks` fields in existing settings load safely, are ignored and are dropped on the next save.
- The legacy deploy, Apply, backup and mode-C staging path is removed: `deployment.json`, backups, deployed-file and directory tracking, the `apply`, `verify` and `staging` CLI commands, and old mode-C manifest and baseline recovery are gone. Removed CLI commands fail with an explicit VFS-only error, and `s2mm vfs finish` recovers pending runs and stale staging locks while refusing a live child process group.
- Existing state with old deployment or mode-C run data loads safely but is not migrated or applied; there is no automatic game-folder migration or cleanup of previously deployed files. Unmanaged physical files under the game's `~mods` folder are only reported read-only for explicit manual import.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
The DLC check passes; the shim is `overlay/vfs.c`, built and embedded; no mod files are copied into the game folder on VFS runs. VFS writes mutate the winning mod source in the mod library and keep logs, dumps and shader cache in Overwrite, so `S2MM_VFS_PASSTHROUGH` is gone. Hard-link support is required to build layers; filesystems without it fail explicitly. Steam runs require VFS and a valid launch profile independent of `overlayStaging`. Stop terminates the scope without a graceful game shutdown, so buffered edits not yet written to disk are lost. Legacy stored Steam launch method migrates to `Auto`; earlier #57 delivered the unified launcher and #69 adds Steam VFS and MO2-compatible writes. The #81 amendment supersedes the historical `overlay/vfs.c` path, `overlayStaging` name and old commands with `vfs/shim.c`, `vfsStaging` and `s2mm vfs ...`; no migration is provided. The #59 amendment extends VFS to external tools and `s2mm vfs run`, with native CLI runs using only the host 64-bit shim and needing no launch profile. The #113 amendment maps mod-library tool program and working-directory paths to active VFS targets and rejects inactive or whiteouted library paths. The #105 amendment makes VFS mandatory on every platform, removes the #81 `vfsStaging` setting and the legacy deploy/apply/backup/mode-C path, and provides no automatic game-folder migration.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
FUSE/kernel overlayfs (rejected: replacing Binaries/Win64 breaks the DLC check); per-mod lowerdir stacks (rejected: mount page limit); copy into the game folder (rejected: mutates the install); Steam-client launch through `steam://` or `xdg-open` (rejected: no VFS, Steam VFS is mandatory); copy-up-only writes (rejected: breaks MO2 in-place mod edits and duplicates data).
<!-- SECTION:ALTERNATIVES:END -->

