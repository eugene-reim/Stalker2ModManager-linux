---
type: C4 Container
title: Tauri backend
status: stable
groma:
  id: tauri-backend
  parent: stalker-2-mod-manager
description: Tauri 2 desktop backend in Rust
---

The Rust side of the desktop app: persisted state (model, persistence), staging and planning (layout, plan, deploy, install), the staging lifecycle group, overlay launches (overlay group), integrations (nexus, lutris, game), feature modules (tweaks, keybinds, gvas, fomod, autosort) and game-folder maintenance (vanilla restore and quarantine, external tools, archive and pak handling). Exposes Tauri commands consumed by the React frontend.
