---
type: C4 Component
title: Plan
status: stable
groma:
  id: plan
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/plan.rs
description: 'Builds the active plan: conflicts, fingerprints, DLL target names'
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/plan.rs](../../../../../../src-tauri/src/plan.rs) | [src-tauri/src/deploy.rs](../../../../../../src-tauri/src/deploy.rs) | The built plan is applied to the game folder and the overlay farm | Rust module call |
