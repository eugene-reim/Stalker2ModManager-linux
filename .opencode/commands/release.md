---
description: Build full Linux release packages
agent: verifier
subagent: true
---

Follow the existing release gates and required user confirmations before running
the build. Run `npm run release` and report the generated files in `release/`.
This is the public Linux build without the Nexus feature; do not use it for
development testing. Do not publish as part of this command.
