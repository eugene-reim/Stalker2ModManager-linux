---
id: decision-16
title: GitHub Issues and simplified harness
date: '2026-12-25'
status: accepted
supersedes: [decision-11, decision-15]
---

> Note: decision-19 supersedes the model-effort and Patchloom clauses of this
> decision. The GitHub Issues and Project #6 workflow remains in force.

## Decision

GitHub Issues and the dedicated S2MM Project #6 are the sole task management
system. Preserve legacy task IDs and full historical technical context in
migrated issues. Keep durable architecture decisions in docs/decisions/.
Use pinned Superpowers and a single DeepSeek V4.1 Flash High model across
project agents; do not modify global settings or add quota-routing layers.

Retire the generated architecture map from the live workflow. Use Patchloom
structural navigation and ordinary search, checking results against source.
The maintainer validated Patchloom effectiveness before this migration; no
repeat comparison is required. Patchloom is not a replacement for explaining
the rationale of decisions. Git history retains the old map. Live workflow
acceptance evidence belongs in issue #87.

## Consequences

The primary agent owns issue and board updates at package boundaries.
Maintain independent review, worktree isolation, TDD and verification.
No parallel ledger or mandatory map maintenance. Preserve relevant
architecture constraints in decision records.
