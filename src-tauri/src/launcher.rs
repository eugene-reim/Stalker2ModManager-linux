use crate::game::{steam_compat_prefix, GameInfo, STEAM_APP_ID};
use crate::model::{Db, GameProfile, MangoHudSettings, Platform, Settings};
use crate::{lutris, tr, util, vfs};
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub enum Target<'a> {
    Proton { profile: &'a GameProfile, umu: PathBuf },
}

pub fn saved_profile<'a>(game: &GameInfo, settings: &'a Settings) -> Result<&'a GameProfile> {
    let profile = settings.game_profile.as_ref().ok_or_else(|| {
        anyhow!(tr!(
            "Set up a Proton profile in Launch settings.",
            "Настройте профиль Proton в настройках запуска."
        ))
    })?;
    validate_profile(profile, game)?;
    Ok(profile)
}

/// Resolves the umu launcher and validates the Proton runtime for a profile.
pub fn proton_umu(profile: &GameProfile) -> Result<PathBuf> {
    if !Path::new(&profile.runner).is_absolute() || !lutris::proton_script_ready(Path::new(&profile.runner)) {
        bail!(tr!(
            "Select a compatible Proton installation in Launch settings.",
            "Выберите совместимую установку Proton в настройках запуска."
        ));
    }
    let gamescope = ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP"]
        .iter()
        .any(|key| std::env::var(key).as_deref() == Ok("gamescope"));
    if gamescope {
        bail!(tr!(
            "umu removes the VFS in a Gamescope session. Start S2MM from a desktop session to use the VFS.",
            "umu отключает VFS в сессии Gamescope. Запустите S2MM из обычной сессии рабочего стола."
        ));
    }
    find_umu().ok_or_else(|| {
        anyhow!(tr!(
            "Install umu-launcher to run the game with Proton.",
            "Для запуска игры через Proton установите umu-launcher."
        ))
    })
}

pub fn target<'a>(game: &GameInfo, settings: &'a Settings) -> Result<Target<'a>> {
    let profile = saved_profile(game, settings)?;
    let umu = proton_umu(profile)?;
    Ok(Target::Proton { profile, umu })
}

pub fn validate_profile(profile: &GameProfile, game: &GameInfo) -> Result<()> {
    let root = Path::new(&profile.root).canonicalize().ok();
    let Some(root) = root.filter(|root| game.root().canonicalize().is_ok_and(|game| game == *root)) else {
        bail!(tr!(
            "The launch profile is for a different game folder. Review it in Launch settings.",
            "Профиль запуска относится к другой папке игры. Проверьте его в настройках запуска."
        ));
    };
    let exe = Path::new(&profile.exe);
    if !exe.is_absolute() || !exe.is_file() || !exe.canonicalize().is_ok_and(|exe| exe.starts_with(&root)) {
        bail!(tr!(
            "Select an existing EXE inside the game folder.",
            "Выберите существующий EXE внутри папки игры."
        ));
    }
    let prefix = Path::new(&profile.prefix);
    if !prefix.is_absolute() || !(prefix.join("drive_c").is_dir() || prefix.join("pfx/drive_c").is_dir()) {
        bail!(tr!(
            "Select an existing Wine or Steam compatdata prefix (containing drive_c or pfx/drive_c).",
            "Выберите существующий префикс Wine или Steam compatdata - папку с drive_c или pfx/drive_c."
        ));
    }
    Ok(())
}

fn first_runner_version(runner: &Path) -> u64 {
    let Ok(text) = std::fs::read_to_string(runner.join("version")) else {
        return 0;
    };
    let digits = text
        .chars()
        .skip_while(|c| !c.is_ascii_digit())
        .take_while(|c| c.is_ascii_digit())
        .collect::<String>();
    digits.parse().unwrap_or(0)
}

fn preferred_runner(runners: &[PathBuf]) -> Option<&PathBuf> {
    let mut sorted = runners.iter().collect::<Vec<_>>();
    sorted.sort_by(|a, b| {
        first_runner_version(b)
            .cmp(&first_runner_version(a))
            .then_with(|| a.cmp(b))
    });
    sorted.into_iter().next()
}

/// Builds a Steam launch profile for an existing install without writing anything.
pub fn build_steam_profile(game_root: &Path, runners: &[PathBuf]) -> Result<GameProfile, String> {
    let root = crate::game::normalize_root(game_root).ok_or_else(|| {
        tr!(
            "No Stalker 2 found in {path} (expected a folder containing “Stalker2\\Content\\Paks”).",
            "В {path} не найден Stalker 2 (ожидается папка с «Stalker2\\Content\\Paks»).",
            path = game_root.display()
        )
    })?;
    let root = root.canonicalize().unwrap_or(root);
    let settings = Settings {
        platform: Platform::Steam,
        ..Settings::default()
    };
    let game = crate::game::inspect(&root, &settings);
    let exe = game.exe.clone().ok_or_else(|| {
        tr!(
            "No Stalker 2 executable found in {path}. Select a game folder containing Stalker2.exe or the shipping EXE.",
            "В {path} не найден исполняемый файл Stalker 2. Выберите папку игры с Stalker2.exe или shipping EXE.",
            path = root.display()
        )
    })?;
    let prefix = steam_compat_prefix(&root).ok_or_else(|| {
        tr!(
            "No Steam Proton prefix found for Stalker 2 (expected steamapps/compatdata/1643320/pfx/drive_c next to the game). Start the game once from Steam to create it.",
            "Не найден префикс Proton для Stalker 2 (ожидается steamapps/compatdata/1643320/pfx/drive_c рядом с игрой). Запустите игру один раз через Steam, чтобы его создать."
        )
    })?;
    let runner = preferred_runner(runners).ok_or_else(|| {
        tr!(
            "No compatible Proton runner found. Install Proton or GE-Proton in Steam, then try again.",
            "Совместимый раннер Proton не найден. Установите Proton или GE-Proton в Steam и повторите попытку."
        )
    })?;
    let profile = GameProfile {
        root: root.to_string_lossy().into_owned(),
        exe,
        prefix: prefix.to_string_lossy().into_owned(),
        runner: runner.to_string_lossy().into_owned(),
        ..GameProfile::default()
    };
    validate_profile(&profile, &game).map_err(|error| format!("{error:#}"))?;
    Ok(profile)
}

/// Validates the Steam suggestion first, then assigns all settings at once.
pub fn setup_steam_install(
    db: &mut Db,
    game_root: &Path,
    runners: &[PathBuf],
) -> Result<(), String> {
    let profile = build_steam_profile(game_root, runners)?;
    let mut settings = db.settings.clone();
    settings.game_path = Some(profile.root.clone());
    settings.platform = Platform::Steam;
    settings.game_profile = Some(profile);
    db.settings = settings;
    db.normalize();
    Ok(())
}

