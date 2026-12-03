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
description: Lutris game discovery and explicit profile import via the s2mm profile import <id> CLI; when DLL-override management is enabled, syncs DLL overrides into the Lutris YAML config on the Lutris launch path
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/lutris.rs](../../../../../../src-tauri/src/lutris.rs) | [Lutris app](../../../../../externals/lutris-app.md "lutris-app") | Imports the game profile via the CLI; syncs DLL overrides when enabled | Lutris YAML config (read and write) |
