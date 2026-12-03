---
type: C4 System
title: Stalker 2 (the game)
status: stable
groma:
  id: stalker-2-the-game
  technology: GOG or Steam build (Wine/Proton)
---

The modded game. Steam installs open steam://rungameid under Steam's Proton, with no overlay. A Lutris-profile install runs through the Lutris GE-Proton runner, where the LD_PRELOAD VFS resolves Overwrite > merged mod layer > real game folder at run time. The GOG DLC ownership check must keep passing against the real volume.
