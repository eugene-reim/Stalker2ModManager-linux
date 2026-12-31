---
id: decision-25
title: Automatic archive install routing
date: '2026-12-31'
status: accepted
---

## Context

Issue #66 makes installing archives with MO2-style unrecognized layouts
usable without manual structure selection. Decision-9 established that S2MM
never silently discards unrecognized files and never guesses targets from
filenames or `_P` heuristics, but its consequences left forced placement as
the normal path for every archive outside the known layout. Many such
archives have deterministic structures that can be routed from directory
layout alone: explicit `Stalker2/...` trees, a single wrapper folder around
pak files, or flat pak archives. Other archives (FOMOD installers, root
binaries or scripts, mixed roots, unknown packaging) need a user decision or
cannot be routed safely by guessing. The maintainer approved automatic
routing for deterministic structures on 2026-12-27 and deferred a manual
structure confirmation dialog.

## Decision

- New archive installs classify extracted file paths before staging. Routing
  uses only explicit directory structure, the existing `PAK_EXTS`, `DOC_EXTS`,
  checksum and junk sets, the `ROOT_BINARY_EXTS` set (`dll`, `asi`, `ini`,
  `json`, `toml`, `cfg`, `yaml`), the `STRUCTURAL` root-folder set, and the
  shared root mapping `~mods`, `Win64` and `GameRoot`; there is no filename or
  `_P` guessing. Windows separators, `Stalker2` and structural folder names are
  matched case-insensitively.
- Accepted deterministic structures install the whole tree, preserving
  companion files such as executables and readmes:
  - explicit `Stalker2/...` tree at archive root routes each file through
    `roots::virtual_to_root_path` (`~mods`, `Win64` or `GameRoot`);
  - a single wrapper folder whose inner tree contains at least one pak-family
    file (`.pak`, `.utoc`, `.ucas`, `.sig`) installs under
    `~mods/<wrapper>/<rel>`;
  - a flat archive with at least one top-level pak-family file and only
    top-level pak-family, documentation or checksum files installs each file
    under `~mods/<name>`.
- New mods store routed files root-keyed as `mods/<id>/<root>/<rel>` with
  `root_layout: true`, empty layout/options and `needs_setup: false`. The mod
  `meta.ini` remains mod metadata and is carried into the mod when present.
  Nothing is copied or staged into the real game folder. Already-installed
  logical-layout and FOMOD mods keep working; forced files/folders remain
  available for their unresolved files.
- Unsupported or ambiguous archives are rejected with a typed
  `ArchiveRejected` reason (`RootBinary`, `RootScript`, `Fomod`, `MixedRoots`
  or `UnknownPackaging`) and localized `tr!` message. Rejection is atomic: no
  mod entry, no temporary or final folder and no game-folder change, and a
  rejected reinstall leaves the existing mod unchanged. `add_mods` returns
  rejected files in `AddResult.rejected` as `{file, reason}`; download install
  keeps the download row, sets `state = "failed"` and persists the localized
  error in `downloads.json`. The approved UI warning modal for rejected files
  is implemented with locale keys `mods.install.rejectedTitle`,
  `mods.install.rejectedDescription`, `mods.install.rejectedNote` and
  `mods.install.rejectedClose`: an `alertdialog` at `max-w-md` listing each
  rejected file path with its localized reason, with no close icon and no
  Escape or backdrop dismissal, so only its footer button closes it.
- Decision-9's "install the whole tree at the data root" instruction is
  superseded for new archive installs by deterministic root-keyed routing or
  typed rejection. Its never-discard and no-guessing rule remains: never
  silently discard unrecognized files and do not guess targets from filenames
  or `_P` heuristics. This decision also amends decision-9's consequences:
  manual forced placement is no longer the default for deterministic archive
  structures.

## Consequences

- Deterministic archives install in one step without manual target selection,
  including companion files next to paks.
- Ambiguous archives fail loudly with a clear localized reason and no partial
  state; users are not asked to resolve every archive by hand.
- New archive installs no longer create FOMOD option groups; existing FOMOD
  mods retain their groups and selection.
- Rejected download installs remain in history with a persisted localized
  error, so the user can retry after fixing or replacing the archive.
- Callers must handle `AddResult.rejected` separately from generic errors;
  the implemented warning modal shows the rejected files and their localized
  reasons.
- `docs/BEHAVIOR.md` documents the accepted and rejected structures and the
  root-keyed storage contract.

## Alternatives

- Manual structure confirmation or forced placement for every archive:
  deferred per the 2026-12-27 issue comment. It burdens users for
  deterministic structures and can still be added later for ambiguous cases;
  forced files/folders remain for existing logical-layout mods.
- Install ambiguous archives at the data root as decision-9's Decision
  instructed: rejected. Root DLL/ASI/config files, scripts and FOMOD
  installers need an explicit choice, and root files can break the game or
  produce silent surprises.
- Guess targets from filenames, `_P` suffixes or looser structural heuristics:
  rejected. It is unreliable and violates decision-9's no-guessing rule.
- Skip unknown files or install a partial tree: rejected. It loses content and
  produces silently incomplete mods.
- Accept any single wrapper folder without pak evidence: rejected. Non-pak
  wrappers are ambiguous and route to no safe target.
