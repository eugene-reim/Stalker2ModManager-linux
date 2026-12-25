---
id: decision-19
title: DeepSeek-only project roles and active tooling
date: '2026-12-25'
status: accepted
---

## Decision

Use DeepSeek V4.1 Flash only for project agents. Plan and orchestrator roles use
`max`; working roles use `high`, and the project default remains `high`. No
automatic provider or model substitution and no quota-based routing. Keep
global OpenCode configuration unchanged.

Use `rg` for literal and source lookup, `mcpls` where structural navigation is
useful, and Context Mode for large output. Verify results against source;
structural links are not proof of runtime behavior. Patchloom is retired from
the live workflow.

This supersedes only the model-effort and Patchloom clauses of decision-16.
The GitHub Issues and S2MM Project #6 workflow from decision-16 remains in
force.

## Consequences

Role configuration lives in `opencode.json` and `.opencode/agents/`. Historical
decision records keep their original text as history.
