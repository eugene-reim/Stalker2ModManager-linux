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
description: Lutris game discovery and profile import (import-only by design)
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/lutris.rs](../../../../../../src-tauri/src/lutris.rs) | [Lutris app](../../../../../externals/lutris-app.md "lutris-app") | Imports the game profile once by button; never writes back | Lutris YAML config (read-only import) |
