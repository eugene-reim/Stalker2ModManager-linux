---
id: TASK-3
title: Tools through the VFS (vfs run for ISL/xEdit)
status: To Do
assignee: []
created_date: '2026-12-03T11:00:08Z'
updated_date: '2026-12-03T15:06:04Z'
labels: []
milestone: m-2
dependencies:
  - TASK-24
priority: medium
type: feature
ordinal: 3000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The broken s2mm overlay run command is removed by TASK-24 (it passed no mounts and no environment). This task delivers the capability that command was meant to provide: external tools (ISL Configurator, xEdit) run with the VFS so they see the farm and Overwrite, MO2-style. Implementation via the renamed s2mm vfs run with the direct_spec environment (LD_PRELOAD and S2MM_VFS_*).
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 s2mm vfs run starts a command with the VFS environment (LD_PRELOAD and S2MM_VFS_*) and the tool sees the farm and Overwrite
- [ ] #2 ISL Configurator and xEdit verified against the farm in a real run
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
