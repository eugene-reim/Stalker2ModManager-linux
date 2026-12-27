# S2MM behavior and data reference

Product behavior and data locations. Durable rationale lives in
`docs/decisions/`. `AGENTS.md` points here; this file is a reference, not a
rules surface. Rules and gates live in `AGENTS.md`.

## Data locations (Linux)

S2MM data directory:

```text
~/.local/share/de.s2mm.stalker2modmanager/
  state.json              # mods, profiles, settings
  deployment.json         # deployed files, backups, fingerprint
  downloads.json          # persistent download history
  downloads/              # downloaded archives
  vfs/s2mm-vfs.so         # extracted 64-bit LD_PRELOAD shim
  vfs/s2mm-vfs32.so       # extracted 32-bit LD_PRELOAD shim
  vfs/layers/merged/      # hard-linked merged mod layer
  vfs/work/<run>/         # per-run work directory
  vfs/session.json        # active VFS session
  mods/<id>/files/        # extracted mod library
  mangohud.conf           # generated MangoHud overlay config (when enabled)
```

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
- Run game uses a per-process `LD_PRELOAD` VFS for Steam installations always
  and for other installations when VFS mode (`vfsStaging`) is enabled.
  Every path below the game
  folder resolves as Overwrite > merged mod layer > real game folder. Nothing is
  mounted over the game and no mod files are copied into the game folder on VFS
  runs. The shim is `src-tauri/src/vfs/shim.c`, built by `build.rs` for 64-bit
  and 32-bit (`s2mm-vfs.so` and `s2mm-vfs32.so`), embedded in the binary and
  written to `<data>/vfs/` on demand. `LD_PRELOAD` lists both shim paths so
  each Wine process loads the matching ELF class; the loader may print a
  harmless wrong-ELF-class warning for the other shim, and suppressing that log
  remains issue #70. Layers,
  work directories and the session file live under `<data>/vfs/`; the backend
  modules are `src-tauri/src/vfs/{mod,shim,exec,session}.rs` and
  `src-tauri/src/staging/farm.rs`. Aliases cover
  Wine and Steam compatdata prefixes (`dosdevices/c:` and `z:`); drive symlinks
  created later (for example Proton's `pfx/dosdevices/s:`) are resolved at call
  time. `open`/`openat`, stdio entry points (`fopen`, `fopen64`, `freopen`,
  `creat`) and the directory, stat, unlink, rename and link calls are hooked.
- VFS write routing is MO2/USVFS-compatible: an existing Overwrite file is
  updated in place; an existing active mod-layer file is written in place to the
  winning mod source in the mod library (including mod configs), including
  replacement via temp+rename, rename-over or delete+recreate (recreating a
  whiteouted active mod-layer path updates the winning source in place and
  clears its whiteout); a base-game-only file is copied up to Overwrite so the
  original stays intact; new files, including logs, crash dumps and
  `vkd3d-proton.cache.write`, land in Overwrite; deleting a mod-layer file
  creates a whiteout under `<overwrite>/.s2mm-whiteout` (hidden from the plan)
  that stays until recreated, and recreating a deleted base-only or new path
  creates a new Overwrite object and clears its whiteout. A delete-only whiteout
  keeps hiding the file while its source stays untouched. A failed read-write
  (`r+`) open preserves the whiteout, leaves the mod source untouched and
  creates no Overwrite parents.
  `S2MM_VFS_PASSTHROUGH` is removed; a stale legacy value has no effect. The
  merged layer is built with hard links to the winning mod source: if
  hard-linking fails, layer build fails with an explicit error instead of
  silently copying.
- `Auto` and `Proton` both launch through the S2MM-owned `umu-run` path using a
  saved launch profile: the game folder, an existing executable inside it, an
  existing Wine or Steam `compatdata` prefix (`drive_c` or `pfx/drive_c`) and a
  compatible Proton folder with an executable `proton` script. Runtime lookups
  use the effective Wine prefix root: `<prefix>/pfx` when the saved folder is a
  Steam compatdata root containing `pfx/drive_c`, otherwise `<prefix>`. Steam
  installations require a valid saved profile for both methods; a missing or
  invalid profile fails before staging with an actionable localized error (for
  example asking to set up a Proton profile or select a compatible Proton
  installation). Steam-client dispatch is removed (no `steam://`,
  `steam -applaunch`, `xdg-open` to Steam, `uses_steam` or `Target::Steam`) and
  Steam installs use mandatory VFS. For Steam, the launch environment sets
  `GAMEID=umu-1643320` and, when discoverable,
  `STEAM_COMPAT_CLIENT_INSTALL_PATH`; `SteamClientLaunch`, `SteamAppId` and
  `SteamGameId` are not injected. Set the profile up manually or explicitly
  import it from Lutris. Launch and Apply do not update Lutris configuration.
  Stored legacy launch methods migrate safely in memory: `steam` reads as
  `auto`, and `direct`/`lutris` read as `proton` (loading does not rewrite
  `state.json`). S2MM-owned Proton launches and tools launched from the UI
  require a working Linux `systemd --user` manager and the host `systemctl`
  and `systemd-run` commands.
- `s2mm launch --dry-run` prints the Run command's arguments, working directory
  and environment overrides without staging; Steam installs still include VFS
  variables. `s2mm vfs launch` explicitly uses the VFS (`--dry-run` prints its
  launch spec). `s2mm vfs run [--dry-run] -- <program> [args...]` starts a
  native command against the current farm and Overwrite with `LD_PRELOAD` set
  to the host 64-bit shim and `S2MM_VFS_ROOT`, `S2MM_VFS_UPPER`,
  `S2MM_VFS_LAYER` and `S2MM_VFS_ALIAS` in the environment; stdio stays
  visible, the command's exit status is propagated, and the VFS staging
  lock/session is cleaned up on success and error. On an interactive terminal,
  Ctrl-Z/SIGTSTP stops the child, restores the terminal foreground group to
  the invoking job, and stops S2MM under normal job control; `fg` or SIGCONT
  re-hands the terminal to the child and resumes it. Background runs never
  take the terminal foreground group. It needs no launch profile
  or umu, and `--dry-run` prints argv, cwd and env JSON without staging.
  `s2mm vfs farm` builds or rebuilds the merged layer, `s2mm vfs session`
  inspects the active session state, and `s2mm vfs finish` clears the session
  file and per-run work directory headlessly.
- Settings -> MangoHud (just after Launch) has a block (toggle, presets,
  grouped metrics with localized descriptions, appearance, optional FPS limit,
  extra lines) stored in `Settings.mangohud`; enabling causes game launches
  to write `<data>/mangohud.conf`, set `MANGOHUD=1` and
  `MANGOHUD_CONFIGFILE=<data>/mangohud.conf` and drop `MANGOHUD_CONFIG` from
  the inherited env; system `~/.config/MangoHud` is never read or modified;
  disabled launches add no MangoHud env and write no file; dry-run prints the
  env without writing the file; host detection shows a non-blocking hint;
  external tools and `s2mm vfs run` are unaffected.
- The top bar has one Run/Stop button. Run tool always uses the VFS
  regardless of the VFS mode setting and runs the VFS lifecycle
  (recover -> launch -> watch -> finish). Run game uses that VFS lifecycle in
  VFS mode and runs the non-VFS lifecycle
  (recover -> apply -> launch -> watch -> finish) when VFS mode is off. No
  VFS run applies files into the game folder. Each owned launch has its own
  systemd scope.
  Stop terminates that scope after confirmation, even after S2MM restarts.
  Stop does not save in-game edits. If S2MM cannot determine whether the scope
  is still running, it leaves staging intact for later recovery.
- Only one staged run (game or tool) per S2MM data directory. Stalker 2 started
  outside S2MM has no S2MM Stop button; close it from its own window. Staging is
  recovered after the game exits. Steam launches are owned by S2MM like other
  launches and do have Stop.
- After a successful finish, `deployment.json` and the in-memory deployment are
  cleared; `pending` becomes true and the next Run deploys again. Do not mark a
  finished run as applied.
- Overwrite (`<data>/overwrite`) is the highest-priority pseudo-mod
  (`__overwrite__`) and is applied on every Run. In VFS runs, writes reach
  Overwrite (or the winning mod source for active mod files) while the game runs
  and stay there after finish. In non-VFS staged runs (GOG/Lutris with VFS
  mode off), S2MM deploys into the game folder with backups
  and on finish restores the original files, writes changed deployed mod configs
  (`.ini/.cfg/.json/.yaml/.yml/.xml/.txt`) back to the mod library when owned,
  captures other changed or new non-ignored game-root files into Overwrite, and
  leaves ignored runtime files (saves, logs, crash dumps, temp/cache files) in
  the game folder. Manual/baseline files are preserved, never deleted by S2MM.
- UE4SS is a deployment target for Lua mods, but must be installed manually.
- After changing exclusions or DLL target names the user must click Apply
  (Russian UI: «Применить»). Previously deployed files are removed on the next
  apply.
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
  Overwrite. Absolute program and working-directory paths physically inside
  the S2MM mod library map to their winning active VFS plan target; disabled,
  excluded, unmapped or whiteouted library paths return a localized error and
  never launch the physical library file.
  A virtual working directory inside the game folder without a physical
  counterpart falls back to the nearest existing physical ancestor; a host path
  outside the game folder and mod library is used as-is when it exists, and a
  missing one is an error. Arguments are parsed into argv without a shell.
  Tool runs use the full VFS lifecycle, their writes land in Overwrite or the
  winning mod source, and the real game folder stays unchanged. `.sh` tools
  preload both shim classes (`s2mm-vfs.so` and `s2mm-vfs32.so`); `s2mm vfs run`
  preloads only the 64-bit host shim.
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
- `Deployment.dirs` tracks folders created by S2MM so they can be removed when
  deselected or purged. Only empty folders are removed, and folders that
  existed before S2MM are never tracked.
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
- Applying with DLL conflicts asks for confirmation, including TopBar
  auto-apply when launching the game.
- `deploy::unmanaged()` scans only the game's `~mods` folder, not `Binaries`.
- Local development rebuilds use the Fedora RPM (`scripts/rebuild-restart-rpm.sh`);
  AppImage is release-only.
- Public release packages (RPM, deb, AppImage) may lag the source tree; rebuild to
  test new code.
- Mods with FOMOD/variant groups use `effective_selection`; excluded files are
  filtered in `layout::resolve`, while `resolve_selected` keeps them for the
  file list.
