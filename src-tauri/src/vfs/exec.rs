//! Helper that re-executes the current binary with a serialized VFS spec.
//!
//! The parent process spawns the current executable again with [`EXEC_ARG`]
//! and the serialized [`ExecSpec`] in [`SPEC_ENV`]. The child is a fresh,
//! single-threaded process, which makes environment setup and `exec` safe.

use super::ExecSpec;
use anyhow::{bail, Context, Result};
use std::ffi::CString;
use std::path::Path;
use std::process::{Command, ExitStatus};

pub const EXEC_ARG: &str = "vfs-exec";
pub const SPEC_ENV: &str = "S2MM_VFS_SPEC";

pub fn is_exec_invocation() -> bool {
    std::env::args().nth(1).as_deref() == Some(EXEC_ARG)
}

/// Child entry point: read the spec and exec the game.
pub fn exec_from_env() -> Result<()> {
    let raw = std::env::var(SPEC_ENV).context("missing S2MM_VFS_SPEC")?;
    let spec: ExecSpec = serde_json::from_str(&raw).context("invalid VFS spec")?;
    exec(&spec)
}

/// Command that runs `spec.argv` through the VFS exec helper.
pub fn command(spec: &ExecSpec) -> Result<Command> {
    let exe = std::env::current_exe().context("cannot locate the S2MM executable")?;
    command_with(&exe, spec)
}

/// Same as [`command`] for an explicit S2MM binary (integration tests).
pub fn command_with(exe: &Path, spec: &ExecSpec) -> Result<Command> {
    let mut cmd = Command::new(exe);
    cmd.arg(EXEC_ARG)
        .env(SPEC_ENV, serde_json::to_string(spec)?);
    Ok(cmd)
}

/// Runs the command and waits for it.
pub fn execute(spec: &ExecSpec) -> Result<ExitStatus> {
    command(spec)?.status().context("start the VFS helper")
}

/// Starts the command without blocking; the helper is reaped in the background.
pub fn spawn(spec: &ExecSpec) -> Result<()> {
    let mut child = command(spec)?.spawn().context("start the VFS helper")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn exec(spec: &ExecSpec) -> Result<()> {
    if spec.argv.is_empty() {
        bail!("vfs exec: empty command");
    }
    let game = Path::new(&spec.game);
    if !game.is_dir() {
        bail!("vfs exec: game folder does not exist: {}", game.display());
    }
    if !Path::new(&spec.upper).is_dir() {
        bail!("vfs exec: upper directory does not exist: {}", spec.upper);
    }

    // No setuid helpers from here on; capabilities are gone after exec anyway.
    unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    }

    strip_appimage_environment();
    std::env::set_var("S2MM_VFS_UPPER_ROOTS", crate::roots::env_mapping());
    for (key, value) in &spec.env {
        std::env::set_var(key, value);
    }
    std::env::set_current_dir(&spec.cwd).with_context(|| format!("chdir {}", spec.cwd))?;
    let program = CString::new(spec.argv[0].as_str())?;
    let args: Vec<CString> = spec
        .argv
        .iter()
        .map(|arg| CString::new(arg.as_str()))
        .collect::<std::result::Result<_, _>>()?;
    let mut pointers: Vec<*const libc::c_char> = args.iter().map(|arg| arg.as_ptr()).collect();
    pointers.push(std::ptr::null());
    unsafe {
        libc::execvp(program.as_ptr(), pointers.as_ptr());
    }
    Err(std::io::Error::last_os_error()).with_context(|| format!("exec {}", spec.argv[0]))
}

/// The AppImage runtime leaks its own mount into `PYTHONHOME`, `PATH`,
/// `LD_LIBRARY_PATH` and module paths. `umu-run` is Python and aborts on that,
/// so drop everything that points into `/tmp/.mount_*` before exec.
fn strip_appimage_environment() {
    for key in [
        "APPDIR",
        "APPIMAGE",
        "ARGV0",
        "OWD",
        "PYTHONHOME",
        "PYTHONPATH",
        "LD_PRELOAD",
    ] {
        std::env::remove_var(key);
    }
    for key in [
        "GDK_PIXBUF_MODULE_FILE",
        "GI_TYPELIB_PATH",
        "GSETTINGS_SCHEMA_DIR",
        "GTK_DATA_PREFIX",
        "GTK_EXE_PREFIX",
        "GTK_IM_MODULE_FILE",
        "GTK_PATH",
        "GIO_MODULE_DIR",
        "QT_PLUGIN_PATH",
        "PERLLIB",
        "GST_PLUGIN_SYSTEM_PATH",
        "GST_PLUGIN_SYSTEM_PATH_1_0",
    ] {
        if std::env::var(key).is_ok_and(|value| value.contains("/tmp/.mount_")) {
            std::env::remove_var(key);
        }
    }
    for key in ["PATH", "LD_LIBRARY_PATH", "XDG_DATA_DIRS"] {
        if let Ok(value) = std::env::var(key) {
            match clean_path(&value) {
                Some(cleaned) => std::env::set_var(key, cleaned),
                None => std::env::remove_var(key),
            }
        }
    }
}

/// Drops empty and AppImage-mount entries from a colon-separated path list.
fn clean_path(value: &str) -> Option<String> {
    let kept: Vec<&str> = value
        .split(':')
        .filter(|part| !part.is_empty() && !part.contains("/tmp/.mount_"))
        .collect();
    (!kept.is_empty()).then(|| kept.join(":"))
}

#[cfg(test)]
mod env_tests {
    use super::clean_path;

    #[test]
    fn removes_appimage_entries_from_paths() {
        let value = "/tmp/.mount_S2MM_x/usr/bin:/usr/bin:/bin:/tmp/.mount_S2MM_x/usr/lib:";
        assert_eq!(clean_path(value).as_deref(), Some("/usr/bin:/bin"));
        assert_eq!(clean_path("/tmp/.mount_S2MM_x/usr/bin"), None);
        assert_eq!(
            clean_path("/usr/bin:/bin").as_deref(),
            Some("/usr/bin:/bin")
        );
    }
}
