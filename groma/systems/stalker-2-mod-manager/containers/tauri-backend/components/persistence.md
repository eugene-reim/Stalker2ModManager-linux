---
type: C4 Component
title: Persistence
status: stable
groma:
  id: persistence
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/persistence.rs
description: State loading, crash recovery, migration
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/persistence.rs](../../../../../../src-tauri/src/persistence.rs) | [src-tauri/src/model.rs](../../../../../../src-tauri/src/model.rs) | State is loaded from and saved to the persisted models | serde JSON (state.json) |
