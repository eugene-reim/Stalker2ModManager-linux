---
type: C4 Component
title: Install
status: stable
groma:
  id: install
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/install.rs
description: Archive extraction and staging, updates, mod entry creation
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/install.rs](../../../../../../src-tauri/src/install.rs) | [src-tauri/src/layout.rs](../../../../../../src-tauri/src/layout.rs) | Analyses staged mods for layout, name, author and version | Rust module call |
