---
id: TASK-22
title: Audit groma component descriptions against source
status: Done
assignee: []
created_date: '2026-12-03T11:30:52Z'
updated_date: '2026-12-03T19:53:56Z'
labels: []
dependencies: []
modified_files:
  - groma/actors/mod-user.md
  - groma/externals/lutris-app.md
  - groma/externals/nexus-mods.md
  - groma/externals/stalker-2-the-game.md
  - groma/groups/react-frontend-pages.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/about.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/api.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/downloadspage.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/modspage.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/optionsdialog.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/settingspage.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/shell.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/stalker-2-mod-manager-src-i18n.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/vanilladialog.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/autosort.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/game.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/gvas.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/install.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/keybinds.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/lutris.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/overlay.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/pak.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/plan.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/session.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/tauri-backend/components/tweaks.md
  - groma/systems/stalker-2-mod-manager/containers/tauri-backend/container.md
  - groma/systems/stalker-2-mod-manager/system.md
priority: high
type: chore
ordinal: 22000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The PR2 review found 2 of ~15 spot-checked component descriptions stating intent rather than code (the lutris never-writes claim, the launch legacy claim); both were fixed in the cutover fix commit. Audit the remaining component descriptions and overviews against the source files they own and correct any that describe planned rather than current behavior.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Every groma component description and overview is verified against the source files it owns
- [x] #2 Descriptions of future intent are corrected or moved to the owning board task
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Relevant /check commands pass with quoted result lines
- [x] #2 Tests added or updated for behavior changes
- [x] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [x] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Create chore/groma-description-audit and land the pending TASK-24 milestone edit first (TASK-22.1).
2. Audit every C4 element (65: actor, system, 3 externals, 2 containers, 58 components) plus the 3 groups and project.md against the source files recorded in groma.code, in batches (tauri-backend, react-frontend, cross-cutting); record a per-element verdict in notes.
3. Keep only current behavior in descriptions/overviews; move future-intent statements to the owning board tasks (TASK-1, TASK-15) as notes.
4. Verify groma lint/view, npm run check and backlog doctor; quote results.
5. Review the exact base..head range, then squash-merge the PR.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
Audited all 69 map documents (65 C4 elements: 58 components, 2 containers, 4 systems, 1 actor; plus 3 groups and project.md) against the source files recorded in groma.code.
Corrected 26 descriptions/overviews in 27 documents. Main corrections: lutris (non-existent button import + TASK-1 removal claim -> CLI import and the current YAML write), autosort (UE4SS-only + 0.6.0 removal -> every profile mod, current behavior), system and game external (overlay described as unconditional -> overlay vs deployment and Steam paths), pak (classification -> pak/utoc index readers), session (env field did not exist), tweaks (presets -> Engine.ini edits), settings/shell (profile import, tools and language live on other components), i18n (no key fallback tier), vanilladialog (backup -> restore-to-vanilla).
Future-intent wording removed from the map (TASK-1 Lutris override write, TASK-15/0.6.0 autosort removal); the owning tasks already carry that scope (TASK-1 AC#5, TASK-15 AC#1).
Observed but not changed: select.md and ui.md omit some scanner-derived relationship rows; that is relationship structure, outside this description audit.

Review verdict With fixes: fixed the Important finding (game external now qualifies the Lutris VFS path by overlay mode), plus two precision minors (system overview: merged farm only in overlay mode and deployment places hardlinks or copies; Lutris YAML write qualified by manage_lutris_overrides). Deferred: docs/BEHAVIOR.md:41 still lists a third i18n fallback tier (key) that i18n.ts does not implement; pre-existing and outside this map-only PR, needs a user-approved follow-up task.
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Audited all 69 groma documents against the source files they own: 65 C4 elements (58 components, 2 containers, 4 systems, 1 actor), 3 groups and project.md. Corrected 26 descriptions/overviews in 27 documents that stated planned, outdated or misplaced behavior, including lutris (non-existent button import and TASK-1 removal claim), autosort (UE4SS-only and 0.6.0 removal), system and game external (overlay described as unconditional), pak (classification), session (env field), tweaks (presets), settings/shell ownership, i18n fallback tier and vanilladialog (backup vs restore). Future-intent wording was removed; TASK-1 AC#5/#14 and TASK-15 AC#1 already own that scope. Verification: npm run check exit 0 (tsc clean; '✓ built in 1.72s'; 'i18n ok: 695 keys, 2 locales, 0 unused'; 30/30 node tests; version 0.3.1 consistent across 6 files); backlog doctor clean; groma view renders; groma lint reports only pre-existing duplicate-logic notes. Review: first verdict With fixes (game external overlay claim, two precision minors, uncommitted acceptance record), all fixed, scoped re-review Ready to merge: Yes. Deferred: docs/BEHAVIOR.md:41 still names a key fallback tier; pre-existing and outside this map-only PR, needs a user-approved follow-up.
<!-- SECTION:FINAL_SUMMARY:END -->
