---
type: C4 System
title: Lutris app
status: stable
groma:
  id: lutris-app
  technology: YAML game configs
---

The Lutris game launcher: source of the imported game profile (root, Wine prefix, runner, exe, env, DLL overrides). The profile is imported explicitly with the s2mm profile import <id> CLI, never automatically. When DLL-override management is enabled, S2MM writes DLL-override keys to its YAML config on the Lutris launch path, managed per lutris-overrides.json with a backup.
