---
type: C4 Component
title: Nexus
status: stable
groma:
  id: nexus
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/nexus.rs
description: Nexus API client and the Linux nxm:// handler registration
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/nexus.rs](../../../../../../src-tauri/src/nexus.rs) | [Nexus Mods](../../../../../externals/nexus-mods.md "nexus-mods") | Downloads mod archives and resolves file update chains; registers the nxm:// handler | HTTPS REST + nxm:// protocol handler |
