---
superseded_by: decision-14
updated_date: '2026-12-04T18:18:17Z'
id: decision-1
title: Launch through the imported Lutris profile
date: '2026-12-03T16:53:13Z'
status: superseded
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. Launching through Lutris requires DLL overrides in its YAML config and couples S2MM to an external tool. The profile (root, prefix, runner, exe, env, DLL overrides) is everything S2MM needs.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Import the profile once and launch with <runner>/proton run <exe>; put WINEDLLOVERRIDES from the plan plus the imported overrides into the environment. After import, S2MM neither reads nor writes the Lutris config. Until TASK-1 lands, the legacy Lutris launch path still writes DLL-override keys to the YAML (decision-3); after TASK-1 the import is read-only.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
An own launch path with no YAML dependency; a plain Wine runner is imported but not launched; Steam installs keep their own path.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Keep launching through Lutris (rejected: YAML dependency and extra risk); read the YAML on every run (rejected: external state).
<!-- SECTION:ALTERNATIVES:END -->

