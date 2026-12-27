---
id: decision-17
title: Steam-first launcher direction
date: '2026-12-25'
status: accepted
supersedes: [decision-4]
---

## Decision

Prioritize the licensed Steam build and independent launch through supported
Proton/runtime mechanisms. Prefer an S2MM-managed launch without starting
Steam or triggering automatic updates, when supported without bypassing DRM.
Preserve existing GOG/Lutris compatibility and the current Steam fallback
until the replacement has been validated.

## Consequences

Reassess the unmerged launcher work (#57) and prioritize Steam native path
(#69). Test inherited VFS, DLC, saves, native DLL mods, Overwrite, process
ownership, performance and unchanged original game files. No claim that
independent Steam launch is already implemented.

## Amendment

Amended by #69: the Steam launch path now uses the S2MM-owned Proton/umu launch
with the per-process VFS from decision-7, and the Steam-client fallback has
been removed. See docs/BEHAVIOR.md for the implemented behavior.

Amended by #105: VFS is the only launch mode for Steam, GOG and Lutris game and
tool launches. The legacy non-VFS deploy/apply path and the VFS mode setting are
removed; decision-7 records Amendment #105.
