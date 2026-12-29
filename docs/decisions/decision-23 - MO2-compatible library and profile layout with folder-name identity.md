---
id: decision-23
title: MO2-compatible library and profile layout with folder-name identity
date: '2026-12-29'
status: accepted
---

## Context

Issue #92 aims for MO2 parity and issue #137 makes S2MM's mod library and
profiles directly compatible with Mod Organizer 2 layouts. Previously S2MM
stored mods as `mods/<id>/files/` with `mod.json`, kept profiles inside
`state.json`, and had no separator concept. Users could not copy a MO2 mods
and profiles directory into S2MM, edit `meta.ini` or `modlist.txt` in MO2 and
S2MM, or copy separator colors and collapsed state between the two managers.
S2MM-only data (FOMOD choices, exclusions, DLL targets, forced files, fixed
targets and similar fields) has no MO2 representation, while state.json
produced a second source of truth for shared metadata.

## Decision

- The mod library is MO2-compatible: `mods/<Name>/` is the mod content root
  and folder name, with `meta.ini` at its top level. The folder name is the
  mod identity, id, and display name; there is no UUID or wrapper `files/`
  directory. New names are sanitized for Windows-invalid characters and are
  unique case-insensitively with a ` (2)` suffix; `.s2mm-` prefixes and the
  `_separator` suffix are reserved. Folder names that cannot be stored in
  `modlist.txt` are skipped with a warning.
- `meta.ini` is authoritative for MO2-shared mod metadata (`[General]`
  `modid`, `version`, `author`, `notes`, `installationFile`) and separator
  color (raw `@Variant` QColor). Unknown keys, sections and line endings are
  preserved. Invalid `meta.ini` files are backed up under
  `<data>/meta-ini-backups/` and replaced; `meta.ini` and `.s2mm-*` entries are
  never deployed to the game.
- S2MM-only metadata stays in `state.json` version 2: settings, active profile
  name, external tools, and per-mod layout, FOMOD selection, exclusions, DLL
  targets, forced files/folders, fixed targets, generated link, summary,
  category, picture URL, update info, setup flag and Nexus file id. No
  per-mod S2MM sidecar file lives in the mod folder, and `mod.json` is no
  longer written.
- Profiles are MO2 folders `profiles/<Name>/modlist.txt` and `settings.ini`.
  The folder name is the profile id and name. `modlist.txt` uses the MO2
  header, CRLF, highest priority first (the first line is highest priority;
  S2MM entry order is reversed, so `entries[0]`/priority 1 is the top,
  lowest-priority row and the last enabled mod entry wins), `+`/`-` for
  disabled state and always `+` for separators; `*` reads as enabled, and
  comments, blank lines and duplicates are ignored.
  Normalization maps names case-insensitively to library folders, drops
  unknown entries and appends missing folders as disabled mods or separators.
  `settings.ini` stores `[UserInterface] collapsed_separators` as a QSettings
  list of separator display names and preserves unknown keys. A Default
  profile is created only when no profile folder with `modlist.txt` exists;
  the last profile cannot be deleted.
- Separators are full-parity list entries stored as
  `mods/<Display>_separator/meta.ini`. Create adds the separator to the active
  profile and normalizes other profiles; rename and remove update every
  profile modlist and collapsed list; color/reset writes `meta.ini` and the
  last separator color; collapse writes only the active profile settings.ini;
  send-mods and combined reorder update the active profile. Separator folder
  and profile updates restore the previous folder, profile files and in-memory
  state on failure and report rollback failures. Case-insensitive collisions
  are rejected using Unicode lowercase folding; color is validated hex stored
  as a raw MO2 QColor and reused as the last separator color for new
  separators.
- Mod priority is dense over mods only: later profile entries have higher
  priority, `entries[0]`/priority 1 is the top, lowest-priority row, and the
  last enabled mod entry wins conflicting files; disabled mods keep a slot,
  and separators are skipped from planning, conflicts and obsolete checks.
  Inserting or moving separators must not change mod priorities, flat pak
  numbering, fixed targets or generated patch targets. Overwrite remains the
  highest-priority pseudo-mod.
- Migration v1 to v2 is explicit and automatic on normal startup and non-dry
  CLI loading: it writes `state.v1.backup.json`, records moves in
  `layout-migration.json` for rollback or resume, moves `files/` to the new
  content roots with sanitized unique names, writes `meta.ini`, converts
  profiles to folders, rewrites generated links, tool library paths and
  download replace ids, preserves a custom `library_dir`, and archives v1
  recovery candidates. It ignores legacy mod ids that are not safe direct
  library folder names, skips state mods without a `files` folder with a
  warning, removes their existing v1 container folders during post-commit
  cleanup, and keeps the journal for retry when cleanup fails. A failed
  migration rolls back before commit; an interrupted load rolls back and
  retries on the next start, or reports a distinct rollback-failure message and
  leaves the v1 data and journal in place for review when rollback fails.
  Read-only dry-run CLI loading refuses while migration is pending and writes
  nothing.
- Rescan / Refresh scans the library and profiles, adopts foreign folders and
  separators, syncs `meta.ini`, drops missing folders and normalizes profile
  modlists. Path-changing operations (mod and separator rename/remove, rescan,
  library move) are refused while an owned game or tool run is active or the
  game is running.
- This record supersedes the mod library path and `files/` layout details of
  decision-7; the VFS, Overwrite and launch decisions remain in force.

## Alternatives

- Importer/exporter commands that convert between a private S2MM layout and
  an MO2 layout: rejected. Two formats create drift and a second source of
  truth, and users editing either manager would need repeated conversions.
- Projection or virtual MO2 view that presents a private store as MO2 files:
  rejected. It is not real on-disk compatibility: copied folders would not
  work in MO2, external edits would be ambiguous, and separator or profile
  round-trips would require custom sync logic.
- Keeping UUID folder ids and only displaying names in `modlist.txt`:
  rejected. MO2 modlists and separator names are folder names, so folder
  renames are the actual mod identity; mapping display names to ids would
  break direct copying and rename semantics.
- Storing S2MM-only metadata in `meta.ini`: rejected. MO2 would see unknown
  keys, and S2MM would risk clobbering or reinterpreting MO2 fields. Keeping
  S2MM extras in `state.json` preserves a clean MO2-shared metadata boundary.
- Replacing sparse priority numbering with separator-inclusive numbering:
  rejected. Separator insertion or movement would renumber mods, flat pak
  targets and fixed targets; dense priority over mods keeps those stable.
- Importing v1 state in place without a journal: rejected. Move failures would
  leave mixed v1/v2 folders with no reliable recovery; a backup plus journal
  gives rollback and resumable cleanup.

## Consequences

- MO2 mods and profiles folders can be copied into S2MM and rescanned, and
  S2MM libraries and profiles remain usable in MO2 for shared metadata,
  modlist order, enabled state, separator color and collapsed separators.
- S2MM-only features (FOMOD options, exclusions, DLL targets, forced files,
  fixed targets, generated links, Nexus file ids) remain in `state.json` and
  do not travel with copied MO2 folders or profiles alone.
- Renaming a mod renames its folder and updates profile modlists, generated
  links and download replace ids; renaming a profile renames its folder and
  updates the active profile name. Users editing library folders externally
  must use Refresh.
- The v1 layout is migrated once with `state.v1.backup.json` retained; old
  `mod.json` files stop being written and are not used after migration.
- `decision-7` remains the VFS and Overwrite entry point; only its mod-library
  storage path note is superseded here.