pub fn installed_proton() -> Vec<String> {
    let candidates = crate::game::steam_libraries().into_iter()
        .flat_map(|library| [library.join("compatibilitytools.d"), library.join("steamapps/common")]);
    candidates
        .filter_map(|dir| std::fs::read_dir(dir).ok())
        .flatten()
        .filter_map(|entry| entry.ok()?.path().canonicalize().ok())
        .filter(|path| lutris::proton_script_ready(path))
        .filter_map(|path| path.into_os_string().into_string().ok())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect()
}

fn find_umu() -> Option<PathBuf> {
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(PathBuf::from);
    std::env::split_paths(&path)
        .chain(home.map(|home| home.join(".local/bin")))
        .filter(|dir| dir.is_absolute())
        .map(|dir| dir.join("umu-run"))
        .find(|path| {
            std::fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
        })
}

#[derive(Debug, Serialize)]
pub struct LaunchSpec {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub removed_env: Vec<String>,
}

impl LaunchSpec {
    pub fn command(&self) -> Command {
        let mut command = util::external_command(&self.argv[0]);
        command.args(&self.argv[1..]).current_dir(&self.cwd).envs(&self.env).process_group(0);
        for name in &self.removed_env {
            command.env_remove(name);
        }
        command
    }
}

pub struct VfsPaths<'a> {
    pub data: &'a Path,
    pub upper: &'a Path,
    pub layer: &'a Path,
}

pub fn launch_spec(
    umu: &Path,
    profile: &GameProfile,
    platform: Platform,
    args: &str,
    dll_overrides: BTreeMap<String, String>,
    vfs_paths: VfsPaths<'_>,
    mangohud: Option<(&MangoHudSettings, &Path)>,
) -> Result<LaunchSpec> {
    let steam_client_root = if platform == Platform::Steam { crate::game::steam_client_root() } else { None };
    launch_spec_with_client_root(umu, profile, platform, steam_client_root.as_deref(), args, dll_overrides, vfs_paths, mangohud)
}

fn profile_env(
    profile: &GameProfile,
    platform: Platform,
    steam_client_root: Option<&Path>,
    dll_overrides: BTreeMap<String, String>,
) -> (PathBuf, BTreeMap<String, String>) {
    let prefix = crate::game::effective_prefix(Path::new(&profile.prefix));
    let mut env = profile.env.clone();
    let mut overrides = profile.overrides.clone();
    overrides.extend(dll_overrides);
    let mut groups: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (name, value) in overrides {
        if !value.is_empty() {
            groups.entry(value).or_default().push(name);
        }
    }
    let dll_overrides = groups.into_iter().map(|(value, names)| format!("{}={value}", names.join(","))).collect::<Vec<_>>().join(";");
    env.insert("WINEDLLOVERRIDES".into(), dll_overrides);
    env.insert("WINEPREFIX".into(), prefix.to_string_lossy().into_owned());
    env.insert("PROTONPATH".into(), profile.runner.clone());
    // Keep ownership of the staged run until Proton's Wine session exits.
    env.insert("PROTON_VERB".into(), "waitforexitandrun".into());
    if platform == Platform::Steam {
        // umu 1.4.4 only derives child SteamAppId/SteamGameId from `umu-<digits>`.
        env.insert("GAMEID".into(), format!("umu-{STEAM_APP_ID}"));
        if let Some(root) = steam_client_root {
            env.insert("STEAM_COMPAT_CLIENT_INSTALL_PATH".into(), root.to_string_lossy().into_owned());
        }
    }
    (prefix, env)
}

fn push_shared_path(paths: &mut Vec<PathBuf>, path: &Path) {
    if !path.as_os_str().is_empty() && !paths.iter().any(|existing| existing == path) {
        paths.push(path.to_path_buf());
    }
}

fn apply_vfs_env(
    env: &mut BTreeMap<String, String>,
    profile: &GameProfile,
    prefix: &Path,
    game: &Path,
    paths: &VfsPaths<'_>,
    extra_paths: &[PathBuf],
    save_redirects: &[String],
    removed_env: &mut Vec<String>,
) -> Result<()> {
    let mut shared_paths = Vec::new();
    push_shared_path(&mut shared_paths, paths.data);
    push_shared_path(&mut shared_paths, game);
    for path in extra_paths {
        push_shared_path(&mut shared_paths, path);
    }
    let extra = env.get("PRESSURE_VESSEL_FILESYSTEMS_RW").cloned().or_else(|| std::env::var("PRESSURE_VESSEL_FILESYSTEMS_RW").ok());
    if let Some(extra) = extra {
        for path in std::env::split_paths(&extra) {
            push_shared_path(&mut shared_paths, &path);
        }
    }
    let shared_paths = std::env::join_paths(shared_paths)?;
    env.insert("PRESSURE_VESSEL_FILESYSTEMS_RW".into(), shared_paths.to_string_lossy().into_owned());
    env.insert("LD_PRELOAD".into(), vfs::shim::shim_preload(paths.data));
    env.insert("S2MM_VFS_ROOT".into(), profile.root.clone());
    env.insert("S2MM_VFS_UPPER".into(), paths.upper.to_string_lossy().into_owned());
    env.insert("S2MM_VFS_LAYER".into(), paths.layer.to_string_lossy().into_owned());
    env.insert("S2MM_VFS_UPPER_ROOTS".into(), crate::roots::env_mapping());
    env.insert("S2MM_VFS_ALIAS".into(), vfs::shim::aliases(prefix, game).join("|"));
    if save_redirects.is_empty() {
        env.remove("S2MM_VFS_REDIRECTS");
        if !removed_env.iter().any(|name| name == "S2MM_VFS_REDIRECTS") {
            removed_env.push("S2MM_VFS_REDIRECTS".to_string());
        }
    } else {
        env.insert("S2MM_VFS_REDIRECTS".into(), save_redirects.join("|"));
    }
    Ok(())
}

fn launch_spec_with_client_root(
    umu: &Path,
    profile: &GameProfile,
    platform: Platform,
    steam_client_root: Option<&Path>,
    args: &str,
    dll_overrides: BTreeMap<String, String>,
    vfs_paths: VfsPaths<'_>,
    mangohud: Option<(&MangoHudSettings, &Path)>,
) -> Result<LaunchSpec> {
    let game = Path::new(&profile.root);
    let exe = Path::new(&profile.exe);
    let (prefix, mut env) = profile_env(profile, platform, steam_client_root, dll_overrides);
    let save_redirects = vfs::shim::redirects(&prefix, game, platform)?;
    let mut removed_env = Vec::new();
    apply_vfs_env(&mut env, profile, &prefix, game, &vfs_paths, &[], &save_redirects, &mut removed_env)?;
    if let Some((settings, data)) = mangohud {
        for name in crate::mangohud::apply_launch_env(&mut env, settings, &crate::mangohud::config_path(data)) {
            if !removed_env.iter().any(|existing| existing == &name) {
                removed_env.push(name);
            }
        }
    }

    let mut argv = vec![umu.to_string_lossy().into_owned(), profile.exe.clone()];
    argv.extend(crate::tools::split_args(args));
    let cwd = profile
        .work_dir
        .as_deref()
        .map(str::trim)
        .filter(|dir| !dir.is_empty())
        .map(|dir| {
            let path = Path::new(dir);
            if path.is_absolute() {
                path.to_path_buf()
            } else {
                game.join(path)
            }
        })
        .unwrap_or_else(|| exe.parent().unwrap_or(game).to_path_buf());
    Ok(LaunchSpec { argv, cwd, env, removed_env })
}

