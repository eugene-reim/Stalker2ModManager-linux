# Changelog

All notable changes to the Linux build of S2MM.

## [Unreleased]

### Added

- Unified launch target selector and Launch settings dialog: choose the game or
  an external tool from the top bar next to a separate Run button, edit game
  title, executable, working folder, arguments and hidden state, and add, edit,
  remove or reorder tools in one dialog. Executable icons are extracted and
  cached with a four-square fallback. The separate External tools page and
  sidebar item are removed.
- MangoHud overlay toggle and configurable overlay settings (presets, grouped
  metrics, appearance, optional FPS limit and extra lines) with its own
  `<data>/mangohud.conf` config file, without touching the system MangoHud
  config.
- MO2-style virtual filesystem for overlay runs (Settings → Launch, Linux).
  A small `LD_PRELOAD` shim intercepts the game's libc file calls and resolves
  paths below the game folder as Overwrite > merged mod layer > real folder.
  Nothing is mounted over the game and no mod files are copied into it, so GOG
  keeps seeing the real volume and DLC ownership while paks, UE4SS DLLs,
  native mods and runtime-created files all work.
- External tools run through the VFS with the saved launch profile and the full
  staged run lifecycle, including Steam installs. `.sh` files run natively and
  `.exe`, `.bat`, `.cmd` use the profile's Proton runtime; tool writes stay in
  Overwrite or the winning mod source and the game folder is never modified.
- External tools whose program or working directory is inside the S2MM mod
  library resolve to the winning active VFS plan target. Disabled, excluded,
  unmapped or whiteouted library paths fail with a localized error and never
  launch the physical library file; host paths outside the game folder and
  library stay physical.
- `s2mm vfs run [--dry-run] -- <program> [args...]` runs a native command with
  the VFS environment against the current farm and Overwrite. stdio stays
  visible, the exit status propagates, staging is cleaned up on success and
  error, and `--dry-run` prints argv, cwd and env without staging; no launch
  profile or umu is required.
- Writes are copied up into Overwrite, deletions become whiteouts, and logs or
  crash dumps (`*.log`, `*.dmp`) pass through to the real folder. Reads merge
  the mod layer, Overwrite and the untouched game files.
- Overlay runs start GE-Proton directly with `proton run` from the Lutris
  runtime, without the pressure-vessel container, so the shim is inherited by
  every Wine process. `s2mm overlay launch` uses the same path; `overlay farm`,
  `overlay session` and `overlay finish` remain for headless checks.
- Right-click context menu on mod rows, MO2-style: open, enable/disable,
  install options, files/exclusions, configs, load-order moves, per-mod update
  check and Nexus update, reinstall from archive or download, open mod folder
  or Nexus page, edit and remove. Entries that cannot apply are omitted, so
  builds without Nexus show no Nexus entries, and the menu is compact.
  Right-click only targets the mod; the details panel opens on left click or
  via “Open”. Arrow keys, `Shift+F10` and a hover “⋯” button open the same
  menu.
- Multi-selection menus collapse to enable/disable/remove for the whole
  selection.
- `check_updates` accepts an optional mod id, so the update check can target a
  single mod instead of the whole library.

### Fixed

- Dropdowns across selects, the profile and run menus, and mod row action and
  right-click menus now share one behavior: clicking the trigger again or
  clicking outside closes the menu, Escape restores focus, the menu flips and
  scrolls within the viewport, keyboard navigation and typeahead skip disabled
  entries, and triggers expose expanded and controls state. The mod row `⋯`
  actions button and right-click menu keep their existing actions and labels.
- `s2mm vfs run` handles Ctrl-Z/SIGTSTP: stopping the child restores terminal
  foreground to the invoking job, stops S2MM under normal job control, and
  `fg`/SIGCONT re-hands the terminal to the child and resumes it.
- VFS replacement writes update active mod-layer files in place: temp+rename,
  rename-over and delete+recreate of a winning mod-layer file update the mod
  source and clear its whiteout instead of leaving a new Overwrite shadow; new
  and backup files still go to Overwrite and the real game folder stays
  untouched.
- Overlay runs keep GOG DLC ownership: the real executable directory is never
  mounted over or replaced, so the game stays on `C:`, the main menu reports
  “DLC КУПЛЕНО” and DLC saves load with mods active. The executable directory
  is part of the same VFS, but unchanged files are served from the real path.
- The old overlayfs mode is gone from the Run path. Leftover
  `system.prefix_command` wrappers are removed from the Lutris config, so
  launching the game from Lutris stays vanilla.
- A second S2MM instance no longer panics when forwarding its arguments to the
  running instance fails; it exits quietly instead.
- Stopping a running game now warns that a forced stop may make the game ask
  whether to load mods on the next start.
- The Lutris wrapper now restores the caller's working directory. The AppImage
  runtime changes it to its own mount directory, so the game started from
  `/tmp/.mount_*` and reported that its DLCs were not installed. This also
  affected passthrough launches while the wrapper was configured.
