---
name: S2MM VFS debug
description: Use when debugging S2MM VFS behavior, Steam/GOG DLC ownership, UE4SS or native DLL loading, VFS write routing, whiteouts, or a failed proton launch in Stalker 2.
---

# S2MM VFS debug

## Model

- Real game folder is never modified.
- Every path below the game root resolves as
  **Overwrite > merged farm > real game folder**.
- Reads come from the winning layer. Writes follow MO2 routing: an existing
  active mod-layer file is written in place to the winning mod source, a
  base-game-only file is copied up to Overwrite, and new files (including
  logs, dumps and shader cache) go to Overwrite.
- Deletes create a whiteout under `<overwrite>/.s2mm-whiteout/<rel>`;
  re-creating the path writes a new Overwrite object and clears the whiteout.
- `S2MM_VFS_PASSTHROUGH` is removed and must not be set; there is no log/dump
  bypass.
- No mounts and no copies into the game folder.

Key code:

- `src-tauri/src/vfs/shim.c` - the shim.
- `src-tauri/src/vfs/shim.rs` - aliases, Windows exe path, embedded shim.
- `src-tauri/src/vfs/{mod,exec,session}.rs` - shared types, exec wrapper, session state.
- `src-tauri/src/staging/farm.rs` - merged farm, layers and work directories.
- `<data>/vfs/s2mm-vfs.so` - extracted 64-bit shim.
- `<data>/vfs/s2mm-vfs32.so` - extracted 32-bit shim.
- `<data>/vfs/session.json` - game, upper, layers, work.
- `<data>/vfs/layers/merged` - farm.
- `<data>/vfs/work` - per-run work directories.
- `<data>/overwrite` - Overwrite.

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
grep merged /proc/<GameThread>/maps
ls <data>/vfs/layers/merged/Stalker2/Content/Paks/~mods
```

`state` (or the direct checks) must show whether `GameThread` and
`session.json` exist before any test.

## Triage order

1. `s2mm state` (or the direct fallback checks above) - game/session/farm/Overwrite.
2. Screenshot the window; menu or loading screen.
3. `UE4SS.log` - mods started, hooks registered.
4. `/proc/<GameThread>/maps | grep merged` - native DLLs/ASI from the farm.
5. Real game folder: `find <game> -newermt '-10 minutes' -type f`; expect no
   changes (logs, dumps and shader cache also go to Overwrite).
6. Overwrite: new files under `<data>/overwrite`, including logs, dumps,
   shader cache and generated configs.
7. If needed, inspect `S2MM_VFS_ALIAS`; only then enable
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
  `<overwrite>/.s2mm-whiteout/<game-relative-path>`. Remove the marker to
  restore it. A directory marker hides the whole subtree.
- **Logs, dumps or shader cache appear in Overwrite**: expected; new files
  always route to Overwrite. `S2MM_VFS_PASSTHROUGH` is removed and must not be
  set.
- **A write reached a mod file instead of Overwrite**: expected for an existing
  active mod-layer file; it is written in place to the winning mod source.
  Base-game-only files copy up to Overwrite.
- **A write landed in the real game**: the path is outside the game root, or
  the process is missing the shim/VFS environment. Check `LD_PRELOAD`,
  `S2MM_VFS_ROOT`, `S2MM_VFS_ALIAS` and the `S2MM_VFS_LOG` interception log.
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
- New Overwrite files.
