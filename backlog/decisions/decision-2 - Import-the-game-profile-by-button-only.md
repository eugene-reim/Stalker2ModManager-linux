---
updated_date: '2026-12-03T17:10:43Z'
id: decision-2
title: Import the game profile by button only
date: '2026-12-03T16:53:16Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. The Lutris library can contain several Stalker 2 entries and unrelated entries; auto-picking can launch the wrong prefix.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
The user imports the profile explicitly. S2MM shows the found entries, scores them, and asks for a choice when candidates are ambiguous. No auto-import on the first Run.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
One extra setup step; a deterministic choice; re-import repairs the launch after a runner change.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Auto-import the first match (rejected: wrong prefix); auto-import on first Run (rejected: no control).
<!-- SECTION:ALTERNATIVES:END -->

