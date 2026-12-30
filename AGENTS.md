# S2MM agent instructions

S2MM is a Linux mod manager built with Tauri 2, Rust, React, TypeScript and
Tailwind CSS v4. Steam-first and Fedora-first are the product direction.
Aim for MO2 parity: VFS, mod priority, Overwrite and an unchanged game folder.
GOG and Lutris remain supported; do not remove them without approval.

## Workflow

Project instructions override plugin skills where they define project artifacts
or quality gates. Superpowers v7.0.2 supplies the development methodology;
use its applicable skills once per task phase, not a second methodology.
For the task lifecycle and SDD adaptations, use `s2mm-task`.

- GitHub Issues and [S2MM Project #6](https://github.com/users/eugene-reim/projects/6)
  are the single task queue; the primary agent owns issue and board mutations.
- In chat with the maintainer, call the GitHub Issues board simply "the board"
  ("доска"); do not call it "Project #6". Technical commands, scripts and links
  may still use the numeric project identifier.
- Start with `/start`; read the active issue, relevant source and decisions only
  as needed. For read-only startup and status queries do not load implementation
  or lifecycle skills. Reuse valid evidence and context.
- User approval precedes implementation. In Plan mode keep a cumulative
  checklist; classify follow-ups as clarification, replan or new work.
  Remove approved items only on explicit request.
- Before implementing UI elements or visible UI behavior, build a prototype in
  Doop (canvas `UQg9Sgi3eG`) and show it to the maintainer. Apply the
  maintainer's corrections in Doop and implement in code only after explicit
  approval of the prototype.
- Keep task prototypes on a dedicated Doop page named for the current task so
  the maintainer does not search among existing pages. After the prototype is
  approved and implemented, move the approved screens and components to their
  main Doop pages and delete the task page.
- Approved implementation uses Orchestrator and isolated worktrees, with
  independent specification/code review and verification. Build is an explicit
  fallback, not an automatic bypass. See the agent definitions.
- Any permission denial from a tool or edit restriction is a stop condition:
  report the blocker to the maintainer and never bypass it through shell,
  Python, git commands or another tool. Operations requiring broader
  permissions, such as removing a temporary worktree after its branch is
  verifiably merged and clean, are delegated to a subagent with sufficient
  rights; the primary agent does not perform them directly.
- Project role runtime permissions live in each `.opencode/agents/*.md`
  frontmatter and are described in its Permissions section. A machine-local
  ignored `.opencode/opencode.json` may add local tool restrictions
  (`ctx_*`/`mcpls_*`) but is not tracked; OpenCode does not put raw permission
  rules into model context. A permission denial is final.
- One major roadmap item per branch or PR. Use `/handoff` at phase boundaries.
  Complete the current task before taking the next unless the user reprioritizes.
- All project agents use DeepSeek V4.1 Flash only: plan and orchestrator use
  `max`, working roles use `high`, and the project default remains `high`.
  No automatic provider or model substitution and no quota-based routing.
  Keep global OpenCode configuration unchanged.

## Navigation and memory

- Product behavior and data paths: `docs/BEHAVIOR.md`.
- Durable decisions: `docs/decisions/`; supersede obsolete decisions explicitly.
- Artifact map and language policy: `docs/README.md`.
- Per-session recovery state: `<git-common-dir>/s2mm/sessions/<sessionId>.md`;
  `docs/STATE.md` is legacy and not shared mutable state.
- Navigate with `rg` for literal and source lookup and `mcpls` where structural
  navigation is useful. Use Context Mode for large output and verify results against source.
  Structural links are not proof of runtime behavior.
- All AI-facing artifacts and code are English; UI is English and Russian.
  Preserve matching i18n placeholders. No third dictionary without asking.
  Use ASCII hyphens and no emoji in code or documentation.

## Concurrent sessions and task claims

- Local claims in `<git-common-dir>/s2mm/claims/<issue>.json` are shared by all
  worktrees and never committed; `S2MM_CLAIM_DIR` overrides the location.
  Claim, release and transfer mutations hold a transient `claims/.lock-<issue>`
  file with a bounded wait (5000 ms default, `S2MM_CLAIM_LOCK_TIMEOUT_MS`
  override); remove a stale lock manually after an unclean exit once no claim
  operation is running. Each session writes only its own
  `<git-common-dir>/s2mm/sessions/<sessionId>.md`; never overwrite another
  session's file and never publish session IDs, paths or machine details.
- A session state file is only for same-session recovery after compaction or
  resume. A fresh parent session after handoff recovers from GitHub issue
  progress, recorded commits, branches/worktrees and reports.
- Activation order: after duplicate and dependency checks confirm the issue
  is eligible and unblocked, run task preflight, local claim and the public
  claim comment before moving the issue to In Progress, creating a branch or
  worktree, or editing code. Use
  `node scripts/s2mm-claim.mjs preflight <issue>` and
  `node scripts/s2mm-claim.mjs claim <issue> --branch <branch> --worktree
  <path>`. `/start` is read-only and shows claims from `status` and conflicts
  from `preflight <issue>`.
- New task branches include the issue number: `feat/<issue>-slug`,
  `fix/<issue>-slug`, `chore/<issue>-slug`, `docs/<issue>-slug` or
  `release/<issue>-slug`; worktree directories contain `<issue>-slug`.
  Existing branches are not renamed.
- After a successful claim the primary agent posts
  `claimed locally; branch <branch>` on the issue. Release on handoff, merge
  or completion with `node scripts/s2mm-claim.mjs release <issue>` and post a
  short release comment.
- There is no TTL and no automatic expiry. A dead session never silently frees
  an issue; takeover or `release <issue> --force` happens only manually on
  explicit maintainer confirmation recorded in the issue.

## Safety and product constraints

- Never modify original game files. Classification/quarantine of game files
  requires explicit user approval; back up any selected config before changing it.
  Shell commands must not bypass edit restrictions or touch Lutris configuration.
- File exclusions are logical mod paths, not install targets. Do not reintroduce
  filename or _P guessing in core logic.
- DLL renaming is user-confirmed only, limited to root
  `Stalker2/Binaries/Win64/*.dll` and names in `plan::INJECTION_NAMES`.
  Renaming cannot verify export or proxy compatibility.
- Steam-first independent launch must respect normal ownership and DRM; no
  automatic game update or modification. VFS is the only launch mode.
- Fedora native RPM is the primary local build and verification artifact;
  AppImage is release-only and stays portable, alongside `.deb` as a release
  format. Existing packages and verification procedures remain valid until
  issue #88 is accepted.

## Verification and release

- `/check` owns the canonical commands and evidence. Run targeted RED/GREEN
  tests for behavior changes; do not claim passed without exact result lines.
- Full `/check` is mandatory for app-affecting changes. Run `/rebuild` only when
  runtime, UI or packaging verification of S2MM itself is required or the
  maintainer explicitly asks. `s2mm-done` defines applicable runtime gates.
  Preserve clean game-folder checks.
- Docs-only changes (Markdown/instructions only, no code, config or
  build/runtime input) use the `/check` docs-only rule: run only relevant Node
  doc/workflow tests (for example `npm test` or focused
  `node --test scripts/*.test.mjs`) and verify the changed paths. Do not run
  Cargo tests/checks, full `/check`, `/rebuild`, release package builds or game
  tests. If unsure whether a code, config or build/runtime input is affected,
  use full `/check`.
- Never repeat valid checks because an agent or session changed.

## Git and review

- Work on feat/, fix/, chore/, docs/ or release/ branches; never push to main.
- Run `/review` on the exact base..head range, including documentation/workflow.
  Only `Ready to merge: Yes` authorizes merge. With fixes requires scoped
  re-review and a new verdict; No blocks. A canceled review is not approval.
- Review findings must not live only in PR text or chat. A finding is any
  concrete concern in the reviewed range, including Minor style,
  documentation, maintainability and test-quality concerns. Every finding must
  be concrete (`file:line`, what is wrong, why it matters and required fix) and
  is either fixed before merge or deferred: tracked in a GitHub issue naming
  the source review/range, `file:line` and reason, linked from the PR. A
  deferred finding is a finding tracked instead of fixed; record every
  deferred finding and its verdict. PR records distinguish fixed and
  deferred/tracked findings only. Reviewers report only concrete findings:
  do not include non-actionable commentary, thinking-out-loud observations or
  facts that require no change; if there is nothing to change, it is not
  reported.
- Primary agent owns reviewed PR lifecycle: push branch, create PR with a
  conventional-commit title, wait for CI check, then squash-merge.
- Release branch: bump version with `node scripts/bump-version.mjs <version>`,
  update CHANGELOG, merge through review, then tag v<version>.
- Do not commit machine-specific state, credentials or scratch logs.
