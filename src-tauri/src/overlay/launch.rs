//! Launching a game through the overlay from outside S2MM.
//!
//! Lutris runs `system.prefix_command` before the game command, so S2MM points
//! it at a small wrapper script in its data directory. The wrapper re-executes
//! the S2MM binary as `overlay-session-exec`, which mounts the overlay when a
//! session is active and otherwise passes the command through unchanged.

use crate::overlay::session::OverlaySession;
use crate::overlay::ExecSpec;
use anyhow::{bail, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// A stale session (for example after a crash) must not wrap unrelated
/// launches. Twelve hours is longer than any realistic play session.
const MAX_AGE: Duration = Duration::from_secs(12 * 60 * 60);

#[derive(Debug, PartialEq, Eq)]
pub enum PrefixStatus {
    /// S2MM's wrapper was added.
    Set,
    /// The wrapper was already configured.
    Already,
    /// Another command is configured; S2MM never overwrites it.
    Conflict(String),
}

/// Stable path of the wrapper that Lutris calls before the game.
pub fn wrapper_path(data: &Path) -> PathBuf {
    data.join("overlay").join("s2mm-overlay-run")
}

/// The outer executable. Inside an AppImage `current_exe` points into the
/// temporary mount, so the AppImage file itself is used.
pub fn app_executable() -> Result<PathBuf> {
    if let Some(appimage) = std::env::var_os("APPIMAGE") {
        return Ok(PathBuf::from(appimage));
    }
    std::env::current_exe().context("cannot locate the S2MM executable")
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', r"'\''"))
}

/// Environment snapshot taken by the wrapper before the AppImage runtime
/// modifies `LD_LIBRARY_PATH`, `PYTHONHOME`, `PATH` and friends.
pub fn env_snapshot_path(data: &Path) -> PathBuf {
    data.join("overlay").join("original-env")
}

/// The caller's working directory, captured by the wrapper before the
/// AppImage runtime changes it to its own mount directory.
pub fn cwd_snapshot_path(data: &Path) -> PathBuf {
    data.join("overlay").join("original-cwd")
}

/// Reads and consumes the working-directory snapshot, if it is still valid.
pub fn take_cwd_snapshot(data: &Path) -> Option<std::path::PathBuf> {
    let path = cwd_snapshot_path(data);
    let text = fs::read_to_string(&path).ok()?;
    let _ = fs::remove_file(&path);
    let dir = std::path::PathBuf::from(text.trim());
    dir.is_dir().then_some(dir)
}

/// Rewrites the wrapper script so it always points at the current executable.
pub fn write_wrapper(data: &Path) -> Result<PathBuf> {
    let path = wrapper_path(data);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let app = app_executable()?;
    let script = format!(
        "#!/bin/sh\n\
         # Managed by S2MM. Runs the game inside the mod overlay when an overlay\n\
         # session is active and passes the command through otherwise.\n\
         # The AppImage runtime modifies LD_LIBRARY_PATH/PYTHONHOME/PATH; keep the\n\
         # caller's environment so Wine, umu-run and mangohud start normally.\n\
         umask 077\n\
         env -0 > {}\n\
         pwd -P > {} 2>/dev/null || true\n\
         S2MM_DATA={} exec {} overlay-session-exec \"$@\"\n",
        shell_quote(&env_snapshot_path(data).to_string_lossy()),
        shell_quote(&cwd_snapshot_path(data).to_string_lossy()),
        shell_quote(&data.to_string_lossy()),
        shell_quote(&app.to_string_lossy())
    );
    fs::write(&path, script).with_context(|| format!("write overlay wrapper {}", path.display()))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o755))?;
    }
    Ok(path)
}

/// True when an overlay session is recent and its work directory still exists.
pub fn session_active(session: &OverlaySession, now: u64) -> bool {
    if now.saturating_sub(session.started_at) > MAX_AGE.as_secs() {
        return false;
    }
    !session.work.is_empty() && Path::new(&session.work).is_dir()
}

