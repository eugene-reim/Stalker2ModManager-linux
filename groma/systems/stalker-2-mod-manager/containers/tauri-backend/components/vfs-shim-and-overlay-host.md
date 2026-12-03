---
type: C4 Component
title: VFS shim and overlay host
description: 'LD_PRELOAD shim host modules and the C shim contract (virtual: unattributed by the deterministic scan)'
status: stable
groma:
  id: vfs-shim-and-overlay-host
  parent: tauri-backend
  technology: C (vfs.c), Rust cfg-gated host modules
---

Documents what the deterministic scan cannot attribute. src-tauri/src/overlay/vfs.rs embeds and deploys the C shim: vfs.c is built by build.rs into s2mm-vfs.so, embedded in the S2MM binary and written to the data directory on demand. overlay/ns.rs is the namespace re-exec helper for the legacy mount path. overlay/launch.rs wraps outside launches (Lutris prefix_command) with a stale-session guard. All three Rust modules are declared behind #[cfg(target_os = "linux")] in overlay.rs, which the Rust scanner does not select; vfs.c itself is unscanned because the experimental C scanner is deliberately disabled. This component is virtual: it owns no code and exists to name the responsibility on the map.
