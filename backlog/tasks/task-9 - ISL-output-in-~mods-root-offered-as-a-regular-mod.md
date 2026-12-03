---
id: TASK-9
title: ISL output in ~mods root offered as a regular mod
status: To Do
assignee: []
created_date: '2026-12-03T11:00:29Z'
updated_date: '2026-12-03T15:05:57Z'
labels:
  - defect
dependencies: []
priority: medium
type: bug
ordinal: 9000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Generated paks in the ~mods root are offered as regular mods because the generated_from/fixed_targets heuristic is not replaced (archive P0.3). Target: Overwrite plus an explicit target path, MO2-style attach/sync, no second mod entry.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 An ISL pak in the ~mods root is not offered as a regular mod; it can be attached to its target pak without creating a second entry
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