/// Entry point for `s2mm overlay-session-exec <command...>`.
///
/// Runs the command inside the overlay when a session is active, otherwise
/// executes it unchanged (this is what makes the Lutris prefix safe to keep).
pub fn exec_session() -> Result<()> {
    let data = crate::portable_data_dir();
    let cwd = take_cwd_snapshot(&data);
    restore_environment(&data);
    let argv: Vec<String> = std::env::args().skip(2).collect();
    if argv.is_empty() {
        bail!("overlay-session-exec: missing command");
    }
    let session = OverlaySession::load(&data)?.filter(|session| session_active(session, crate::util::now()));
    if let Some(session) = session {
        // Lutris starts the game from the executable's directory; the AppImage
        // runtime replaces it with its own mount, so use the snapshot.
        let cwd = cwd
            .map(|dir| dir.to_string_lossy().into_owned())
            .unwrap_or_else(|| session.game.clone());
        let spec = ExecSpec {
            game: session.game.clone(),
            upper: session.upper,
            work: session.work,
            layers: session.layers,
            cwd,
            argv,
            env: Vec::new(),
            mounts: session.mounts.clone(),
        };
        let status = crate::overlay::ns::execute(&spec)?;
        std::process::exit(status.code().unwrap_or(1));
    }
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        if let Some(dir) = cwd {
            let _ = std::env::set_current_dir(dir);
        }
        let error = std::process::Command::new(&argv[0]).args(&argv[1..]).exec();
        return Err(error).with_context(|| format!("exec {}", argv[0]));
    }
    #[cfg(not(unix))]
    bail!("overlay-session-exec is only supported on Linux");
}

/// Replaces the AppImage-injected environment with the caller's original one.
/// Without this, `LD_LIBRARY_PATH`/`PYTHONHOME` from the AppImage break Wine,
/// `umu-run` and Proton inside the wrapper.
pub fn restore_environment(data: &Path) {
    let path = env_snapshot_path(data);
    let Ok(raw) = fs::read(&path) else { return };
    let _ = fs::remove_file(&path);
    let mut restored: Vec<(String, String)> = Vec::new();
    for entry in raw.split(|byte| *byte == 0) {
        if entry.is_empty() {
            continue;
        }
        let text = String::from_utf8_lossy(entry);
        let Some((key, value)) = text.split_once('=') else { continue };
        if key.is_empty() || key == "S2MM_DATA" {
            continue;
        }
        restored.push((key.to_string(), value.to_string()));
    }
    let current: Vec<std::ffi::OsString> = std::env::vars_os().map(|(key, _)| key).collect();
    for key in current {
        std::env::remove_var(key);
    }
    for (key, value) in restored {
        std::env::set_var(key, value);
    }
}

