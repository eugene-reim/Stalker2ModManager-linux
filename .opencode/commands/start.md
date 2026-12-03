---
description: Load S2MM state and show the next step
---

Read `docs/STATE.md`, the top two entries of `docs/WORKLOG.md` and the
`backlog/` board (`backlog board` or `backlog task list`).

If `docs/STATE.md` or `docs/WORKLOG.md` is absent (fresh public clone), read
`docs/README.md` and the `backlog/` board instead and
continue with the same brief; mark the missing local files as unavailable.

Then print a short brief:

1. Branch, HEAD and PR state.
2. Whether the game or an overlay session is running.
3. The active VFS mode and the farm/Overwrite state.
4. The last verified check and its result.
5. The next three steps.
6. Blockers or gotchas that matter now.

Do not edit files.

!`git status --short --branch`
!`pgrep -x GameThread >/dev/null && echo "game: running" || echo "game: stopped"`
!`test -f "$HOME/.local/share/de.s2mm.stalker2modmanager/overlay/session.json" && echo "overlay session: active" || echo "overlay session: none"`
!`test -d "$HOME/.local/share/de.s2mm.stalker2modmanager/overlay/layers/merged" && echo "farm: present" || echo "farm: absent"`
