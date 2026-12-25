---
superseded_by: decision-14
updated_date: '2026-12-04T18:18:17Z'
id: decision-3
title: Remove the legacy Lutris DLL overrides silently
date: '2026-12-03T16:53:18Z'
status: superseded
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. The old path wrote system.dll overrides into the Lutris YAML; S2MM's own launch uses WINEDLLOVERRIDES, so the YAML write is dead weight.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Remove only the old keys recorded in lutris-overrides.json, with a config backup. No backward compatibility, migration prompt or dual path.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Plain Lutris launches stay vanilla; TASK-1 removes the code path and supersedes this record.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Keep the YAML write (rejected: extra code and risk); prompt the user (rejected: there are no real users to migrate).
<!-- SECTION:ALTERNATIVES:END -->

