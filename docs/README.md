# S2MM development artifacts

| Artifact | Role |
| --- | --- |
| [GitHub Issues](https://github.com/eugene-reim/Stalker2ModManager-linux/issues) | Scope, acceptance criteria, approved plans, evidence and history |
| [Project #6](https://github.com/users/eugene-reim/projects/6) | Status, priority and delivery views |
| AGENTS.md | Shared project rules and quality gates |
| opencode.json, .opencode/agents/ | Project model and role configuration |
| .opencode/commands/, .opencode/skills/ | Operational commands and project-specific skill adaptations |
| docs/BEHAVIOR.md | Current product behavior and data locations |
| docs/decisions/ | Durable architecture and workflow rationale |
| docs/design-system.md | Design system rules, components, contrast and token sync workflow |
| design/tokens.json | Tracked snapshot of Doop design tokens |
| `<git-common-dir>/s2mm/` (ignored) | Local task claims (`claims/<issue>.json`), transient `claims/.lock-<issue>` mutation locks (`S2MM_CLAIM_LOCK_TIMEOUT_MS`, default 5000 ms) and per-session state (`sessions/<sessionId>.md`) |
| docs/STATE.md (ignored) | Legacy local snapshot; not shared mutable state |
| .superpowers/sdd/ (ignored) | Temporary SDD plan projections, briefs and reports |
| .opencode/tools/s2mm, scripts/s2mm-cli.sh (ignored) | Optional local helpers |

The issue is the only durable task ledger. Historical TASK-N identifiers are
preserved in migrated issue titles. The old tracked task and architecture
records remain available in Git history, not live project memory.
Do not commit local state, credentials, personal paths or raw logs.

English is required for AI-facing artifacts, commit messages, code and paths.
Quoted localized UI/game strings may remain in their original language.
All user-facing UI strings remain English and Russian.

Read AGENTS.md first; load product documentation, decisions and relevant
skills only as needed. Use /start and /handoff for session transitions.
