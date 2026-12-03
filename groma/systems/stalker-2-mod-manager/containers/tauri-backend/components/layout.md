---
type: C4 Component
title: Layout
status: stable
groma:
  id: layout
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/layout.rs
description: Staged mod analysis, FOMOD option groups, file classification, resolve
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/layout.rs](../../../../../../src-tauri/src/layout.rs) | [src-tauri/src/plan.rs](../../../../../../src-tauri/src/plan.rs) | Resolved layouts and selections feed plan building | Rust module call |
