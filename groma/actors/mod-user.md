---
type: C4 Actor
title: Mod user
status: stable
groma:
  id: mod-user
---

Installs mods from local archives and folders (and from Nexus in builds with the nexus feature), arranges the load order, configures the game profile, applies the plan and launches the game. Expects the real game folder to stay untouched during overlay runs; deployment mode and the CLI apply write into it.

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [Mod user](mod-user.md "mod-user") | [Stalker 2 Mod Manager](../systems/stalker-2-mod-manager/system.md "stalker-2-mod-manager") | Installs and orders mods, configures the profile, applies the plan and launches the game | Desktop UI (Tauri) |
