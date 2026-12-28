# S2MM behavior and data reference

Product behavior and data locations. Durable rationale lives in
`docs/decisions/`. `AGENTS.md` points here; this file is a reference, not a
rules surface. Rules and gates live in `AGENTS.md`.

## Data locations (Linux)

S2MM data directory:

```text
~/.local/share/de.s2mm.stalker2modmanager/
  state.json              # mods, profiles, settings
  downloads.json          # persistent download history
  downloads/              # downloaded archives
  vfs/s2mm-vfs.so         # extracted 64-bit LD_PRELOAD shim
  vfs/s2mm-vfs32.so       # extracted 32-bit LD_PRELOAD shim
  vfs/layers/merged/      # hard-linked merged mod layer
  vfs/work/<run>/         # per-run work directory
  vfs/session.json        # active VFS session
  overwrite/.s2mm-layout  # Overwrite layout marker (`v2`)
  overwrite/~mods/<rel>   # Overwrite files for Stalker2/Content/Paks/~mods
  overwrite/Win64/<rel>   # Overwrite files for Stalker2/Binaries/Win64
  overwrite/GameRoot/<rel> # Overwrite files for all other game-relative paths
  overwrite/.s2mm-whiteout/<game-rel> # delete markers keyed by full game-relative path
  mods/<id>/files/        # extracted mod library
  mods/<id>/files/<root>/<rel> # root-layout mod (`rootLayout: true`)
  mangohud.conf           # generated MangoHud overlay config (when enabled)
```

Overwrite physical storage is root-keyed (`~mods`, `Win64`, `GameRoot`); plan
targets, Overwrite listings and `overwrite` CLI paths remain full
game-relative paths. Two mod-file UI labels (mod config file lists and
keybinding file labels) are relative to the mod's `files/` directory and
therefore root-prefixed for root-layout mods (for example
`Win64/UE4SS-settings.ini`); the physical path remains the request value. Old
logical-layout mods (`rootLayout: false`, the default) keep their existing
`files/` layout.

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
- Display typography uses `Barlow Condensed` for Latin and `Roboto Condensed`
  (Cyrillic subset) for Cyrillic headings; body text uses system UI fonts.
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
records: `decision-7` (VFS) is the entry point in `docs/decisions/`.

## Current behavior notes

- Profiles hold separate mod sets over one global game installation. The only
  built-in profile is the editable Default profile; there is no Vanilla profile,
  no vanilla restore flow and no `vanilla-sicherung` backup folder. Existing
  state with an old `vanilla` profile id or `firstRunDone` field loads without
  migration, and stale fields are dropped on the next save.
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
  not shown in first-run.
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
- Shared root mapping: `~mods` -> `Stalker2/Content/Paks/~mods`, `Win64` ->
  `Stalker2/Binaries/Win64`, and `GameRoot` -> game root (empty virtual prefix
  and fallback for all other game-relative paths). Matching is case-insensitive
  on prefixes while preserving relative casing; absolute paths, `..`, drive
  colons, reserved `.s2mm-*` components and unknown root folders are rejected.
  Overwrite stores files as `<overwrite>/<root>/<rel>`: `~mods/<rel>`,
  `Win64/<rel>` and `GameRoot/<game-relative path>`. Physical root folders and
  `.s2mm-*` metadata are hidden from Overwrite listings, plan and CLI listings;
  plan targets and `overwrite` CLI paths remain game-relative. Mod config and
  keybinding file labels are relative to the mod's `files/` directory and
  root-prefixed for root-layout mods; the physical relative path stays the
  request value.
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
- Root-layout mods store files as `mods/<id>/files/<root>/<rel>` with
  `ModEntry.root_layout` (`rootLayout` in JSON, default `false`). Create-mod
  from Overwrite moves files into their root folders, sets root layout and
  preserves wrapper folders and file names; sync into a root-layout mod writes
  `<root>/<rel>`. Existing logical-layout mods keep the classifier and their
  current `files/` layout; exclusions, forced files/dirs, fixed targets, plan
  mapping and keybind scanning work for both.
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
- Launch uses the S2MM-owned `umu-run` path using a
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
  every launch uses the mandatory VFS. For Steam, the launch environment sets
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
- `s2mm launch --dry-run` prints the Run command's arguments, working directory
  and environment overrides without staging; every installation includes VFS
  variables. `s2mm vfs launch` uses the same VFS spec (`--dry-run` prints it).
  `s2mm vfs run [--dry-run] -- <program> [args...]` starts a
  native command against the current farm and Overwrite with `LD_PRELOAD` set
  to the host 64-bit shim and `S2MM_VFS_ROOT`, `S2MM_VFS_UPPER`,
  `S2MM_VFS_LAYER`, `S2MM_VFS_UPPER_ROOTS` and `S2MM_VFS_ALIAS` in the
  environment; stdio stays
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
- Settings -> MangoHud (just after Launch) has a block (toggle, presets,
  grouped metrics with localized descriptions, appearance, optional FPS limit,
  extra lines) stored in `Settings.mangohud`; enabling causes game launches
  to write `<data>/mangohud.conf`, set `MANGOHUD=1` and
  `MANGOHUD_CONFIGFILE=<data>/mangohud.conf` and drop `MANGOHUD_CONFIG` from
  the inherited env; system `~/.config/MangoHud` is never read or modified;
  disabled launches add no MangoHud env and write no file; dry-run prints the
  env without writing the file; host detection shows a non-blocking hint;
  external tools and `s2mm vfs run` are unaffected.
- The top bar has one Run/Stop button. Run game and Run tool both use the VFS
  regardless of platform and run the VFS lifecycle
  (recover -> launch -> watch -> finish). No VFS run writes files into the
  game folder. Each owned launch has its own systemd scope.
  Stop terminates that scope after confirmation, even after S2MM restarts.
  Stop does not save in-game edits. If S2MM cannot determine whether the scope
  is still running, it leaves run state intact for later `s2mm vfs finish`
  recovery.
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
  config and keybinding labels stay relative to `files/` and root-prefixed for
  root-layout mods. Writes reach Overwrite (or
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
- External tools are stored in `Db.tools` (`state.json`). They launch through
  the VFS with the saved launch profile on Steam and GOG/Lutris: `.exe`, `.bat`
  and `.cmd` use the profile's Proton/umu runtime, and `.sh` runs natively on
  Linux. Program and working directory paths may be absolute or relative to
  the game folder; virtual-only paths resolve through the active plan and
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
- Unclassified files can be force-installed through `ModEntry.forced_files`
  (logical path -> target). An empty value means “derive the target”: from the
  closest selected ancestor folder, otherwise `Stalker2/<logical>`.
- Unclassified folders can be selected independently through
  `ModEntry.forced_dirs` (logical folder -> game-relative target). A selected
  folder is created even when no file inside it is selected; selecting a folder
  never selects its children.
- Folder and file targets must be relative and may not contain `..`, absolute
  paths or drive prefixes. Loose `.cfg`/`.ini` files may still require a `.pak`
  to load.
- Archive extraction normalizes Windows `\` entry names into real nested
  folders on Linux; some Nexus ZIPs store FOMOD and pak paths that way.
- When a freshly installed or reinstalled mod has FOMOD/option groups, the
  options dialog opens automatically (`mod-needs-setup` event). Mods with a
  download archive can be reinstalled from it via `reinstall_from_download`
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
