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
  vfs/s2mm-vfs.so         # extracted LD_PRELOAD shim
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
- Fallback order in `src/i18n.ts`: selected language → English. A missing key
  cannot reach the UI: `MessageKey` is the `en.json` key union and
  `npm run i18n:check` enforces en/ru parity, so there is no bare-key tier.
- Code identifiers, file names, folder names and comments are English.

## Long-term direction

Steam-first and Fedora-first are the planned direction (decisions 17 and 18).
Current main and unmerged work must not be confused; see issues #57, #69 and #88.

MO2 parity on Linux: staging stays outside the game, an overlay resolves
priorities, Overwrite captures runtime/tool writes, and generated output is
attributed by paths/receipts, never by mod-name heuristics.

## Design rationale

The durable reasoning for the VFS and the launch path is in the decision
records: `decision-7` (VFS) is the entry point in `docs/decisions/`.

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
- `Auto` opens Steam installations through Steam. Other installations launch
  through `umu-run` with an S2MM profile containing the game executable, an
  existing Wine prefix and a compatible Proton installation. Set it up manually
  or explicitly import it from Lutris. Launch and Apply do not update Lutris
  configuration. Existing local legacy launch settings are migrated manually.
  S2MM-owned Proton and tool launches require a working Linux `systemd --user`
  manager and the host `systemctl` and `systemd-run` commands.
- `s2mm launch --dry-run` prints the Run command's arguments, working directory
  and environment overrides without staging. `s2mm overlay launch` explicitly
  uses the VFS. `s2mm overlay run` still passes no mounts or VFS environment.
- The top bar has one Run/Stop button. Run game and Run tool both perform the
  full staging lifecycle (recover -> apply -> launch -> watch -> finish).
  Each owned launch has its own systemd scope. Stop terminates that scope after
  confirmation, even after S2MM restarts. Stop does not save in-game edits.
  If S2MM cannot determine whether the scope is still running, it leaves
  staging intact for later recovery.
- Only one staged run (game or tool) per S2MM data directory. Steam launches
  and other external games have no S2MM Stop button. Close them from Steam or
  from the game window; staging is recovered after the game exits.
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
  game's Lutris Wine prefix. `.exe`, `.bat` and `.cmd` are supported; `.sh` runs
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
