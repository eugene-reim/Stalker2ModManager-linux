# S2MM behavior and data reference

Product behavior, data locations and design rationale. `AGENTS.md` points here;
this file is a reference, not a rules surface. Rules and gates live in
`AGENTS.md`.

## Data locations (Linux)

S2MM data directory:

```text
~/.local/share/de.s2mm.stalker2modmanager/
  state.json              # mods, profiles, settings
  deployment.json         # deployed files, backups, fingerprint
  downloads.json          # persistent download history
  downloads/              # downloaded archives
  vfs/s2mm-vfs.so         # extracted LD_PRELOAD shim
  lutris-overrides.json   # DLL overrides added by S2MM (removed by TASK-1)
  mods/<id>/files/        # extracted mod library
  vanilla-sicherung/      # vanilla/restore backups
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
- Fallback order in `src/i18n.ts`: selected language → English → key.
- Code identifiers, file names, folder names and comments are English.

## Long-term direction

MO2 parity on Linux: staging stays outside the game, an overlay resolves
priorities, Overwrite captures runtime/tool writes, and generated output is
attributed by paths/receipts, never by mod-name heuristics.

## Design rationale (context, not authorization)

These facts explain why the overlay is built the way it is. They are context,
not standing decisions: the user may revisit any of them at any time (see
Record ≠ authorization in `AGENTS.md`).

- FUSE/kernel overlayfs was rejected: replacing `Binaries/Win64` breaks the
  GOG DLC ownership check (the menu shows the DLC as not purchased). The
  per-process `LD_PRELOAD` shim is the chosen approach.
- Per-mod lowerdir stacks do not fit the `mount(2)` one-page limit — hence
  the single merged farm layer built from the already-resolved plan.

## Current behavior notes

- Run uses a per-process `LD_PRELOAD` VFS (MO2 model): every path below the
  game folder resolves as Overwrite > merged mod layer > real game folder.
  Nothing is mounted over the game and no mod files are copied into it. The
  shim is `src-tauri/src/overlay/vfs.c`, built by `build.rs`, embedded in the
  binary and written to `<data>/vfs/s2mm-vfs.so` on demand.
- VFS writes are copied up into Overwrite; deletions become whiteouts under
  `<overwrite>/.s2mm-whiteout` (hidden from the plan); `*.log` and `*.dmp`
  bypass the overlay and stay in the real game folder. Changed mod configs stay
  in Overwrite (no write-back into the mod library).
- Overlay runs start GE-Proton with `proton run` from the Lutris runner, not
  through `umu-run`/pressure-vessel, so the shim is inherited by Wine. Any old
  S2MM `system.prefix_command` wrapper is removed and plain Lutris launches
  stay vanilla. `s2mm overlay launch` uses the VFS. `s2mm overlay run` currently
  passes no mounts and no environment, so it applies nothing; treat it as
  broken until the backlog item lands.
- The top bar has one Run/Stop button. Run game and Run tool both perform the
  full staging lifecycle (recover -> apply -> launch -> watch -> finish).
  Stop terminates the S2MM-owned process tree after confirmation.
- Only one run (game or tool) per app instance. An external game is detected
  but not owned: Run is disabled and there is no Stop.
- After a successful finish, `deployment.json` and the in-memory deployment are
  cleared; `pending` becomes true and the next Run deploys again. Do not mark a
  finished run as applied.
- Overwrite (`<data>/overwrite`) is the highest-priority pseudo-mod
  (`__overwrite__`) and is applied on every Run. Runtime changes to mod configs
  (`.ini/.cfg/.json/.yaml/.yml/.xml`) and to Overwrite-owned files are copied
  into Overwrite on finish; logs are never captured and stay in the game
  folder. Manual/baseline files are preserved, never deleted by S2MM.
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
- External tools are stored in `Db.tools` (`state.json`). They launch with the
  game's Lutris Wine prefix on Linux; the Windows direct-launch branch is
  removed by TASK-23. `.exe`, `.bat` and `.cmd` are supported; `.sh` runs
  natively on Linux. Steam Proton tool launching is not implemented yet.
  Arguments are parsed into argv without a shell.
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
- Public AppImage/deb builds may lag the source tree; rebuild to test new code.
- Mods with FOMOD/variant groups use `effective_selection`; excluded files are
  filtered in `layout::resolve`, while `resolve_selected` keeps them for the
  file list.
