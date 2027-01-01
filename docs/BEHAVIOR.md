# S2MM behavior and data reference

Product behavior and data locations. Durable rationale lives in
`docs/decisions/`. `AGENTS.md` points here; this file is a reference, not a
rules surface. Rules and gates live in `AGENTS.md`.

## Data locations (Linux)

S2MM data directory:

```text
~/.local/share/de.s2mm.stalker2modmanager/
  state.json              # v2 state: settings, active profile, S2MM-only metadata, tools
  state.recovery.json     # latest reloadable state snapshot
  state.backup.json       # previous v2 state snapshot
  state.v1.backup.json    # v1 state archived before layout migration
  layout-migration.json   # temporary journal while a migration recovery is pending
  downloads.json          # persistent download history
  downloads/              # downloaded archives
  meta-ini-backups/       # invalid meta.ini backups from scan/adoption,
                          # migration, install/update and mod/separator writes
  profiles/<Name>/modlist.txt  # MO2 profile mod list, highest priority first
  profiles/<Name>/settings.ini # MO2 profile settings, including collapsed_separators
  mods/<Name>/            # mod library content root; folder name is mod id and name
  mods/<Name>/meta.ini    # MO2 metadata shared with MO2
  mods/<Name>/<root>/<rel> # root-layout mod (`rootLayout: true`; new archive installs)
  mods/<Display>_separator/meta.ini # separator folder; color is a raw MO2 QColor
  vfs/s2mm-vfs.so         # extracted 64-bit LD_PRELOAD shim
  vfs/s2mm-vfs32.so       # extracted 32-bit LD_PRELOAD shim
  vfs/layers/merged/      # hard-linked merged mod layer
  vfs/work/<run>/         # per-run work directory
  vfs/session.json        # active VFS session
  save-backups/steam-null-<hash>/ # one-time Steam NULL save adoption backup
                                  # (.adopted, NULL/, conflict/STEAM/, conflict/NULL/)
  steam-backups/loginusers.vdf # first Steam loginusers.vdf backup before edits
  overwrite/.s2mm-layout  # Overwrite layout marker (`v2`)
  overwrite/~mods/<rel>   # Overwrite files for Stalker2/Content/Paks/~mods
  overwrite/Win64/<rel>   # Overwrite files for Stalker2/Binaries/Win64
  overwrite/GameRoot/<rel> # Overwrite files for all other game-relative paths
  overwrite/.s2mm-whiteout/<game-rel> # delete markers keyed by full game-relative path
  mangohud.conf           # generated MangoHud overlay config (when enabled)
  cache/icons/<key>.png   # cached launch target executable icons
```

The mod library is MO2-compatible: each folder name under `mods/` is the mod
id and display name, and the folder itself is the mod content root with
`meta.ini` at its top level. Separator pseudo-mods end in `_separator`. The
`library_dir` setting may move the library folder to a custom absolute path;
profiles always stay under `<data>/profiles`. `state.json` version 2 keeps
settings, the active profile name, external tools and S2MM-only mod metadata;
it no longer stores profiles or writes per-mod `mod.json`.

Overwrite physical storage is root-keyed (`~mods`, `Win64`, `GameRoot`); plan
targets, Overwrite listings and `overwrite` CLI paths remain full
game-relative paths. Two mod-file UI labels (mod config file lists and
keybinding file labels) are relative to the mod's content root
(`mods/<Name>/`) and therefore root-prefixed for root-layout mods (for example
`Win64/UE4SS-settings.ini`); the physical path remains the request value.
Classifier-layout mods (`rootLayout: false`, the default) keep their logical
layout resolved from the content root.

Lutris game configs live under `~/.local/share/lutris/games/*.yml`.
Do not hardcode the user's game path; use detection/settings.

Machine-specific state (game path, active profile, local Lutris config) is
recorded in `.local/ENVIRONMENT.md` when present. It is gitignored and may be
stale; treat it as local context, not as repository documentation.

## Localization conventions

- UI strings use explicit dotted keys stored in `src/locales/en.json` and
  `src/locales/ru.json`: `t("mods.title")`.
- Every key must exist in both JSON files with identical placeholders
  (`{name}`, `{count}`, ...). `npm run i18n:check` enforces parity.
- Backend messages use `tr!("English", "Русский")`.
- Plurals use `tp()` with `.one/.few/.many/.other` forms.
- The user prefers the Russian UI. Check Russian translations, not only English.
- Typography follows the design system roles in `docs/design-system.md`:
  bundled `Inter` for all UI text and `JetBrains Mono` for paths, keycaps and
  code values, covering Latin and Cyrillic offline.
- Fallback order in `src/i18n.ts`: selected language → English. A missing key
  cannot reach the UI: `MessageKey` is the `en.json` key union and
  `npm run i18n:check` enforces en/ru parity, so there is no bare-key tier.
- Code identifiers, file names, folder names and comments are English.

## Long-term direction

Steam-first and Fedora-first are the planned direction (decisions 17 and 18).
Current main and unmerged work must not be confused; see issues #57, #69 and #88.

MO2 parity on Linux: staging stays outside the game, a VFS resolves
priorities, Overwrite captures runtime/tool writes, and generated output is
attributed by paths/receipts, never by mod-name heuristics.

## Design rationale

The durable reasoning for the VFS and the launch path is in the decision
records: `decision-7` (VFS) is the entry point in `docs/decisions/`. The MO2
library, profile and separator layout is recorded in `decision-23`.
Platform-aware save path redirection is recorded in `decision-26`.

## Current behavior notes

- Profiles are MO2-style folders under `<data>/profiles/<Name>/` with
  `modlist.txt` and `settings.ini`; the folder name is the profile id and name.
  Profiles hold separate mod sets over one global game installation. The only
  built-in profile is the editable Default folder, created only when no
  profile folder with `modlist.txt` exists; there is no Vanilla profile, no
  vanilla restore flow and no `vanilla-sicherung` backup folder. Existing state
  with an old `vanilla` profile id or `firstRunDone` field loads without
  migration, and stale fields are dropped on the next save.
