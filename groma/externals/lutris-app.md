---
type: C4 System
title: Lutris app
status: stable
groma:
  id: lutris-app
  technology: YAML game configs
---

The Lutris game launcher: source of the imported game profile (root, Wine prefix, runner, exe, env, DLL overrides). Import is by button only. Today S2MM still writes DLL-override keys to its YAML config on the legacy Lutris launch path, managed per lutris-overrides.json with a backup; TASK-1 (0.4.0-b PR2) removes that write, after which plain Lutris launches stay vanilla and S2MM does not touch the config again.
