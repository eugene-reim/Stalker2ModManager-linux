---
type: C4 Component
title: Api
status: stable
groma:
  id: api
  parent: react-frontend
  code:
    - scanner: typescript
      file: src/api.ts
description: Tauri command wrappers (invoke) consumed by pages and the store
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src/api.ts](../../../../../../src/api.ts) | [src-tauri/src/lib.rs](../../../../../../src-tauri/src/lib.rs) | Invokes Tauri commands for state, plan, apply and launch | Tauri IPC (invoke) |
