---
type: C4 Component
title: Lutris
status: stable
groma:
  id: lutris
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/lutris.rs
description: Lutris game discovery and profile import (by button); today also writes DLL overrides to YAML on the legacy Lutris launch path — that write is removed by TASK-1 (0.4.0-b PR2)
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/lutris.rs](../../../../../../src-tauri/src/lutris.rs) | [Lutris app](../../../../../externals/lutris-app.md "lutris-app") | Imports the game profile by button; on the legacy Lutris launch path also syncs DLL overrides into the YAML config (the write is removed by TASK-1) | Lutris YAML config (read plus the legacy write path) |
