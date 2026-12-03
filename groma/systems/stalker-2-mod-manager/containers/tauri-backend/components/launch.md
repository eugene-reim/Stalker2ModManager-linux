---
type: C4 Component
title: Launch
status: stable
groma:
  id: launch
  parent: tauri-backend
  code:
    - scanner: rust
      file: src-tauri/src/staging/launch.rs
description: 'Run gate and launched-game watch: single-run gate (try_begin_run/end_run) and wait/timeout handling for the staging lifecycle'
---
