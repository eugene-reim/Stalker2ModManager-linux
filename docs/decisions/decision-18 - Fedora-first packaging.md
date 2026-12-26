---
id: decision-18
title: Fedora-first packaging
date: '2026-12-25'
status: accepted
---

## Decision

Fedora Linux is the primary development and verification target. Provide a
native RPM and retain AppImage for portable Linux distribution. Avoid
removing existing formats without maintainer approval.

## Consequences

Issue #88 owns implementation and acceptance. Keep the existing AppImage
verification procedures until the RPM workflow is implemented and verified.

## Amendment (2026-12-26)

Issue #88 implemented and verified the Fedora RPM workflow. Fedora RPM is the
primary local build and verification artifact: `scripts/rebuild-restart-rpm.sh`
builds the Nexus RPM, extracts it into a per-run staging directory and starts
the packaged binary. AppImage is release-only and remains a portable release
format alongside `.deb`; local release builds follow the host (`rpm,appimage`
on Fedora, `deb,appimage` elsewhere), while the release workflow builds all
release packages.

Per the maintainer decision recorded in issue #88, full `/check` remains
mandatory for app-affecting changes, but `/rebuild` runs only when runtime, UI
or packaging verification of S2MM itself is required or the maintainer
explicitly asks. Docs-only rules and the separate real-game approval gate are
unchanged.
