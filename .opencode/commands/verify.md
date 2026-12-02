---
description: Verify S2MM by delegating to the canonical check command
---

Read `.opencode/commands/check.md` and run exactly the commands it defines,
from the directory it specifies. That file is the only verification standard;
`/verify` exists to execute it, not to redefine it.

- Report the exact result line for every command that ran.
- Do not add a check, skip a check or replace a check with a narrower one.
- Do not commit.

If `check.md` and this file ever disagree, `check.md` wins and this file must be
corrected.
