---
id: doc-1
title: Staging note
type: other
created_date: '2026-12-03T10:37:59Z'
updated_date: '2026-12-03T10:38:05Z'
---
# Staging — this board is not live yet

This Backlog.md board is a staging scaffold: it becomes the only work queue
when the cutover pull request merges (see the migration plan).

Until then:

- `docs/BACKLOG.md` remains the only list of future work and priorities.
- Do not create tasks here; the roadmap conversion happens in the cutover PR.
- This staging note is deleted by that same cutover PR.

After the cutover merges, the invariant becomes: a task exists only in
`backlog/`; anything not in `backlog/` is not work.
