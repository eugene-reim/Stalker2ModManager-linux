---
description: Load S2MM state and show the next step
---

Prepare a concise, read-only startup brief.

Read `docs/STATE.md` once if it is not already available
in context. Compare its branch and task with live Git and
Backlog state. Treat a mismatched snapshot as historical.
If absent or stale, recover from the board and Git.

Follow the Backlog overview requirement in AGENTS.md.
Use the CLI as the primary Backlog interface.
Do not fetch equivalent MCP instructions.

The shell outputs below are already collected for this
invocation. Reuse them without repeating commands unless
the information is missing, inconsistent or stale.

Do not read this command file again.
Do not load `s2mm-task` or implementation skills for this
read-only brief. The Backlog overview requirement still applies.
Do not read unrelated tasks, decisions or product documentation.

If an active task exists on the current branch, read its
Backlog record when needed to determine the next action.
Report pending worker recovery information when relevant.

Only when selecting new work, query a bounded ready-task
shortlist using:
`backlog task list --ready --sort priority --max-count 5 --plain`.

Print a short brief:

1. Branch, HEAD and PR state.
2. Game and overlay session status.
3. Active VFS mode and farm/Overwrite state.
4. Last verified check and its result.
5. Active task, To Do total, ready and not-ready counts; shortlist only if needed.
6. Next three steps.
7. Relevant blockers or gotchas.

Distinguish recorded state from live observations.
Mark unavailable information as unknown.

Do not edit files or start implementation.

!`git status --short --branch`
!`git log -1 --oneline`
!`pgrep -x GameThread >/dev/null && echo "game: running" || echo "game: stopped"`
!`test -f "$HOME/.local/share/de.s2mm.stalker2modmanager/overlay/session.json" && echo "overlay session: active" || echo "overlay session: none"`
!`test -d "$HOME/.local/share/de.s2mm.stalker2modmanager/overlay/layers/merged" && echo "farm: present" || echo "farm: absent"`
!`export PATH="$HOME/.npm-global/bin:$PATH"; backlog task list --status "In Progress" --plain || echo "backlog query unavailable"`
!`export PATH="$HOME/.npm-global/bin:$PATH"; total=$(backlog task list --status "To Do" --count --plain) && ready=$(backlog task list --status "To Do" --ready --count --plain) && [[ "$total" =~ ^[0-9]+$ && "$ready" =~ ^[0-9]+$ ]] && (( ready <= total )) && printf 'To Do total: %s; ready: %s; not ready: %s\\n' "$total" "$ready" "$((total-ready))" || echo "backlog counts unavailable"`