/// Adds `system.prefix_command` to a Lutris game config. Never overwrites a
/// different command; the previous file is kept as `<config>.s2mm-backup`.
pub fn ensure_prefix_command(config: &Path, wrapper: &Path) -> Result<PrefixStatus> {
    let text = fs::read_to_string(config).with_context(|| format!("read {}", config.display()))?;
    let value = shell_quote(&wrapper.to_string_lossy());
    let lines: Vec<&str> = text.lines().collect();

    let system = lines.iter().position(|line| line.trim_end() == "system:");
    let mut output: Vec<String> = lines.iter().map(|line| line.to_string()).collect();
    let status;

    match system {
        Some(start) => {
            let end = lines
                .iter()
                .enumerate()
                .skip(start + 1)
                .find(|(_, line)| !line.trim().is_empty() && !line.starts_with(' ') && !line.starts_with('\t'))
                .map(|(index, _)| index)
                .unwrap_or(lines.len());
            let existing = (start + 1..end).find(|&index| lines[index].trim_start().starts_with("prefix_command:"));
            match existing {
                Some(index) => {
                    let current = lines[index]
                        .split_once(':')
                        .map(|(_, value)| value.trim().trim_matches(['\'', '"']))
                        .unwrap_or("");
                    if current == wrapper.to_string_lossy() {
                        return Ok(PrefixStatus::Already);
                    }
                    if !current.is_empty() {
                        return Ok(PrefixStatus::Conflict(current.to_string()));
                    }
                    output[index] = format!("  prefix_command: {value}");
                    status = PrefixStatus::Set;
                }
                None => {
                    output.insert(start + 1, format!("  prefix_command: {value}"));
                    status = PrefixStatus::Set;
                }
            }
        }
        None => {
            if !output.last().is_some_and(|line| line.is_empty()) {
                output.push(String::new());
            }
            output.push("system:".into());
            output.push(format!("  prefix_command: {value}"));
            status = PrefixStatus::Set;
        }
    }

    let backup = PathBuf::from(format!("{}.s2mm-backup", config.display()));
    if !backup.exists() {
        fs::copy(config, &backup).with_context(|| format!("backup {}", config.display()))?;
    }
    let mut result = output.join("\n");
    result.push('\n');
    fs::write(config, result).with_context(|| format!("write {}", config.display()))?;
    Ok(status)
}

