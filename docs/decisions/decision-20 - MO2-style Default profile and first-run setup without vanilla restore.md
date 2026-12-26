---
id: decision-20
title: MO2-style Default profile and first-run setup without vanilla restore
date: '2026-12-26'
status: accepted
---

## Context

Issue #97 makes the first launch of S2MM usable through the normal GUI on a
clean installation. Locally checked Mod Organizer 2 2.5.2: it ships a single
writable `profiles/Default` folder with an empty `modlist.txt`, has no built-in
read-only Vanilla profile and no restore-vanilla flow.

## Decision

- Remove the vanilla-restore concept completely (option C): the first-run
  welcome dialog, the Settings restore button, the `restore_vanilla` command,
  `vanilla-sicherung` handling, the built-in read-only Vanilla profile and its
  special cases, and `firstRunDone` / `finish_first_run`.
- Rename the built-in Standard profile to Default (id stays `default`); it is an
  ordinary editable empty profile. No migration code is added for old
  `state.json` `vanilla` profile ids: the maintainer is the only current user
  and live state is already clean. An old `vanilla` id remains an ordinary
  profile under normal rules.
- Keep one global install/instance model for this issue. Multiple stored
  instances are out of scope; a multi-instance model is deferred until ready
  mod-pack builds need it.
- First-run setup is a dedicated screen shown until the game configuration is
  valid. It detects Steam libraries and Lutris only, offers manual folder
  browse, never selects a detected install silently, and asks for the
  interface language first when the language is automatic. The game
  confirmation screen shows detected installs with game title and platform
  and a single Continue button, with no technical launch preview; for Steam
  installs, Continue configures the Steam launch profile atomically before
  entering the manager. Setup errors are plain localized messages.
- The conditional rebuild gate stays unchanged: full `/check` is mandatory for
  app-affecting changes, while `/rebuild` and real-game runtime verification
  run only when runtime or packaging verification is needed or explicitly
  requested.

## Consequences

Existing `vanilla-sicherung` folders on disk are not deleted automatically.
Documentation and UI copy no longer promise vanilla restore, Game Pass/GOG/Epic
auto-detection, or a read-only Vanilla profile.
