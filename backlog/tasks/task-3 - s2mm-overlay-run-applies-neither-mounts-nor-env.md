---
id: TASK-3
title: s2mm overlay run applies neither mounts nor env
status: To Do
assignee: []
created_date: '2026-12-03T11:00:08Z'
labels:
  - defect
milestone: m-2
dependencies: []
type: bug
ordinal: 3000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
overlay run passes mounts: [] and env: [], so it applies no mods. Fix or remove the command; ISL/xEdit must see the farm through the VFS.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 s2mm overlay run either applies the resolved plan (mounts + env) or is removed; external tools see the farm through the VFS
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
