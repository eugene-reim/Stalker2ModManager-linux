---
type: C4 Component
title: Game
status: stable
groma:
  id: game
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/game.rs
description: Game path detection, platform-specific directories, game launch and process stop
---

## Relationships

| Source | Target | Description | Technology |
| --- | --- | --- | --- |
| [src-tauri/src/game.rs](../../../../../../src-tauri/src/game.rs) | [Stalker 2 (the game)](../../../../../externals/stalker-2-the-game.md "stalker-2-the-game") | Detects the installed game and its platform directories | Filesystem probing |
