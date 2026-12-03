---
id: TASK-4
title: overlay_ready does not hand the runtime on
status: To Do
assignee: []
created_date: '2026-12-03T11:00:14Z'
updated_date: '2026-12-03T15:18:15Z'
labels:
  - defect
dependencies:
  - TASK-1
priority: medium
type: bug
ordinal: 4000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The launch re-reads the Lutris config after purge, and direct_spec errors can surface after cleanup instead of before it. Lands with or right after TASK-1, before the TASK-24 rename (its overlay_ready/direct_spec identifiers change there).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The runtime is handed on from the gate; no Lutris re-read after purge; direct_spec errors surface before any cleanup runs
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
