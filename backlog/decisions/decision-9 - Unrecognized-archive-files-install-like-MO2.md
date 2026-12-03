---
updated_date: '2026-12-03T17:10:44Z'
id: decision-9
title: Unrecognized archive files install like MO2
date: '2026-12-03T16:53:33Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. Nexus archives contain files outside the known mod layout; silently discarding them loses content.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Install the whole tree at the data root and never silently discard; do not guess targets from filenames or _P heuristics.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Force-install support through forced_files and forced_dirs; users may need to select the right target.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Skip unknown files (rejected: data loss); filename heuristics (rejected: unreliable and reintroduces guessing).
<!-- SECTION:ALTERNATIVES:END -->

