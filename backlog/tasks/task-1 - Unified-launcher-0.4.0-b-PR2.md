---
id: TASK-1
title: Unified launcher (0.4.0-b PR2)
status: To Do
assignee: []
created_date: '2026-12-03T11:00:00Z'
updated_date: '2026-12-03T15:18:15Z'
labels: []
milestone: m-0
dependencies:
  - TASK-23
priority: high
type: feature
ordinal: 1000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Own launch for the game from the imported profile, replacing every Lutris launch dependency. Decisions (2026-11-30): import by button only, no auto-import; old keys in Lutris YAML are removed silently per lutris-overrides.json with a config backup (no backward compatibility needed); Steam installs stay on steam://rungameid (overlay not available for them); Proton mode only when an executable <runner>/proton exists — a plain Wine runner is imported but not launched; Windows out of scope: LaunchMethod = Auto | Steam | Proton, migration lutris -> proton and direct -> proton. Fix Auto on Linux: today platform == Steam || !cfg!(windows) is always true and a GOG profile tries to open Steam; correct behavior is Steam platform -> URL, otherwise a Proton profile, otherwise a clear error.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 LaunchMethod = Auto | Steam | Proton; stored lutris/direct values migrate to proton
- [ ] #2 Auto on Linux opens steam:// only for a Steam platform; otherwise it uses the Proton profile or fails with a clear error, never opening Steam for a GOG profile
- [ ] #3 A single launch_spec builds <runner>/proton run <exe> with WINEDLLOVERRIDES from the plan plus the imported overrides
- [ ] #4 Overlay launches add LD_PRELOAD and S2MM_VFS_* to the same launch_spec
- [ ] #5 sync_lutris_overrides, manage_lutris_overrides and the YAML write are removed from the apply path and the settings toggle
- [ ] #6 A one-time silent cleanup removes the old keys listed in lutris-overrides.json, backing the config up to <data>/backups/lutris/
- [ ] #7 Profile not configured: Run is inactive with an explanation and a jump to settings; a profile row shows runner, prefix and exe with an import button
- [ ] #8 Runner labels resolve winehq-* through WINE_PATHS (/opt/...) and read wine.custom_wine_path; ge-proton (umu) is rejected with an explicit message, never silently substituted with PATH Wine
- [ ] #9 Proton installed only in Steam compatibilitytools.d is not reported as not installed
- [ ] #10 Real-game verification: DLC КУПЛЕНО, a save loads, UE4SS and a DLL mod work
- [ ] #11 The Lutris YAML config mtime does not change during a run
- [ ] #12 Without a profile Run does not start and explains why; after a runner change Re-import repairs the launch
- [ ] #13 A --dry-run prints the exact launch command and environment
- [ ] #14 S2MM's own system.prefix_command entry and the old wrapper file are removed with a config backup when present (the cleanup today lives in the overlay_ready path that TASK-24 deletes)
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
