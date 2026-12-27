<div align="center">

<img src="docs/media/nexus/06-s2mm-header-fresh-1300x372.png" width="1300" alt="S2MM — Stalker 2 Mod Manager, showing the application in a three-dimensional view">

# S2MM — Stalker 2 Mod Manager

Linux · English & Russian · RPM, AppImage & source

[Repository](https://github.com/eugene-reim/Stalker2ModManager-linux) · [Releases](https://github.com/eugene-reim/Stalker2ModManager-linux/releases) · [Report an issue](https://github.com/eugene-reim/Stalker2ModManager-linux/issues) · [MIT License](LICENSE)

</div>

> **Linux fork.** This is a separate Linux build maintained at
> `eugene-reim/Stalker2ModManager-linux`. It is not a pull-request branch for
> the upstream Windows project, and upstream compatibility is not a goal.

## A personal project. Please read this first.

**This app is completely vibe-coded.** I built it with AI assistance as a hobby project for my own S.T.A.L.K.E.R. 2: Heart of Chornobyl setup. It has been working well for my purposes so far. That is my experience, not a promise that it will work just as well with every mod collection or on every system.

I do not know how regularly I will keep working on it. Updates, fixes and replies may be sporadic, and development may stop altogether. There is no support schedule or commitment to keeping up with future game patches.

The source is available under the MIT License. Use it, change it, fork it, improve it, or leave it alone.

## What it does

### Mod installation

Drop ZIP, 7z or RAR archives, loose `.pak` / `.utoc` / `.ucas` files, DLL/ASI plugins or folders into the app. S2MM recognises classic pak mods, Zone Kit mods, UE4SS Lua mods and binary plugins, and maps them to the appropriate destinations in the game folder.

Mods with FOMOD installers or multiple variants get an options dialog. You can revisit those choices later without downloading the archive again.

Right-click a mod (or use the hover “⋯” button, `Shift+F10`) for a context menu with the actions that otherwise live in the details panel: enable/disable, install options, files and exclusions, configs, load-order moves, per-mod update check, reinstall, folder/Nexus links, edit and remove. Entries that cannot apply are left out, so the menu stays short and the public build has no Nexus entries at all. Right-click does not open the details panel; left click or “Open” does. Selecting several mods collapses the menu to enable/disable/remove for the whole selection.

![Mod list, load order and details panel](docs/media/01-mods.png)

<details>
<summary>Installation formats and destinations</summary>

| Mod type                               | Virtual destination inside the game folder                                                                 |
| -------------------------------------- | ---------------------------------------------------------------------------------------------------------- |
| Classic pak mods                       | `Stalker2/Content/Paks/~mods`, keeping the archive's folders and file names (a bare pak stays at the root) |
| Pak/NewContent/OverrideContent wrapper | `Stalker2/Content/Paks/~mods/<Mod>/Windows/...`, keeping the full folder structure                         |
| Zone Kit game feature                  | `<game>/Stalker2/Mods/<Name>/...`, plus optional `~mods/<Name>_P.pak` and `Binaries/Win64/<Name>.addon64`  |
| UE4SS Lua mods                         | The installation's UE4SS `Mods` directory                                                                  |
| DLL plugins and UE4SS framework files  | The installation's `Binaries/Win64` directory                                                              |
| ASI plugins                            | `Binaries/Win64`; they require an ASI loader such as `dsound.dll` or `version.dll`                         |
| Loose game files                       | Their matching path inside `Stalker2/`                                                                     |

UE4SS must be installed manually. S2MM makes Lua mods available to its `Mods` folder through the VFS, but it does not download, update or check UE4SS.

By default S2MM no longer renames pak files or flattens their folders: mods keep the same names and structure they have, like a manual install and like Mod Organizer 2. The old flat behaviour (numbered names plus `_P`) is still available in Settings if a mod needs it. A mod whose every file is overwritten by a higher-priority mod is marked as fully overwritten.

![Installer options](docs/media/02-options.png)

</details>

### Load order and conflicts

Reorder mods by drag and drop. Mods further down the list take priority. S2MM resolves file conflicts like MO2: when two mods provide the same target path, only the higher-priority file is active, and a mod whose every file loses is marked "fully overwritten". Inspect overlapping files to see which mod overrides another, or preview an auto-sort suggestion before applying it.

Conflict detection reads pak and IoStore indexes. It helps identify overlapping content; it does not establish whether an entire mod collection is compatible.

![Conflict details and file overrides](docs/media/03-conflicts.png)

<details>
<summary>Reordering and auto-sort preview</summary>

![Reordering mods](docs/media/reorder.gif)

![Auto-sort preview](docs/media/08-autosort.png)

</details>

### Profiles and VFS

Keep separate mod profiles, starting from the single built-in **Default** profile. Every profile uses the same global game installation; there is no built-in Vanilla profile and no vanilla restore flow. Mods live in a separate library. S2MM launches the game and external tools with a per-process VFS on Steam, GOG and Lutris, so the original game files stay untouched and no mod files are copied into the game folder. VFS is the only launch mode; there is no file deployment, backup or restore workflow and no manual Apply step.

S2MM keeps a recovery copy of its state and metadata. If library entries need to be recovered, they are added disabled so you can review them before enabling them.

### Overwrite

Files written by the game or by tools outside the mod library are collected in the Overwrite layer. Overwrite participates in every Run and wins over mods. Internally, Overwrite and mods created from it store files under shared root folders (`~mods`, `Win64`, `GameRoot`); plan targets and Overwrite CLI paths stay game-relative, while mod config and keybinding labels remain relative to the mod's `files/` directory (root-prefixed for root-layout mods, such as `Win64/UE4SS-settings.ini`). Runtime changes to mod-owned configs (for example `S2AE.cfg`, `SOTZ.ini`, `UE4SS-settings.ini`, `VTableLayout.ini` or `mods.txt`) are written back into the owning mod's library, like MO2; updating or reinstalling the mod resets them. New files and changes to vanilla game files stay in Overwrite; logs, crash dumps and shader cache are captured there. Use **Create mod** or **Sync** to turn Overwrite files into a regular mod.

### Mod settings and key bindings

**Mod Configuration Menu support is optional.** S2MM can edit settings stored in an existing MCM settings file without launching the game. MCM must be installed separately and is not included with S2MM. Available settings depend on your installed mods and their MCM support.

Independently of MCM, you can inspect key bindings found in mod scripts and configuration files, spot duplicate bindings, and edit supported bindings or `.ini`, `.lua` and `.json` config files from the app.

![Mod settings editor](docs/media/05-mod-settings.png)

<details>
<summary>Key bindings overview</summary>

![Key bindings and duplicate bindings](docs/media/04-keybindings.png)

</details>

### Engine.ini tweaks

Change selected graphics and engine settings, add your own CVars, and import or export `Engine.ini` files. S2MM backs up the file before its first modification. Optional read-only protection prevents the game from overwriting the file when it exits; S2MM can still edit it.

![Game tweaks](docs/media/06-game-tweaks.png)

_Interface screenshots use example mod data._

## Download and get started

Get the available packages from [GitHub Releases](https://github.com/eugene-reim/Stalker2ModManager-linux/releases).

| Package             | File                            |
| ------------------- | ------------------------------- |
| Fedora (RPM)        | `S2MM_<version>_x86_64.rpm`     |
| Debian / Ubuntu     | `S2MM_<version>_amd64.deb`      |
| AppImage (portable) | `S2MM_<version>_amd64.AppImage` |

Releases include a Fedora RPM, a Debian package and an AppImage for x86_64 Linux.

1. Back up your saves and any existing manual mod setup.
2. Start S2MM. On first run, choose the interface language if needed, then confirm the detected game installation (or choose the game folder manually). **Continue** saves the game folder and configures the Steam launch profile automatically for Steam installs; setup problems show a plain message.
3. Drop your downloaded mod archives into the app.
4. Choose installation options, arrange the load order and review conflicts.
5. Close the game, then click **Run**.

The RPM installs S2MM into the system menu on Fedora. The `.deb` package installs S2MM into the system menu. The AppImage is a release-only portable option: make it executable with `chmod +x S2MM_<version>_amd64.AppImage` and run it. It needs FUSE 2 (`libfuse2` on Debian/Ubuntu); without FUSE, run it with `--appimage-extract-and-run`.

### Nexus Mods downloads

The built-in Nexus API integration is **disabled in public builds pending application registration**. Download mods in your browser and drop the archives into S2MM. MCM and other third-party mods are not bundled with the app.

## Source, feedback and contributions

Bug reports and contributions are welcome. If you [report an issue](https://github.com/eugene-reim/Stalker2ModManager-linux/issues), include your app version, game version, platform and steps to reproduce it. Please do not include API keys or other private information.

I may not be able to investigate or reply. If you want to take the project in your own direction, you are welcome to fork it under the MIT License.

### Building from source

You need Rust, Node.js 20.11 or newer, and the [Tauri Linux prerequisites](https://tauri.app/start/prerequisites/). On Fedora:

```sh
sudo dnf install gcc gcc-c++ glibc-devel.i686 make pkgconf-pkg-config webkit2gtk4.1-devel gtk3-devel librsvg2-devel libappindicator-gtk3-devel openssl-devel nodejs npm rust cargo
```

On Debian/Ubuntu:

```sh
sudo apt-get install gcc-multilib libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf
```

```sh
npm ci
npm run tauri dev          # desktop app
npm run dev                # browser preview with example data
npm run build              # TypeScript check and frontend build
cd src-tauri
cargo test --locked
```

Local development rebuilds use the Fedora RPM via `scripts/rebuild-restart-rpm.sh`; the AppImage is release-only.

From the repository root, `npm run release` builds the host targets into `release/`: `rpm,appimage` on Fedora and `deb,appimage` on other Linux hosts, with files such as `S2MM_<version>_x86_64.rpm`, `S2MM_<version>_amd64.deb` and `S2MM_<version>_amd64.AppImage`. The build script remaps personal source paths out of the Rust binary. Pushing a `v*` tag runs the release workflow, which builds all Linux release packages and creates a draft release; an already published release is left unchanged.

`node scripts/ui-regression.mjs` exercises the browser preview's protection toggle, draft preservation and diagnostics using Chrome or Chromium. Set `CHROME_PATH` if it is not found automatically. These tests use example data and do not touch your installed game.

`cargo build --features nexus` enables the Nexus integration for development. On Linux this also enables `nxm://` registration through `xdg-mime` (requires `xdg-utils`); disabling it restores the previous handler. Public distribution with that feature requires application registration under the [Nexus API policy](https://help.nexusmods.com/article/114-api-acceptable-use-policy).

## Credits

- [UE4SS / RE-UE4SS](https://github.com/UE4SS-RE/RE-UE4SS) — Lua scripting framework and game configuration (MIT)
- **Mod Configuration Menu authors** — MCM support; S2MM edits the settings files created by their mod
- [uesave](https://github.com/trumank/uesave-rs) — Unreal SaveGame handling (MIT)
- **UnRAR**, by Alexander Roshal / RARLAB — RAR extraction, under its own license
- **Tauri, React, Tailwind CSS, dnd-kit, Lucide, Barlow Condensed, IBM Plex Mono**, and the other projects listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md) and the app's About screen
- Inspired by **Definitive Mod Manager** and [CDUMM](https://github.com/faisalkindi/CrimsonDesert-UltimateModsManager) for Crimson Desert

Created with AI assistance using **Claude by Anthropic** and **Codex by OpenAI**. The app is completely vibe-coded.

_If you have any concerns about how your work is used or credited in this project, please reach out._

## License

S2MM is released under the [MIT License](LICENSE). Third-party components retain their respective licenses.

This is an unofficial fan project. It is not affiliated with or endorsed by GSC Game World, Nexus Mods, Valve or Microsoft. S.T.A.L.K.E.R. and S.T.A.L.K.E.R. 2: Heart of Chornobyl are trademarks of GSC Game World.
