---
id: TASK-17
title: Live update test release
status: To Do
assignee: []
created_date: '2026-12-03T11:01:03Z'
updated_date: '2026-12-03T15:05:58Z'
labels: []
milestone: m-3
dependencies: []
priority: low
type: task
ordinal: 17000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Install the old AppImage, update to the new release, verify the relaunch; the Gear Lever desktop entry keeps working.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 End-to-end update verified on a real installation and recorded
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
