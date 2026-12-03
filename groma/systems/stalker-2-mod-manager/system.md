---
type: C4 System
title: Stalker 2 Mod Manager
status: stable
groma:
  id: stalker-2-mod-manager
description: 'Linux mod manager for S.T.A.L.K.E.R. 2 with MO2-style staging: with overlay mode on (Lutris launch method plus a Proton runner) mods resolve through a per-process VFS overlay and the real game folder stays untouched; otherwise the files from the resolved plan are copied into the game folder.'
---

S2MM imports a Lutris game profile, stages mods in its library, builds a resolved plan and launches the game. With overlay mode on it builds the merged farm and starts the profile's GE-Proton runner with an LD_PRELOAD VFS: every path below the game root resolves as Overwrite > merged mod layer > real game folder, nothing is mounted over the game and no mod files are copied into it, so the GOG DLC ownership check keeps passing. Otherwise Run falls back to deployment mode and places the files from the resolved plan into the game folder (hardlinks or copies); Steam installs open steam://rungameid without an overlay. Work is tracked on the Backlog.md board in backlog/; this map lives in groma/.
