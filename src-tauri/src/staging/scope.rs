//! Hands an exact command to the scope member without exposing its environment
//! in process arguments or applying the command's loader settings to systemd.

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::File;
use std::io::{BufReader, Seek};
use std::os::fd::{AsRawFd, FromRawFd, RawFd};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

pub const PAYLOAD_ARG: &str = "--internal-scope-payload";

#[derive(Serialize, Deserialize)]
struct Payload {
    argv: Vec<Vec<u8>>,
    env: Vec<(Vec<u8>, Vec<u8>)>,
}

pub(super) fn spawn(
    unit: &str,
    executable: &std::path::Path,
    command: &Command,
    lock: &File,
    silent: bool,
) -> Result<Child> {
    let fd = unsafe { libc::memfd_create(c"s2mm-scope-payload".as_ptr(), libc::MFD_CLOEXEC) };
    if fd < 0 {
        return Err(std::io::Error::last_os_error()).context("create scope payload descriptor");
    }
    let mut file = unsafe { File::from_raw_fd(fd) };
    let mut env: BTreeMap<_, _> = std::env::vars_os().collect();
    for (name, value) in command.get_envs() {
        if let Some(value) = value {
            env.insert(name.to_owned(), value.to_owned());
        } else {
            env.remove(name);
        }
    }
    let argv = std::iter::once(command.get_program())
        .chain(command.get_args())
        .map(|arg| arg.as_bytes().to_vec())
        .collect();
    let env = env.into_iter().map(|(key, value)| (key.into_vec(), value.into_vec())).collect();
    serde_json::to_writer(&mut file, &Payload { argv, env })?;
    file.rewind()?;

    let mut runner = crate::util::external_command("systemd-run");
    runner.args(["--user", "--scope", "--quiet", "--collect", "--property=TimeoutStopSec=7s", "--unit"])
        .arg(unit);
    // The helper is S2MM itself and may need its AppImage libraries. The
    // original command's environment takes over only when the helper execs it.
    if std::env::var_os("APPDIR").is_some() {
        if let Some(libraries) = std::env::var_os("LD_LIBRARY_PATH") {
            let mut setting = OsString::from("--setenv=LD_LIBRARY_PATH=");
            setting.push(libraries);
            runner.arg(setting);
        }
    }
    if let Some(cwd) = command.get_current_dir() {
        runner.current_dir(cwd);
    }
    if silent {
        runner.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    }
    let lock_fd = lock.as_raw_fd();
    runner.process_group(0).arg("--").arg(executable).arg(PAYLOAD_ARG)
        .arg(fd.to_string()).arg(lock_fd.to_string());
    unsafe {
        runner.pre_exec(move || {
            set_fd_flags(fd, 0)?;
            set_fd_flags(lock_fd, 0)
        });
    }
    Ok(runner.spawn()?)
}

/// Entry point after systemd has registered the helper in the scope.
pub fn exec_payload() -> Result<()> {
    let mut args = std::env::args().skip(2);
    let fd = args.next().context("missing scope payload descriptor")?.parse::<RawFd>()?;
    let lock = args.next().context("missing scope lock descriptor")?.parse::<RawFd>()?;
    if fd < 3 || lock < 3 || fd == lock {
        bail!("invalid scope descriptors");
    }
    set_fd_flags(fd, libc::FD_CLOEXEC)?;
    set_fd_flags(lock, libc::FD_CLOEXEC)?;
    let file = unsafe { File::from_raw_fd(fd) };
    let Payload { argv, env } = serde_json::from_reader(BufReader::new(file))?;
    let mut argv = argv.into_iter().map(OsString::from_vec);
    let program = argv.next().context("missing scope payload executable")?;
    let env = env.into_iter().map(|(key, value)| (OsString::from_vec(key), OsString::from_vec(value)));
    Err(Command::new(program).args(argv).env_clear().envs(env).exec())
        .context("exec scope payload")
}

fn set_fd_flags(fd: RawFd, flags: i32) -> std::io::Result<()> {
    if unsafe { libc::fcntl(fd, libc::F_SETFD, flags) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}
