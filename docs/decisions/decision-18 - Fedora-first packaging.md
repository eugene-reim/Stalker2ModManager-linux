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
