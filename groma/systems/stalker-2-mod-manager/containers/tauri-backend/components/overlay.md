---
type: C4 Component
title: Overlay
status: stable
groma:
  id: overlay
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/overlay.rs
description: 'Overlay orchestration: farm build, VFS environment, WINEDLLOVERRIDES'
---

Builds the merged hardlink farm from the resolved plan and hands the launch its VFS environment: LD_PRELOAD points at the extracted shim (s2mm-vfs.so), S2MM_VFS_* carries roots and aliases, writes copy up into Overwrite, deletions become whiteouts, and log/dmp files pass through to the real folder. Owns the C shim source contract: vfs.c built by build.rs, embedded via the cfg-gated vfs.rs host module and written to the data directory on demand. The cfg-gated siblings (vfs.rs, ns.rs, launch.rs) cannot be attributed by the deterministic scan; the VFS shim and overlay host virtual component documents them.
