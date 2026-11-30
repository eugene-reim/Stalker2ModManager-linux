//! Linux namespace helper for the P3 overlay.
//!
//! The parent process spawns the current executable again with [`EXEC_ARG`]
//! and the serialized [`ExecSpec`] in [`SPEC_ENV`]. The child is a fresh,
//! single-threaded process, which makes `unshare` + `mount` + `exec` safe.

use super::ExecSpec;
use anyhow::{bail, Context, Result};
use std::ffi::CString;
use std::io::Write;
use std::path::Path;
use std::process::{Command, ExitStatus};

pub const EXEC_ARG: &str = "overlay-exec";
pub const SPEC_ENV: &str = "S2MM_OVERLAY_SPEC";

pub fn is_exec_invocation() -> bool {
    std::env::args().nth(1).as_deref() == Some(EXEC_ARG)
}

/// Child entry point: read the spec, set up the namespace and exec the game.
pub fn exec_from_env() -> Result<()> {
    let raw = std::env::var(SPEC_ENV).context("missing S2MM_OVERLAY_SPEC")?;
    let spec: ExecSpec = serde_json::from_str(&raw).context("invalid overlay spec")?;
    exec(&spec)
}

/// Command that runs `spec.argv` inside the overlay namespace.
pub fn command(spec: &ExecSpec) -> Result<Command> {
    let exe = std::env::current_exe().context("cannot locate the S2MM executable")?;
    command_with(&exe, spec)
}

/// Same as [`command`] for an explicit S2MM binary (integration tests).
pub fn command_with(exe: &Path, spec: &ExecSpec) -> Result<Command> {
    let mut cmd = Command::new(exe);
    cmd.arg(EXEC_ARG).env(SPEC_ENV, serde_json::to_string(spec)?);
    Ok(cmd)
}

/// Runs the command and waits for it. Mounts disappear with the child.
pub fn execute(spec: &ExecSpec) -> Result<ExitStatus> {
    command(spec)?.status().context("start the overlay helper")
}

/// Starts the command without blocking; the helper is reaped in the background.
pub fn spawn(spec: &ExecSpec) -> Result<()> {
    let mut child = command(spec)?.spawn().context("start the overlay helper")?;
    std::thread::spawn(move || {
        let _ = child.wait();
    });
    Ok(())
}