- MO2 library layout and metadata: mod folders are `mods/<Name>/` content
  roots with `meta.ini`; the folder name is the mod id and display name (no
  UUID). New names are sanitized for Windows-invalid characters, trimmed, and
  unique case-insensitively with a ` (2)` style suffix; `.s2mm-` prefixes and
  the `_separator` suffix are reserved. `meta.ini` is authoritative for
  `[General]` `modid`, `version`, `author`, `notes`, `installationFile` and
  separator `color`; unknown keys, sections and line endings are preserved,
  and cleared values remove their keys (`notes` is written even when empty).
  S2MM-only metadata stays in `state.json` v2:
  layout, FOMOD selection, exclusions, DLL targets, forced files and folders,
  fixed targets, `generatedFrom`, summary, category, picture URL, update info,
  setup flag, Nexus `fileId`, settings, external tools and `activeProfile`.
  `state.json` v2 has no `profiles` array and no `mod.json` sidecar is written.
- Profile modlists use `profiles/<Name>/modlist.txt`: the MO2 header, CRLF
  line endings, highest priority first (the first line is highest priority;
  S2MM entry order is reversed, so `entries[0]`/priority 1 is the top,
  lowest-priority row and the last enabled mod entry wins), `+` for enabled
  mods, `-` for disabled mods, `+` for separators, and `*` accepted as
  enabled when reading. Comments, blank lines, BOM and duplicate names are
  ignored; bare names read as enabled. Loading or saving normalizes against
  known folders:
  case-insensitive names map to the current folder name, unknown or duplicate
  entries are dropped, and missing folders are appended as disabled mods or
  separators. Existing profile folders with `modlist.txt` are adopted when
  their name is a valid modlist name without the `.s2mm-` prefix; new and
  renamed profile names use the stricter folder rules (no Windows-invalid
  characters, no trailing dot or space, no trailing `_separator` suffix and
  no `.s2mm-` prefix); creating a profile can copy the active profile
  directory intact or start with all current mods disabled plus existing
  separators; rename, delete and switch update `activeProfile`, and the last
  remaining profile cannot be deleted.
  Profile commands are `create_profile`, `rename_profile`, `delete_profile`
  and `switch_profile`.
- Profile `settings.ini` stores `[UserInterface] collapsed_separators` as a
  QSettings string list of separator display names (without `_separator`);
  updates rewrite only that key and preserve unknown keys, sections and line
  endings. Collapsed state is per profile.
- Separators are full-parity list entries: `mods/<Display>_separator/meta.ini`
  stores an optional `[General] color` as a raw MO2 `@Variant` QColor; S2MM
  accepts `#RRGGBB` and `#RRGGBBAA` hex values and exposes `#rrggbb` or
  `#rrggbbaa`. Backend commands are `create_separator`, `rename_separator`,
  `remove_separator`, `set_separator_color`, `set_collapsed`,
  `send_mods_to_separator` and `reorder_entries`. Create makes the folder and
  `meta.ini`, uses `lastSeparatorColor`, inserts above a target or at the end
  in the active profile, and normalizes other profiles. Rename renames the
  folder (including case-only renames), preserves `meta.ini` content, updates
  every profile modlist and `collapsed_separators` display name, rejects
  case-insensitive collisions and rolls back on failure. Remove deletes the
  folder and removes the entry and collapsed name from every profile; its
  mods stay in the list. Color writes the raw QColor and remembers
  `lastSeparatorColor` in settings; reset removes the key. Send moves selected
  entries (mods or separators), preserving current list order, to the end of
  the target separator group; selecting the target separator itself is
  ignored. Reorder accepts the combined mod and separator order, ignores
  unknown or duplicate ids and appends entries missing from the list in
  current order. `set_collapsed` applies only to separator entries present in
  the active profile and ignores non-separator or unknown ids. Rename, remove
  and color require an existing separator folder and reject invalid, missing
  or non-separator targets; send rejects a target that is not a separator
  entry in the active profile.
- Separator UI: rows show drag handle, a two-digit sequential entry priority
  aligned with mod rows, name, mod count, collapse chevron and an actions
  menu; double-click toggles collapse. Stored separator colors stay
  unchanged in `meta.ini` and are rendered as a soft tint mixing the chosen
  color over the panel surface at 42%; the ColorModal preview, separator row
  foreground contrast and controls all derive from that effective tint. The
  separator actions menu uses icons and submenus: Rename separator; Create
  separator submenu with Above and Below (Below inserts before the next entry
  or appends when the separator is last); Color (one item opening the color
  dialog, which keeps reset); Move submenu with move up/top/down/bottom,
  Move to priority (numeric modal 1..entries length calling `reorder_entries`)
  and Send to separator (modal excluding the current separator and calling
  `send_mods_to_separator` with the separator entry); Collapse submenu with
  collapse/expand, collapse others (other separators only), collapse all and
  expand all, keeping unavailable/filtered hints; Information modal with name,
  folder `mods/<id>`, color swatch/hex and mod/enabled counts; and Delete
  separator with confirmation. Ellipses are removed only from separator menu
  labels. The mod and selection menus offer Send to separator, and the
  background menu offers create separator and collapse/expand all. Dragging a
  mod onto a separator inserts it at the end of that group; dragging is
  disabled while filtering or selecting. While a search or filter is active a
  separator mode control chooses Filter (show separators with matching mods or
  a name match), Show all, or Hide; collapsing is disabled while filtering.
  Collapsed groups hide their child mods. Selected or hovered separators
  outline only their own row; child mods keep the normal surface and the old
  group highlight setting and toggle are removed (legacy
  `separatorHighlightGroup` values load safely and are dropped on save). With
  the separator settings on, collapsed separators show summary badges (wins,
  losses, updates, warning) computed from their children. The mod list uses a
  custom scrollbar overlay (native scrollbar hidden) with a track and thumb
  over the rows: it is hidden when `scrollHeight <= clientHeight`, the thumb
  center and separator/mod markers share content-height proportions computed
  from actual row pixel offsets, only real separator colors or mod/status
  colors show markers (no gray marker for uncolored separators; dark fills
  keep their real color and gain a 1px readable theme outline when contrast
  against the track is insufficient), clicking a marker centers its row, and
  geometry updates on scroll, resize, row, collapse and filter changes. The
  color dialog has preset swatches, a picker, a validated hex field, live
  preview, reset and labelled controls. Settings toggles in the Mod list
  section control collapsible separators, collapsed separator summary,
  separator colors in the scroll bar and mod status marks in the scroll bar
  (all default on); `lastSeparatorColor` stores the last color.
