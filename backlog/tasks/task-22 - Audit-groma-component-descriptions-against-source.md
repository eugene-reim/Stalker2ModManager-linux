---
id: TASK-22
title: Audit groma component descriptions against source
status: To Do
assignee: []
created_date: '2026-12-03T11:30:52Z'
updated_date: '2026-12-03T15:05:56Z'
labels: []
dependencies: []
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
- [ ] #1 Every groma component description and overview is verified against the source files it owns
- [ ] #2 Descriptions of future intent are corrected or moved to the owning board task
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
