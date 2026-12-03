---
id: TASK-5
title: AppImage dies with SIGBUS after about 56 minutes
status: To Do
assignee: []
created_date: '2026-12-03T11:00:16Z'
updated_date: '2026-12-03T15:05:57Z'
labels:
  - defect
dependencies: []
priority: medium
type: bug
ordinal: 5000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The AppImage dies with SIGBUS after roughly 56 minutes; cores exist — check coredumpctl list / coredumpctl info for the S2MM process.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Root cause identified from coredumpctl; either a fix lands or the cause is documented and split into a fix task
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