- Entry priority slots and dense mod priority: profile entry order numbers
  mods and separators sequentially for display (`StateView.entries` and
  `ModView` expose those slots; mod and separator rows show aligned two-digit
  numbers and ModDetail shows the mod slot). Internal runtime priority remains
  dense over mods only: `entries[0]`/priority 1 is the top, lowest-priority
  row (the first mod is priority 1), later entries have higher priority, and
  the last enabled mod entry wins conflicting files; disabled mods keep a
  slot. Separators are skipped and never enter the plan, conflicts or obsolete
  checks. Inserting or moving separators does not change dense mod priorities,
  flat pak numbering, fixed targets or generated patch targets; Overwrite
  remains the highest-priority pseudo-mod.
- Rescan / Refresh (`rescan_state`) scans the mod library and profiles, adopts
  valid foreign folders as mods from `meta.ini` plus content analysis (with
  FOMOD setup not required) and `_separator` folders as separators, syncs
  `meta.ini`, drops state entries whose folders are gone, normalizes every
  profile modlist and ensures a Default profile when none exists. Stray files
  are ignored; reserved `.s2mm-*`, non-UTF-8 and modlist-invalid folder names
  are skipped with localized warnings; invalid mod or separator `meta.ini`
  files are backed up to `<data>/meta-ini-backups/` and replaced with fresh
  metadata.
- Layout migration v1 to v2 runs automatically on normal startup (GUI and
  non-dry CLI) when a v1 state or pending journal is found; read-only dry-run
  CLI loading refuses while a migration is pending and writes nothing. Before
  changing files it writes `state.v1.backup.json` and the
  `layout-migration.json` journal; a failure before v2 commit rolls everything
  back. An interrupted load rolls back and reports the restoration message so
  the next start retries; if that rollback fails, it reports a distinct
  rollback-failure message and leaves the v1 data and journal in place for
  review. A crash after commit finishes cleanup, and cleanup keeps the journal
  when removing a skipped v1 container folder fails so the next start retries.
  A failure to remove a migrated v1 old folder is only reported as a warning
  and the journal is still removed. Migration moves each `mods/<id>/files`
  content into a sanitized unique `mods/<Name>` folder,
  writes `meta.ini` (backing up an invalid root `meta.ini`), ignores legacy mod
  ids that are not safe direct library folder names, skips state mods without a
  files folder with a warning and removes their existing v1 container folders
  during cleanup, recovers v1 orphan library folders
  (optional `mod.json`) as disabled mods, converts legacy profiles into
  `profiles/<Name>` with reversed modlist order, maps the active profile,
  rewrites `generatedFrom`, library paths in external tools and
  `downloads.json` replace ids, preserves a custom `library_dir`, and archives
  v1 recovery candidates as `state.v1.recovery.json` and
  `state.v1.state-backup.json`. A fresh empty data directory becomes v2 with a
  Default profile and creates no migration artifacts.
- Active-run guard: path-changing operations (rename or remove mod, rename or
  remove separator, rescan and moving the mod library) refuse with a localized
  message while an owned game or tool run is active or the game is running.
  Library move rejects paths inside the current library or game folder and
  non-empty targets, and updates `library_dir` only after a successful move;
  generic settings saves never change `library_dir`. Tool path saving maps
  paths inside the mod library (including a custom library folder) to their
  active virtual plan target instead of storing physical library paths.
- First-run setup appears when no valid game is configured (`!game ||
  !game.valid`). Detection scans Steam libraries and Lutris only; other
  installations use manual folder selection. Startup never auto-selects a
  detected install. When the saved language is `auto`, the first screen asks
  for the interface language and saves it before showing the game screen.
  The game screen shows "Game found" with detected install cards (game title
  and platform, no raw paths) and one Continue button; the user selects a
  card or chooses another folder manually. There is no technical launch
  preview. For a Steam install (detected Steam or a manual folder under
  `steamapps`), Continue calls `setup_steam_profile`, which validates and
  saves game path, `platform = steam` and the launch profile atomically. Non-Steam/Lutris
  folders call `set_game_path`, and a missing launch profile keeps the
  existing launch issue in the main UI. Setup failures render plain localized
  messages inline and keep the setup screen open; raw backend error text is
  not shown in first-run. For a selected Steam install the setup screen also
  shows the Steam panel (warning, the two Steam toggles and the manual
  auto-update instructions described under Steam client automation); setup
  language and Steam toggle saves are serialized and awaited before profile
  setup runs.
