# S2MM — roadmap

Updated: 2026-12-02. This file is the only source of priorities.
`docs/STATE.md` describes "where we are now"; this file says "where to go and in
which order".

Rule: do not take the next item until the previous one is verified in the real
game and committed. Core before interface: architecture and launching first,
then UI.

## Decisions made 2026-11-30

1. **Lutris — import only, no fallback.** The game profile (root, prefix,
   runner, exe, env, DLL overrides) is imported once and lives in
   `state.json`. After that S2MM neither reads nor writes the Lutris config.
   Reason: launching through Lutris requires keeping `system.dll overrides` in
   YAML, otherwise mods with DLLs do not work — extra code and extra risk. Our
   own launch puts `WINEDLLOVERRIDES` into the environment, so YAML is not
   needed.
2. **Localization: English (primary) + Russian.** German is removed; other
   languages are optional later. UI keys stay everywhere.
3. **Unrecognized files in archives** — behave like MO2 (data root + install the
   whole tree, never silently discard anything). Read the MO2 sources before
   designing; do not guess.
4. **The game folder is cleaned only with classification and quarantine**,
   never with automatic deletion.
5. **Overwrite** stays `<data>/overwrite`, outside the game root.

## 0.4.0 — our own launch

### 0.4.0-a Localization: drop German — DONE (PR #39, PR #40)

- `tr!(de, en, ru)` → `tr!(en, ru)`; 281 sites in `src-tauri/src`.
- `src/locales/de.json` deleted (695 keys), language list → "Automatic /
  English / Русский" ("Automatic" is «Автоматически» in the Russian UI),
  `npm run i18n:check` for two locales.
- Language policy in `AGENTS.md`; fallback `selected → en → key`.
- PR #40 follow-up: a stored `language: "de"` is normalized to `en` on load,
  so the language selector does not stay empty.
- Criterion: build and `npm run i18n:check` green; UI in Russian and English
  without empty strings and with working language switching.

### 0.4.0-b Game profile and our own launcher

Decisions 2026-11-30 (discussed with the user):

- **Import by button only**, no auto-import on the first Run. Reason: control
  and several Stalker 2 entries in the Lutris library — the import shows the
  list of found entries and the user picks the right one.
- **Old keys in YAML are removed silently** according to
  `lutris-overrides.json` (config backup, only our keys). There are no real
  users, so backward compatibility is not needed.
- **Steam installs are left alone**: `steam://rungameid` as is, overlay is not
  available for them, with an explanation. A native Steam path is 0.6.0.
- **A mode is called Proton only if the launch really goes through Proton**
  (an executable `<runner>/proton` exists). A plain Wine runner is imported, but
  the mode is not offered and Run refuses before any cleanup.
- **Windows is out of scope**: `LaunchMethod` = `Auto | Steam | Proton`;
  `Lutris` and `Direct` are removed, migration `lutris → proton`,
  `direct → proton`.
- **`Auto` on Linux is fixed**: today `platform == Steam || !cfg!(windows)` is
  always true and a GOG profile tries to open Steam. Correct behavior: Steam
  platform → URL, otherwise a Proton profile, otherwise a clear error.

Scope:

- `GameProfile` in `Settings.game_profile` (done in PR #41), import by button
  only, with entry selection.
- A single `launch_spec`: `<runner>/proton run <exe>`, `WINEDLLOVERRIDES` from
  the plan plus the imported overrides; overlay adds `LD_PRELOAD` and
  `S2MM_VFS_*`.
- Remove `sync_lutris_overrides`, `manage_lutris_overrides`, the YAML write from
  the apply path and the calls made when the setting is turned off.
- "Profile not configured" state: Run inactive, an explanation and a jump to
  settings; a profile row with runner, prefix and exe.
- Criterion: real game — "DLC КУПЛЕНО", a save, UE4SS, a mod with a DLL; the
  Lutris config mtime does not change; without a profile Run does not start and
  explains why; after a runner change "Re-import" repairs the launch;
  `--dry-run` prints the exact command and env.

Split: PR1 — model and import (done), PR2 — launcher, migration, cleanup, UI,
PR3 — polish.

Late review findings for PR #41 (arrived after the merge, part of PR2):

- Resolve `winehq-*` through `WINE_PATHS` (`/opt/...`), not silently from PATH.
- Read `wine.custom_wine_path` for the `custom` runner.
- `ge-proton` is umu-managed: reject it with an explicit message instead of
  substituting PATH Wine.
- Do not treat Proton installed only in Steam `compatibilitytools.d` as
  "not installed".

## 0.5.0 — installation correctness

### 0.5.1 Unrecognized files like MO2

- Research first: `installer_manual.cpp`, `installationmanager.cpp`, the
  Stalker 2 game plugin in the MO2 sources.
- Data-root selection dialog; install the whole tree; `forced_files` remains a
  manual tool, not the only way out.
- Criterion: an archive with an unfamiliar structure installs predictably; no
  file disappears silently; behavior cross-checked against MO2.

### 0.5.2 Game folder inventory and quarantine

- Classification: file from the mod library (size + hash), vanilla file (GOG
  manifest), generated by the runtime, unknown.
- `s2mm doctor --inventory`; move into a dated quarantine only after
  confirmation.
- Criterion: a report on a real installation; no deletion without consent.

## 0.6.0 — staging parity

- Tools through the VFS: fix or remove `s2mm overlay run` (today it applies
  neither mounts nor env); ISL/xEdit must see the farm.
- Overwrite: partial transfer of selected files/folders into a mod (today only
  "everything at once"); UX modeled on MO2.
- Steam path: appid + Proton from the library.
- VFS: a 32-bit shim stub, whiteout cleanup in the UI, a path/readdir cache.
- UI details: remove auto-sorting and "Add folder" from the mods page; a custom
  Stop modal instead of the system `confirm`.

## OTA updates (AppImage) — later, after the launcher line

- AppImage OTA is realistic via `tauri-plugin-updater` +
  `@tauri-apps/plugin-process`: minisign `.AppImage.sig`, the updater
  verifies and replaces the file at `APPIMAGE`; a Gear Lever desktop entry
  keeps working.
- `.deb`: no OTA (`dpkg -i` needs root; an APT repository is a separate
  project) — show "update available" plus a link to the release.
- Needs: `bundle.createUpdaterArtifacts` in a release-only
  `tauri.release.conf.json`; minisign pubkey in `tauri.conf.json`; private
  key in GitHub Secrets (`TAURI_SIGNING_PRIVATE_KEY[_PASSWORD]`), kept
  offline — losing it breaks updates for installed copies; CI builds
  `.AppImage` + `.AppImage.sig` + `latest.json` with only the
  `linux-x86_64-appimage` entry (no deb entry, or deb clients try to
  install the AppImage).
- UI: startup check + "Check for updates" button; banner/progress/install/
  relaunch; blocked while an overlay session/run is active; dev guard
  `S2MM_DISABLE_UPDATER=1` in `scripts/rebuild-restart-appimage.sh`.
- Estimate: ~2–3 PRs + one live test release (install old, update to new,
  verify Gear Lever relaunch).

## 1.0.0 — MO2 parity

- Root union, tool folders, saves.
- Test runs and bisect.
- Changed-mod detection (`tree.json`), Merge/Replace/Backup.
- Full Data/Conflicts UI with origin and alternatives.

## Defects by readiness (outside versions, take as they block)

1. `s2mm overlay run` passes `mounts: []` and `env: []` — it does not apply
   mods.
2. `overlay_ready` does not hand the runtime on; the launch re-reads the Lutris
   config after purge, and `direct_spec` errors can surface after cleanup.
3. The AppImage dies with `SIGBUS` after ~56 minutes; cores exist, check
   `coredumpctl list` / `coredumpctl info` for the S2MM process.
4. `rebuild-restart-appimage.sh` does not start the app when no instance is
   running, and it does not update the copy in `release/`.
5. The `UE4SS` mod page shows a build-version warning — check whether that is
   ours.
6. `scripts/ui-regression.mjs` does not start without Chrome/Chromium; it needs
   either a found browser or a headless dependency in the project.
7. ISL Configurator output in the root of `~mods` is still offered as a regular
   unmanaged mod: the `generated_from`/`fixed_targets` heuristic is not replaced
   yet (archive P0.3). Target: Overwrite + explicit target path.

## Work order

1. 0.4.0-b PR2: launcher, migration, YAML cleanup, UI and runner labels.
2. 0.4.0-b PR3: polish.
3. Defects as they get in the way.
4. 0.5.x, then 0.6.0.

---

# Archive

The sections below are the history of decisions from 2026-11-29…30. Not a guide
to action.

## P0 — stabilize the current state

### P0.1 Git baseline — DONE

- `git init`, `.gitignore`, first commit, tag `baseline-2026-11-29`.
- Criterion: `git status` clean; `target`/`node_modules` not in the index.

### P0.2 Move these documents into the repo — DONE

- Documents moved into the repo + a link from `AGENTS.md`.
- Criterion: documents in Git, available after a context reset.
- Historical remark (2026-12-02): later only `README.md` and `05-BACKLOG.md`
  stayed in Git, the other documents are local; the folder was then collapsed
  to `docs/README.md` and `docs/BACKLOG.md` at the docs root. This clarifies
  rather than cancels the entry: at the time of P0.2 the documents really were
  moved.

### P0.3 Remove the ISL heuristic from the UI

Now: an unmanaged pak in the root of `~mods` is shown as "add mod".
Needed:

- a separate banner "Generated file found";
- an **Attach/Sync** action with an explicit target path;
- do not create a regular mod from such a file.

Criterion: an ISL pak in the root is not offered as a regular mod; it can be
attached to the base pak without a second entry.

Status (2026-12-02): still open; tracked in the current defects section as item 7.

## P1 — headless CLI and a fast loop

### P1.1 Move core out of Tauri

- `Core`, `plan`, `deploy`, `overwrite` without `AppHandle`.
- Tauri commands are thin wrappers.
- Criterion: `cargo check` and unit tests without the Tauri runtime.

### P1.2 `s2mm-cli` — MVP DONE

Commands:

- `state`, `plan`, `apply --dry-run`, `apply --yes`, `verify`, `doctor`.
- Criterion: plan/deploy can be checked in seconds without the AppImage.
- Wrapper: `scripts/s2mm-cli.sh`.

### P1.3 Fixtures

- `fixtures/game-mini`, `fixtures/mods`.
- Tests: preserve/flat, conflicts, obsolete, overwrite, generated.
- Criterion: `cargo test` covers the new scenarios.

## P2 — transactional staging (mode C) — DONE (historical path)

### P2.1 Baseline + manifest

- Game snapshot before deploy.
- `verify` (missing/extra/changed).
- Lock and crash recovery.
- Criterion: after `kill -9` the game is restored.

### P2.2 Launch

- `Launch` = deploy → start Steam/Lutris → wait → diff → cleanup.
- Criterion: outside a run the game directory is clean; Overwrite holds the
  changes.

### P2.3 Overwrite

- First-class layer; priority max+1.
- UI: Create mod, Sync to mod, Clear, Open.
- Criterion: a file from Overwrite can be turned into a mod; conflicts are
  counted.

### P2.4 Tool run + receipts

- Launch tools through the manager.
- Snapshot/diff; output → Overwrite.
- Receipt: tool/profile/order/exe.
- `capture_mod`/`target_path` (explicit).
- Criterion: ISL output can be routed once to the target pak; no name
  heuristics.

## P3 — overlay: per-process LD_PRELOAD VFS — DONE

Spike 2026-11-29: FUSE rejected. The kernel overlayfs produced a false "DLC not
purchased" (replacing `Binaries/Win64` breaks the ownership check). Outcome
2026-11-30: an `LD_PRELOAD` shim, without `mount(2)` and without a user
namespace.

### P3.1 Farm + VFS — DONE

- `s2mm overlay farm` builds one merged hardlink layer from the already
  resolved plan. One directory instead of per-mod layers: the plan already
  contains only the winners, and per-mod lowerdirs do not fit the `mount(2)`
  one-page limit.
- `s2mm overlay launch` starts GE-Proton through `proton run` from the Lutris
  runner (not `umu-run`, otherwise pressure-vessel loses `LD_PRELOAD`) with
  `LD_PRELOAD=<data>/vfs/s2mm-vfs.so`.
- The shim resolves paths below the game root as Overwrite > merged > real
  folder. Writes are copied into Overwrite, deletes become whiteouts in
  `overwrite/.s2mm-whiteout`, `*.log`/`*.dmp` are written to the real folder.
- Wine sees `C:` through `<prefix>/dosdevices/c:` and
  `<prefix>/pfx/dosdevices/c:`; both aliases go into `S2MM_VFS_ALIAS`.
- Verified in the real game on 2026-11-30: the menu shows "DLC КУПЛЕНО", the
  DLC save loads, UE4SS/S2AE/native DLLs and `~mods` are active; only logs
  changed in the real folder. Tests: union reads, copy-up, whiteout,
  passthrough, chmod.

### P3.2 Launch and Stop — DONE (GUI)

- The Run button performs the whole staging lifecycle: recover → apply →
  launch → watch → finish. Verified 2026-11-30 on a built AppImage.
- Stop is confirmed by a dialog and terminates the process tree; then the
  session is cleared, `work` is empty, `deployment.json` is empty, and the
  button is Run again.
- Stop is a kill: unflushed config edits by the game do not reach Overwrite.
  The dialog warns about that.
- The old `system.prefix_command` wrapper is removed on launch; a plain Lutris
  launch stays vanilla.
- For UI tests: run S2MM under Wayland with `GDK_BACKEND=x11`, otherwise the
  window is invisible to X11 tools; raise a fullscreen game through
  `_NET_ACTIVE_WINDOW`, because KWin ignores `XRaiseWindow`.

### P4 — full MO2 identity (moved to 1.0.0)

- Root union, tool folders, saves.
- Test runs, bisect.
- Session records.
- Modified mod detection (`tree.json`), Merge/Replace/Backup UI.
- Full Data/Conflicts UI with origin/alternatives.

### P5 — polish (moved to 0.6.0/1.0.0)

- VFS performance.
- Crash recovery.
- Logs/diagnostics.
- User documentation.
- Release AppImages only at milestones.

## Resolved questions

1. FUSE in Rust or a C++ helper? — Rejected: an `LD_PRELOAD` shim in C.
2. Launch through Steam `%command%` vs manager watch? — Manager watch already
   works; the Steam path is separate in 0.6.0.
3. Lutris: wrapper or pre/post scripts? — Rejected: our own launch by profile.
4. Store `tree.json` with hashes? — Yes, optionally; hash only when size/mtime
   changes (1.0.0).
5. Where to write Overwrite? — `<data>/overwrite`, outside the game root.
   Decided.

## Update 2026-11-29 — CI/branches DONE

- CI and release are Linux only (deb + AppImage).
- `main` is protected, work goes through a PR + squash + branch deletion.
- Commit authorship fixed.

## Update 2026-11-29 — P6 DONE, P2 merged

- P6 i18n: 724 explicit keys, 0 legacy, 0 unused; `t()`/`tp()` key-typed.
- P2 mode C landed in three PRs: manifest/snapshot/diff/recovery, persistent run
  state + crash recovery, apply/launch integration.
- Remaining at that moment: a real run apply → launch → exit →
  Overwrite/restore; tool-run capture; Steam detach.

## Update 2026-11-29 — scope cut: no Live Map / UE4SS management

Removed from the direction:

- Live Map page, map server, joric proxy, bundled Lua mod, map cache.
- UE4SS install/update, enable/disable, signature checks and log viewer.

Kept:

- UE4SS as a deployment target for Lua mods (`ue4ss/Mods`, `enabled.txt`),
  classification/auto-sorting of UE4SS mods, keybind parsing, vanilla cleanup.
  (Auto-sorting is planned to be removed from the UI in 0.6.0.)
- MCM and external tools.

## Update 2026-11-30 — our own strings and our own launcher

- PR #37: hint about the VFS instead of user namespaces.
- PR #38: `proton` is checked before the deploy cleanup; a single source of
  truth for launch conditions.
- Next on the roadmap — 0.4.0-b PR2.