/// Removes S2MM's own wrapper from `system.prefix_command`.
///
/// Older S2MM versions routed Lutris launches through the wrapper. The VFS
/// launches Proton directly, so a leftover wrapper would make normal Lutris
/// launches depend on S2MM. Only S2MM's exact wrapper is removed; any other
/// user command is left alone.
pub fn clear_prefix_command(config: &Path, wrapper: &Path) -> Result<bool> {
    let text = fs::read_to_string(config).with_context(|| format!("read {}", config.display()))?;
    let lines: Vec<&str> = text.lines().collect();
    let Some(system) = lines.iter().position(|line| line.trim_end() == "system:") else {
        return Ok(false);
    };
    let end = lines
        .iter()
        .enumerate()
        .skip(system + 1)
        .find(|(_, line)| !line.trim().is_empty() && !line.starts_with(' ') && !line.starts_with('\t'))
        .map(|(index, _)| index)
        .unwrap_or(lines.len());
    let Some(index) = (system + 1..end).find(|&index| lines[index].trim_start().starts_with("prefix_command:")) else {
        return Ok(false);
    };
    let current = lines[index]
        .split_once(':')
        .map(|(_, value)| value.trim().trim_matches(['\'', '"']))
        .unwrap_or("");
    if current != wrapper.to_string_lossy() {
        return Ok(false);
    }
    let mut output: Vec<String> = lines
        .iter()
        .enumerate()
        .filter(|(line, _)| *line != index)
        .map(|(_, line)| line.to_string())
        .collect();
    let backup = PathBuf::from(format!("{}.s2mm-backup", config.display()));
    if !backup.exists() {
        fs::copy(config, &backup).with_context(|| format!("backup {}", config.display()))?;
    }
    let mut result = output.join("\n");
    result.push('\n');
    fs::write(config, result).with_context(|| format!("write {}", config.display()))?;
    output.clear();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("s2mm-overlay-launch-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    const CONFIG: &str = "game:\n  exe: /games/Stalker2.exe\n  prefix: /games/prefix\nsystem:\n  env: {}\nwine:\n  version: GE-Proton11-12\n";

    #[test]
    fn adds_the_prefix_command_once() {
        let dir = temp("prefix");
        let config = dir.join("game.yml");
        fs::write(&config, CONFIG).unwrap();
        let wrapper = dir.join("run");

        assert_eq!(ensure_prefix_command(&config, &wrapper).unwrap(), PrefixStatus::Set);
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains(&format!("  prefix_command: '{}'", wrapper.display())));
        assert!(text.contains("  env: {}"), "other system keys stay");
        assert!(text.contains("  version: GE-Proton11-12"));
        assert!(dir.join("game.yml.s2mm-backup").is_file());

        assert_eq!(ensure_prefix_command(&config, &wrapper).unwrap(), PrefixStatus::Already);
        assert_eq!(fs::read_to_string(&config).unwrap(), text);
        assert_eq!(text.matches("prefix_command:").count(), 1);
    }

    #[test]
    fn never_overwrites_another_command() {
        let dir = temp("conflict");
        let config = dir.join("game.yml");
        let original = CONFIG.replace("  env: {}\n", "  env: {}\n  prefix_command: gamemoderun\n");
        fs::write(&config, &original).unwrap();
        let status = ensure_prefix_command(&config, &dir.join("run")).unwrap();
        assert_eq!(status, PrefixStatus::Conflict("gamemoderun".into()));
        assert_eq!(fs::read_to_string(&config).unwrap(), original);
    }

    #[test]
    fn clears_only_its_own_prefix_command() {
        let dir = temp("clear-prefix");
        let config = dir.join("game.yml");
        let wrapper = dir.join("run");
        let with_wrapper = CONFIG.replace(
            "  env: {}\n",
            &format!("  env: {{}}\n  prefix_command: '{}'\n", wrapper.display()),
        );
        fs::write(&config, &with_wrapper).unwrap();
        assert!(clear_prefix_command(&config, &wrapper).unwrap());
        assert!(!fs::read_to_string(&config).unwrap().contains("prefix_command"));
        assert!(!clear_prefix_command(&config, &wrapper).unwrap());

        let other = CONFIG.replace("  env: {}\n", "  env: {}\n  prefix_command: gamemoderun\n");
        fs::write(&config, &other).unwrap();
        assert!(!clear_prefix_command(&config, &wrapper).unwrap());
        assert_eq!(fs::read_to_string(&config).unwrap(), other);
    }

    #[test]
    fn appends_a_system_block_when_missing() {
        let dir = temp("append");
        let config = dir.join("game.yml");
        fs::write(&config, "game:\n  exe: /games/Stalker2.exe\n").unwrap();
        assert_eq!(ensure_prefix_command(&config, &dir.join("run")).unwrap(), PrefixStatus::Set);
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("system:\n  prefix_command:"));
    }

    #[test]
    fn wrapper_quotes_paths_and_is_executable() {
        let dir = temp("wrapper");
        let path = write_wrapper(&dir).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.starts_with("#!/bin/sh"));
        assert!(text.contains("overlay-session-exec"));
        assert!(text.contains(&format!("S2MM_DATA='{}'", dir.display())));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o755);
        }
    }

    #[test]
    fn wrapper_snapshots_the_environment_before_the_appimage_runs() {
        let dir = temp("env-wrapper");
        let path = write_wrapper(&dir).unwrap();
        let text = fs::read_to_string(&path).unwrap();
        assert!(text.contains("env -0 >"));
        assert!(text.contains("pwd -P >"));
        assert!(text.contains("umask 077"));
        assert!(text.contains(&format!("S2MM_DATA='{}'", dir.display())));
    }

    #[test]
    fn stale_sessions_are_inactive() {
        let dir = temp("stale");
        let session = OverlaySession {
            game: "/game".into(),
            upper: "/upper".into(),
            work: dir.to_string_lossy().into_owned(),
            layers: vec![],
            started_at: 1,
            origins: Default::default(),
            upper_before: Default::default(),
            mounts: vec![],
            deployed: vec![],
            vfs: false,
        };
        assert!(!session_active(&session, session.started_at + MAX_AGE.as_secs() + 1));
        assert!(session_active(&session, session.started_at + 10));
        let missing = OverlaySession {
            work: dir.join("gone").to_string_lossy().into_owned(),
            ..session
        };
        assert!(!session_active(&missing, 10));
    }
}
