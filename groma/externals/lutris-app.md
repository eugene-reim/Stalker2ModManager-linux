---
type: C4 System
title: Lutris app
status: stable
groma:
  id: lutris-app
  technology: YAML game configs
---

The Lutris game launcher: source of the imported game profile (root, Wine prefix, runner, exe, env, DLL overrides). Import-only by decision: S2MM neither reads nor writes its config after the import; plain Lutris launches stay vanilla.
