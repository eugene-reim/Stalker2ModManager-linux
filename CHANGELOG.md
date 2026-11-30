# Changelog

All notable changes to the Linux build of S2MM.

## [Unreleased]

### Added

- Headless overlay commands for the P3 preview: `s2mm overlay farm` builds a
  hardlink layer from the resolved plan and `s2mm overlay run -- <cmd>` runs a
  command with the game folder overlaid in a private user+mount namespace
  (Overwrite is the writable upper layer). The real game folder is untouched.
- Experimental overlay mode (Settings → Launch, Linux): Run builds a
  per-process overlay and starts the game **directly** through the Lutris
  Wine/Proton runtime (`umu-run`) inside the namespace, without
  `system.prefix_command`. The prefix, runner, environment and DLL overrides
  are read from the Lutris game config. Falls back to the Lutris wrapper, and
  then to normal deployment, when parts are unavailable.
- Overlay sessions: `s2mm overlay session` shows the active run and
  `s2mm overlay finish` writes changed mod-owned configs back into the mod
  library, removes them from Overwrite, prunes empty copy-up folders and
  clears the work directory. Files that were already in Overwrite before the
  run stay there and keep winning over the mod.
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

- Overlay runs keep the executables' directory out of the overlay. Mounting
  union files over `Stalker2/Binaries/Win64` made GOG report missing DLC (and
  broke the game drive). The overlay now covers only the mod directories
  (`Content/Paks`, `Mods`, `ue4ss`, custom folders); DLL/ASI/config files that
  live directly in `Win64` are deployed with a backup and restored on exit.
  Direct launches also keep the game on drive `C:` by passing the host mount
  point as `STEAM_COMPAT_LIBRARY_PATHS`.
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

- Menus and dropdowns size themselves to their content instead of fixed
  widths: the mod context menu, the profile switcher, the Run menu and every
  form select.
- One `Menu` component now powers the context menu, the profile switcher, the
  Run menu and all selects; one `Select` component replaces every native
  `<select>` (language, platform, launch method, Lutris game, MCM file,
  Overwrite sync target, DLL injection name, mod config file), so dropdowns
  follow the app palette instead of the GTK theme.
- The Run menu lists external tools by name only.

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
