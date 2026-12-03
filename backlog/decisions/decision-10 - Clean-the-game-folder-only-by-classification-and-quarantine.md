---
updated_date: '2026-12-03T17:10:44Z'
id: decision-10
title: Clean the game folder only by classification and quarantine
date: '2026-12-03T16:53:35Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. S2MM must never destroy user or game data, but unmanaged files still need a cleanup path.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Classify first; move removed files into a dated quarantine folder in the S2MM data directory, never delete automatically; back up any config modified.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Manual review of the quarantine; no automatic deletion.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Delete unmanaged files (rejected: data loss); never clean (rejected: stale files break mods).
<!-- SECTION:ALTERNATIVES:END -->