fn exec(spec: &ExecSpec) -> Result<()> {
    if spec.argv.is_empty() {
        bail!("overlay exec: empty command");
    }
    let game = Path::new(&spec.game);
    if !game.is_dir() {
        bail!("overlay exec: game folder does not exist: {}", game.display());
    }
    if !Path::new(&spec.upper).is_dir() {
        bail!("overlay exec: upper directory does not exist: {}", spec.upper);
    }

    // The LD_PRELOAD VFS needs no namespace; only overlayfs mounts do.
    if !spec.mounts.is_empty() {
    let uid = unsafe { libc::getuid() };
    let gid = unsafe { libc::getgid() };

    if unsafe { libc::unshare(libc::CLONE_NEWUSER | libc::CLONE_NEWNS) } != 0 {
        return Err(std::io::Error::last_os_error()).context("unshare(CLONE_NEWUSER|CLONE_NEWNS)");
    }
    // Unprivileged mappings; the uid stays the same so Wine sees the real user.
    write_proc("/proc/self/setgroups", "deny")?;
    write_proc("/proc/self/uid_map", &format!("{uid} {uid} 1"))?;
    write_proc("/proc/self/gid_map", &format!("{gid} {gid} 1"))?;

    // Never propagate the overlay mount back to the host namespace.
    let root = CString::new("/")?;
    if unsafe {
        libc::mount(
            std::ptr::null(),
            root.as_ptr(),
            std::ptr::null(),
            (libc::MS_REC | libc::MS_PRIVATE) as libc::c_ulong,
            std::ptr::null(),
        )
    } != 0
    {
        return Err(std::io::Error::last_os_error()).context("make mounts private");
    }

    let mut roots = spec.mounts.clone();
    // Mount parents before children so nested roots stay visible.
    roots.sort_by_key(|root| root.matches('/').count());
    for root in &roots {
        let target = if root.is_empty() { game.to_path_buf() } else { game.join(root) };
        std::fs::create_dir_all(&target).with_context(|| format!("create overlay target {}", target.display()))?;
        let upper = if root.is_empty() {
            std::path::PathBuf::from(&spec.upper)
        } else {
            std::path::Path::new(&spec.upper).join(root)
        };
        let work = if root.is_empty() {
            std::path::PathBuf::from(&spec.work)
        } else {
            std::path::Path::new(&spec.work).join(root)
        };
        std::fs::create_dir_all(&upper)?;
        std::fs::create_dir_all(&work)?;
        let lower = lowerdir_for(&spec.layers, game, root)?;
        let options = format!("lowerdir={lower},upperdir={},workdir={}", upper.display(), work.display());
        match mount_overlay(&target, &options) {
            Ok(()) => {}
            Err(error) if error.raw_os_error() == Some(libc::EINVAL) => {
                // Filesystems without trusted xattrs need user xattrs in a userns.
                mount_overlay(&target, &format!("{options},userxattr"))
                    .with_context(|| format!("mount overlay over {}", target.display()))?;
            }
            Err(error) => return Err(error).with_context(|| format!("mount overlay over {}", target.display())),
        }
    }
    }

    // No setuid helpers from here on; capabilities are gone after exec anyway.
    unsafe {
        libc::prctl(libc::PR_SET_NO_NEW_PRIVS, 1, 0, 0, 0);
    }

    strip_appimage_environment();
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

/// `lowerdir` for one game-relative root: existing layer subdirectories in
/// priority order, then the real directory.
fn lowerdir_for(layers: &[String], game: &Path, root: &str) -> Result<String> {
    let mut dirs = Vec::new();
    for layer in layers.iter().rev() {
        let dir = if root.is_empty() {
            std::path::PathBuf::from(layer)
        } else {
            std::path::Path::new(layer).join(root)
        };
        if dir.is_dir() {
            dirs.push(dir.to_string_lossy().into_owned());
        }
    }
    let real = if root.is_empty() { game.to_path_buf() } else { game.join(root) };
    dirs.push(real.to_string_lossy().into_owned());
    for dir in &dirs {
        if dir.contains(':') || dir.contains(',') {
            bail!("overlay path contains a reserved character (':' or ','): {dir}");
        }
    }
    Ok(dirs.join(":"))
}

fn mount_overlay(target: &Path, options: &str) -> std::io::Result<()> {
    let source = cstring("overlay")?;
    let target = cstring(&target.to_string_lossy())?;
    let fstype = cstring("overlay")?;
    let options = cstring(options)?;
    let result = unsafe {
        libc::mount(
            source.as_ptr(),
            target.as_ptr(),
            fstype.as_ptr(),
            0,
            options.as_ptr() as *const libc::c_void,
        )
    };
    if result == 0 {
        Ok(())
    } else {
        Err(std::io::Error::last_os_error())
    }
}

/// The AppImage runtime leaks its own mount into `PYTHONHOME`, `PATH`,
/// `LD_LIBRARY_PATH` and module paths. `umu-run` is Python and aborts on that,
/// so drop everything that points into `/tmp/.mount_*` before exec.
fn strip_appimage_environment() {
    for key in ["APPDIR", "APPIMAGE", "ARGV0", "OWD", "PYTHONHOME", "PYTHONPATH", "LD_PRELOAD"] {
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
        assert_eq!(clean_path("/usr/bin:/bin").as_deref(), Some("/usr/bin:/bin"));
    }
}

fn cstring(value: &str) -> std::io::Result<CString> {
    CString::new(value).map_err(|_| std::io::Error::new(std::io::ErrorKind::InvalidInput, "NUL byte in overlay option"))
}

fn write_proc(path: &str, value: &str) -> Result<()> {
    let mut file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .with_context(|| format!("open {path}"))?;
    file.write_all(value.as_bytes()).with_context(|| format!("write {path}"))?;
    Ok(())
}

/// User namespaces may be disabled by a distribution; callers can fall back.
#[allow(dead_code)]
pub fn user_namespaces_available() -> bool {
    Command::new("unshare")
        .args(["--user", "--map-current-user", "true"])
        .output()
        .map(|output| output.status.success())
        .unwrap_or(false)
}
