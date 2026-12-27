---
name: S2MM VFS debug
description: Use when debugging S2MM VFS behavior, Steam/GOG DLC ownership, UE4SS or native DLL loading, VFS write routing, whiteouts, or a failed proton launch in Stalker 2.
---

# S2MM VFS debug

## Model

- Real game folder is never modified.
- Every path below the game root resolves as
  **Overwrite > merged farm > real game folder**.
- Overwrite is root-keyed: virtual game-relative paths map through the shared
  root table `~mods` -> `Stalker2/Content/Paks/~mods`, `Win64` ->
  `Stalker2/Binaries/Win64`, `GameRoot` -> game root (fallback for all other
  paths), and are stored at `<overwrite>/<root>/<rel>`. The merged layer and
  real game folder stay full virtual paths; plan targets, Overwrite listings
  and `overwrite` CLI paths are logical game-relative paths. Mod config-file
  and keybinding file labels are relative to the mod's `files/` directory and
  root-prefixed (`Win64/...`) for root-layout mods; the physical path remains
  the request value.
- Reads come from the winning layer. Writes follow MO2 routing: an existing
  active mod-layer file is written in place to the winning mod source, a
  base-game-only file is copied up to Overwrite, and new files (including
  logs, dumps and shader cache) go to Overwrite root storage.
- Deletes create a whiteout under
  `<overwrite>/.s2mm-whiteout/<full game-relative path>` (a virtual key, not
  the root-keyed storage path); a directory marker hides the whole subtree.
  Re-creating a deleted active mod-layer path updates the winning mod source in
  place; a deleted base-only or new path creates a new Overwrite object; both
  clear the whiteout.
- `S2MM_VFS_PASSTHROUGH` is removed and must not be set; there is no log/dump
  bypass.
- No mounts and no copies into the game folder.

Key code:

- `src-tauri/src/vfs/shim.c` - the shim.
- `src-tauri/src/vfs/shim.rs` - aliases, Windows exe path, embedded shim.
- `src-tauri/src/vfs/{mod,exec,session}.rs` - shared types, exec wrapper, session state.
- `src-tauri/src/roots.rs` - shared root table, env mapping and Overwrite migration.
- `src-tauri/src/staging/farm.rs` - merged farm, layers and work directories.
- `<data>/vfs/s2mm-vfs.so` - extracted 64-bit shim.
- `<data>/vfs/s2mm-vfs32.so` - extracted 32-bit shim.
- `<data>/vfs/session.json` - `game`, `upper` (absolute Overwrite root path),
  `work` and `layers` (absolute host paths), `startedAt`, `origins`
  (lowercase game-relative target -> `{modId, source}` object, with `source`
  the absolute mod file path) and `upperBefore` (lowercase game-relative
  targets already in Overwrite before the run).
- `<data>/vfs/layers/merged` - farm.
- `<data>/vfs/work` - per-run work directories.
- `<data>/overwrite` - Overwrite root. Files live under `~mods/`, `Win64/` and
  `GameRoot/`; `.s2mm-layout` holds `v2`; whiteouts live under
  `.s2mm-whiteout/<full game-relative path>`.
- `mods/<id>/files/<root>/<rel>` - root-layout mod (`rootLayout: true`); old
  logical-layout mods (`rootLayout: false`, the default) keep their existing
  `files/` classifier layout. Mod config and keybinding file labels are
  relative to `files/` and therefore root-prefixed for root-layout mods.

## First commands

The helper `.opencode/tools/s2mm` is local-only. It is not tracked and may be
absent in a fresh clone; if it exists, prefer it:

```sh
.opencode/tools/s2mm state
.opencode/tools/s2mm logs ue4ss --lines 60
.opencode/tools/s2mm logs game --lines 40
.opencode/tools/s2mm vfs resolve 'Stalker2/Binaries/Win64/dwmapi.dll'
.opencode/tools/s2mm vfs ls 'Stalker2/Content/Paks/~mods'
```

Direct fallback when the helper is absent (`<data>` is the S2MM data directory
from `docs/BEHAVIOR.md`):

