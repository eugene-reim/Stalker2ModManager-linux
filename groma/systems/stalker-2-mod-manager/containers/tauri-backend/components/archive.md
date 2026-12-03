---
type: C4 Component
title: Archive
status: stable
groma:
  id: archive
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/archive.rs
description: Archive extraction; normalizes Windows backslash entry names into nested folders on Linux
---
