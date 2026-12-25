---
name: S2MM VFS debug
description: Use when debugging S2MM overlay/VFS behavior, Steam/GOG DLC ownership, UE4SS or native DLL loading, whiteouts, passthrough logs, or a failed proton launch in Stalker 2.
---

# S2MM VFS debug

## Model

- Real game folder is never modified.
- Every path below the game root resolves as
  **Overwrite > merged farm > real game folder**.
- Reads come from the winning layer. Writes copy up into Overwrite.
- Deletes create a whiteout under `<overwrite>/.s2mm-whiteout/<rel>`.
- `*.log` and `*.dmp` bypass the overlay and stay in the real folder.
- No mounts and no copies into the game folder.

Key code:

- `src-tauri/src/overlay/vfs.c` - the shim.
- `src-tauri/src/overlay/vfs.rs` - aliases, Windows exe path, embedded shim.
- `<data>/vfs/s2mm-vfs.so` - extracted shim.
- `<data>/overlay/session.json` - game, upper, layers, work.
- `<data>/overlay/layers/merged` - farm.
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
test -f <data>/overlay/session.json && cat <data>/overlay/session.json
ls <data>/overlay/layers/merged <data>/overwrite
grep merged /proc/<GameThread>/maps
ls <data>/overlay/layers/merged/Stalker2/Content/Paks/~mods
```

`state` (or the direct checks) must show whether `GameThread` and
`session.json` exist before any test.

## Triage order

1. `s2mm state` (or the direct fallback checks above) - game/session/farm/Overwrite.
2. Screenshot the window; menu or loading screen.
3. `UE4SS.log` - mods started, hooks registered.
4. `/proc/<GameThread>/maps | grep merged` - native DLLs/ASI from the farm.
5. Real game folder: `find <game> -newermt '-10 minutes' -type f ! -name '*.log'`.
6. Overwrite: new files under `<data>/overwrite`.
7. Only if needed, enable `S2MM_VFS_LOG=<scratch>/s2mm-vfs.log` for one run,
   grep, then remove it. Never leave verbose logging on.

## Known failure modes

- **DLC missing**: the exe directory must stay real. Confirm the shim is loaded
  in the game process and both aliases are present:
  `<prefix>/dosdevices/c:/<rel>` and `<prefix>/pfx/dosdevices/c:/<rel>`.
  Wine’s loader uses the `pfx/dosdevices` spelling for DLLs.
- **UE4SS not loading**: check `WINEDLLOVERRIDES` contains `dwmapi=n,b` (and the
  other proxies from Lutris), that the farm has `Win64/dwmapi.dll` and
  `ue4ss/UE4SS.dll`, and that maps show a `merged` path.
- **A file is invisible**: inspect
  `<overwrite>/.s2mm-whiteout/<game-relative-path>`. Remove the marker to
  restore it. A directory marker hides the whole subtree.
- **Logs appear in Overwrite**: passthrough patterns must include `*.log`;
  `S2MM_VFS_PASSTHROUGH='*.log|*.dmp'`.
- **A write landed in the real game**: the path is outside the game root, or it
  matched a passthrough pattern.
- **`wrong ELF class`**: a 32-bit Wine process preloaded the 64-bit shim; harmless.

## Safety

- Never run `wineserver -k` while `GameThread` exists.
- Never use `pkill -f` with a pattern that can match the current shell.
- Do not edit original game files. Any explicitly approved configuration change requires a backup.
- Do not start a game test while another session/game is active.

## Evidence to keep

- The exact `s2mm state` output.
- The screenshot path.
- `UE4SS.log` mtime and the last hook lines.
- The non-log diff of the real game folder.
- New Overwrite files.
