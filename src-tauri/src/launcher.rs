use crate::game::{GameInfo, STEAM_APP_ID};
use crate::model::{GameProfile, LaunchMethod, Platform, Settings};
use crate::{lutris, overlay::vfs, tr, util};
use anyhow::{anyhow, bail, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub enum Target<'a> {
    Steam,
    Proton { profile: &'a GameProfile, umu: PathBuf },
}

pub(crate) fn uses_steam(method: LaunchMethod, platform: Platform) -> bool {
    method == LaunchMethod::Steam || (method == LaunchMethod::Auto && platform == Platform::Steam)
}

pub fn target<'a>(game: &GameInfo, settings: &'a Settings, use_vfs: bool) -> Result<Target<'a>> {
    if uses_steam(settings.launch_method, game.platform) {
        return Ok(Target::Steam);
    }

    let profile = settings.game_profile.as_ref().ok_or_else(|| {
        anyhow!(tr!(
            "Set up a Proton profile in Launch settings.",
            "Настройте профиль Proton в настройках запуска."
        ))
    })?;
    validate_profile(profile, game)?;
    if !Path::new(&profile.runner).is_absolute() || !lutris::proton_script_ready(Path::new(&profile.runner)) {
        bail!(tr!(
            "Select a compatible Proton installation in Launch settings.",
            "Выберите совместимую установку Proton в настройках запуска."
        ));
    }
    let gamescope = ["XDG_CURRENT_DESKTOP", "XDG_SESSION_DESKTOP"]
        .iter()
        .any(|key| std::env::var(key).as_deref() == Ok("gamescope"));
    if use_vfs && gamescope {
        bail!(tr!(
            "umu removes the VFS in a Gamescope session. Start S2MM from a desktop session to use the overlay.",
            "umu отключает VFS в сессии Gamescope. Запустите S2MM из обычной сессии рабочего стола."
        ));
    }
    let umu = find_umu().ok_or_else(|| {
        anyhow!(tr!(
            "Install umu-launcher to run the game with Proton.",
            "Для запуска игры через Proton установите umu-launcher."
        ))
    })?;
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
    if !Path::new(&profile.prefix).is_absolute() || !Path::new(&profile.prefix).join("drive_c").is_dir() {
        bail!(tr!(
            "Select an existing Wine prefix (the folder containing drive_c).",
            "Выберите существующий префикс Wine — папку с drive_c."
        ));
    }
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

pub fn steam_url(args: &str) -> String {
    let args = args.trim();
    if args.is_empty() {
        format!("steam://rungameid/{STEAM_APP_ID}")
    } else {
        format!("steam://run/{STEAM_APP_ID}//{args}/")
    }
}

#[derive(Debug, Serialize)]
pub struct LaunchSpec {
    pub argv: Vec<String>,
    pub cwd: PathBuf,
    pub env: BTreeMap<String, String>,
}

impl LaunchSpec {
    pub fn command(&self) -> Command {
        let mut command = util::external_command(&self.argv[0]);
        command.args(&self.argv[1..]).current_dir(&self.cwd).envs(&self.env).process_group(0);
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
    args: &str,
    dll_overrides: BTreeMap<String, String>,
    overlay: Option<VfsPaths<'_>>,
) -> Result<LaunchSpec> {
    let game = Path::new(&profile.root);
    let prefix = Path::new(&profile.prefix);
    let exe = Path::new(&profile.exe);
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
    env.insert("WINEPREFIX".into(), profile.prefix.clone());
    env.insert("PROTONPATH".into(), profile.runner.clone());
    // Keep ownership of the staged run until Proton's Wine session exits.
    env.insert("PROTON_VERB".into(), "waitforexitandrun".into());

    if let Some(paths) = overlay {
        let mut shared_paths = vec![paths.data.to_path_buf(), game.to_path_buf()];
        let extra = env.get("PRESSURE_VESSEL_FILESYSTEMS_RW").cloned().or_else(|| std::env::var("PRESSURE_VESSEL_FILESYSTEMS_RW").ok());
        if let Some(extra) = extra {
            shared_paths.extend(std::env::split_paths(&extra).filter(|path| !path.as_os_str().is_empty()));
        }
        let shared_paths = std::env::join_paths(shared_paths)?;
        env.insert("PRESSURE_VESSEL_FILESYSTEMS_RW".into(), shared_paths.to_string_lossy().into_owned());
        env.insert("LD_PRELOAD".into(), vfs::shim_path(paths.data).to_string_lossy().into_owned());
        env.insert("S2MM_VFS_ROOT".into(), profile.root.clone());
        env.insert("S2MM_VFS_UPPER".into(), paths.upper.to_string_lossy().into_owned());
        env.insert("S2MM_VFS_LAYER".into(), paths.layer.to_string_lossy().into_owned());
        env.insert("S2MM_VFS_ALIAS".into(), vfs::aliases(prefix, game).join("|"));
        env.insert("S2MM_VFS_PASSTHROUGH".into(), "*.log|*.dmp".into());
    }

    let mut argv = vec![umu.to_string_lossy().into_owned(), profile.exe.clone()];
    argv.extend(crate::tools::split_args(args));
    Ok(LaunchSpec { argv, cwd: exe.parent().unwrap_or(game).to_path_buf(), env })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn auto_only_uses_steam_for_steam_installations() {
        let settings = Settings::default();
        assert!(matches!(target(&game(Platform::Steam), &settings, true), Ok(Target::Steam)));
        assert!(target(&game(Platform::Gog), &settings, true).is_err());
        assert!(target(&game(Platform::Unknown), &settings, false).is_err());
    }

    #[test]
    fn launch_spec_uses_umu_merges_dlls_and_only_adds_vfs_when_requested() {
        let profile = GameProfile {
            root: "/games/Stalker 2".into(),
            exe: "/games/Stalker 2/Stalker2.exe".into(),
            prefix: "/home/player/prefix".into(),
            runner: "/home/player/proton".into(),
            overrides: BTreeMap::from([("dwmapi".into(), "b".into()), ("version".into(), "n,b".into())]),
            ..GameProfile::default()
        };
        let umu = Path::new("/usr/bin/umu-run");
        let plan_overrides = BTreeMap::from([("dwmapi".into(), "n,b".into())]);
        let plain = launch_spec(umu, &profile, r#"--name "two words""#, plan_overrides.clone(), None).unwrap();
        let vfs = launch_spec(umu, &profile, r#"--name "two words""#, plan_overrides, Some(VfsPaths {
            data: Path::new("/data"),
            upper: Path::new("/data/overwrite"),
            layer: Path::new("/data/merged"),
        })).unwrap();
        assert_eq!(plain.argv, ["/usr/bin/umu-run", "/games/Stalker 2/Stalker2.exe", "--name", "two words"]);
        assert_eq!(vfs.argv, plain.argv);
        assert_eq!(plain.env["WINEPREFIX"], "/home/player/prefix");
        assert_eq!(plain.env["PROTONPATH"], "/home/player/proton");
        assert_eq!(plain.env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(plain.env["WINEDLLOVERRIDES"], "dwmapi,version=n,b");
        assert!(!plain.env.contains_key("LD_PRELOAD"));
        assert_eq!(vfs.env["LD_PRELOAD"], "/data/vfs/s2mm-vfs.so");
        assert_eq!(vfs.env["S2MM_VFS_LAYER"], "/data/merged");
    }
}
