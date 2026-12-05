---
description: Rebuild the Nexus AppImage in the background
---

The orchestrator delegates the rebuild to `verifier` with the exact
integrated revision and repository location.

The verifier, or explicitly selected Build fallback, runs:

`scripts/rebuild-restart-appimage.sh`

The script detaches and returns immediately. Report the revision,
status and log paths. A started build is not a successful build.
Use `/rebuild-status` to obtain the final result.
