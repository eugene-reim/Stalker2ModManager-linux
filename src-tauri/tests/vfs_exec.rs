//! Integration checks for the VFS child-exec helper.
//!
//! They spawn the real `stalker2mm` binary (`vfs-exec`) so the serialized spec
//! reaches a fresh single-threaded process, exactly like in the application.

use stalker2mm_lib::staging::farm::{make_work, remove_work};
use stalker2mm_lib::vfs::exec;
use stalker2mm_lib::vfs::ExecSpec;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_stalker2mm");

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("s2mm-vfs-exec-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn remove_root(root: &Path) -> bool {
    remove_work(root)
}

fn helper(spec: &ExecSpec) -> Command {
    exec::command_with(Path::new(BIN), spec).unwrap()
}

#[test]
fn vfs_exec_applies_the_spec_environment_and_working_directory() {
    let root = temp("spec-env");
    let game = root.join("game");
    fs::create_dir_all(&game).unwrap();
    let upper = root.join("overwrite");
    fs::create_dir_all(&upper).unwrap();
    let data = root.join("data");
    let work = make_work(&data, "env").unwrap();
    assert!(
        work.starts_with(data.join("vfs/work")),
        "work dirs live under <data>/vfs/work: {}",
        work.display()
    );
    let spec = ExecSpec {
        game: game.to_string_lossy().into_owned(),
        upper: upper.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: vec![],
        cwd: game.to_string_lossy().into_owned(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "printf '%s|%s' \"$S2MM_TEST_VAR\" \"$(pwd -P)\"".into(),
        ],
        env: vec![("S2MM_TEST_VAR".into(), "hello".into())],
    };
    let output = helper(&spec).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected_dir = fs::canonicalize(&game).unwrap();
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        format!("hello|{}", expected_dir.display())
    );
    assert!(remove_root(&root));
}

#[test]
fn vfs_exec_command_uses_protocol_arg_and_spec_environment() {
    let root = temp("protocol");
    let spec = ExecSpec {
        game: root.join("game").to_string_lossy().into_owned(),
        upper: root.join("overwrite").to_string_lossy().into_owned(),
        work: root.join("work").to_string_lossy().into_owned(),
        layers: vec![],
        cwd: root.to_string_lossy().into_owned(),
        argv: vec!["true".into()],
        env: vec![("S2MM_TEST_VAR".into(), "value".into())],
    };
    let command = exec::command_with(Path::new(BIN), &spec).unwrap();
    assert_eq!(exec::EXEC_ARG, "vfs-exec");
    assert_eq!(exec::SPEC_ENV, "S2MM_VFS_SPEC");
    let args: Vec<String> = command
        .get_args()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    assert_eq!(args, vec!["vfs-exec".to_string()]);
    let raw = command
        .get_envs()
        .find(|(key, _)| *key == exec::SPEC_ENV)
        .and_then(|(_, value)| value)
        .expect("vfs exec command must serialize the spec into the child environment");
    let parsed: serde_json::Value = serde_json::from_str(&raw.to_string_lossy()).unwrap();
    assert_eq!(parsed["game"], spec.game);
    assert_eq!(parsed["upper"], spec.upper);
    assert!(
        parsed.get("mounts").is_none(),
        "VFS specs carry no mount list"
    );
    assert!(remove_root(&root));
}

#[test]
fn vfs_exec_sets_default_upper_root_mapping_env() {
    let root = temp("roots-env");
    let game = root.join("game");
    fs::create_dir_all(&game).unwrap();
    let upper = root.join("overwrite");
    fs::create_dir_all(&upper).unwrap();
    let data = root.join("data");
    let work = make_work(&data, "roots-env").unwrap();
    let spec = ExecSpec {
        game: game.to_string_lossy().into_owned(),
        upper: upper.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: vec![],
        cwd: game.to_string_lossy().into_owned(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "printf '%s|%s' \"$S2MM_VFS_UPPER_ROOTS\" \"$S2MM_CUSTOM\"".into(),
        ],
        env: vec![("S2MM_CUSTOM".into(), "kept".into())],
    };
    let output = helper(&spec).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot|kept"
    );
    assert!(remove_root(&root));
}

#[test]
fn vfs_exec_rejects_invalid_specs_without_hanging() {
    let output = Command::new(BIN)
        .arg("vfs-exec")
        .env(exec::SPEC_ENV, "{not json")
        .output()
        .unwrap();
    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("invalid VFS spec"), "stderr: {stderr}");

    let missing = Command::new(BIN)
        .arg("vfs-exec")
        .env_remove(exec::SPEC_ENV)
        .output()
        .unwrap();
    assert!(!missing.status.success());
    let stderr = String::from_utf8_lossy(&missing.stderr);
    assert!(stderr.contains("missing S2MM_VFS_SPEC"), "stderr: {stderr}");
}

#[test]
fn vfs_exec_strips_the_appimage_environment() {
    let root = temp("spec-appimage-env");
    let game = root.join("game");
    fs::create_dir_all(&game).unwrap();
    let upper = root.join("overwrite");
    fs::create_dir_all(&upper).unwrap();
    let data = root.join("data");
    let work = make_work(&data, "env").unwrap();
    let spec = ExecSpec {
        game: game.to_string_lossy().into_owned(),
        upper: upper.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: vec![],
        cwd: game.to_string_lossy().into_owned(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "echo \"PH=${PYTHONHOME-unset}\"; echo \"PATH=$PATH\"".into(),
        ],
        env: Vec::new(),
    };
    let output = exec::command_with(Path::new(BIN), &spec)
        .unwrap()
        .env("PYTHONHOME", "/tmp/.mount_S2MM_test/usr")
        .env("PATH", "/tmp/.mount_S2MM_test/usr/bin:/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("PH=unset"), "{text}");
    assert!(text.contains("PATH=/usr/bin:/bin"), "{text}");
    assert!(remove_root(&root));
}
