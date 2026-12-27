//! Launch external tools through the saved Proton profile or natively.

use crate::game::{self, GameInfo};
use crate::model::{GameProfile, Settings, Tool};
use crate::{launcher, tr};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

pub(crate) fn extension(path: &Path) -> String {
    path.extension()
        .map(|ext| ext.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default()
}

pub fn expand_path(value: &str) -> PathBuf {
    let value = value.trim();
    if let Some(rest) = value.strip_prefix("~/") {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(rest);
        }
    }
    PathBuf::from(value)
}

pub fn validated_path(value: &str) -> Result<PathBuf> {
    let path = expand_path(value);
    if !path.is_absolute() {
        bail!(tr!(
            "The path must be absolute: {}",
            "Путь должен быть абсолютным: {}",
            path.display()
        ));
    }
    if !path.is_file() {
        bail!(tr!(
            "Program file not found: {}",
            "Файл программы не найден: {}",
            path.display()
        ));
    }
    if !matches!(extension(&path).as_str(), "exe" | "bat" | "cmd" | "sh") {
        bail!(tr!(
            "Only .exe, .bat, .cmd and .sh files are supported.",
            "Поддерживаются только файлы .exe, .bat, .cmd и .sh."
        ));
    }
    Ok(path)
}

/// Splits an argument string into argv without invoking a shell. Single and
/// double quotes group words; backslashes are left untouched so Windows paths
/// such as `C:\Tools\x.exe` survive.
pub fn split_args(input: &str) -> Vec<String> {
    let mut args = Vec::new();
    let mut current = String::new();
    let mut quote: Option<char> = None;
    let mut started = false;
    for ch in input.chars() {
        if let Some(active) = quote {
            if ch == active {
                quote = None;
            } else {
                current.push(ch);
            }
            started = true;
            continue;
        }
        match ch {
            '"' | '\'' => {
                quote = Some(ch);
                started = true;
            }
            c if c.is_whitespace() => {
                if started {
                    args.push(std::mem::take(&mut current));
                    started = false;
                }
            }
            c => {
                current.push(c);
                started = true;
            }
        }
    }
    if started {
        args.push(current);
    }
    args
}

pub(crate) fn windows_path(prefix: &Path, path: &Path) -> String {
    let prefix = game::effective_prefix(prefix);
    let prefix = prefix.canonicalize().unwrap_or(prefix);
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let drive_c = prefix.join("drive_c");
    if let Ok(relative) = path.strip_prefix(&drive_c) {
        format!("C:\\{}", relative.to_string_lossy().replace('/', "\\"))
    } else {
        let relative = path.strip_prefix(Path::new("/")).unwrap_or(&path);
        format!("Z:\\{}", relative.to_string_lossy().replace('/', "\\"))
    }
}

pub fn command(
    tool: &Tool,
    game: &GameInfo,
    settings: &Settings,
    data: &Path,
    overwrite: &Path,
) -> Result<Command> {
    command_with_umu(tool, game, settings, data, overwrite, |profile| {
        launcher::proton_umu(profile, true)
    })
}

