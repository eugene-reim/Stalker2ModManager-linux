---
updated_date: '2026-12-03T17:10:43Z'
id: decision-4
title: Steam installs stay on steam://rungameid
date: '2026-12-03T16:53:20Z'
status: superseded
superseded_by: decision-17
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. The LD_PRELOAD overlay is not available for a Steam-managed install without a native Steam integration.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Steam platforms launch through steam://rungameid; the overlay is not offered and the UI explains why. A native Steam path is 0.6.0.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
No mod overlay for Steam until the native path; no silent fallback to an unsupported launch.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Native Steam path now (rejected: too large for 0.4.0); block Steam (rejected: users lose a working launch).
<!-- SECTION:ALTERNATIVES:END -->