```sh
pgrep -x GameThread
test -f <data>/vfs/session.json && cat <data>/vfs/session.json
ls <data>/vfs/layers/merged <data>/overwrite
cat <data>/overwrite/.s2mm-layout
ls <data>/overwrite/Win64 <data>/overwrite/GameRoot
ls <data>/overwrite/.s2mm-whiteout
grep merged /proc/<GameThread>/maps
ls <data>/vfs/layers/merged/Stalker2/Content/Paks/~mods
```

## Overwrite layout and CLI

- Physical storage: `<data>/overwrite/<root>/<rel>` for `~mods`, `Win64` and
  `GameRoot`; `.s2mm-layout` holds `v2`; whiteouts are
  `<data>/overwrite/.s2mm-whiteout/<full game-relative path>`. Physical root
  folders and `.s2mm-*` metadata are hidden from Overwrite listings and plan;
  plan targets and `overwrite` CLI paths stay logical game-relative, while mod
  config/keybinding labels stay relative to `files/` and root-prefixed for
  root-layout mods.
- Old flat Overwrite data (`<data>/overwrite/Stalker2/...`) is migrated once at
  startup and on non-dry CLI commands under the operation lock:
  `Stalker2/Content/Paks/~mods/<rel>` -> `~mods/<rel>`,
  `Stalker2/Binaries/Win64/<rel>` -> `Win64/<rel>`, all other entries ->
  `GameRoot/<old rel>`; whiteouts and reserved `.s2mm-*` entries are
  preserved. Collisions, non-empty targets or non-directory ancestors fail
  with a localized error and no files changed; root-keyed folders without a
  marker get the marker, and dry-run launch/run commands read an unmigrated
  Overwrite read-only without migrating. There is no backup
  migration/restoration or game-folder migration.
- CLI examples (logical game-relative paths, not physical root paths):
  - `s2mm overwrite list` prints logical paths such as
    `Stalker2/Content/Paks/~mods/Foo.pak` or
    `Stalker2/Binaries/Win64/UE4SS.log`.
  - `s2mm overwrite import Stalker2/Content/Paks/~mods/Foo.pak` moves an
    unmanaged game-folder file into matching root storage.
  - `s2mm overwrite sync <mod-id> --path Stalker2/Binaries/Win64/UE4SS.log`
    moves the logical Overwrite file into the mod; a root-layout mod receives
    `files/<root>/<rel>`, an old logical-layout mod keeps classifier layout.
  - `s2mm overwrite create-mod "From Overwrite"` creates a root-layout mod
    (`rootLayout: true`) preserving root folders and clears Overwrite.
  - `s2mm overwrite clear` removes Overwrite data and whiteouts while
    preserving `.s2mm-layout`.

`state` (or the direct checks) must show whether `GameThread` and
`session.json` exist before any test.

## Triage order

1. `s2mm state` (or the direct fallback checks above) - game/session/farm/Overwrite.
2. Screenshot the window; menu or loading screen.
3. `UE4SS.log` - mods started, hooks registered.
4. `/proc/<GameThread>/maps | grep merged` - native DLLs/ASI from the farm.
5. Real game folder: `find <game> -newermt '-10 minutes' -type f`; expect no
   changes (logs, dumps and shader cache also go to Overwrite).
6. Overwrite: new files under root-keyed storage (`<data>/overwrite/Win64/`,
   `<data>/overwrite/GameRoot/`, `<data>/overwrite/~mods/`), including logs,
   dumps, shader cache and generated configs; check `.s2mm-layout` and
   `.s2mm-whiteout/<full game-relative path>`.
7. If needed, inspect `S2MM_VFS_ROOT`, `S2MM_VFS_UPPER_ROOTS`,
   `S2MM_VFS_UPPER`, `S2MM_VFS_LAYER` and `S2MM_VFS_ALIAS`;
   `S2MM_VFS_UPPER_ROOTS` is the `|`-separated
   `virtual-prefix=root-folder` mapping
   (`Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot`).
   Missing or empty uses that fixed default; malformed or reserved values
   disable the shim. Only then enable
   `S2MM_VFS_LOG=<scratch>/s2mm-vfs.log` for one run, grep, then remove it.
   Never leave verbose logging on.

