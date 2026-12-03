---
updated_date: '2026-12-03T17:10:44Z'
id: decision-8
title: 'Localization: English primary, Russian, no third dictionary'
date: '2026-12-03T16:53:30Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-11-30. German was removed; the user prefers the Russian UI; UI keys must stay complete.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Two languages: English (primary) and Russian. Every key exists in both JSON files with identical placeholders; backend messages use tr!, plurals use tp(). Do not add a third dictionary without asking.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
npm run i18n:check enforces parity; a stored de normalizes to en.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Keep German (rejected: unmaintained keys); English-only (rejected: the user uses Russian).
<!-- SECTION:ALTERNATIVES:END -->