- VFS is the only launch mode for game and tool runs on Steam, GOG and Lutris.
  Run game and Run tool use a per-process `LD_PRELOAD` VFS on every platform;
  the former VFS mode setting was removed and old settings files load safely
  with stale settings fields dropped on the next save.
  Every path below the game
  folder resolves as Overwrite > merged mod layer > real game folder. Nothing is
  mounted over the game and no mod files are copied into the game folder on VFS
  runs. The shim is `src-tauri/src/vfs/shim.c`, built by `build.rs` for 64-bit
  and 32-bit (`s2mm-vfs.so` and `s2mm-vfs32.so`), embedded in the binary and
  written to `<data>/vfs/` on demand. `LD_PRELOAD` lists both shim paths so
  each Wine process loads the matching ELF class; the loader may print a
  harmless wrong-ELF-class warning for the other shim, and suppressing that log
  remains issue #70. Both shims map virtual upper paths to root-keyed Overwrite
  storage using `S2MM_VFS_UPPER_ROOTS` (`virtual-prefix=root-folder` entries
  joined by `|`, default
  `Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot`);
  the merged layer and real game folder stay full virtual paths and whiteout
  keys stay game-relative. A missing or empty value uses the default mapping;
  malformed or reserved values disable the shim. Layers,
  work directories and the session file live under `<data>/vfs/`; the backend
  modules are `src-tauri/src/vfs/{mod,shim,exec,session}.rs`,
  `src-tauri/src/roots.rs` and `src-tauri/src/vfs/shim.c`; the shared root
  helpers and migration live in `src-tauri/src/roots.rs`. The session fields
  are `game`, `upper` (absolute Overwrite root path), `work` and `layers`
  (absolute host paths), `startedAt`, `origins` (lowercase game-relative
  target -> `{modId, source}` object, with `source` the absolute winning mod
  file path) and `upperBefore` (lowercase game-relative targets present in
  Overwrite before the run).
  Aliases cover
  Wine and Steam compatdata prefixes (`dosdevices/c:` and `z:`); drive symlinks
  created later (for example Proton's `pfx/dosdevices/s:`) are resolved at call
  time. `open`/`openat`, stdio entry points (`fopen`, `fopen64`, `freopen`,
  `creat`) and the directory, stat, unlink, rename and link calls are hooked.
  Host path redirects are configured centrally with `S2MM_VFS_REDIRECTS`
  (`|`-separated absolute host `from=to` entries, at most 8, parsed once; a
  malformed value disables the shim): before normal VFS resolution, intercepted
  file operations rewrite paths under a redirect source to its target, honoring
  path-component boundaries and Wine drive alias spellings. Steam launches set
  `<local app data>/Stalker2/Saved/NULL/SaveGames=<local app data>/Stalker2/Saved/STEAM/SaveGames`;
  non-Steam game launches, tool launches and `s2mm vfs run` have no redirect
  and remove any inherited `S2MM_VFS_REDIRECTS`. Redirects use no prefix
  symlinks and leave the physical `Saved/NULL` directory untouched.
- Shared root mapping: `~mods` -> `Stalker2/Content/Paks/~mods`, `Win64` ->
  `Stalker2/Binaries/Win64`, and `GameRoot` -> game root (empty virtual prefix
  and fallback for all other game-relative paths). Matching is case-insensitive
  on prefixes while preserving relative casing; absolute paths, `..`, drive
  colons, reserved `.s2mm-*` components and unknown root folders are rejected.
  Overwrite stores files as `<overwrite>/<root>/<rel>`: `~mods/<rel>`,
  `Win64/<rel>` and `GameRoot/<game-relative path>`. Physical root folders and
  `.s2mm-*` metadata are hidden from Overwrite listings, plan and CLI listings;
  plan targets and `overwrite` CLI paths remain game-relative. Mod config and
  keybinding file labels are relative to the mod's content root
  (`mods/<Name>/`) and root-prefixed for root-layout mods; the physical
  relative path stays the request value.
- Overwrite layout migration: startup (GUI setup) and non-dry CLI commands run
  a one-time migration under the operation lock before using Overwrite. Old
  flat entries move from `Stalker2/Content/Paks/~mods/<rel>` to `~mods/<rel>`,
  from `Stalker2/Binaries/Win64/<rel>` to `Win64/<rel>`, and all other old
  entries to `GameRoot/<old rel>`; `.s2mm-whiteout` and reserved `.s2mm-*`
  entries are preserved. `<overwrite>/.s2mm-layout` holds `v2`; root-keyed
  folders without a marker get the marker, a current marker makes migration a
  no-op, and collisions, existing non-empty targets or non-directory ancestors
  fail with a localized error without changing files (the GUI reports the
  migration failure and closes; dry-run launch/run commands read an unmigrated
  Overwrite read-only without migrating). No backup migration/restoration or
  automatic game-folder migration is added.
- Root-layout mods store files as `mods/<Name>/<root>/<rel>` with
  `ModEntry.root_layout` (`rootLayout` in JSON, default `false`). New archive,
  folder and loose-file installs use root layout; create-mod from Overwrite
  moves files into their root folders, sets root layout and preserves wrapper
  folders and file names; sync into a root-layout mod writes `<root>/<rel>`.
  Existing classifier-layout mods that are not reinstalled keep the classifier
  over their content root; reinstalling an existing mod from an archive converts
  it to root layout (`root_layout: true`, default layout, empty selection)
  while preserving recorded exclusions, forced files/dirs, DLL targets and
  fixed targets. Exclusions, forced files/dirs, fixed targets, plan mapping and
  keybind scanning work for both layouts. A root `meta.ini` and `.s2mm-*`
  entries are never deployed.
- Archive, folder and loose-file installs (zip/7z/rar, `.pak`/`.utoc`/`.ucas`/
  `.sig`, `.dll`/`.asi` and folders) use the same routing and rejection rules
  and auto-route deterministic structures without filename or `_P` guessing;
  `install_layout::classify` maps extracted files to the shared roots `~mods`,
  `Win64` and `GameRoot`, and new mods are stored root-keyed as
  `mods/<id>/<root>/<rel>` with `root_layout: true`, empty layout/options and
  `needs_setup: false`. Extraction normalizes `\` to `/`, ignores root
  `meta.ini` during routing (it is copied into the mod when present) and skips
  junk paths (`__MACOSX`, `.DS_Store`, `Thumbs.db`); `Stalker2` and structural
  names match case-insensitively. A loose `.pak` family input is staged as a
  flat archive, a loose `.dll`/`.asi` is rejected as `RootBinary`, and a folder
  input is staged as a wrapper folder. Accepted structures:
  - explicit `Stalker2/...` tree at archive root: every file routes through
    `roots::virtual_to_root_path` (`Stalker2/Content/Paks/~mods/...` to
    `~mods/...`, `Stalker2/Binaries/Win64/...` to `Win64/...`, other game-root
    files to `GameRoot/Stalker2/...`); a wrapper folder around `Stalker2` is
    rejected as `UnknownPackaging`;
  - single wrapper folder whose inner tree contains at least one pak-family
    file (`.pak`, `.utoc`, `.ucas`, `.sig`): the whole wrapper tree, including
    nested folders and companion files such as `exe` or readme, installs under
    `~mods/<wrapper>/<rel>`;
  - flat archive with at least one top-level pak-family file and only top-level
    pak-family, documentation (`DOC_EXTS`) or checksum (`.sha512`, `.sha256`,
    `.sha1`, `.md5`) files: each file installs under `~mods/<name>`.
  Everything else is rejected with a typed `ArchiveRejected` reason: root or
  top-level mod-folder DLL/ASI/config (`dll`, `asi`, `ini`, `json`, `toml`,
  `cfg`, `yaml`) is `RootBinary`; root or wrapper-root `Scripts/main.lua` is
  `RootScript`; any `fomod` path component is `Fomod`; mixed roots and
  structural root folders are `MixedRoots` (wrapper-around-`Stalker2` is
  `UnknownPackaging` instead); archives whose files are all ignored (for example
  only `meta.ini` or junk), docs-only, nested non-pak, invalid or escaping,
  duplicate-destination and other unknown packaging are `UnknownPackaging`. A
  truly empty archive fails earlier with the generic localized `{} contains no
  files` error before classification and does not take the typed rejection or
  download-failed path. Rejection is atomic: no mod entry, no leftover temporary
  or final folder, no files in the game folder and the archive is untouched; a
  rejected reinstall leaves the existing mod unchanged. `add_mods` reports
  rejected paths in `AddResult.rejected` as `{file, reason}` with a localized
  `tr!` reason instead of `added` or generic `errors`; download install keeps
  the row, sets `state = "failed"` and persists the localized error in
  `downloads.json`. The UI shows a rejection warning modal with locale keys
  `mods.install.rejectedTitle`, `mods.install.rejectedDescription`,
  `mods.install.rejectedNote` and `mods.install.rejectedClose`: an `alertdialog`
  at `max-w-md` that lists each rejected file path with its localized reason,
  has no close icon, ignores Escape and backdrop clicks and closes only from
  its footer button. The rejected list is replaced after every completed
  install so stale warnings do not persist.
- VFS write routing is MO2/USVFS-compatible: an existing Overwrite file is
  updated in place; an existing active mod-layer file is written in place to the
  winning mod source in the mod library (including mod configs), including
  replacement via temp+rename, rename-over or delete+recreate (recreating a
  whiteouted active mod-layer path updates the winning source in place and
  clears its whiteout); a base-game-only file is copied up to Overwrite so the
  original stays intact; new files, including logs, crash dumps and
  `vkd3d-proton.cache.write`, land in Overwrite; deleting a mod-layer file
  creates a whiteout under `<overwrite>/.s2mm-whiteout` keyed by the full
  game-relative path (hidden from the plan) that stays until recreated, and
  recreating a deleted base-only or new path creates a new Overwrite object and
  clears its whiteout. A delete-only whiteout
  keeps hiding the file while its source stays untouched. A failed read-write
  (`r+`) open preserves the whiteout, leaves the mod source untouched and
  creates no Overwrite parents.
  `S2MM_VFS_PASSTHROUGH` is removed; a stale legacy value has no effect. The
  merged layer is built with hard links to the winning mod source: if
  hard-linking fails, layer build fails with an explicit error instead of
  silently copying.
- Launch uses the S2MM-owned `umu-run` path with a
  saved launch profile: the game folder, an existing executable inside it, an
  existing Wine or Steam `compatdata` prefix (`drive_c` or `pfx/drive_c`) and a
  compatible Proton folder with an executable `proton` script. Runtime lookups
  use the effective Wine prefix root: `<prefix>/pfx` when the saved folder is a
  Steam compatdata root containing `pfx/drive_c`, otherwise `<prefix>`. Steam
  installations require a valid saved profile; a missing or
  invalid profile fails before staging with an actionable localized error (for
  example asking to set up a Proton profile or select a compatible Proton
  installation). Steam-client dispatch is removed (no `steam://`,
  `steam -applaunch`, `xdg-open` to Steam, `uses_steam` or `Target::Steam`) and
  every launch uses the mandatory VFS. Optional native Steam client
  automation around a launch never dispatches the game through Steam. For
  Steam, the launch environment sets
  `GAMEID=umu-1643320` and, when discoverable,
  `STEAM_COMPAT_CLIENT_INSTALL_PATH`; `SteamClientLaunch`, `SteamAppId` and
  `SteamGameId` are not injected. Set the profile up manually or explicitly
  import it from Lutris. Launch does not update Lutris configuration.
  The obsolete Launch method setting is removed. Stale legacy `launchMethod`
  values in `state.json` (`auto`, `proton`, `steam`, `direct`, `lutris`) are
  ignored and dropped on the next save; loading does not rewrite `state.json`.
  S2MM-owned Proton launches and tools launched from the UI require a working
  Linux `systemd --user` manager and the host `systemctl` and `systemd-run`
  commands.
