---
id: TASK-10
title: Unrecognized files like MO2
status: To Do
assignee: []
created_date: '2026-12-03T11:00:35Z'
updated_date: '2026-12-03T15:05:57Z'
labels: []
milestone: m-1
dependencies: []
priority: medium
type: feature
ordinal: 10000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Research first: installer_manual.cpp, installationmanager.cpp and the Stalker 2 game plugin in the MO2 sources. Data-root selection dialog; install the whole tree; forced_files remains a manual tool, not the only way out.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 An archive with an unfamiliar structure installs predictably
- [ ] #2 No file disappears silently
- [ ] #3 Behavior cross-checked against MO2 sources
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
