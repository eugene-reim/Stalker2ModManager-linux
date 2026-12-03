---
id: TASK-26
title: >-
  Move durable memory into Backlog.md (decisions, drafts, STATE role, groma
  workSources)
status: To Do
assignee: []
created_date: '2026-12-03T16:02:38Z'
labels: []
dependencies:
  - TASK-25
priority: high
type: chore
ordinal: 24000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Backlog.md can hold durable decisions (context, decision, consequences, alternatives, supersede links) and pre-task drafts, and groma can name a work source; none of it is used. Decisions live as prose in STATE.md and AGENTS.md, new drafting still goes to docs/superpowers, and groma/config.json has an empty workSources list. This task moves the durable memory surfaces into the tools and redefines what STATE and WORKLOG are for. It starts only after the workflow consolidation task lands.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Durable decisions live in backlog decision records with context, decision, consequences and alternatives; the 2026-11-30 decisions are migrated with their IDs referenced from STATE
- [ ] #2 docs/STATE.md keeps only the current snapshot and decision IDs; duplicate decision prose is removed from it and from AGENTS.md
- [ ] #3 New pre-task drafting uses backlog draft then promote; docs/superpowers is retired for new work and kept only as history
- [ ] #4 groma/config.json names the Backlog board as its work source and one task exercises task-to-component links through references and modified files
- [ ] #5 The WORKLOG role is decided and documented: keep local history or fold it into task final summaries
- [ ] #6 s2mm-task and /handoff reflect the new memory surfaces; npm run check passes; the PR is merged with Ready to merge: Yes
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Relevant /check commands pass with quoted result lines
- [ ] #2 Tests added or updated for behavior changes
- [ ] #3 i18n keys exist in en.json and ru.json with identical placeholders
- [ ] #4 Change merged through the reviewed PR gate
<!-- DOD:END -->