- Platform-aware saves: S2MM uses the detected game `Platform`. Only
  `Platform::Steam` redirects the game's NULL save fallback
  (`Stalker2/Saved/NULL/SaveGames` under the prefix user's
  `AppData/Local`) to the canonical Steam folder
  (`Stalker2/Saved/STEAM/SaveGames`); GOG, Epic, Game Pass and Unknown keep
  their existing `Saved/NULL/SaveGames` path unchanged. Save-file listing and
  editing (`gvas::save_dir`) follows the same platform rule: Steam reads
  `Saved/STEAM/SaveGames`, non-Steam platforms read `Saved/NULL/SaveGames`.
  Before a real non-dry-run Steam game launch (GUI Run game and
  `s2mm vfs launch`, after launch eligibility, lock and run checks; not tools,
  not dry-run) S2MM ensures the canonical `Saved/STEAM/SaveGames` directory
  exists and performs a one-time safe adoption of regular files from a legacy
  `Saved/NULL/SaveGames` directory: original NULL files are first snapshotted
  under `<data>/save-backups/steam-null-<hash>/NULL/`, then missing files are
  copied atomically (temp `.s2mm-tmp-<uuid>` plus rename), identical files are
  skipped, and differing files keep the newer mtime in canonical while the
  older or conflicting copy is preserved under
  `<backup>/conflict/STEAM/<rel>` or `<backup>/conflict/NULL/<rel>` (a tie
  keeps canonical and preserves the NULL copy). An `.adopted` marker makes
  adoption idempotent; stale S2MM-owned `.s2mm-tmp-<uuid>` files and
  directories are cleaned. Symlinks and special files are not adopted or
  followed; foreign symlinks or non-directories at the canonical STEAM path
  are refused. Preparation failures abort the launch with a localized
  `Could not prepare Steam saves: ...` error without deleting data, and the
  original physical NULL directory is never written, deleted or replaced.
  The redirect mechanism is the intended basis for future per-profile saves;
  per-profile save paths are not implemented yet.
