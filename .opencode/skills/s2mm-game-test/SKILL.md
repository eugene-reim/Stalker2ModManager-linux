---
name: S2MM game test
description: Use when verifying S2MM in the real Stalker 2 game: launch, DLC ownership, save loading, UE4SS/native mods, screenshots, and clean shutdown.
---

# S2MM game test

## Pre-flight

Record build ID, runner/runtime and prefix. Until #57/#69 deliver the Steam VFS path, the licensed Steam install on Fedora covers Steam fallback tests only; use the supported Lutris profile for overlay/VFS acceptance tests below. Prefer Steam for new acceptance tests once the assigned revision supports the required path. Preserve GOG/Lutris compatibility. Confirm the user is ready before launching or closing a game. Capture a clean non-passthrough file baseline and compare it after Stop.

1. If the local-only helper `.opencode/tools/s2mm` exists (it is not tracked),
   run `.opencode/tools/s2mm state`. Otherwise run the direct checks:
   `pgrep -x GameThread`, read `<data>/overlay/session.json`, and check whether
   `<data>/overlay/layers/merged` exists. There must be no `GameThread` and no
   active session.
2. If a previous test is still open, close it with
   `$XWIN close "S.T.A.L.K.E.R."` and wait. `XWIN` is a local X11 helper
   (path supplied by the maintainer, not part of the repo). If it is
   unavailable, skip UI automation and ask the user. Do not kill wineserver
   while the game is running.
3. Note the current real-folder state and the `UE4SS.log` mtime.

## Launch

Preferred: the CLI path, which uses the same `direct_spec` as the GUI:

```sh
if [ -x scripts/s2mm-cli.sh ]; then
  scripts/s2mm-cli.sh overlay launch
else
  # Fresh clone: build the binary or use an existing AppImage.
  cargo build --locked --features nexus --manifest-path src-tauri/Cargo.toml
  src-tauri/target/debug/stalker2mm overlay launch
fi
```

For the AppImage path, pick the newest build (the glob can match several
versions):

```sh
"$(ls -1t release/S2MM_*_amd64.AppImage | head -1)" overlay launch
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

- Main menu shows **“DLC КУПЛЕНО”**.
- Click “ПРОДОЛЖИТЬ” or “ЗАГРУЗИТЬ”; the DLC save must load without a missing
  DLC warning.
- `UE4SS.log` mtime/size changed and contains mod hooks.
- `grep merged /proc/<GameThread>/maps` shows native DLLs/ASI from the farm.
- `~mods` paks are read (VFS log or game behavior).
- `find <game> -newermt '-10 minutes' -type f ! -name '*.log'` is empty.
- Runtime config changes appear under `<data>/overwrite`.

## Close

```sh
"$XWIN" close "S.T.A.L.K.E.R."
```

If `XWIN` is unavailable, ask the user to close the game normally.

Wait for the process to exit, then verify:

- `overlay/session.json` is gone;
- the work directory is empty;
- the real game folder only changed in passthrough logs.

## KDE / input

- KDE blocks synthetic key presses; mouse clicks usually work.
- Ask the user to press keys (F to continue, Space, etc.) instead of fighting
  the compositor.
- Never force-kill the game; Stalker 2 asks about loading mods after a crash.

## Failure handling

- If the window never appears, check `proton` output, `Stalker2.log`, and
  `session.json`.
- If mods are missing, use the `s2mm-vfs-debug` skill; do not start copying
  files into the game folder.
