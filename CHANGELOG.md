# Changelog

All notable changes to the Linux build of S2MM.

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
