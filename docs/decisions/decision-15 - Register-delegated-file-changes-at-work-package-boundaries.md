---
id: decision-15
title: Register delegated file changes at work-package boundaries
date: '2026-12-05T10:21:39Z'
status: superseded
superseded_by: decision-16
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Groma requires immediate per-file Backlog registration. Delegated implementation uses isolated worktrees, while the primary session is the sole Backlog writer. Per-file coordination would increase context traffic and risk conflicting board updates.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
Register planned references before dispatch. Implementers report changed paths and affected components without mutating Backlog. The primary session registers actual changes after integration and before the next package starts. Direct primary-session changes and structural Groma operations retain immediate registration.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Backlog remains the canonical durable record. Delegated changes become visible on the architecture map at integration boundaries. Pending paths must survive blocked work and handoff. Existing modified-file entries must be preserved.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Allow multiple Backlog writers (rejected: conflicting updates); coordinate every worker file change with the primary session (rejected: excessive context and synchronization overhead); defer registration until task completion (rejected: stale architecture links).
<!-- SECTION:ALTERNATIVES:END -->

