---
id: TASK-27
title: Align the i18n fallback doc and record the scanner relationship limit
status: Done
assignee: []
created_date: '2026-12-04T10:19:27Z'
updated_date: '2026-12-04T10:30:48Z'
labels: []
dependencies: []
modified_files:
  - AGENTS.md
  - docs/BEHAVIOR.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/select.md
  - >-
    groma/systems/stalker-2-mod-manager/containers/react-frontend/components/ui.md
priority: low
type: chore
ordinal: 26000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Follow-ups from TASK-22, approved by the user. (1) docs/BEHAVIOR.md:41 lists a third i18n fallback tier (the bare key) that src/i18n.ts does not implement: lookup() returns selected -> English only, and unknown keys are prevented by the MessageKey union and i18n:check parity. Align the doc with the code instead of adding a dead runtime tier. (2) The React scanner's Derived relationships lists in select.md and ui.md omit real callback-prop usages (Select is also used by OverwritePage and McmPage; ui Modal/Input consumers such as KeyCapture, AutosortDialog and OptionsDialog are missing). Record that these lists are partial so readers do not treat them as complete.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 docs/BEHAVIOR.md states the implemented fallback (selected -> English) with the typed-key and i18n:check guarantee, and no key tier
- [x] #2 select.md and ui.md overviews state that their Derived relationships lists are partial for callback props the React scanner does not record
- [x] #3 AGENTS.md known limits mention the partial React derived-relationship lists
- [x] #4 npm run check, groma view and backlog doctor pass with quoted result lines
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [x] #1 Relevant /check commands pass with quoted result lines
- [x] #2 Tests added or updated for behavior changes
- [x] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [x] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->

## Implementation Plan

<!-- SECTION:PLAN:BEGIN -->
1. Create docs/task-27-i18n-and-map-limits and edit docs/BEHAVIOR.md:41 to the implemented two-tier fallback plus the MessageKey/i18n:check guarantee.
2. Record the partial React derived-relationship lists in the select.md and ui.md overviews (groma CLI) and in the AGENTS.md known limits.
3. Verify npm run check, groma view, backlog doctor; quote results.
4. Review the exact base..head range, then squash-merge.
<!-- SECTION:PLAN:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
BEHAVIOR.md now states selected -> English plus the MessageKey/i18n:check guarantee and drops the key tier; this matches src/i18n.ts:41-43. select.md and ui.md overviews say their derived relationship lists are partial, naming real missing consumers; AGENTS.md known limits records the same scanner limitation. Verification: npm run check exit 0 ('✓ built in 1.71s', 'i18n ok: 695 keys, 2 locales, 0 unused', 30/30 node tests, version 0.3.1 consistent); groma view --plain exit 0; backlog doctor clean; workflow-surface test passes with AGENTS.md at 200 lines (ceiling 200).

Review fixes (verdict Ready to merge: Yes with three non-blocking minors): restored the full `src-tauri/src/overlay/vfs.c` path and used "derived-relationship" wording in AGENTS.md. Quoted evidence for AC4: groma view --plain exit 0; backlog doctor -> "No duplicate IDs, self-referential dependencies, or dependency cycles found."; npm run check exit 0 (30/30 node tests).
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Follow-ups from TASK-22. docs/BEHAVIOR.md now describes the implemented i18n fallback (selected -> English) and the guarantee that unknown keys cannot reach the UI (MessageKey is the en.json key union; i18n:check enforces en/ru parity), removing the never-implemented bare-key tier. select.md and ui.md overviews state that their Derived relationships lists are partial because the React scanner skips some callback props, naming real missing consumers; AGENTS.md known limits records the same within its 200-line test ceiling. Verification: npm run check exit 0 ('built in 1.71s', 'i18n ok: 695 keys, 2 locales, 0 unused', 30/30 node tests, version 0.3.1 consistent across 6 files); groma view --plain exit 0; backlog doctor clean. Review: Ready to merge: Yes with three non-blocking minors, all fixed (full vfs.c path, derived-relationship wording, quoted evidence), scoped re-review Ready to merge: Yes. PR #53.
<!-- SECTION:FINAL_SUMMARY:END -->
