//! Launch external executables in the game's Wine prefix (Lutris) or natively.

use crate::game::{self, GameInfo};
use crate::model::{Platform, Tool};
use crate::{lutris, tr, util};
use anyhow::{bail, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

fn extension(path: &Path) -> String {
    path.extension().map(|ext| ext.to_string_lossy().to_ascii_lowercase()).unwrap_or_default()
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

fn windows_path(prefix: &Path, path: &Path) -> String {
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

pub fn command(tool: &Tool, game: &GameInfo) -> Result<Command> {
    let path = validated_path(&tool.path)?;
    let args = split_args(&tool.args);
    let work_dir = tool
        .work_dir
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(expand_path)
        .unwrap_or_else(|| path.parent().unwrap_or(Path::new(".")).to_path_buf());
    if !work_dir.is_absolute() {
        bail!(tr!(
            "The working directory must be absolute: {}",
            "Рабочая папка должна быть абсолютной: {}",
            work_dir.display()
        ));
    }
    if !work_dir.is_dir() {
        bail!(tr!(
            "Working directory not found: {}",
            "Рабочая папка не найдена: {}",
            work_dir.display()
        ));
    }
    let ext = extension(&path);

    if ext == "sh" {
        let mut command = util::external_command("sh");
        command
            .arg(&path)
            .args(&args)
            .current_dir(&work_dir);
        return Ok(command);
    }

    let runtime = lutris::runtime_for_root(&game.root())?;
    let Some(runtime) = runtime else {
        if game.platform == Platform::Steam {
            bail!(tr!(
                "Steam Proton tools are not supported yet. Use a Lutris Wine prefix.",
                "Инструменты Steam Proton пока не поддерживаются. Используйте Wine-префикс Lutris."
            ));
        }
        bail!(tr!(
            "No Lutris Wine prefix was found for this external tool.",
            "Для этого внешнего инструмента не найден Wine-префикс Lutris."
        ));
    };

    let prefix = game::effective_prefix(&runtime.prefix);
    let mut command = util::external_command(&runtime.wine);
    command.env("WINEPREFIX", &prefix);
    if ext == "exe" {
        command.arg(&path);
    } else {
        command.arg("cmd").arg("/c").arg(windows_path(&prefix, &path));
    }
    command
        .args(&args)
        .current_dir(&work_dir);
    lutris::sanitize(&mut command);
    Ok(command)
}

#[cfg(test)]
mod tests {
    use super::*;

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
            windows_path(Path::new("/prefix"), Path::new("/prefix/drive_c/Games/My Tool/tool.bat")),
            r"C:\Games\My Tool\tool.bat"
        );
        assert_eq!(windows_path(Path::new("/prefix"), Path::new("/opt/tool.exe")), r"Z:\opt\tool.exe");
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
