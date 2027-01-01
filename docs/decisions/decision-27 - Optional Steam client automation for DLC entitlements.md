---
id: decision-27
title: Optional Steam client automation for DLC entitlements
date: '2027-01-01'
status: accepted
---

## Context

Stalker 2 on Steam requires a running Steam client for purchased DLC
entitlements: without it the game falls back to the online subsystem's NULL
mode and does not see the DLC. With the client running, including in offline
mode, DLC remains available, but an online Steam client can start updating the
game by itself. S2MM's launch path is independent of the Steam client
(decision-14, decision-17), so nothing managed the client around a game run.
The maintainer approved optional Steam client automation in issue #172 after a
Doop prototype review.

## Decision

- Keep the S2MM-owned Proton/umu launch with mandatory VFS (decision-7,
  decision-17 amendment #105 and decision-26) unchanged. Optional Steam client
  automation runs around the launch only for Steam game launches, never
  launches the game through Steam and never changes launch mode.
- Add two opt-in settings, both default `false` and safe for old `state.json`
  files: `steamAutoStartOffline` and `steamStartMinimized`.
- Detect the native Steam client only from `~/.steam/steam`,
  `~/.local/share/Steam` and `~/.steam/root`, rejecting Flatpak Steam paths.
  Report `notFound`, `stopped`, `runningOffline` or `runningOnline`; live
  detection requires a live PID from `steam.pid` with an open `steam.pipe`
  descriptor, and offline state comes from the active account's
  `WantsOfflineMode` in `config/loginusers.vdf`.
- On a Steam install, Setup and Settings (Settings only for the Steam game
  platform) show a warning, both toggles and manual instructions to disable
  Steam self-updates. Missing native Steam disables both toggles and still
  allows launching the game without add-ons.
- When auto offline mode is enabled and Steam is stopped, S2MM sets
  `WantsOfflineMode=true` for the active account while Steam is stopped
  (backing up `loginusers.vdf` once under `<data>/steam-backups/`) and starts
  Steam through `steam.sh` (with `-silent` when minimized), then waits for
  offline mode. When Steam is running online, the GUI explains the tradeoff
  and asks the user to cancel, continue online, or restart in offline mode;
  choosing restart while Steam downloads or updates other games shows a
  warning with the active downloads and lets the user cancel. Running offline
  or missing Steam needs no action. Steam flags such as `-offline`,
  `-offlinemode` and `steam://` are not used, and live switching without a
  restart is not implemented.
- Post-game restore shuts down a running Steam client for a managed launch,
  restores the previous `WantsOfflineMode`, and restarts Steam only if it was
  running before the launch. Restore is attempted only after the game process
  is confirmed stopped and the VFS run finishes under the staging operation
  lock; if stop or cleanup is not confirmed (wait, lock or finish failure, or
  an already-cleared run), Steam is left as-is and the run is kept for recovery
  where still present. Where an error is reported, the localized message says
  "Steam was not restored" and preserves the original cause; GUI watchers whose
  watched run was already replaced stay silent, while the CLI reports the
  error. S2MM never closes a Steam client it did not start or modify. Launch
  errors roll back the same state. The CLI uses automatic behavior and fails
  rather than silently switching an online client.
- S2MM does not edit Steam `AutoUpdateBehavior` or `appmanifest` files,
  automatically update games, replace Steam with emulators or DLLs, bypass
  DRM, modify game files, or change the clean-game-folder and VFS-only rules.
  The auto-update protection remains a manual Steam instruction in the UI.
- This decision amends decision-17 (Steam-first launcher direction) for the
  optional client automation; it does not supersede decision-17, decision-7
  or decision-26.

## Consequences

- Steam users who enable auto offline mode can keep DLC entitlements and
  avoid background game updates without dispatching the game through Steam.
- Steam client automation is opt-in and limited to Steam platform game
  launches; GOG/Lutris installs, tools, `s2mm vfs run` and dry-run commands
  have no Steam side effects.
- The UI explains offline mode, active download interruption and manual
  Steam update settings in plain English and Russian, without technical
  details.
- Users who keep Steam online, run Flatpak Steam or have no native Steam keep
  the current manual flow and can still launch the game; the UI warns that
  add-ons need native Steam running.
- `docs/BEHAVIOR.md` documents the states, dialogs, restore rules and missing
  Steam behavior.

## Alternatives

- Automatic switching to offline without restarting Steam (for example
  through CEF remote debugging): rejected. It depends on Steam internals and
  brittle UI automation.
- Editing Steam `AutoUpdateBehavior` or appmanifest files automatically:
  rejected. It modifies Steam-owned configuration outside S2MM's data and can
  affect other games; a manual instruction is clearer and reversible.
- Supporting Flatpak Steam automatically: rejected for now. Its paths,
  sandbox and process model differ and are not verified; Flatpak-only Steam is
  treated as not found.
- Hiding missing Steam or blocking game launch: rejected. The game remains
  launchable without add-ons, and blocking would prevent recovery after Steam is
  installed.
- Launching the game through the Steam client to get DLC: rejected. It breaks
  the mandatory VFS and clean game folder rules from decision-7 and
  decision-17.
