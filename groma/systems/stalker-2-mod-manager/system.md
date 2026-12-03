---
type: C4 System
title: Stalker 2 Mod Manager
status: stable
groma:
  id: stalker-2-mod-manager
description: 'Linux mod manager for S.T.A.L.K.E.R. 2 with MO2-style staging: mods apply through a per-process VFS overlay while the real game folder stays untouched.'
---

S2MM imports a Lutris game profile, stages mods into a merged farm, builds a resolved plan and launches the game through GE-Proton with an LD_PRELOAD VFS: every path below the game root resolves as Overwrite > merged mod layer > real game folder. Nothing is mounted over the game and no mod files are copied into it, so the GOG DLC ownership check keeps passing. Work is tracked on the Backlog.md board in backlog/; this map lives in groma/.
