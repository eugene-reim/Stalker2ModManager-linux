---
name: S2MM game test
description: Use when verifying S2MM in the real Stalker 2 game: launch, DLC ownership, save loading, UE4SS/native mods, screenshots, and clean shutdown.
---

# S2MM game test

## Pre-flight

Record build ID, runner/runtime and prefix. The supported path for Steam, GOG and Lutris is S2MM-owned Proton/umu launch from a saved profile; the removed Steam-client launch is not a Steam fallback (no `steam://`, `steam -applaunch` or `xdg-open` to Steam). Launch always uses the mandatory VFS on every platform; use the supported Lutris VFS acceptance path for non-Steam checks. Prefer Steam for new acceptance tests on a revision that includes #69. Preserve GOG/Lutris compatibility. Confirm the user is ready before launching or closing a game. Capture a clean real-game-folder file baseline before the run and record the existing `<data>/overwrite` root-keyed tree (`.s2mm-layout`, `~mods/`, `Win64/`, `GameRoot/`, `.s2mm-whiteout/`, including logs, crash dumps and shader cache such as `Win64/vkd3d-proton.cache.write`), then compare the real folder and Overwrite after Stop. VFS session fields: `game`, `upper` (absolute Overwrite root path), `work` and `layers` are absolute host paths; `origins` maps lowercase game-relative targets to `{modId, source}` objects (absolute mod source path), and `upperBefore` lists lowercase logical game-relative targets already in Overwrite before the run.

1. If the local-only helper `.opencode/tools/s2mm` exists (it is not tracked),
   run `.opencode/tools/s2mm state`. Otherwise run the direct checks:
   `pgrep -x GameThread`, read `<data>/vfs/session.json`, and check whether
   `<data>/vfs/layers/merged` exists. There must be no `GameThread` and no
   active session.
2. If a previous test is still open, close it with
   `$XWIN close "S.T.A.L.K.E.R."` and wait. `XWIN` is a local X11 helper
   (path supplied by the maintainer, not part of the repo). If it is
   unavailable, skip UI automation and ask the user. Do not kill wineserver
   while the game is running.
3. Note the current real-folder state, the `<data>/overwrite` contents and the
   existing `UE4SS.log` location and mtime.

## Launch

Preferred: the CLI path, which uses the same `game_launch_spec` as the GUI:

```sh
if [ -x scripts/s2mm-cli.sh ]; then
  scripts/s2mm-cli.sh vfs launch
else
  # Fresh clone: build the binary or use an installed RPM.
  cargo build --locked --features nexus --manifest-path src-tauri/Cargo.toml
  src-tauri/target/debug/stalker2mm vfs launch
fi
```

For a packaged RPM, run the installed `stalker2mm` binary (`/usr/bin/stalker2mm`),
or the last binary extracted by the rebuild script (its path is recorded in
`s2mm-rebuild.bin` under `${XDG_RUNTIME_DIR:-/tmp}`):

```sh
/usr/bin/stalker2mm vfs launch
# Or the rebuild script's extracted binary:
"$(cat "${XDG_RUNTIME_DIR:-/tmp}/s2mm-rebuild.bin")" vfs launch
```

Wait for the window:

```sh
"$XWIN" list | grep 'S.T.A.L.K.E.R.'
```

If `XWIN` is unset or missing, ask the user to confirm the game window
instead.

Screenshot it (set `SHOTS` to a local scratch directory):

```sh
DISPLAY=:0 import -window <id> "$SHOTS/<name>.png"
```

## Checks

- DLC ownership: observe the main menu or DLC screen and record the exact
  visible text; do not report DLC UI as verified unless it was directly seen.
  Load an owned DLC save and record whether a missing-DLC warning appears.
- `UE4SS.log` under `<data>/overwrite/Win64/UE4SS.log` changed and contains
  mod hooks (logical path `Stalker2/Binaries/Win64/UE4SS.log`).
- `grep merged /proc/<GameThread>/maps` shows native DLLs/ASI from the merged
  mod layer.
- `~mods` paks are read from the merged layer (VFS debug log or game behavior).
- Compare the real game folder with its baseline: no files changed (VFS runs
  keep logs and dumps in Overwrite).
- New runtime output such as logs (`<data>/overwrite/GameRoot/Stalker2/Saved/Logs/Stalker2.log`),
  crash dumps and `Stalker2/Binaries/Win64/vkd3d-proton.cache.write`
  (`<data>/overwrite/Win64/vkd3d-proton.cache.write`) is captured under
  `<data>/overwrite` root storage.
- Existing active mod-layer writes appear in the winning mod source in the mod
  library in place (for example a changed mod config in `files/<root>/<rel>`
  for a root-layout mod or the old logical layout); base-game-only writes copy
  up to `<data>/overwrite/<root>/<rel>`. Whiteouts remain
  `<data>/overwrite/.s2mm-whiteout/<full game-relative path>`.

## Close

```sh
"$XWIN" close "S.T.A.L.K.E.R."
```

If `XWIN` is unavailable, ask the user to close the game normally.

Wait for the process to exit, then verify:

- `vfs/session.json` is gone and no owned `s2mm-run-*.scope` remains;
- the work directory is empty;
- the real game folder matches its baseline (no changed, added or removed
  files);
- Overwrite holds the expected new runtime output (logs, dumps, shader cache)
  under root-keyed storage (`~mods/`, `Win64/`, `GameRoot/`) and any
  base-game copy-ups; mod-library writes landed in the winning mod source
  (`files/<root>/<rel>` for root-layout mods); `.s2mm-layout` is intact.

## KDE / input

- KDE blocks synthetic key presses; mouse clicks usually work.
- Ask the user to press keys (F to continue, Space, etc.) instead of fighting
  the compositor.
- Never force-kill the game; Stalker 2 asks about loading mods after a crash.

## Failure handling

- If the window never appears, check the dry-run launch spec
  (`s2mm vfs launch --dry-run` or `s2mm launch --dry-run`), `umu`/`proton` output, `Stalker2.log`
  (`<data>/overwrite/GameRoot/Stalker2/Saved/Logs/Stalker2.log` or the real
  game folder), and `session.json`.
- If launch reports a missing or invalid saved profile, fix the launch profile
  in Settings (game folder, existing EXE, prefix with `drive_c` or
  `pfx/drive_c`, compatible Proton folder with an executable `proton`).
  Steam-client launch is not a fallback.
- If startup or a CLI command reports an Overwrite layout migration failure,
  read the collision details and do not move files blindly; root folders and
  old flat entries cannot coexist until the legacy entries are moved or removed
  (back up first).
- If mods are missing, use the `s2mm-vfs-debug` skill; do not start copying
  files into the game folder and do not set the removed
  `S2MM_VFS_PASSTHROUGH` variable.
