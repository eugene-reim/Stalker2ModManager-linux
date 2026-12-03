---
updated_date: '2026-12-03T17:10:45Z'
id: decision-7
title: 'VFS: per-process LD_PRELOAD over Overwrite > merged farm > real folder'
date: '2026-12-03T16:53:28Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. Mods must resolve as an overlay while the real game folder stays untouched and the GOG DLC ownership check keeps passing.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Run with a per-process LD_PRELOAD shim: every path below the game root resolves as Overwrite > merged mod layer > real folder. Writes copy up into Overwrite, deletes become whiteouts under <overwrite>/.s2mm-whiteout, and *.log/*.dmp pass through. Nothing is mounted and no mod files are copied. Overwrite lives at <data>/overwrite.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
The DLC check passes; the shim is overlay/vfs.c, built and embedded; logs stay real; overlay/vfs.c is not groma-scanned until TASK-23. Stop terminates the process tree without a graceful game shutdown, so unsaved config edits never reach Overwrite.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
FUSE/kernel overlayfs (rejected: replacing Binaries/Win64 breaks the DLC check); per-mod lowerdir stacks (rejected: mount page limit); copy into the game folder (rejected: mutates the install).
<!-- SECTION:ALTERNATIVES:END -->

