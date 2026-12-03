---
id: TASK-14
title: 'VFS: 32-bit shim stub, whiteout cleanup UI, path and readdir cache'
status: To Do
assignee: []
created_date: '2026-12-03T11:00:48Z'
updated_date: '2026-12-03T15:05:58Z'
labels: []
milestone: m-2
dependencies: []
priority: low
type: feature
ordinal: 14000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A 32-bit shim stub stops the harmless wrong-ELF-class logs from 32-bit Wine processes; whiteout cleanup lands in the UI; a path/readdir cache speeds the shim.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Each of the three items lands or is explicitly descoped with the user
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