pub fn tool_launch_spec(
    umu: Option<&Path>,
    profile: &GameProfile,
    platform: Platform,
    program: &Path,
    args: &str,
    work_dir: Option<&Path>,
    vfs_paths: VfsPaths<'_>,
) -> Result<LaunchSpec> {
    let steam_client_root = if platform == Platform::Steam {
        crate::game::steam_client_root()
    } else {
        None
    };
    tool_launch_spec_with_client_root(
        umu,
        profile,
        platform,
        steam_client_root.as_deref(),
        program,
        args,
        work_dir,
        vfs_paths,
    )
}

fn umu_arg(umu: Option<&Path>) -> Result<String> {
    umu.map(|path| path.to_string_lossy().into_owned())
        .ok_or_else(|| {
            anyhow!(tr!(
                "Install umu-launcher to run the game with Proton.",
                "Для запуска игры через Proton установите umu-launcher."
            ))
        })
}

#[allow(clippy::too_many_arguments)]
fn tool_launch_spec_with_client_root(
    umu: Option<&Path>,
    profile: &GameProfile,
    platform: Platform,
    steam_client_root: Option<&Path>,
    program: &Path,
    args: &str,
    work_dir: Option<&Path>,
    vfs_paths: VfsPaths<'_>,
) -> Result<LaunchSpec> {
    let root = Path::new(&profile.root);
    let program = if program.is_absolute() {
        program.to_path_buf()
    } else {
        root.join(program)
    };
    let ext = crate::tools::extension(&program);
    if !matches!(ext.as_str(), "exe" | "bat" | "cmd" | "sh") {
        bail!(tr!(
            "Only .exe, .bat, .cmd and .sh files are supported.",
            "Поддерживаются только файлы .exe, .bat, .cmd и .sh."
        ));
    }
    let work_dir = work_dir
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| {
            if dir.is_absolute() {
                dir.to_path_buf()
            } else {
                root.join(dir)
            }
        })
        .unwrap_or_else(|| program.parent().unwrap_or(root).to_path_buf());
    let mut shared_extras = Vec::new();
    if let Some(parent) = program.parent() {
        shared_extras.push(parent.to_path_buf());
    }
    shared_extras.push(work_dir.clone());
    let (prefix, mut env) = profile_env(profile, platform, steam_client_root, BTreeMap::new());
    let mut removed_env = Vec::new();
    apply_vfs_env(&mut env, profile, &prefix, root, &vfs_paths, &shared_extras, &[], &mut removed_env)?;

    let mut argv = match ext.as_str() {
        "sh" => vec!["sh".to_string(), program.to_string_lossy().into_owned()],
        "exe" => vec![umu_arg(umu)?, program.to_string_lossy().into_owned()],
        "bat" | "cmd" => vec![
            umu_arg(umu)?,
            "cmd".to_string(),
            "/c".to_string(),
            crate::tools::windows_path(&prefix, &program),
        ],
        _ => unreachable!(),
    };
    argv.extend(crate::tools::split_args(args));
    Ok(LaunchSpec {
        argv,
        cwd: work_dir,
        env,
        removed_env,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Db;

    fn game(platform: Platform) -> GameInfo {
        GameInfo {
            path: "/games/Stalker 2".into(),
            platform,
            valid: true,
            binaries_dir: "Stalker2/Binaries/Win64".into(),
            mods_dir: "Stalker2/Content/Paks/~mods".into(),
            ue4ss_mods_dir: "Stalker2/Binaries/Win64/ue4ss/Mods".into(),
            ue4ss_installed: false,
            exe: None,
            config_dir: None,
            build: None,
        }
    }

    #[test]
    fn steam_installations_require_a_saved_profile() {
        let error = target(&game(Platform::Steam), &Settings::default()).err()
            .expect("Steam launch must require a saved profile");
        assert!(error.to_string().contains("Set up a Proton profile in Launch settings."), "missing-profile error: {error:#}");
        assert!(target(&game(Platform::Gog), &Settings::default()).is_err());
        assert!(target(&game(Platform::Unknown), &Settings::default()).is_err());
    }

    #[test]
    fn validates_wine_and_steam_compatdata_prefixes() {
        let root = std::env::temp_dir().join(format!("s2mm-prefix-validation-{}", uuid::Uuid::new_v4()));
        let game_root = root.join("S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        let exe = game_root.join("Stalker2.exe");
        std::fs::write(&exe, b"").unwrap();
        let steam_prefix = root.join("steamapps/compatdata/1643320");
        std::fs::create_dir_all(steam_prefix.join("pfx/drive_c")).unwrap();
        let wine_prefix = root.join("wineprefix");
        std::fs::create_dir_all(wine_prefix.join("drive_c")).unwrap();
        let invalid_prefix = root.join("not-a-prefix");
        std::fs::create_dir_all(&invalid_prefix).unwrap();

        let game = GameInfo {
            path: game_root.to_string_lossy().into_owned(),
            platform: Platform::Steam,
            ..game(Platform::Steam)
        };
        let profile = |prefix: &Path| GameProfile {
            root: game_root.to_string_lossy().into_owned(),
            exe: exe.to_string_lossy().into_owned(),
            prefix: prefix.to_string_lossy().into_owned(),
            ..GameProfile::default()
        };

        assert!(validate_profile(&profile(&steam_prefix), &game).is_ok(), "Steam compatdata prefix with pfx/drive_c must validate");
        assert!(validate_profile(&profile(&wine_prefix), &game).is_ok(), "ordinary Wine prefix with drive_c must remain valid");
        assert!(validate_profile(&profile(&invalid_prefix), &game).is_err(), "a folder without drive_c or pfx/drive_c must be rejected");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn launch_spec_uses_effective_prefix_for_compatdata_and_direct_shapes() {
        let base = std::env::temp_dir().join(format!("s2mm-launch-prefix-{}", uuid::Uuid::new_v4()));
        let compat = base.join("steamapps/compatdata/1643320");
        std::fs::create_dir_all(compat.join("pfx/drive_c")).unwrap();
        let direct = base.join("wineprefix");
        std::fs::create_dir_all(direct.join("drive_c")).unwrap();
        let umu = Path::new("/usr/bin/umu-run");
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        for (prefix, effective) in [(&compat, compat.join("pfx")), (&direct, direct.clone())] {
            let profile = GameProfile {
                root: "/games/Stalker 2".into(),
                exe: "/games/Stalker 2/Stalker2.exe".into(),
                prefix: prefix.to_string_lossy().into_owned(),
                runner: "/home/player/proton".into(),
                ..GameProfile::default()
            };
            let spec = launch_spec(umu, &profile, Platform::Gog, "", BTreeMap::new(), vfs(), None).unwrap();
            assert_eq!(spec.env["WINEPREFIX"], effective.to_string_lossy(), "WINEPREFIX for {}", prefix.display());
            let aliases = spec.env["S2MM_VFS_ALIAS"].split('|').collect::<Vec<_>>();
            let expected = format!("{}/dosdevices/z:/games/Stalker 2", effective.display());
            assert!(aliases.contains(&expected.as_str()), "missing alias {expected} in {:?}", spec.env["S2MM_VFS_ALIAS"]);
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn launch_spec_uses_configured_work_dir_or_exe_parent() {
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let default_spec = launch_spec(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Gog,
            "",
            BTreeMap::new(),
            vfs(),
            None,
        )
        .unwrap();
        assert_eq!(default_spec.cwd, PathBuf::from("/games/Stalker 2"));

        let configured = GameProfile {
            work_dir: Some("/games/Stalker 2/Work".into()),
            ..profile
        };
        let spec = launch_spec(
            Path::new("/usr/bin/umu-run"),
            &configured,
            Platform::Gog,
            "--dx12",
            BTreeMap::new(),
            vfs(),
            None,
        )
        .unwrap();
        assert_eq!(spec.cwd, PathBuf::from("/games/Stalker 2/Work"));
        assert_eq!(
            spec.argv,
            [
                "/usr/bin/umu-run",
                "/games/Stalker 2/Stalker2.exe",
                "--dx12"
            ]
        );

        let relative = GameProfile {
            work_dir: Some("Work".into()),
            ..configured
        };
        let spec = launch_spec(
            Path::new("/usr/bin/umu-run"),
            &relative,
            Platform::Gog,
            "",
            BTreeMap::new(),
            vfs(),
            None,
        )
        .unwrap();
        assert_eq!(spec.cwd, PathBuf::from("/games/Stalker 2/Work"));
    }

    #[test]
    fn launch_spec_uses_umu_merges_dlls_and_always_applies_vfs_env() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/proton".into(),
            overrides: BTreeMap::from([
                ("dwmapi".into(), "b".into()),
                ("version".into(), "n,b".into()),
            ]),
            ..GameProfile::default()
        };
        let umu = Path::new("/usr/bin/umu-run");
        let plan_overrides = BTreeMap::from([("dwmapi".into(), "n,b".into())]);
        let vfs = launch_spec(
            umu,
            &profile,
            Platform::Unknown,
            r#"--name "two words""#,
            plan_overrides,
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
            None,
        )
        .unwrap();
        assert_eq!(
            vfs.argv,
            [
                "/usr/bin/umu-run",
                "/games/Stalker 2/Stalker2.exe",
                "--name",
                "two words"
            ]
        );
        assert_eq!(vfs.env["WINEPREFIX"], "/home/player/prefix");
        assert_eq!(vfs.env["PROTONPATH"], "/home/player/proton");
        assert_eq!(vfs.env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(vfs.env["WINEDLLOVERRIDES"], "dwmapi,version=n,b");
        assert_eq!(
            vfs.env["LD_PRELOAD"],
            "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so"
        );
        assert_eq!(vfs.env["S2MM_VFS_ROOT"], profile.root);
        assert_eq!(vfs.env["S2MM_VFS_UPPER"], "/data/overwrite");
        assert_eq!(vfs.env["S2MM_VFS_LAYER"], "/data/merged");
        assert_eq!(
            vfs.env["S2MM_VFS_UPPER_ROOTS"],
            "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
        );
        assert!(vfs.env.contains_key("S2MM_VFS_ALIAS"));
        assert!(!vfs.env.contains_key("S2MM_VFS_PASSTHROUGH"));
    }

    #[test]
    fn steam_launch_spec_adds_umu_app_id_context_and_keeps_vfs() {
        let profile = GameProfile {
            root: "/games/SteamLibrary/steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl".into(),
            exe: "/games/SteamLibrary/steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl/Stalker2.exe".into(),
            prefix: "/games/SteamLibrary/steamapps/compatdata/1643320".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let spec = launch_spec_with_client_root(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Steam,
            Some(Path::new("/home/player/.local/share/Steam")),
            "--selftest",
            BTreeMap::new(),
            VfsPaths { data: Path::new("/data"), upper: Path::new("/data/overwrite"), layer: Path::new("/data/merged") },
            None,
        )
        .unwrap();
        assert_eq!(spec.env["GAMEID"], "umu-1643320");
        assert_eq!(spec.env["STEAM_COMPAT_CLIENT_INSTALL_PATH"], "/home/player/.local/share/Steam");
        assert_eq!(spec.env["WINEPREFIX"], profile.prefix);
        assert_eq!(spec.env["PROTONPATH"], profile.runner);
        assert_eq!(spec.env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(spec.env["LD_PRELOAD"], "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so");
        assert_eq!(spec.env["S2MM_VFS_ROOT"], profile.root);
        assert_eq!(spec.env["S2MM_VFS_LAYER"], "/data/merged");
        assert!(!spec.env.contains_key("S2MM_VFS_PASSTHROUGH"));
        assert_eq!(spec.argv, ["/usr/bin/umu-run", profile.exe.as_str(), "--selftest"]);
        assert!(!spec.argv.iter().any(|arg| arg.contains("steam://") || arg == "xdg-open"));
        for key in ["SteamClientLaunch", "SteamAppId", "SteamGameId"] {
            assert!(!spec.env.contains_key(key), "{key} must not be injected");
        }
    }

    #[test]
    fn steam_launch_spec_sets_game_id_without_a_discovered_client_root() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/games/Stalker 2/steamapps/compatdata/1643320".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let spec = launch_spec_with_client_root(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Steam,
            None,
            "",
            BTreeMap::new(),
            VfsPaths { data: Path::new("/data"), upper: Path::new("/data/overwrite"), layer: Path::new("/data/merged") },
            None,
        )
        .unwrap();
        assert_eq!(spec.env["GAMEID"], "umu-1643320");
        assert!(!spec.env.contains_key("STEAM_COMPAT_CLIENT_INSTALL_PATH"));
        assert_eq!(spec.env["LD_PRELOAD"], "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so");
    }

    #[test]
    fn non_steam_launch_spec_ignores_steam_app_id_context() {
        let profile = GameProfile {
            root: "/games/GOG Game".into(),
            exe: "/games/GOG Game/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let spec = launch_spec_with_client_root(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Gog,
            Some(Path::new("/home/player/.local/share/Steam")),
            "",
            BTreeMap::new(),
            VfsPaths { data: Path::new("/data"), upper: Path::new("/data/overwrite"), layer: Path::new("/data/merged") },
            None,
        )
        .unwrap();
        for key in ["GAMEID", "STEAM_COMPAT_CLIENT_INSTALL_PATH", "SteamClientLaunch", "SteamAppId", "SteamGameId"] {
            assert!(!spec.env.contains_key(key), "{key} must not be set for non-Steam");
        }
        assert_eq!(spec.env["LD_PRELOAD"], "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so");
    }

    #[test]
    fn launch_spec_applies_mangohud_env_for_steam_and_gog() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            env: BTreeMap::from([
                ("MANGOHUD".into(), "0".into()),
                ("MANGOHUD_CONFIG".into(), "gpu_temp".into()),
                ("CUSTOM".into(), "1".into()),
            ]),
            ..GameProfile::default()
        };
        let settings = MangoHudSettings {
            enabled: true,
            ..Default::default()
        };
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        for platform in [Platform::Steam, Platform::Gog] {
            let spec = launch_spec(
                Path::new("/usr/bin/umu-run"),
                &profile,
                platform,
                "",
                BTreeMap::new(),
                vfs(),
                Some((&settings, Path::new("/data"))),
            )
            .unwrap();
            assert_eq!(spec.env["MANGOHUD"], "1", "{platform:?}");
            assert_eq!(
                spec.env["MANGOHUD_CONFIGFILE"], "/data/mangohud.conf",
                "{platform:?}"
            );
            assert!(!spec.env.contains_key("MANGOHUD_CONFIG"), "{platform:?}");
            let mut expected_removed = Vec::new();
            if platform != Platform::Steam {
                expected_removed.push("S2MM_VFS_REDIRECTS".to_string());
            }
            expected_removed.push("MANGOHUD_CONFIG".to_string());
            assert_eq!(spec.removed_env, expected_removed, "{platform:?}");
            assert_eq!(spec.env["CUSTOM"], "1", "{platform:?}");
        }
    }

    #[test]
    fn launch_spec_keeps_profile_env_when_mangohud_disabled() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            env: BTreeMap::from([
                ("MANGOHUD".into(), "0".into()),
                ("MANGOHUD_CONFIG".into(), "gpu_temp".into()),
                ("CUSTOM".into(), "1".into()),
            ]),
            ..GameProfile::default()
        };
        let settings = MangoHudSettings::default();
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        for platform in [Platform::Steam, Platform::Gog] {
            let spec = launch_spec(
                Path::new("/usr/bin/umu-run"),
                &profile,
                platform,
                "",
                BTreeMap::new(),
                vfs(),
                Some((&settings, Path::new("/data"))),
            )
            .unwrap();
            assert_eq!(spec.env["MANGOHUD"], "0", "{platform:?}");
            assert_eq!(spec.env["MANGOHUD_CONFIG"], "gpu_temp", "{platform:?}");
            assert!(
                !spec.env.contains_key("MANGOHUD_CONFIGFILE"),
                "{platform:?}"
            );
            assert_eq!(spec.env["CUSTOM"], "1", "{platform:?}");
            if platform == Platform::Steam {
                assert!(spec.removed_env.is_empty(), "{platform:?}");
            } else {
                assert_eq!(
                    spec.removed_env,
                    vec!["S2MM_VFS_REDIRECTS".to_string()],
                    "{platform:?}"
                );
            }
            let command = spec.command();
            assert!(
                !command
                    .get_envs()
                    .any(|(name, value)| name == "MANGOHUD_CONFIG" && value.is_none()),
                "{platform:?}: disabled MangoHud must not add env removals"
            );
            assert!(
                command.get_envs().any(|(name, value)| {
                    name == "MANGOHUD_CONFIG"
                        && value.and_then(|value| value.to_str()) == Some("gpu_temp")
                }),
                "{platform:?}: disabled MangoHud must preserve profile env"
            );
        }
    }

    #[test]
    fn launch_spec_command_removes_inherited_mangohud_config_when_enabled() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            env: BTreeMap::new(),
            ..GameProfile::default()
        };
        let settings = MangoHudSettings {
            enabled: true,
            ..Default::default()
        };
        let spec = launch_spec(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Gog,
            "",
            BTreeMap::new(),
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
            Some((&settings, Path::new("/data"))),
        )
        .unwrap();
        assert_eq!(
            spec.removed_env,
            vec![
                "S2MM_VFS_REDIRECTS".to_string(),
                "MANGOHUD_CONFIG".to_string()
            ]
        );
        let command = spec.command();
        assert!(
            command
                .get_envs()
                .any(|(name, value)| name == "MANGOHUD_CONFIG" && value.is_none()),
            "enabled MangoHud launch must remove process-inherited MANGOHUD_CONFIG"
        );
    }

    #[test]
    fn launch_and_tool_specs_remove_inherited_save_redirects_when_empty() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        let gog = launch_spec(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Gog,
            "",
            BTreeMap::new(),
            vfs(),
            None,
        )
        .unwrap();
        assert!(!gog.env.contains_key("S2MM_VFS_REDIRECTS"));
        assert!(
            gog.removed_env.iter().any(|name| name == "S2MM_VFS_REDIRECTS"),
            "non-Steam launch must remove inherited redirects: {:?}",
            gog.removed_env
        );
        assert!(
            gog.command()
                .get_envs()
                .any(|(name, value)| name == "S2MM_VFS_REDIRECTS" && value.is_none()),
            "non-Steam command must env_remove inherited S2MM_VFS_REDIRECTS"
        );

        let steam = launch_spec(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Steam,
            "",
            BTreeMap::new(),
            vfs(),
            None,
        )
        .unwrap();
        assert!(steam.env.contains_key("S2MM_VFS_REDIRECTS"));
        assert!(
            !steam.removed_env.iter().any(|name| name == "S2MM_VFS_REDIRECTS"),
            "Steam launch must keep its redirect value: {:?}",
            steam.removed_env
        );
        let steam_command = steam.command();
        assert!(
            steam_command
                .get_envs()
                .any(|(name, value)| name == "S2MM_VFS_REDIRECTS" && value.is_some()),
            "Steam command must set S2MM_VFS_REDIRECTS"
        );
        assert!(
            !steam_command
                .get_envs()
                .any(|(name, value)| name == "S2MM_VFS_REDIRECTS" && value.is_none()),
            "Steam command must not remove its redirect value"
        );

        let tool = tool_launch_spec_with_client_root(
            Some(Path::new("/usr/bin/umu-run")),
            &profile,
            Platform::Steam,
            None,
            Path::new("/games/Stalker 2/Tools/probe.sh"),
            "",
            Some(Path::new("/games/Stalker 2/Tools")),
            vfs(),
        )
        .unwrap();
        assert!(!tool.env.contains_key("S2MM_VFS_REDIRECTS"));
        assert!(
            tool.removed_env.iter().any(|name| name == "S2MM_VFS_REDIRECTS"),
            "tool launch must remove inherited redirects: {:?}",
            tool.removed_env
        );
        assert!(
            tool.command()
                .get_envs()
                .any(|(name, value)| name == "S2MM_VFS_REDIRECTS" && value.is_none()),
            "tool command must env_remove inherited S2MM_VFS_REDIRECTS"
        );
    }

    #[test]
    fn steam_launch_spec_rejects_redirect_separators_in_prefix() {
        for (label, token) in [("equals", "="), ("pipe", "|")] {
            let base = std::env::temp_dir().join(format!(
                "s2mm-launch-redirect-sep-{label}-{}",
                uuid::Uuid::new_v4()
            ));
            let prefix = base.join(format!("prefix{token}bad"));
            std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
            let game_root = base.join("game");
            std::fs::create_dir_all(&game_root).unwrap();
            let profile = GameProfile {
                root: game_root.to_string_lossy().into_owned(),
                exe: game_root.join("Stalker2.exe").to_string_lossy().into_owned(),
                prefix: prefix.to_string_lossy().into_owned(),
                runner: "/home/player/proton".into(),
                ..GameProfile::default()
            };
            let error = launch_spec_with_client_root(
                Path::new("/usr/bin/umu-run"),
                &profile,
                Platform::Steam,
                None,
                "",
                BTreeMap::new(),
                VfsPaths {
                    data: Path::new("/data"),
                    upper: Path::new("/data/overwrite"),
                    layer: Path::new("/data/merged"),
                },
                None,
            )
            .unwrap_err();
            let text = format!("{error:#}");
            assert!(
                text.contains("Cannot prepare Steam save redirect"),
                "{label}: expected localized redirect error, got: {text}"
            );
            std::fs::remove_dir_all(&base).unwrap();
        }
    }

    #[test]
    fn tool_launch_spec_for_steam_uses_saved_profile_env_and_vfs() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/games/SteamLibrary/steamapps/compatdata/1643320".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            wine: "/home/player/.local/share/lutris/runners/wine/old/bin/wine".into(),
            env: BTreeMap::from([("TOOL_FLAG".into(), "on".into())]),
            overrides: BTreeMap::from([("dwmapi".into(), "n,b".into())]),
            ..GameProfile::default()
        };
        let spec = tool_launch_spec_with_client_root(
            Some(Path::new("/usr/bin/umu-run")),
            &profile,
            Platform::Steam,
            Some(Path::new("/home/player/.local/share/Steam")),
            Path::new("/games/Stalker 2/Tools/ISL Configurator.exe"),
            r#"--config "my file" -x"#,
            Some(Path::new("/games/Stalker 2/Tools")),
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
        )
        .unwrap();
        assert_eq!(
            spec.argv,
            [
                "/usr/bin/umu-run",
                "/games/Stalker 2/Tools/ISL Configurator.exe",
                "--config",
                "my file",
                "-x",
            ]
        );
        assert_eq!(spec.cwd, PathBuf::from("/games/Stalker 2/Tools"));
        assert_eq!(spec.env["GAMEID"], "umu-1643320");
        assert_eq!(
            spec.env["STEAM_COMPAT_CLIENT_INSTALL_PATH"],
            "/home/player/.local/share/Steam"
        );
        assert_eq!(spec.env["WINEPREFIX"], profile.prefix);
        assert_eq!(spec.env["PROTONPATH"], profile.runner);
        assert_eq!(spec.env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(spec.env["TOOL_FLAG"], "on");
        assert_eq!(spec.env["WINEDLLOVERRIDES"], "dwmapi=n,b");
        assert_eq!(
            spec.env["LD_PRELOAD"],
            "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so"
        );
        assert_eq!(spec.env["S2MM_VFS_ROOT"], profile.root);
        assert_eq!(spec.env["S2MM_VFS_UPPER"], "/data/overwrite");
        assert_eq!(spec.env["S2MM_VFS_LAYER"], "/data/merged");
        assert!(spec.env.contains_key("PRESSURE_VESSEL_FILESYSTEMS_RW"));
        let shared = spec.env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .collect::<Vec<_>>();
        assert!(shared.contains(&"/data"), "shared paths: {shared:?}");
        assert!(
            shared.contains(&"/games/Stalker 2"),
            "shared paths: {shared:?}"
        );
        assert!(
            !spec.argv.iter().any(|arg| arg.contains("lutris")),
            "tool must not use the raw Lutris Wine path: {:?}",
            spec.argv
        );
        assert!(
            !spec.env.values().any(|value| value.contains("lutris")),
            "tool env must not use the raw Lutris Wine path: {:?}",
            spec.env
        );
    }

    #[test]
    fn tool_launch_spec_for_gog_runs_bat_and_cmd_through_cmd_with_windows_path() {
        for ext in ["bat", "cmd"] {
            let profile = GameProfile {
                root: "/games/GOG Game".into(),
                exe: "/games/GOG Game/Stalker2.exe".into(),
                prefix: "/home/player/prefix".into(),
                runner: "/home/player/GE-Proton11-12".into(),
                wine: "/home/player/.local/share/lutris/runners/wine/old/bin/wine".into(),
                ..GameProfile::default()
            };
            let program = PathBuf::from(format!("Tools/My Tool/tool.{ext}"));
            let spec = tool_launch_spec_with_client_root(
                Some(Path::new("/usr/bin/umu-run")),
                &profile,
                Platform::Gog,
                Some(Path::new("/home/player/.local/share/Steam")),
                &program,
                "--arg",
                None,
                VfsPaths {
                    data: Path::new("/data"),
                    upper: Path::new("/data/overwrite"),
                    layer: Path::new("/data/merged"),
                },
            )
            .unwrap();
            let windows = format!(r"Z:\games\GOG Game\Tools\My Tool\tool.{ext}");
            assert_eq!(
                spec.argv,
                ["/usr/bin/umu-run", "cmd", "/c", windows.as_str(), "--arg"]
            );
            assert_eq!(spec.cwd, PathBuf::from("/games/GOG Game/Tools/My Tool"));
            for key in ["GAMEID", "STEAM_COMPAT_CLIENT_INSTALL_PATH"] {
                assert!(!spec.env.contains_key(key), "{key} must not be set");
            }
            assert_eq!(spec.env["WINEPREFIX"], profile.prefix);
            assert_eq!(
                spec.env["LD_PRELOAD"],
                "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so"
            );
            assert!(spec.env.contains_key("PRESSURE_VESSEL_FILESYSTEMS_RW"));
        }
    }

    #[test]
    fn tool_launch_spec_runs_sh_natively_with_vfs_env_and_relative_work_dir() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            env: BTreeMap::from([("TOOL_FLAG".into(), "on".into())]),
            ..GameProfile::default()
        };
        let spec = tool_launch_spec_with_client_root(
            None,
            &profile,
            Platform::Gog,
            None,
            Path::new("Improving Stashes Loot/run.sh"),
            r#"--hello "two words""#,
            Some(Path::new("tools/work")),
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
        )
        .unwrap();
        assert_eq!(
            spec.argv,
            [
                "sh",
                "/games/Stalker 2/Improving Stashes Loot/run.sh",
                "--hello",
                "two words",
            ]
        );
        assert_eq!(spec.cwd, PathBuf::from("/games/Stalker 2/tools/work"));
        assert_eq!(spec.env["TOOL_FLAG"], "on");
        assert_eq!(
            spec.env["LD_PRELOAD"],
            "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so"
        );
        assert_eq!(spec.env["S2MM_VFS_ROOT"], profile.root);
        assert!(!spec.env.contains_key("GAMEID"));
    }

    #[test]
    fn tool_launch_spec_defaults_working_directory_to_program_directory() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        for work_dir in [None, Some(Path::new(""))] {
            let spec = tool_launch_spec_with_client_root(
                Some(Path::new("/usr/bin/umu-run")),
                &profile,
                Platform::Gog,
                None,
                Path::new("Tools/tool.exe"),
                "",
                work_dir,
                VfsPaths {
                    data: Path::new("/data"),
                    upper: Path::new("/data/overwrite"),
                    layer: Path::new("/data/merged"),
                },
            )
            .unwrap();
            assert_eq!(
                spec.argv,
                ["/usr/bin/umu-run", "/games/Stalker 2/Tools/tool.exe"]
            );
            assert_eq!(spec.cwd, PathBuf::from("/games/Stalker 2/Tools"));
        }
    }

    #[test]
    fn tool_launch_spec_shares_program_directory_and_work_dir_with_pressure_vessel() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        let spec = tool_launch_spec_with_client_root(
            Some(Path::new("/usr/bin/umu-run")),
            &profile,
            Platform::Steam,
            Some(Path::new("/home/player/.local/share/Steam")),
            Path::new("/opt/S2MM Tools/run.exe"),
            "",
            Some(Path::new("/srv/tool work")),
            vfs(),
        )
        .unwrap();
        let shared = spec.env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .collect::<Vec<_>>();
        for expected in [
            "/data",
            "/games/Stalker 2",
            "/opt/S2MM Tools",
            "/srv/tool work",
        ] {
            assert!(
                shared.contains(&expected),
                "missing {expected} in {shared:?}"
            );
        }
        let spec = tool_launch_spec_with_client_root(
            Some(Path::new("/usr/bin/umu-run")),
            &profile,
            Platform::Steam,
            Some(Path::new("/home/player/.local/share/Steam")),
            Path::new("/opt/S2MM Tools/run.exe"),
            "",
            Some(Path::new("/opt/S2MM Tools")),
            vfs(),
        )
        .unwrap();
        let shared = spec.env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .collect::<Vec<_>>();
        assert_eq!(
            shared
                .iter()
                .filter(|path| **path == "/opt/S2MM Tools")
                .count(),
            1,
            "duplicate program/work directory: {shared:?}"
        );
        assert_eq!(
            shared.iter().filter(|path| **path == "/data").count(),
            1,
            "duplicate data directory: {shared:?}"
        );
    }

    #[test]
    fn tool_launch_spec_rejects_unsupported_extension() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            ..GameProfile::default()
        };
        let error = tool_launch_spec_with_client_root(
            None,
            &profile,
            Platform::Gog,
            None,
            Path::new("Tools/tool.txt"),
            "",
            None,
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
        )
        .unwrap_err();
        assert!(
            error
                .to_string()
                .contains("Only .exe, .bat, .cmd and .sh files are supported."),
            "unsupported extension error: {error:#}"
        );
    }

    fn temp_root(label: &str) -> PathBuf {
        std::env::temp_dir().join(format!("s2mm-{label}-{}", uuid::Uuid::new_v4()))
    }

    fn steam_game_root(root: &Path) -> PathBuf {
        let game = root.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(game.join("Stalker2/Content/Paks")).unwrap();
        std::fs::write(game.join("Stalker2.exe"), b"").unwrap();
        game
    }

    fn steam_prefix(root: &Path) -> PathBuf {
        let prefix = root.join("steamapps/compatdata/1643320/pfx");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        prefix
    }

    fn runner(root: &Path, name: &str, version: Option<&str>) -> PathBuf {
        let runner = root.join("runners").join(name);
        std::fs::create_dir_all(&runner).unwrap();
        if let Some(version) = version {
            std::fs::write(runner.join("version"), version).unwrap();
        }
        runner
    }

    #[test]
    fn build_steam_profile_derives_steam_paths() {
        let root = temp_root("steam-profile");
        let game_root = steam_game_root(&root);
        let prefix = steam_prefix(&root);
        let runner = runner(&root, "GE-Proton11-12", Some("1712345678"));

        let profile = build_steam_profile(&game_root, &[runner.clone()]).unwrap();
        let game_root = game_root.canonicalize().unwrap();
        assert_eq!(PathBuf::from(&profile.root), game_root);
        assert_eq!(
            PathBuf::from(&profile.exe),
            game_root.join("Stalker2.exe").canonicalize().unwrap()
        );
        assert_eq!(
            PathBuf::from(&profile.prefix),
            prefix.canonicalize().unwrap()
        );
        assert_eq!(
            PathBuf::from(&profile.runner),
            runner.canonicalize().unwrap()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn build_steam_profile_accepts_compatdata_direct_drive_c_layout() {
        let root = temp_root("steam-profile-direct");
        let game_root = steam_game_root(&root);
        let prefix = root.join("steamapps/compatdata/1643320");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let runner = runner(&root, "GE-Proton11-12", Some("1712345678"));

        let profile = build_steam_profile(&game_root, &[runner]).unwrap();
        assert_eq!(
            PathBuf::from(&profile.prefix),
            prefix.canonicalize().unwrap()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn build_steam_profile_picks_runner_with_highest_version_timestamp() {
        let root = temp_root("steam-runner-version");
        let game_root = steam_game_root(&root);
        steam_prefix(&root);
        let older = runner(&root, "Z-Older", Some("1700000000"));
        let older_alias = runner(&root, "A-Older", Some("1700000000"));
        let newest = runner(&root, "M-Newest", Some("  release 1712345678\n"));
        let missing = runner(&root, "A-Missing", None);
        let unreadable = root.join("runners/A-Unreadable");
        std::fs::create_dir_all(unreadable.join("version")).unwrap();

        let profile = build_steam_profile(
            &game_root,
            &[older, older_alias, newest.clone(), missing, unreadable],
        )
        .unwrap();
        assert_eq!(
            PathBuf::from(&profile.runner),
            newest.canonicalize().unwrap()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn build_steam_profile_breaks_runner_timestamp_ties_lexicographically() {
        let root = temp_root("steam-runner-tie");
        let game_root = steam_game_root(&root);
        steam_prefix(&root);
        let lex_first = runner(&root, "A-Proton", Some("1712345678"));
        let lex_last = runner(&root, "Z-Proton", Some("1712345678"));

        let profile = build_steam_profile(&game_root, &[lex_last, lex_first.clone()]).unwrap();
        assert_eq!(
            PathBuf::from(&profile.runner),
            lex_first.canonicalize().unwrap()
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn build_steam_profile_rejects_missing_exe_with_localized_error() {
        let root = temp_root("steam-missing-exe");
        let game_root = root.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        steam_prefix(&root);
        let runner = runner(&root, "GE-Proton11-12", Some("1712345678"));

        let error = build_steam_profile(&game_root, &[runner]).unwrap_err();
        assert!(
            error.to_lowercase().contains("executable"),
            "missing exe error: {error}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn build_steam_profile_rejects_missing_prefix_with_localized_error() {
        let root = temp_root("steam-missing-prefix");
        let game_root = steam_game_root(&root);
        let runner = runner(&root, "GE-Proton11-12", Some("1712345678"));

        let error = build_steam_profile(&game_root, &[runner]).unwrap_err();
        assert!(
            error.to_lowercase().contains("prefix"),
            "missing prefix error: {error}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn build_steam_profile_rejects_missing_runner_with_localized_error() {
        let root = temp_root("steam-missing-runner");
        let game_root = steam_game_root(&root);
        steam_prefix(&root);

        let error = build_steam_profile(&game_root, &[]).unwrap_err();
        assert!(
            error.to_lowercase().contains("runner"),
            "missing runner error: {error}"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn setup_steam_install_leaves_settings_unchanged_on_failure() {
        let root = temp_root("steam-setup-fail");
        let game_root = steam_game_root(&root);
        steam_prefix(&root);
        let mut db = Db::default();
        db.settings.game_path = Some("/old/game".into());
        db.settings.platform = Platform::Gog;
        db.settings.launch_args = "--keep".into();
        db.settings.game_profile = Some(GameProfile {
            root: "/old/game".into(),
            exe: "/old/game/Stalker2.exe".into(),
            prefix: "/old/prefix".into(),
            runner: "/old/runner".into(),
            ..GameProfile::default()
        });
        let before = serde_json::to_value(&db.settings).unwrap();

        let error = setup_steam_install(&mut db, &game_root, &[]).unwrap_err();
        assert!(
            error.to_lowercase().contains("runner"),
            "missing runner error: {error}"
        );
        assert_eq!(serde_json::to_value(&db.settings).unwrap(), before);
        assert_eq!(db.version, 2);
        assert_eq!(db.active_profile, "Default");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn setup_steam_install_sets_steam_path_platform_and_profile() {
        let root = temp_root("steam-setup-ok");
        let game_root = steam_game_root(&root);
        let prefix = steam_prefix(&root);
        let runner = runner(&root, "GE-Proton11-12", Some("1712345678"));
        let mut db = Db::default();
        db.settings.launch_args = "--keep".into();

        setup_steam_install(&mut db, &game_root, &[runner.clone()]).unwrap();
        let game_root = game_root.canonicalize().unwrap();
        let prefix = prefix.canonicalize().unwrap();
        let runner = runner.canonicalize().unwrap();
        assert_eq!(
            db.settings.game_path,
            Some(game_root.to_string_lossy().into_owned())
        );
        assert_eq!(db.settings.platform, Platform::Steam);
        assert_eq!(db.settings.launch_args, "--keep");
        let profile = db.settings.game_profile.as_ref().unwrap();
        assert_eq!(profile.root, game_root.to_string_lossy());
        assert_eq!(
            PathBuf::from(&profile.exe),
            game_root.join("Stalker2.exe").canonicalize().unwrap()
        );
        assert_eq!(PathBuf::from(&profile.prefix), prefix);
        assert_eq!(PathBuf::from(&profile.runner), runner);
        assert_eq!(db.version, 2);
        assert_eq!(db.active_profile, "Default");
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn steam_launch_spec_redirects_null_saves_to_steam_without_touching_disk() {
        let base =
            std::env::temp_dir().join(format!("s2mm-launch-redirect-{}", uuid::Uuid::new_v4()));
        let prefix = base.join("steamapps/compatdata/1643320");
        let local = prefix.join("pfx/drive_c/users/steamuser/AppData/Local");
        std::fs::create_dir_all(&local).unwrap();
        let game_root = base.join("games/Stalker 2");
        std::fs::create_dir_all(&game_root).unwrap();
        let profile = GameProfile {
            root: game_root.to_string_lossy().into_owned(),
            exe: game_root
                .join("Stalker2.exe")
                .to_string_lossy()
                .into_owned(),
            prefix: prefix.to_string_lossy().into_owned(),
            runner: "/home/player/proton".into(),
            ..GameProfile::default()
        };
        let spec = launch_spec_with_client_root(
            Path::new("/usr/bin/umu-run"),
            &profile,
            Platform::Steam,
            None,
            "",
            BTreeMap::new(),
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
            None,
        )
        .unwrap();
        let expected = format!(
            "{}={}",
            crate::game::null_save_games(&local).display(),
            crate::game::steam_save_games(&local).display()
        );
        assert_eq!(spec.env.get("S2MM_VFS_REDIRECTS"), Some(&expected));
        assert!(
            !crate::game::saved_dir_at(&local).exists(),
            "launch spec must not create save directories"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn non_steam_launch_spec_has_no_save_redirects_or_directory_changes() {
        let base =
            std::env::temp_dir().join(format!("s2mm-launch-no-redirect-{}", uuid::Uuid::new_v4()));
        let prefix = base.join("wineprefix");
        let local = prefix.join("drive_c/users/steamuser/AppData/Local");
        std::fs::create_dir_all(&local).unwrap();
        let game_root = base.join("games/Stalker 2");
        std::fs::create_dir_all(&game_root).unwrap();
        let vfs = || VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        };
        for platform in [
            Platform::Gog,
            Platform::GamePass,
            Platform::Epic,
            Platform::Unknown,
        ] {
            let profile = GameProfile {
                root: game_root.to_string_lossy().into_owned(),
                exe: game_root
                    .join("Stalker2.exe")
                    .to_string_lossy()
                    .into_owned(),
                prefix: prefix.to_string_lossy().into_owned(),
                runner: "/home/player/proton".into(),
                env: BTreeMap::from([("S2MM_VFS_REDIRECTS".into(), "stale=/tmp/redirect".into())]),
                ..GameProfile::default()
            };
            let spec = launch_spec_with_client_root(
                Path::new("/usr/bin/umu-run"),
                &profile,
                platform,
                None,
                "",
                BTreeMap::new(),
                vfs(),
                None,
            )
            .unwrap();
            assert!(
                !spec.env.contains_key("S2MM_VFS_REDIRECTS"),
                "unexpected save redirects for {platform:?}: {:?}",
                spec.env.get("S2MM_VFS_REDIRECTS")
            );
            assert!(
                !local.join("Stalker2").exists(),
                "non-Steam launch spec must not create save directories"
            );
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn tool_launch_spec_does_not_add_save_redirects() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/games/SteamLibrary/steamapps/compatdata/1643320".into(),
            runner: "/home/player/GE-Proton11-12".into(),
            env: BTreeMap::from([("S2MM_VFS_REDIRECTS".into(), "stale=/tmp/redirect".into())]),
            ..GameProfile::default()
        };
        let spec = tool_launch_spec_with_client_root(
            Some(Path::new("/usr/bin/umu-run")),
            &profile,
            Platform::Steam,
            None,
            Path::new("/games/Stalker 2/Tools/ISL Configurator.exe"),
            "",
            Some(Path::new("/games/Stalker 2/Tools")),
            VfsPaths {
                data: Path::new("/data"),
                upper: Path::new("/data/overwrite"),
                layer: Path::new("/data/merged"),
            },
        )
        .unwrap();
        assert!(!spec.env.contains_key("S2MM_VFS_REDIRECTS"));
    }
}
