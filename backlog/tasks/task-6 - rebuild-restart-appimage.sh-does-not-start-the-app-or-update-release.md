---
id: TASK-6
title: rebuild-restart-appimage.sh does not start the app or update release/
status: To Do
assignee: []
created_date: '2026-12-03T11:00:19Z'
updated_date: '2026-12-03T15:05:57Z'
labels:
  - defect
dependencies: []
priority: low
type: bug
ordinal: 6000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Without a live instance the script exits after the build instead of starting the app, and it does not update the copy in release/.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 The script starts a fresh instance when none is running and updates the release/ copy
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
