---
id: decision-26
title: Platform-aware save path redirection for Steam-free launch
date: '2027-01-01'
status: accepted
---

## Context

Issue #69 launches Steam installs through S2MM-owned Proton/umu with the VFS
instead of the Steam client. Stalker 2 selects its Unreal online subsystem
save folder from the runtime platform: a Steam-free launch writes to
`Saved/NULL/SaveGames`, while Steam launches use the canonical
`Saved/STEAM/SaveGames` folder. Existing Steam saves, and saves migrated from
earlier Steam-backed runs, live under `STEAM`, so a Steam-free launch would
split saves between two folders or hide them. The maintainer approved the
platform-aware save path behavior on 2027-01-01.

## Decision

- S2MM uses the detected game `Platform`. Only `Platform::Steam` redirects the
  game's NULL save fallback (`Stalker2/Saved/NULL/SaveGames` under the prefix
  user's `AppData/Local`) to the canonical Steam folder
  (`Stalker2/Saved/STEAM/SaveGames`). GOG, Epic, Game Pass and Unknown
  platforms keep their existing `Saved/NULL/SaveGames` path unchanged.
- The redirect is implemented through the VFS shim environment variable
  `S2MM_VFS_REDIRECTS`: `|`-separated absolute host path `from=to` entries,
  parsed once, capped at 8 entries; malformed values disable the shim. The shim
  rewrites matching host paths centrally across intercepted file operations
  before normal VFS resolution, honoring path-component boundaries and Wine
  drive alias spellings. Steam game launches set the map
  `<local app data>/Stalker2/Saved/NULL/SaveGames=<local app data>/Stalker2/Saved/STEAM/SaveGames`;
  non-Steam game launches, tool launches and `s2mm vfs run` remove any
  inherited `S2MM_VFS_REDIRECTS`. No prefix symlinks are created and the
  physical `Saved/NULL` directory is never modified, deleted or replaced.
  Dry-run prints the redirect environment without mutating the filesystem.
- Before a real non-dry-run Steam game launch (GUI Run game and
  `s2mm vfs launch`, after launch eligibility, lock and run checks; not tools
  and not dry-run), S2MM ensures the canonical `Saved/STEAM/SaveGames` folder
  exists and performs a one-time safe adoption of existing regular files from
  a legacy `Saved/NULL/SaveGames` directory:
  - original NULL files are snapshotted under
    `<data>/save-backups/steam-null-<hash>/NULL/` before any merge;
  - identical files are skipped, missing canonical files are copied
    atomically (temp `.s2mm-tmp-<uuid>` plus rename), and differing files keep
    the newer mtime in canonical with the older or conflicting copy preserved
    under `conflict/STEAM/<rel>` or `conflict/NULL/<rel>` (a tie keeps
    canonical and preserves the NULL copy in the backup);
  - an `.adopted` marker makes adoption idempotent, and stale S2MM-owned
    `.s2mm-tmp-<uuid>` files and directories are cleaned up;
  - symlinks and special files are not adopted or followed, and foreign
    symlinks or non-directories at the canonical STEAM path are refused;
  - preparation failures abort the launch with a localized
    `Could not prepare Steam saves: ...` error without deleting data.
- `gvas::save_dir()` is platform-aware in the same way: Steam reads
  `Saved/STEAM/SaveGames`, non-Steam platforms read `Saved/NULL/SaveGames`.
- This decision amends the #69 launch/save behavior (including the #69
  amendments of decision-7 and decision-17) and does not supersede unrelated
  decisions. The redirect mechanism is the intended basis for future
  per-profile save paths, which are not implemented yet.

## Consequences

- Steam-free launches read and write the canonical Steam save folder, so
  existing Steam saves stay visible and new saves remain compatible with Steam
  and future Steam launches.
- Legacy NULL saves are adopted once with a backup snapshot under the S2MM
  data directory; conflicts are never silently discarded and the original
  physical NULL directory stays intact.
- Non-Steam platforms keep their existing save paths unchanged.
- Save-file listing and editing follow the active game platform.
- Preparation runs only for real Steam game launches and can abort a launch
  with a localized error before the game starts; dry-run and tools perform no
  save preparation.
- `docs/BEHAVIOR.md` documents the redirect environment, adoption semantics
  and platform rule.

## Alternatives

- Prefix symlinks (`Saved/NULL` linked to `Saved/STEAM` or a prefix-wide
  symlink): rejected. It mutates composed prefix state, can affect non-Steam
  platforms and tools, is hard to scope per launch, and cannot provide
  conflict-preserving adoption or backups.
- A non-platform-specific mapping (redirect on every platform, or map Steam to
  NULL): rejected. It would change GOG, Epic and Game Pass paths and could hide
  saves that already live under NULL.
- Copying or moving saves only at launch without a runtime redirect: rejected.
  The game would still write to NULL during the run, splitting saves or
  bypassing the canonical folder until the next preparation.
- Editing game files or prefix configuration to change the online subsystem:
  rejected. It violates the no-game-folder-modification rule and cannot be
  scoped safely per launch.