fn command_with_umu(
    tool: &Tool,
    game: &GameInfo,
    settings: &Settings,
    data: &Path,
    overwrite: &Path,
    resolve_umu: impl FnOnce(&GameProfile) -> Result<PathBuf>,
) -> Result<Command> {
    let path = validated_path(&tool.path)?;
    let work_dir = tool
        .work_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(expand_path);
    if let Some(dir) = &work_dir {
        if !dir.is_absolute() {
            bail!(tr!(
                "The working directory must be absolute: {}",
                "Рабочая папка должна быть абсолютной: {}",
                dir.display()
            ));
        }
        if !dir.is_dir() {
            bail!(tr!(
                "Working directory not found: {}",
                "Рабочая папка не найдена: {}",
                dir.display()
            ));
        }
    }
    let profile = launcher::saved_profile(game, settings)?;
    let umu = if extension(&path) == "sh" {
        None
    } else {
        Some(resolve_umu(profile)?)
    };
    let merged = crate::staging::farm::layers_root(data).join("merged");
    let spec = launcher::tool_launch_spec(
        umu.as_deref(),
        profile,
        game.platform,
        &path,
        &tool.args,
        work_dir.as_deref(),
        launcher::VfsPaths {
            data,
            upper: overwrite,
            layer: &merged,
        },
    )?;
    Ok(spec.command())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;
    use std::collections::BTreeMap;
    use std::os::unix::fs::PermissionsExt;

    struct ToolFixture {
        base: PathBuf,
        game: GameInfo,
        game_root: PathBuf,
        prefix: PathBuf,
        runner: PathBuf,
        data: PathBuf,
        overwrite: PathBuf,
        work: PathBuf,
        settings: Settings,
    }

    fn fixture(label: &str) -> ToolFixture {
        let base =
            std::env::temp_dir().join(format!("s2mm-tools-{label}-{}", uuid::Uuid::new_v4()));
        let game_root = base.join("game");
        std::fs::create_dir_all(game_root.join("Stalker2/Content/Paks")).unwrap();
        let exe = game_root.join("Stalker2.exe");
        std::fs::write(&exe, b"").unwrap();
        let prefix = base.join("prefix");
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        let runner = base.join("GE-Proton11-12");
        std::fs::create_dir_all(&runner).unwrap();
        let proton = runner.join("proton");
        std::fs::write(&proton, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&proton, std::fs::Permissions::from_mode(0o755)).unwrap();
        let data = base.join("data");
        let overwrite = data.join("overwrite");
        std::fs::create_dir_all(&overwrite).unwrap();
        let work = base.join("work");
        std::fs::create_dir_all(&work).unwrap();
        let profile = GameProfile {
            root: game_root.to_string_lossy().into_owned(),
            exe: exe.to_string_lossy().into_owned(),
            prefix: prefix.to_string_lossy().into_owned(),
            runner: runner.to_string_lossy().into_owned(),
            env: BTreeMap::from([("TOOL_FLAG".into(), "on".into())]),
            overrides: BTreeMap::from([("dwmapi".into(), "n,b".into())]),
            ..GameProfile::default()
        };
        let settings = Settings {
            platform: Platform::Gog,
            game_profile: Some(profile.clone()),
            ..Settings::default()
        };
        let game = GameInfo {
            path: game_root.to_string_lossy().into_owned(),
            platform: Platform::Gog,
            valid: true,
            binaries_dir: "Stalker2/Binaries/Win64".into(),
            mods_dir: "Stalker2/Content/Paks/~mods".into(),
            ue4ss_mods_dir: "Stalker2/Binaries/Win64/ue4ss/Mods".into(),
            ue4ss_installed: false,
            exe: None,
            config_dir: None,
            build: None,
        };
        ToolFixture {
            base,
            game,
            game_root,
            prefix,
            runner,
            data,
            overwrite,
            work,
            settings,
        }
    }

    fn command_env(command: &Command) -> BTreeMap<String, String> {
        command
            .get_envs()
            .filter_map(|(key, value)| {
                Some((
                    key.to_string_lossy().into_owned(),
                    value?.to_string_lossy().into_owned(),
                ))
            })
            .collect()
    }

    #[test]
    fn command_runs_sh_tool_natively_without_proton_runtime_and_uses_vfs_layout() {
        let f = fixture("sh-command");
        let mut settings = f.settings.clone();
        settings.game_profile.as_mut().unwrap().runner =
            f.base.join("missing-proton").to_string_lossy().into_owned();
        let script = f.base.join("host tools/run.sh");
        std::fs::create_dir_all(script.parent().unwrap()).unwrap();
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let tool = Tool {
            id: "t1".into(),
            name: "Run".into(),
            path: script.to_string_lossy().into_owned(),
            args: r#"--flag "two words""#.into(),
            work_dir: Some(f.work.to_string_lossy().into_owned()),
        };
        let command = command(&tool, &f.game, &settings, &f.data, &f.overwrite).unwrap();
        assert_eq!(command.get_program(), "sh");
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            args,
            [
                script.to_string_lossy().into_owned(),
                "--flag".into(),
                "two words".into()
            ]
        );
        assert_eq!(command.get_current_dir(), Some(f.work.as_path()));
        let env = command_env(&command);
        assert_eq!(env["TOOL_FLAG"], "on");
        assert_eq!(env["WINEDLLOVERRIDES"], "dwmapi=n,b");
        assert_eq!(env["WINEPREFIX"], f.prefix.to_string_lossy());
        assert_eq!(
            env["PROTONPATH"],
            settings.game_profile.as_ref().unwrap().runner
        );
        assert_eq!(env["PROTON_VERB"], "waitforexitandrun");
        assert_eq!(
            env["LD_PRELOAD"],
            format!(
                "{}/vfs/s2mm-vfs.so:{}/vfs/s2mm-vfs32.so",
                f.data.display(),
                f.data.display()
            )
        );
        assert_eq!(env["S2MM_VFS_ROOT"], f.game_root.to_string_lossy());
        assert_eq!(env["S2MM_VFS_UPPER"], f.overwrite.to_string_lossy());
        assert_eq!(
            env["S2MM_VFS_LAYER"],
            f.data.join("vfs/layers/merged").to_string_lossy()
        );
        assert!(!env.contains_key("GAMEID"));
        let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        for expected in [
            f.data.to_string_lossy().into_owned(),
            f.game_root.to_string_lossy().into_owned(),
            script.parent().unwrap().to_string_lossy().into_owned(),
            f.work.to_string_lossy().into_owned(),
        ] {
            assert!(
                shared.contains(&expected),
                "missing {expected} in {shared:?}"
            );
        }
        let command = command_with_umu(&tool, &f.game, &settings, &f.data, &f.overwrite, |_| {
            panic!("umu resolution must not run for .sh tools")
        })
        .unwrap();
        assert_eq!(command.get_program(), "sh");
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_dispatches_windows_tools_through_proton_with_fake_umu() {
        let f = fixture("proton-command");
        let fake_umu = f.base.join("bin/umu-run");
        std::fs::create_dir_all(fake_umu.parent().unwrap()).unwrap();
        std::fs::write(&fake_umu, "#!/bin/sh\nexit 0\n").unwrap();
        std::fs::set_permissions(&fake_umu, std::fs::Permissions::from_mode(0o755)).unwrap();
        let proton_dir = f.game_root.join("Tools");
        std::fs::create_dir_all(&proton_dir).unwrap();
        let exe_tool = proton_dir.join("tool.exe");
        std::fs::write(&exe_tool, b"MZ").unwrap();
        let command = command_with_umu(
            &Tool {
                id: "exe".into(),
                name: "Exe".into(),
                path: exe_tool.to_string_lossy().into_owned(),
                args: "--x".into(),
                work_dir: None,
            },
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
            |_| Ok(fake_umu.clone()),
        )
        .unwrap();
        assert_eq!(command.get_program(), fake_umu.as_os_str());
        let args = command
            .get_args()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>();
        assert_eq!(
            args,
            [exe_tool.to_string_lossy().into_owned(), "--x".into()]
        );
        assert_eq!(command.get_current_dir(), Some(proton_dir.as_path()));
        let env = command_env(&command);
        assert_eq!(env["TOOL_FLAG"], "on");
        assert_eq!(env["WINEDLLOVERRIDES"], "dwmapi=n,b");
        assert_eq!(env["PROTONPATH"], f.runner.to_string_lossy());
        assert_eq!(
            env["S2MM_VFS_LAYER"],
            f.data.join("vfs/layers/merged").to_string_lossy()
        );
        let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
            .split(':')
            .map(str::to_string)
            .collect::<Vec<_>>();
        assert!(
            shared.contains(&proton_dir.to_string_lossy().into_owned()),
            "missing program directory in {shared:?}"
        );

        for ext in ["bat", "cmd"] {
            let tool_file = proton_dir.join(format!("tool.{ext}"));
            std::fs::write(&tool_file, b"@echo off\n").unwrap();
            let win_work = f.base.join("windows work");
            std::fs::create_dir_all(&win_work).unwrap();
            let command = command_with_umu(
                &Tool {
                    id: ext.into(),
                    name: ext.into(),
                    path: tool_file.to_string_lossy().into_owned(),
                    args: "--x".into(),
                    work_dir: Some(win_work.to_string_lossy().into_owned()),
                },
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                |_| Ok(fake_umu.clone()),
            )
            .unwrap();
            assert_eq!(command.get_program(), fake_umu.as_os_str());
            let args = command
                .get_args()
                .map(|arg| arg.to_string_lossy().into_owned())
                .collect::<Vec<_>>();
            assert_eq!(
                args,
                [
                    "cmd".to_string(),
                    "/c".to_string(),
                    windows_path(&f.prefix, &tool_file),
                    "--x".to_string()
                ]
            );
            assert_eq!(command.get_current_dir(), Some(win_work.as_path()));
            let env = command_env(&command);
            assert_eq!(env["WINEDLLOVERRIDES"], "dwmapi=n,b");
            let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
                .split(':')
                .map(str::to_string)
                .collect::<Vec<_>>();
            assert!(
                shared.contains(&win_work.to_string_lossy().into_owned()),
                "missing work directory in {shared:?}"
            );
        }
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn command_validates_host_program_and_work_dir_paths() {
        let f = fixture("validate-command");
        let fake_umu = f.base.join("bin/umu-run");
        let tool = |path: String, work_dir: Option<String>| Tool {
            id: "t".into(),
            name: "T".into(),
            path,
            args: String::new(),
            work_dir,
        };
        let relative = command(
            &tool("relative/tool.sh".into(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
        )
        .err()
        .expect("relative program path must be rejected");
        assert!(
            relative.to_string().contains("must be absolute"),
            "relative program error: {relative:#}"
        );
        let missing = f.base.join("missing.sh");
        let error = command(
            &tool(missing.to_string_lossy().into_owned(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
        )
        .err()
        .expect("missing program file must be rejected");
        assert!(
            error.to_string().contains("Program file not found"),
            "missing program error: {error:#}"
        );
        let txt = f.base.join("tool.txt");
        std::fs::write(&txt, b"x").unwrap();
        let error = command(
            &tool(txt.to_string_lossy().into_owned(), None),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
        )
        .err()
        .expect("unsupported tool extension must be rejected");
        assert!(
            error
                .to_string()
                .contains("Only .exe, .bat, .cmd and .sh files are supported."),
            "unsupported extension error: {error:#}"
        );
        let script = f.base.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\nexit 0\n").unwrap();
        let missing_work = f.base.join("missing-work-dir");
        let error = command(
            &tool(
                script.to_string_lossy().into_owned(),
                Some(missing_work.to_string_lossy().into_owned()),
            ),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
        )
        .err()
        .expect("missing working directory must be rejected");
        assert!(
            error.to_string().contains("Working directory not found"),
            "missing work dir error: {error:#}"
        );
        let relative_work = command(
            &tool(
                script.to_string_lossy().into_owned(),
                Some("relative/work".into()),
            ),
            &f.game,
            &f.settings,
            &f.data,
            &f.overwrite,
        )
        .err()
        .expect("relative working directory must be rejected");
        assert!(
            relative_work.to_string().contains("must be absolute"),
            "relative work dir error: {relative_work:#}"
        );
        // The fake umu path is only used as a resolver result by seam tests.
        assert_eq!(
            command_with_umu(
                &tool(script.to_string_lossy().into_owned(), None),
                &f.game,
                &f.settings,
                &f.data,
                &f.overwrite,
                |_| Ok(fake_umu.clone()),
            )
            .unwrap()
            .get_program(),
            "sh"
        );
        std::fs::remove_dir_all(&f.base).unwrap();
    }

    #[test]
    fn splits_quoted_arguments() {
        assert_eq!(
            split_args(r#"-foo "C:\My Tools\x.exe" 'bar baz'"#),
            vec!["-foo", r"C:\My Tools\x.exe", "bar baz"]
        );
        assert_eq!(split_args(""), Vec::<String>::new());
        assert_eq!(split_args(r#""quoted only""#), vec!["quoted only"]);
    }

    #[test]
    fn converts_paths_to_wine_names() {
        assert_eq!(
            windows_path(
                Path::new("/prefix"),
                Path::new("/prefix/drive_c/Games/My Tool/tool.bat")
            ),
            r"C:\Games\My Tool\tool.bat"
        );
        assert_eq!(
            windows_path(Path::new("/prefix"), Path::new("/opt/tool.exe")),
            r"Z:\opt\tool.exe"
        );
    }

    #[test]
    fn converts_paths_inside_compatdata_prefix_drive_c() {
        let base = std::env::temp_dir().join(format!("s2mm-tools-prefix-{}", uuid::Uuid::new_v4()));
        let compat = base.join("steamapps/compatdata/1643320");
        let tool = compat.join("pfx/drive_c/Games/My Tool/tool.bat");
        std::fs::create_dir_all(tool.parent().unwrap()).unwrap();
        std::fs::write(&tool, b"@echo off\n").unwrap();
        assert_eq!(windows_path(&compat, &tool), r"C:\Games\My Tool\tool.bat");
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn validates_existing_supported_files() {
        let dir = std::env::temp_dir().join(format!("s2mm-tools-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("tool.exe");
        let txt = dir.join("tool.txt");
        std::fs::write(&exe, b"x").unwrap();
        std::fs::write(&txt, b"x").unwrap();
        assert_eq!(validated_path(exe.to_str().unwrap()).unwrap(), exe);
        assert!(validated_path(txt.to_str().unwrap()).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
