---
updated_date: '2026-12-03T17:10:43Z'
id: decision-6
title: Windows is out of scope
date: '2026-12-03T16:53:25Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. The product target is Linux (Steam and Lutris); Windows code and packaging add branches that cannot be tested here.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
LaunchMethod = Auto | Steam | Proton. Remove Windows/macOS branches and Windows packaging. TASK-23 removes the dead platform code and the redundant cfg gates.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Linux-only codebase; the groma scanner can attribute the overlay modules after TASK-23.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Keep Windows packaging (rejected: untested); keep the Lutris and Direct launch methods (rejected: replaced by the Proton import).
<!-- SECTION:ALTERNATIVES:END -->

