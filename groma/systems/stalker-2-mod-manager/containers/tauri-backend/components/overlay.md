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
    - scanner: rust
      file: src-tauri/src/overlay/vfs.rs
    - scanner: rust
      file: src-tauri/src/overlay/ns.rs
    - scanner: rust
      file: src-tauri/src/overlay/launch.rs
description: 'Overlay orchestration: farm build, VFS environment, namespace helper and launch wrapper'
---

Builds the merged hardlink farm from the resolved plan and hands the launch its VFS environment: LD_PRELOAD points at the extracted shim (s2mm-vfs.so), S2MM_VFS_* carries roots and aliases, writes copy up into Overwrite, deletions become whiteouts, and log/dmp files pass through to the real folder. `vfs.rs` embeds the C shim built by `build.rs` and writes it to the data directory on demand. `ns.rs` is the namespace re-exec helper used when a spec carries mounts. `launch.rs` wraps outside launches (the Lutris `prefix_command`) with a stale-session guard and runs the `overlay-session-exec` entry point. The C source `vfs.c` is not scanned; its contract is described here.
