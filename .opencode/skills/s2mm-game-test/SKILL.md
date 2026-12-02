---
name: S2MM game test
description: Use when verifying S2MM in the real Stalker 2 game: launch, DLC ownership, save loading, UE4SS/native mods, screenshots, and clean shutdown.
---

# S2MM game test

## Pre-flight

1. `.opencode/tools/s2mm state` — no `GameThread`, no active session.
2. If a previous test is still open, close it with
   `xwin close "S.T.A.L.K.E.R."` and wait. Do not kill wineserver while the
   game is running.
3. Note the current real-folder state and the `UE4SS.log` mtime.

## Launch

Preferred: the CLI path, which uses the same `direct_spec` as the GUI:

```sh
scripts/s2mm-cli.sh overlay launch
```

For the AppImage path:

```sh
release/S2MM_0.3.1_amd64.AppImage overlay launch
```

Wait for the window:

```sh
/tmp/opencode/xwin/xwin list | grep 'S.T.A.L.K.E.R.'
```

Screenshot it:

```sh
DISPLAY=:0 import -window <id> /tmp/opencode/shots/<name>.png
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
/tmp/opencode/xwin/xwin close "S.T.A.L.K.E.R."
```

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