## Known failure modes

- **DLC missing**: the exe directory must stay real. Confirm the shim is loaded
  in the game process and the c: alias under the effective prefix's
  `dosdevices` is present (`<prefix>/pfx/dosdevices/c:/<rel>` for Steam
  compatdata profiles, `<prefix>/dosdevices/c:/<rel>` for direct Wine
  prefixes). Wine’s loader uses the `pfx/dosdevices` spelling for DLLs.
- **UE4SS not loading**: check `WINEDLLOVERRIDES` contains `dwmapi=n,b` (and the
  other proxies from Lutris), that the farm has `Win64/dwmapi.dll` and
  `ue4ss/UE4SS.dll`, and that maps show a `merged` path.
- **A file is invisible**: inspect
  `<overwrite>/.s2mm-whiteout/<full game-relative path>`. Remove the marker to
  restore it. A directory marker hides the whole subtree.
- **A logical path is missing from Overwrite**: physical storage is root-keyed
  (`<overwrite>/~mods/`, `Win64/`, `GameRoot/`), and root folders are hidden
  from listings and plan. Check the marker `.s2mm-layout` (`v2`); old flat
  entries are migrated at startup or on non-dry CLI commands, and dry-run
  launch/run commands only read them read-only.
- **Migration failed on startup or CLI**: a collision exists between root
  folders and legacy entries, a target already exists, a target is non-empty,
  or an ancestor is not a directory. No files were changed; move or remove the
  legacy entries after backing them up, then retry. Do not delete
  `.s2mm-layout` to skip migration.
- **Logs, dumps or shader cache appear in Overwrite**: expected; new files
  always route to Overwrite root storage. `S2MM_VFS_PASSTHROUGH` is removed
  and must not be set.
- **A write reached a mod file instead of Overwrite**: expected for an existing
  active mod-layer file; it is written in place to the winning mod source.
  Base-game-only files copy up to Overwrite.
- **A write landed in the real game**: the path is outside the game root, or
  the process is missing the shim/VFS environment. Check `LD_PRELOAD`,
  `S2MM_VFS_ROOT`, `S2MM_VFS_UPPER_ROOTS`, `S2MM_VFS_ALIAS` and the
  `S2MM_VFS_LOG` interception log.
- **A root-layout mod file is unmapped or a tool path fails**: root-layout mods
  need `mods/<id>/files/<root>/<rel>` with a known root (`rootLayout: true`);
  old logical-layout mods keep the classifier layout with `rootLayout: false`.
  External tool program and working-directory paths in the mod library map to
  the winning active VFS plan target; disabled, excluded, unmapped or
  whiteouted paths fail with a localized error instead of launching the
  physical library file. Overwrite paths for tools use the same root mapping
  and virtual whiteout keys.
- **`wrong ELF class`**: expected and harmless during the intentional dual
  preload. Wine and `.sh` tool launches preload both `s2mm-vfs.so` and
  `s2mm-vfs32.so`, so ld.so warns when it skips the other ELF class; loader
  log suppression remains issue #70. `s2mm vfs run` preloads only the 64-bit
  host shim, so a warning there means the wrong class was loaded.

## Safety

- Never run `wineserver -k` while `GameThread` exists.
- Never use `pkill -f` with a pattern that can match the current shell.
- Do not edit original game files. Any explicitly approved configuration change requires a backup.
- Do not start a game test while another session/game is active.

## Evidence to keep

- The exact `s2mm state` output.
- The screenshot path.
- `UE4SS.log` mtime and the last hook lines.
- The real game folder diff (expected empty; logs, dumps and shader cache are
  in Overwrite).
- New Overwrite files (root-keyed under `~mods/`, `Win64/`, `GameRoot/`),
  `.s2mm-layout`, and any `.s2mm-whiteout/<full game-relative path>` markers.
