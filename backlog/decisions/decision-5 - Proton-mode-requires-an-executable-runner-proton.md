---
id: decision-5
title: Proton mode requires an executable <runner>/proton
date: '2026-12-03T16:53:23Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
A runner label alone does not prove Proton; a plain Wine runner or umu/ge-proton would change the launch environment and break the shim.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Offer Proton only when <runner>/proton is executable. Import a plain Wine runner but refuse to launch it with a clear message. Reject umu/ge-proton explicitly and never substitute PATH Wine.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Clear failure before any cleanup; the shim's environment is known. Proton installed only in Steam compatibilitytools.d still counts as installed.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Accept plain Wine (rejected: different environment); fall back to PATH wine (rejected: silent surprise).
<!-- SECTION:ALTERNATIVES:END -->