- Steam client automation (optional, Steam installs only, #172): S2MM can
  manage the native Steam client around a game launch so owned DLC stays
  available and the game does not update in the background. Settings
  `steamAutoStartOffline` and `steamStartMinimized` default to `false`; older
  `state.json` files load with these defaults. `StateView.steamClient` reports
  `notFound`, `stopped`, `runningOffline` or `runningOnline`. Only the native
  client roots `~/.steam/steam`, `~/.local/share/Steam` and `~/.steam/root`
  are checked (a root needs `steamapps/libraryfolders.vdf`, or `steam.sh` and
  `steamapps`); any path under `.var/app/com.valvesoftware.Steam` (Flatpak) is
  ignored, including canonicalized paths, so Flatpak-only Steam is treated as
  `notFound` and has no automation. A live client requires `~/.steam/steam.pid`
  with a live non-zombie PID and an open `steam.pipe` descriptor in
  `/proc/<pid>/fd`; otherwise an installed client is `stopped`. A live client
  is `runningOffline` when the active account in `config/loginusers.vdf` has
  `WantsOfflineMode` true and `runningOnline` when it is false or unreadable.
  Missing or malformed `loginusers.vdf` behaves as online. Both the Setup
  Steam panel and the Settings Steam section show the warning, the toggles
  `Start Steam in offline mode` (`steamAutoStartOffline`) and `Start Steam
  minimized` (`steamStartMinimized`), and the manual instructions to disable
  Steam self-updates (`Properties -> Updates -> Wait until I launch the
  game`, or globally `Settings -> Downloads -> Only update at game launch`).
  S2MM never changes Steam update settings or `appmanifest` files. When no
  native Steam is found, the panel shows a not-found warning, disables both
  toggles and still allows continuing or playing without add-ons. With
  `steamAutoStartOffline` enabled, a GUI game launch queries the current
  client state; `stopped` starts Steam offline, `runningOffline` and `notFound`
  leave Steam unchanged, and `runningOnline` opens a dialog offering Cancel,
  `Continue in normal mode` (`continueOnline`, no Steam changes) or
  `Restart in offline mode` (`restartOffline`). Choosing `restartOffline`
  shows a warning listing active or queued Steam downloads only when such
  downloads exist (from `logs/content_log.txt`, `steamapps/downloading` and
  appmanifest flags; user-paused items are excluded); confirming proceeds and
  cancelling aborts the launch. The downloads warning appears only on that
  branch, when at least one active or queued download exists, and never on
  `continueOnline` or when Steam was stopped. Starting or restarting Steam
  offline uses the native `steam.sh` script (with `-silent` when
  `steamStartMinimized` is enabled) and never `-offline`, `-offlinemode` or
  `steam://`; before starting, S2MM writes `WantsOfflineMode=true` for the
  active account only in `config/loginusers.vdf` (atomic write, adding the
  key when missing, original file backed up once to
  `<data>/steam-backups/loginusers.vdf` and an existing backup preserved)
  while Steam is stopped, then waits up to 60 seconds for the expected running
  mode. `Restart in offline mode` first stops Steam with `steam.sh -shutdown`
  and waits for it to stop. After the game exits (or on launch/transition
  rollback), a managed launch shuts down the running Steam client if needed,
  restores the original `WantsOfflineMode`, restarts Steam only when it was
  running before the launch (online or offline as originally, with `-silent`
  when the setting is enabled) and otherwise leaves Steam stopped. Post-game
  restore is attempted only after the game process is confirmed stopped and
  the VFS run finishes under the staging operation lock; when that stop or
  cleanup cannot be confirmed (for example a process wait, operation lock or
  VFS cleanup error) or the watched VFS run is already cleared, Steam is left
  as it is (not restored), the run is kept for recovery where still present,
  and, where an error is reported, the localized message says Steam was not
  restored without hiding the original error. Any failure before or during
  launch rolls back the Steam preference and client state and reports a
  localized error; rollback or restore failures are reported without hiding
  the original error. The CLI `s2mm vfs launch` uses the same
  settings with automatic choice: `stopped` starts Steam offline,
  `runningOffline` is unchanged, and `runningOnline` fails with a clear error
  instead of silently changing Steam; tools and `s2mm vfs run` never automate
  Steam. `s2mm launch --dry-run` and `s2mm vfs launch --dry-run` perform no
  Steam checks, start/stop actions or `loginusers.vdf` writes. Steam
  automation does not change launch mode: VFS remains mandatory, the game
  folder stays clean and original game files are never modified, and no DRM
  bypass, Steam emulator, DLL replacement or automatic game update is added.
- `s2mm launch --dry-run` prints the Run command's arguments, working directory
  and environment overrides without staging; every installation includes VFS
  variables. For Steam the printed overrides include `S2MM_VFS_REDIRECTS`;
  non-Steam game, tool and `s2mm vfs run` specs remove `S2MM_VFS_REDIRECTS`
  and list it in `removed_env`. Dry-run performs no filesystem writes,
  including no save folder preparation, and no Steam client checks, starts,
  stops or `loginusers.vdf` edits. `s2mm vfs launch` uses the same VFS
  spec (`--dry-run` prints it).
  `s2mm vfs run [--dry-run] -- <program> [args...]` starts a
  native command against the current farm and Overwrite with `LD_PRELOAD` set
  to the host 64-bit shim and `S2MM_VFS_ROOT`, `S2MM_VFS_UPPER`,
  `S2MM_VFS_LAYER`, `S2MM_VFS_UPPER_ROOTS` and `S2MM_VFS_ALIAS` in the
  environment; it removes any inherited `S2MM_VFS_REDIRECTS` (listed in
  `removed_env`); stdio stays
  visible, the command's exit status is propagated, and the VFS staging
  lock/session is cleaned up on success and error. On an interactive terminal,
  Ctrl-Z/SIGTSTP stops the child, restores the terminal foreground group to
  the invoking job, and stops S2MM under normal job control; `fg` or SIGCONT
  re-hands the terminal to the child and resumes it. Background runs never
  take the terminal foreground group. It needs no launch profile
  or umu, and `--dry-run` prints argv, cwd and env JSON without staging.
  `s2mm vfs farm` builds or rebuilds the merged layer, `s2mm vfs session`
  inspects the active session state, and `s2mm vfs finish` clears the session
  file and per-run work directory headlessly. Before finishing, `s2mm vfs
  finish` recovers a pending run or stale staging lock and still refuses while
  a live child process group is running.
- The legacy CLI commands `s2mm apply`, `s2mm verify` and `s2mm staging` were
  removed; they exit non-zero with an explicit "VFS is the only launch mode"
  error pointing to `s2mm launch --dry-run` or `s2mm vfs finish`. The help
  output lists the VFS commands (`vfs farm|launch|run|session|finish`) and
  omits the removed `apply`, `verify` and `staging` commands.
- Settings -> MangoHud (follows Launch, or Settings -> Steam when that section
  is shown) has a block (toggle, presets,
  grouped metrics with localized descriptions, appearance, optional FPS limit,
  extra lines) stored in `Settings.mangohud`; enabling causes game launches
  to write `<data>/mangohud.conf`, set `MANGOHUD=1` and
  `MANGOHUD_CONFIGFILE=<data>/mangohud.conf` and drop `MANGOHUD_CONFIG` from
  the inherited env; system `~/.config/MangoHud` is never read or modified;
  disabled launches add no MangoHud env and write no file; dry-run prints the
  env without writing the file; host detection shows a non-blocking hint;
  external tools and `s2mm vfs run` are unaffected.
- Settings -> Steam follows Launch and is visible only when the configured
  game platform is Steam, and the Setup Steam panel only for a selected Steam
  install. It contains the Steam warning, the `steamAutoStartOffline` and
  `steamStartMinimized` toggles and the manual auto-update instructions; see
  Steam client automation above for client states, missing-Steam handling and
  launch rules.
- The top bar has a launch-target selector and a separate Run button; an owned
  run replaces them with Stop. The selector trigger shows the selected target's
  icon and label (`No targets` / `Нет целей` when every target is hidden). Its
  menu order is `Configure launch…`, a separator, the selected target, then the
  remaining visible targets in stored order. Selecting a target only changes
  the selected launch target; selection is local UI state and falls back to the
  first visible target when the selected one is hidden or removed. The game
  target comes first unless hidden; tools keep their stored order. Run launches
  the selected target: Run game and Run tool both use the VFS regardless of
  platform and run the VFS lifecycle
  (recover -> launch -> watch -> finish). No VFS run writes files into the
  game folder. Each owned launch has its own systemd scope.
  Stop terminates that scope after confirmation, even after S2MM restarts.
  Stop does not save in-game edits. If S2MM cannot determine whether the scope
  is still running, it leaves run state intact for later `s2mm vfs finish`
  recovery.
- Launch targets are configured in the Launch settings dialog (Russian UI
  «Настройка запуска»), opened from `Configure launch…` in the selector menu.
  The dialog has no close X button; its footer has Cancel and one primary
  button that is OK/ОК when the draft is clean and Apply/Применить when it is
  dirty. OK closes, Apply validates and saves the draft atomically without
  closing and returns the button to OK, and Cancel discards unsaved changes.
  The program list keeps the game first and non-removable, followed by tools
  with add, remove (confirmed) and reorder controls. The fields edit Name,
  Program file, Working directory, Arguments and Hide in the interface for the
  selected entry. For the game, Name is the optional profile title shown in
  the selector (falling back to the localized game name), Program file must
  be an existing `.exe` inside the game folder, Working directory is optional
  (relative paths resolve against the game folder and must exist; empty uses
  the executable's folder), and Arguments are stored in `Settings.launchArgs`
  and applied on game launch. Game launch uses the configured working folder.
  Tools store id, name (defaults to the file stem), path, arguments, optional
  working directory and hidden flag in `Db.tools`; all tool paths and
  directories are validated before the single save commits, and a validation or
  save failure leaves stored state unchanged and shows a localized error inline
  in the dialog; only when no matching launch profile exists does it also show a
  hint and an Open profile settings action, which confirms before discarding
  unsaved draft changes. Hide in the
  interface hides a target only from the selector and launch menu; the target
  stays editable in the dialog. There is no External tools page or sidebar
  item; the Tools sidebar group holds Mod settings, Key bindings and Game
  tweaks. Creating `.desktop` shortcuts (Stage 2), force-loading libraries,
  overriding the Steam AppID and creating files in a mod instead of Overwrite
  (#114) are not part of this dialog.
- Launch target icons come from configured executables. The backend
  `launch_icons` command snapshots only configured game and tool targets from
  core state, extracts a 64x64 PNG icon from Windows PE `.exe` resources with
  `icoextract_rs`, and returns data URLs keyed by `game` or tool id. Icons are
  cached as `<data>/cache/icons/<key>.png`, keyed by absolute executable path,
  file length and mtime; a valid cached PNG is reused until metadata changes,
  and at most 128 cached PNG files are kept (oldest pruned). Missing files,
  non-PE executables, unsupported extensions (`.sh`, `.bat`, `.cmd`) and failed
  extraction produce no icon entry without an error. The selector, menu and
  dialog program list show the extracted icon when present and a four-square
  fallback otherwise; icons reload after launch targets are saved.
- Only one active run (game or tool) per S2MM data directory. Stalker 2 started
  outside S2MM has no S2MM Stop button; close it from its own window. Run state
  and the VFS session are recovered after the process exits. Steam launches are
  owned by S2MM like other launches and do have Stop.
- After a successful finish, the VFS session file and per-run work directory
  are cleared; no legacy tracking state is kept and the next Run starts fresh.
- Overwrite (`<data>/overwrite`) is the highest-priority pseudo-mod
  (`__overwrite__`) and participates in every Run. Physical storage is
  root-keyed (`~mods/`, `Win64/`, `GameRoot/`) with the `.s2mm-layout` marker;
  the Overwrite page and plan show logical game-relative paths, while mod
  config and keybinding labels stay relative to the content root and
  root-prefixed for root-layout mods. Writes reach Overwrite (or
  the winning mod source for active mod files) while the game runs and stay
  there after finish. The real game folder is never modified by S2MM;
  manual/baseline game files are preserved, never deleted by S2MM.
- The `overwrite` CLI uses logical game-relative paths (`s2mm overwrite list`,
  `s2mm overwrite import <game-relative path...>`, `s2mm overwrite sync
  <mod-id> [--path <game-relative path>]`, `s2mm overwrite create-mod <name>`,
  `s2mm overwrite clear`). Import moves a game-folder file into matching root
  storage; sync moves Overwrite files into the target mod (`<root>/<rel>` for a
  root-layout mod, classifier layout for an old logical-layout mod); create-mod
  creates a root-layout mod and clears Overwrite; clear removes data and
  whiteouts while preserving the layout marker.
- UE4SS is a VFS target for Lua mods, but must be installed manually.
- After changing exclusions or DLL target names the change takes effect on the
  next Run.
- The `nxm://` handler preference is persistent. A build without the Nexus
  feature unregisters the OS association but keeps the setting; a Nexus build
  re-registers it on startup and refreshes the AppImage path in the desktop file.
- Download history is stored in `downloads.json`. If the file does not exist,
  the first start rebuilds history from archives already in `downloads/` and
  marks entries installed when their archive name or Nexus file id matches a
  library mod.
- External tools are managed in the Launch settings dialog and stored in
  `Db.tools` (`state.json`); their stored order is the tool order in the launch
  target selector. They launch through the VFS with the saved launch profile on
  Steam and GOG/Lutris: `.exe`, `.bat` and `.cmd` use the profile's
  Proton/umu runtime, and `.sh` runs natively on Linux. Program and working
  directory paths may be absolute or relative to the game folder;
  virtual-only paths resolve through the active plan and
  Overwrite root mapping, and whiteout checks use the full game-relative path.
  Absolute program and working-directory paths physically inside the S2MM mod
  library map to their winning active VFS plan target; disabled, excluded,
  unmapped or whiteouted library paths return a localized error and never
  launch the physical library file.
  A virtual working directory inside the game folder without a physical
  counterpart falls back to the nearest existing physical ancestor; a host path
  outside the game folder and mod library is used as-is when it exists, and a
  missing one is an error. Arguments are parsed into argv without a shell.
  Tool runs use the full VFS lifecycle, their writes land in Overwrite root
  storage or the winning mod source, and the real game folder stays unchanged.
  `.sh` tools preload both shim classes (`s2mm-vfs.so` and `s2mm-vfs32.so`);
  `s2mm vfs run` preloads only the 64-bit host shim.
- Unclassified files in an installed mod can still be force-installed through
  `ModEntry.forced_files` (logical path -> target). An empty value means
  “derive the target”: from the closest selected ancestor folder, otherwise
  `Stalker2/<logical>`.
- Unclassified folders can be selected independently through
  `ModEntry.forced_dirs` (logical folder -> game-relative target). A selected
  folder is created even when no file inside it is selected; selecting a folder
  never selects its children.
- Folder and file targets must be relative and may not contain `..`, absolute
  paths or drive prefixes. Loose `.cfg`/`.ini` files may still require a `.pak`
  to load.
- Archive extraction normalizes Windows `\` entry names into real nested
  folders on Linux; some Nexus ZIPs store FOMOD and pak paths that way.
- Existing FOMOD mods keep their saved groups and selection (editable from Mod
  Details); new archive installs reject FOMOD archives and never create option
  groups, so automatic `mod-needs-setup` prompts do not run for them. Mods with
  a download archive can be reinstalled from it via `reinstall_from_download`
  (English UI: “Reinstall from download”, Russian UI: «Переустановить из
  загрузки»).
- Root DLLs provided by multiple mods are reported as `dllConflicts` in
  `StateView`; the mod lower in load order wins.
- Update checks only report a version when it is actually newer than the
  installed one; stale/reversed Nexus `file_updates` chains are ignored, and
  persisted updates that are not newer are cleared on startup.
- Launching with DLL conflicts asks for confirmation.
- Unmanaged scanning lists physical files under the game's `~mods` folder (not
  `Binaries`) read-only for explicit manual import; it is read-only and never
  writes to the game folder.
- Local development rebuilds use the Fedora RPM (`scripts/rebuild-restart-rpm.sh`);
  AppImage is release-only.
- Public release packages (RPM, deb, AppImage) may lag the source tree; rebuild to
  test new code.
- Mods with FOMOD/variant groups use `effective_selection`; excluded files are
  filtered in `layout::resolve`, while `resolve_selected` keeps them for the
  file list.
