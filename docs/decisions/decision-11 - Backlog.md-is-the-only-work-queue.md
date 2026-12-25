---
updated_date: '2026-12-03T17:10:45Z'
id: decision-11
title: Backlog.md is the only work queue
date: '2026-12-03T16:53:37Z'
status: superseded
superseded_by: decision-16
---
## Context

<!-- SECTION:CONTEXT:BEGIN -->
Decided 2026-12-03. The previous roadmap document was prose and drifted from the actual order; tasks, priorities and dependencies can be machine-readable.
<!-- SECTION:CONTEXT:END -->

## Decision

<!-- SECTION:DECISION:BEGIN -->
The backlog/ board is the only list of future work; a task exists only there. Durable spec and plan content embeds in the task. New pre-task drafting uses backlog draft then promote; docs/superpowers is history only. Recorded decisions are context, not authorization.
<!-- SECTION:DECISION:END -->

## Consequences

<!-- SECTION:CONSEQUENCES:BEGIN -->
Tasks are created only by the main session with the user; the board is tracked and public; priorities and dependencies resolve with --ready.
<!-- SECTION:CONSEQUENCES:END -->

## Alternatives

<!-- SECTION:ALTERNATIVES:BEGIN -->
Keep the prose roadmap (rejected: drift); two backlogs (rejected: ambiguity).
<!-- SECTION:ALTERNATIVES:END -->

