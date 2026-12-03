---
updated_date: '2026-12-03T17:10:44Z'
id: decision-12
title: Project instructions override Superpowers; pin the plugin
date: '2026-12-03T16:53:40Z'
status: accepted
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-12-03. Superpowers supplies process skills but chooses its own artifact locations, execution menu and review wording, which conflict with the project gates.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Project instructions win; AGENTS.md is a router with one owner per rule, and the compatibility table lives in s2mm-task. Pin Superpowers at v7.0.2 (22f0b46) and re-read the table after a deliberate update.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
The /review verdicts outrank the skill's Assessment; plans live in the task; local merges are disabled; /verify is retired.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Fork or disable Superpowers (rejected: maintenance, loses the methods); track latest (rejected: silent instruction drift); keep the monolith (rejected: duplication).
<!-- SECTION:ALTERNATIVES:END -->