- Direct launches strip the AppImage runtime environment (`PYTHONHOME`,
  `PATH`, `LD_LIBRARY_PATH`, module paths) before starting `umu-run`, so the
  app no longer hits `ModuleNotFoundError: No module named 'encodings'`.
- Overlay mode no longer leaks the AppImage runtime environment
  (`PYTHONHOME`, `PYTHONPATH`, `LD_LIBRARY_PATH`, `PATH`, `GTK_*`, …) into the
  game launch. `umu-run`/Proton previously aborted before the game started
  with `ModuleNotFoundError: No module named 'encodings'`. The Lutris wrapper
  snapshots the caller environment and the helper restores it before exec.

### Changed

- New dark design system applied across the app: semantic color, spacing and
  typography tokens drive the canvas, panels, controls, menus and modals, with
  Inter for UI text and JetBrains Mono for paths, keycaps and code values. Both
  families are bundled offline (Latin and Cyrillic), replacing the previous UI
  and display fonts; legacy palette tokens and classes are removed.
- The obsolete Launch method setting is removed (#131). The Settings -> Launch
  row, `LaunchMethod` type/enum, `Settings.launch_method` field, dev preview
  mock value and launch method labels are gone; stale `launchMethod` values in
  `state.json` (`auto`, `proton`, `steam`, `direct`, `lutris`) load safely, are
  ignored and are dropped on the next save.
- Overwrite and root-layout mods now store files under shared root folders
  (`~mods`, `Win64`, `GameRoot`) while plan targets and Overwrite CLI paths
  keep displaying game-relative paths (#115); mod config and keybinding labels
  stay relative to `files/` and are root-prefixed for root-layout mods.
  Overwrite files live at
  `<data>/overwrite/<root>/<rel>` with a `.s2mm-layout` (`v2`) marker;
  whiteouts stay under `<data>/overwrite/.s2mm-whiteout/<game-relative path>`.
  Existing Overwrite data is migrated once at startup and on non-dry CLI
  commands under the operation lock; collisions refuse with a localized error
  and no files changed. Create-mod from Overwrite produces a root-layout mod
  (`mods/<id>/files/<root>/<rel>`), sync writes root paths for such mods, and
  old logical-layout mods keep working. Both 64-bit and 32-bit VFS shims map
  the upper layer through `S2MM_VFS_UPPER_ROOTS`; the real game folder is never
  written.
- VFS is the only launch mode for Steam, GOG and Lutris game and tool
  launches (#105). The VFS mode setting is removed; stale `vfsStaging` and
  `useHardlinks` fields load safely and are dropped on the next save. The
  legacy deploy, Apply, backup and mode-C path and the `s2mm apply`,
  `s2mm verify` and `s2mm staging` commands are removed; removed commands fail
  with an explicit VFS-only error, `s2mm vfs finish` recovers pending runs and
  stale staging locks while refusing a live child process group, and no
  automatic game-folder migration is performed. Physical files under `~mods`
  are only reported read-only as unmanaged for explicit manual import.
- The VFS shim now builds and embeds a 32-bit companion (`s2mm-vfs32.so`) for
  32-bit Wine processes. Proton launches preload both shim paths, while native
  `s2mm vfs run` commands preload only the host 64-bit shim.
- VFS rename (#81): the headless commands are `s2mm vfs farm|launch|run|session|finish`
  (the previous command names and the old `run` subcommand are removed;
  `s2mm vfs run [--dry-run] -- <program> [args...]` now runs native commands
  through the VFS), runtime state lives under `<data>/vfs/` (`layers`, `work`,
  `session.json`), the shim is `src-tauri/src/vfs/shim.c`, and old names are
  not migrated. The VFS mode setting introduced there was removed by #105.
- Overlay sessions no longer write runtime config changes back into the mod
  library: with the VFS they already live in Overwrite and stay there, as in
  MO2. The legacy write-back only runs for old overlayfs sessions.
- `s2mm overlay finish` now only cleans the session and work directory for VFS
  runs; it no longer copies Overwrite files into mods.
- Menus and dropdowns size themselves to their content instead of fixed
  widths: the mod context menu, the profile switcher, the Run menu and every
  form select.
- One `Menu` component now powers the context menu, the profile switcher, the
  Run menu and all selects; one `Select` component replaces every native
  `<select>` (language, platform, launch method, Lutris game, MCM file,
  Overwrite sync target, DLL injection name, mod config file), so dropdowns
  follow the app palette instead of the GTK theme.
- The Run menu lists external tools by name only.
- UI controls now come in two standardized sizes (`sm` and `md`) backed by
  shared primitives for headings, panels, buttons, tabs, inputs, selects,
  menus and overlays, keeping screens consistent.

## [0.3.1] — 2026-11-29

### Changed

- Runtime changes to mod-owned configs (`.ini`, `.cfg`, `.json`, `.yaml`,
  `.yml`, `.xml`, `.txt`) are now written back into the owning mod's library,
  like MO2, instead of staying in Overwrite. This includes UE4SS framework
  configs such as `UE4SS-settings.ini`, `VTableLayout.ini` and `mods.txt`.
  Updating or reinstalling the mod resets them.
- New files and changes to vanilla game files still go to Overwrite. Logs
  stay in the game folder.
- Overwrite no longer accumulates mod configs, so it remains reserved for
  generated output and unowned files.

## [0.3.0] — 2026-11-29

### Added

- Transactional staging (mode C): baseline and manifest, crash recovery,
  and a single Run entry point for the game and external tools.
- One process per instance: Run becomes Stop while an S2MM-owned game or tool
  runs; Stop terminates the process tree and then finishes the staging run.
  External games are detected but not owned: Run is disabled and Stop is not
  offered.
- Overwrite is applied on every Run as the highest-priority layer. Runtime
  changes to mod configs (for example `S2AE.cfg` or `SOTZ.ini`) are collected
  in Overwrite and survive the next Run. Versioned UE4SS framework configs
  (`UE4SS-settings.ini`, `VTableLayout.ini`, `mods.txt`) are excluded so a
  UE4SS update keeps its new defaults.
- ASI support: ASI is a first-class target type, sidecar `.ini`/`.json`/`.cfg`
  files deploy next to the plugin, and Ultimate ASI Loader is detected by its
  content signature rather than by proxy DLL name. A missing loader shows a
  warning with a download link; there is no auto-install.
- Empty directories left by a finished run are removed from manifest parents
  and the `~mods`, `Stalker2/Mods` and `ue4ss/Mods` roots; the roots and
  non-empty folders are preserved.
- Key-based i18n is complete: 679 explicit keys in English, German and
  Russian, no legacy German strings; `t()`/`tp()` are key-typed and the
  checker rejects unknown keys.
- PR CI now runs checks only. Deb/AppImage packages are built by the release
  workflow, which also validates the CHANGELOG section before packaging.

### Changed

- Live Map and UE4SS management were removed. UE4SS remains a deployment
  target for Lua mods but must be installed manually.
- The top bar has one Run/Stop button; the separate Apply action was removed
  from the UI (CLI `apply --yes` remains).
- Documentation now distinguishes pak/NewContent wrappers under `~mods` from
  Zone Kit game-feature mods under `Stalker2/Mods`.

### Fixed

- Repeated Apply no longer fails while a staging run is active; it recovers
  the previous run first.
- Startup recovery no longer reports a failure when the game is running but
  there is no pending run.
- Recovery ignores logs, crash dumps and saves during Overwrite capture.
- After a finished run, `deployment.json` is cleared so `pending` is accurate
  and stale backup paths are not reused.

### Known issues

- Mode C still physically deploys files; the FUSE union is the next
  architecture step (0.4.0).
- Manual or baseline files in the game folder are preserved, not deleted.
- Steam/Lutris Stop depends on process detection; pressing Stop before the
  shipping executable appears may leave the game starting after the run
  finishes.
- OTA updates are not implemented yet.

## [0.2.0] — 2026-11-29

### Added

- Archive-preserving deployment: pak files keep their original names and
  subfolders; the old flat numbered `_P` layout remains available in Settings.
- MO2-style file overlay: one winner per target path, plus a "fully overwritten"
  marker for mods whose every file is covered.
- First-class **Overwrite** layer with UI and headless commands:
  list, import, sync into an existing mod, create a mod from Overwrite, clear.
- Headless CLI mode for fast checks without building an AppImage:
  `state`, `plan`, `apply` (dry-run by default), `verify`, `doctor`,
  `overwrite`, `mod`.
- Key-based i18n infrastructure: explicit JSON keys, `tp()` plural helper and
  an `i18n:check` validator. The Overwrite page and common actions are migrated;
  the remaining screens keep the legacy fallback during the transition.
- Local git history and release tags; Linux-only fork.

### Fixed

- Magazines Rechambered: its config pak keeps the exact name
  `zzzzzzzzzzzzzz_MagazinesRechambered_P.pak`, so the mod's own startup check
  can find it. The native layer still requires a Steam build; on GOG the mod
  remains partially functional.
- S2MM 1.2 and MCM: the mod list warns when both are enabled and offers a
  one-click MCM disable. S2MM is deployed as `~mods/S2MM/` with all 12 files.
- Improving Stashes Loot: generated paks from the Configurator can be captured
  through Overwrite and synced into the base mod, avoiding a duplicate mod entry
  and a second pak folder.

### Known issues

- The in-game S2MM menu cannot list mods that write directly into MCM's memory
  (for example Zone Essentials); this is a limitation of S2MM, not the manager.
- Magazines Rechambered is built for the Steam version. Its native layer does
  not start on the GOG executable.

## [0.1.2] — 2026-10-27

- Previous upstream release baseline.
