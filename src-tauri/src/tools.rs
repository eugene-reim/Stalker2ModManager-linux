//! Launch external executables in the game's Wine prefix (Lutris) or natively.

use crate::game::GameInfo;
use crate::model::{LaunchMethod, Platform, Settings, Tool};
use crate::{lutris, tr, util};
use anyhow::{bail, Context, Result};
use std::path::{Path, PathBuf};
use std::process::Stdio;
#[cfg(windows)]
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
            "Der Pfad muss absolut sein: {}",
            "The path must be absolute: {}",
            "Путь должен быть абсолютным: {}",
            path.display()
        ));
    }
    if !path.is_file() {
        bail!(tr!(
            "Programmdatei nicht gefunden: {}",
            "Program file not found: {}",
            "Файл программы не найден: {}",
            path.display()
        ));
    }
    if !matches!(extension(&path).as_str(), "exe" | "bat" | "cmd" | "sh") {
        bail!(tr!(
            "Nur .exe, .bat, .cmd und .sh werden unterstützt.",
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

#[cfg(not(windows))]
fn windows_path(prefix: &Path, path: &Path) -> String {
    let prefix = prefix.canonicalize().unwrap_or_else(|_| prefix.to_path_buf());
    let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    let drive_c = prefix.join("drive_c");
    if let Ok(relative) = path.strip_prefix(&drive_c) {
        format!("C:\\{}", relative.to_string_lossy().replace('/', "\\"))
    } else {
        let relative = path.strip_prefix(Path::new("/")).unwrap_or(&path);
        format!("Z:\\{}", relative.to_string_lossy().replace('/', "\\"))
    }
}

pub fn launch(tool: &Tool, game: &GameInfo, settings: &Settings) -> Result<()> {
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
            "Der Arbeitsordner muss absolut sein: {}",
            "The working directory must be absolute: {}",
            "Рабочая папка должна быть абсолютной: {}",
            work_dir.display()
        ));
    }
    if !work_dir.is_dir() {
        bail!(tr!(
            "Arbeitsordner nicht gefunden: {}",
            "Working directory not found: {}",
            "Рабочая папка не найдена: {}",
            work_dir.display()
        ));
    }
    let ext = extension(&path);

    #[cfg(windows)]
    {
        let _ = (game, settings);
        let mut command = match ext.as_str() {
            "bat" | "cmd" => {
                let mut command = Command::new("cmd");
                command.arg("/C").arg(&path);
                command
            }
            "sh" => bail!(tr!(
                "Shell-Skripte werden unter Windows nicht unterstützt.",
                "Shell scripts are not supported on Windows.",
                "Shell-скрипты не поддерживаются в Windows."
            )),
            _ => Command::new(&path),
        };
        command
            .args(&args)
            .current_dir(&work_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
            .spawn()
            .context(tr!(
                "Tool konnte nicht gestartet werden.",
                "Could not start the tool.",
                "Не удалось запустить инструмент."
            ))?;
        return Ok(());
    }

    #[cfg(not(windows))]
    {
        if ext == "sh" {
            let mut command = util::external_command("sh");
            command
                .arg(&path)
                .args(&args)
                .current_dir(&work_dir)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            command.spawn().context(tr!(
                "Tool konnte nicht gestartet werden.",
                "Could not start the tool.",
                "Не удалось запустить инструмент."
            ))?;
            return Ok(());
        }

        let runtime = lutris::runtime_for_root(&game.root())?;
        let Some(runtime) = runtime else {
            if game.platform == Platform::Steam {
                bail!(tr!(
                    "Steam-Proton-Tools werden noch nicht unterstützt. Starte das Tool unter Windows oder nutze Lutris.",
                    "Steam Proton tools are not supported yet. Run the tool on Windows or use Lutris.",
                    "Инструменты Steam Proton пока не поддерживаются. Запустите инструмент в Windows или используйте Lutris."
                ));
            }
            if settings.launch_method == LaunchMethod::Lutris {
                bail!(tr!(
                    "Die Lutris-Konfiguration für dieses Spiel wurde nicht gefunden.",
                    "The Lutris configuration for this game was not found.",
                    "Конфигурация Lutris для этой игры не найдена."
                ));
            }
            bail!(tr!(
                "Kein Wine-Präfix gefunden. Wähle in den Einstellungen „Über Lutris“ oder starte das Tool unter Windows.",
                "No Wine prefix was found. Choose “Via Lutris” in Settings or run the tool on Windows.",
                "Wine-префикс не найден. Выберите «Через Lutris» в настройках или запустите инструмент в Windows."
            ));
        };

        let mut command = util::external_command(&runtime.wine);
        command.env("WINEPREFIX", &runtime.prefix);
        if ext == "exe" {
            command.arg(&path);
        } else {
            command.arg("cmd").arg("/c").arg(windows_path(&runtime.prefix, &path));
        }
        command
            .args(&args)
            .current_dir(&work_dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        lutris::sanitize(&mut command);
        command
            .spawn()
            .context(tr!(
                "Tool konnte nicht über Wine gestartet werden.",
                "Could not start the tool through Wine.",
                "Не удалось запустить инструмент через Wine."
            ))?;
        return Ok(());
    }

    #[allow(unreachable_code)]
    Ok(())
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

    #[cfg(not(windows))]
    #[test]
    fn converts_paths_to_wine_names() {
        assert_eq!(
            windows_path(Path::new("/prefix"), Path::new("/prefix/drive_c/Games/My Tool/tool.bat")),
            r"C:\Games\My Tool\tool.bat"
        );
        assert_eq!(windows_path(Path::new("/prefix"), Path::new("/opt/tool.exe")), r"Z:\opt\tool.exe");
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
