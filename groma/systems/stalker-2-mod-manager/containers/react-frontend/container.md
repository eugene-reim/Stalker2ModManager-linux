---
type: C4 Container
title: React frontend
status: stable
groma:
  id: react-frontend
  parent: stalker-2-mod-manager
description: React 18 + TypeScript frontend on Vite
---

Pages, dialogs and shared UI render mod state through api.ts (Tauri invoke wrappers) and the store. i18n uses explicit dotted keys with t()/tp(); English is primary, Russian secondary; German was removed on 2026-11-30.
