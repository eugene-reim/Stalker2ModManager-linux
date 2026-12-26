---
description: Rebuild the Nexus RPM in the background
---

Use `/rebuild` only when runtime, UI or packaging verification of S2MM itself is
required or the maintainer explicitly asks. Full `/check` remains mandatory for
app-affecting changes.

The orchestrator delegates the rebuild to `verifier` with the exact
integrated revision and repository location.

The verifier, or explicitly selected Build fallback, runs:

`scripts/rebuild-restart-rpm.sh`

The script detaches and returns immediately. Report the revision,
status and log paths. A started build is not a successful build.
Use `/rebuild-status` to obtain the final result.
