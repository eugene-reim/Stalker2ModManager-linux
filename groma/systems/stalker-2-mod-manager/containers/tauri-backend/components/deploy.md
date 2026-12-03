---
type: C4 Component
title: Deploy
status: stable
groma:
  id: deploy
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/deploy.rs
description: Applies the plan, removes stale files, detects unmanaged files
---
