---
id: decision-24
title: Local task claims and per-session state
date: '2026-12-29'
status: accepted
---

## Context

Two OpenCode sessions could start the same GitHub issue at the same time:
both saw the issue open, both moved it to In Progress, both created branches
and worktrees and independently implemented the same change. Board status is
shared and owned by nobody, branch names did not carry the issue number, and
`docs/STATE.md` lived in the primary checkout as a single git-ignored file that
concurrent orchestrators overwrote. Worktrees of one clone share a Git common
directory but not their worktree files.

## Decision

- Local claims and session state live under `<git-common-dir>/s2mm/`, shared
  by all worktrees of one clone and never committed. `S2MM_CLAIM_DIR`
  overrides the location for tests and local runs. Claims are
  `claims/<issue>.json`; session state is `sessions/<sessionId>.md`. Claim,
  release and transfer mutations hold a transient `claims/.lock-<issue>` lock
  file while they run, removed on success or failure; status and listClaims
  ignore lock files, and preflight never locks.
- `scripts/s2mm-claim.mjs` provides `claim`, `status`, `release`, `transfer`
  and read-only `preflight`. `claim` requires a non-empty
  `OPENCODE_SESSION_ID`, creates the claim atomically, refuses another
  session's claim with owner details, and allows idempotent same-session
  updates. `release <issue>` is owner-only; `transfer` is owner-only and
  records the transfer; `preflight` reads issue state, open PRs, local and
  remote-tracking branches, worktrees and the active local claim without
  mutating anything. Preflight warnings from unavailable `gh` or `git`
  commands make the preflight incomplete and exit non-zero instead of
  reporting success. Claim lock acquisition uses a bounded wait of 5000 ms by
  default, overridable through `S2MM_CLAIM_LOCK_TIMEOUT_MS`; an empty,
  whitespace or invalid value falls back to the default. If a process exits
  uncleanly and leaves a stale lock, contention fails with a clear error until
  the lock file is manually removed after confirming no claim operation is
  running.
- Each session writes and reads only its own
  `sessions/<sessionId>.md` with issue, branch/HEAD, phase, pending workers,
  worktree paths, scratch artifacts and next action. A session state file is
  only for same-session recovery after compaction or resume; a fresh parent
  session after handoff does not know the previous session ID and recovers
  from durable GitHub issue progress, recorded commits, branches/worktrees
  and reports. A session never overwrites another session's file. Session
  IDs, paths, hostnames and other machine details are never published to
  GitHub. `docs/STATE.md` is legacy and is no longer a shared mutable
  snapshot.
- Activation timing: `s2mm-task` Issue lifecycle runs duplicate search and
  dependency review first; once the issue is eligible and unblocked, step 3
  runs preflight, claim and the public claim comment before Status In
  Progress, branch or worktree creation, or code changes. `/start` stays
  read-only: it shows `status` claims and runs `preflight <issue>` for the
  active or selected issue; it never claims or releases. `/handoff` writes
  the session state, updates the issue, posts a release comment and then runs
  `node scripts/s2mm-claim.mjs release <issue>` with its own session ID,
  preserving branch and worktree when work is unfinished.
- Public visibility: after a successful claim the primary agent posts the
  issue comment `claimed locally; branch <branch>`. After release, handoff or
  merge it posts a short release comment. Public comments never contain
  session IDs or machine details. Preflight does not read issue comments;
  public comments are written by the primary agent for other sessions and
  humans, while preflight checks issue state, open PRs, local and
  remote-tracking branches, worktrees and the active local claim.
- Takeover: there is no TTL and no auto-expiry; a dead session never silently
  frees an issue. Takeover or `release <issue> --force` happens only manually
  on explicit maintainer confirmation recorded in the issue.
- Naming: new task branches include the issue number as
  `feat/<issue>-slug`, `fix/<issue>-slug`, `chore/<issue>-slug`,
  `docs/<issue>-slug` or `release/<issue>-slug`; worktree directories contain
  `<issue>-slug`. Existing branches are not renamed. Other clones and
  machines are not covered by local claims: preflight checks open PRs and
  local and remote-tracking branches, but remote-tracking conflict detection
  depends on refs fetched into the local clone. Public issue comments
  complement those checks.
- The orchestrator claims before dispatch and owns claims; implementers never
  create, change or release claims. Because the session state path is outside
  the repository, the orchestrator edit allowlist explicitly permits
  `.git/s2mm/**` for its own session state in the primary checkout; a linked
  worktree's shared common dir lies outside that path and needs separate
  support as a follow-up. Shell redirection is never used to bypass edit
  restrictions.

## Alternatives

- GitHub-only lock via assignee, labels or board fields: rejected. It adds
  latency and failure modes to every claim, needs global write rights, and
  still races between reading and writing without a dedicated lock record.
- Distributed lock server or daemon: rejected. It adds a service dependency
  and infrastructure for a single-developer local tool.
- TTL or auto-expiry for stale claims: rejected. A long-running or paused
  session would lose ownership silently and a second session could duplicate
  work; manual confirmed takeover is explicit and auditable.
- Shared `docs/STATE.md` locked by convention: rejected. Every orchestrator
  runs in the same primary checkout, so concurrent writers still overwrite
  each other; per-session files remove shared state.
- Renaming existing branches to include issue numbers: rejected. It would
  rewrite in-flight worktrees and remote branches for no safety gain; preflight
  relies on new naming from activation onward.

## Consequences

- A second session stops at preflight or claim with the owner session, branch,
  worktree and age before touching the board, branches, worktrees or code.
- Local claims are visible only within one clone; other clones and machines
  rely on fetched remote-tracking branches, open PRs and public issue
  comments for coordination.
- Concurrent sessions never overwrite each other's recovery state. A session
  recovers its own file after compaction or resume; a fresh parent session
  after handoff recovers from GitHub issue progress, recorded commits,
  branches/worktrees and reports.
- `docs/STATE.md` remains only as a legacy ignored path; active instructions
  use `<git-common-dir>/s2mm/sessions/<sessionId>.md`.
- Public issue comments remain short and free of machine-specific details.
