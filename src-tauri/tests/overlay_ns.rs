//! Integration checks for the P3 overlay namespace helper.
//!
//! They spawn the real `stalker2mm` binary (`overlay-exec`) so `unshare` runs
//! in a fresh single-threaded process, exactly like in the application. Hosts
//! with unprivileged user namespaces disabled skip instead of failing.

#![cfg(target_os = "linux")]

use stalker2mm_lib::overlay::ns;
use stalker2mm_lib::overlay::{make_work, ExecSpec};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_stalker2mm");

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("s2mm-ns-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: &Path, content: &str) {
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, content).unwrap();
}

fn remove_root(root: &Path) -> bool {
    stalker2mm_lib::overlay::remove_work(root)
}

fn helper(spec: &ExecSpec) -> Command {
    ns::command_with(Path::new(BIN), spec).unwrap()
}

#[test]
fn overlay_is_private_and_writes_go_to_upper() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
    let root = temp("run");
    let game = root.join("game");
    let mods = root.join("mods");
    let layer = mods.join("001-low");
    let upper = root.join("overwrite");
    write(&game.join("Stalker2/Content/Paks/base.pak"), "base");
    write(&game.join("Stalker2/Content/Paks/~mods/vanilla.pak"), "vanilla");
    write(&layer.join("Stalker2/Content/Paks/~mods/mod.pak"), "mod");
    write(&layer.join("Stalker2/Config/engine.ini"), "from-mod");
    fs::create_dir_all(&upper).unwrap();
    let data = root.join("data");
    let work = make_work(&data, "test").unwrap();

    let spec = ExecSpec {
        game: game.to_string_lossy().into_owned(),
        upper: upper.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: vec![layer.to_string_lossy().into_owned()],
        cwd: game.to_string_lossy().into_owned(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "cat Stalker2/Config/engine.ini > merged.txt; \
             cat Stalker2/Content/Paks/~mods/mod.pak Stalker2/Content/Paks/~mods/vanilla.pak >> merged.txt; \
             printf changed > Stalker2/Content/Paks/base.pak; \
             printf new > created.txt"
                .into(),
        ],
        env: Vec::new(),
        mounts: vec![String::new()],
    };

    let output = helper(&spec).output().unwrap();
    assert!(
        output.status.success(),
        "helper failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    let merged = fs::read_to_string(upper.join("merged.txt")).unwrap();
    assert_eq!(merged, "from-modmodvanilla");
    assert_eq!(fs::read_to_string(upper.join("created.txt")).unwrap(), "new");
    assert_eq!(fs::read_to_string(upper.join("Stalker2/Content/Paks/base.pak")).unwrap(), "changed");

    // The real game folder must be exactly as before.
    assert_eq!(fs::read_to_string(game.join("Stalker2/Content/Paks/base.pak")).unwrap(), "base");
    assert_eq!(fs::read_to_string(game.join("Stalker2/Content/Paks/~mods/vanilla.pak")).unwrap(), "vanilla");
    assert!(!game.join("merged.txt").exists());
    assert!(!game.join("created.txt").exists());

    assert!(remove_root(&root), "cleanup failed for {}", root.display());
}

#[test]
fn overlays_of_separate_processes_are_isolated() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
    let root = temp("isolate");
    let game = root.join("game");
    write(&game.join("file.txt"), "base");
    let data = root.join("data");

    let mut runs = Vec::new();
    for index in 0..2 {
        let upper = root.join(format!("upper-{index}"));
        fs::create_dir_all(&upper).unwrap();
        let work = make_work(&data, "iso").unwrap();
        let spec = ExecSpec {
            game: game.to_string_lossy().into_owned(),
            upper: upper.to_string_lossy().into_owned(),
            work: work.to_string_lossy().into_owned(),
            layers: vec![],
            cwd: game.to_string_lossy().into_owned(),
            argv: vec![
                "sh".into(),
                "-c".into(),
                format!("sleep 0.2; printf run-{index} > file.txt; sleep 0.2"),
            ],
            env: Vec::new(),
            mounts: vec![String::new()],
        };
        let child = helper(&spec).spawn().unwrap();
        runs.push((index, upper, child));
    }
    for (index, upper, mut child) in runs {
        assert!(child.wait().unwrap().success(), "overlay helper failed");
        assert_eq!(fs::read_to_string(upper.join("file.txt")).unwrap(), format!("run-{index}"));
        assert_eq!(fs::read_to_string(game.join("file.txt")).unwrap(), "base");
    }
    assert!(remove_root(&root), "cleanup failed for {}", root.display());
}

#[test]
fn session_exec_applies_the_overlay_and_passes_through_without_a_session() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
    let root = temp("session-exec");
    let game = root.join("game");
    let layer = root.join("mods/001-low");
    let upper = root.join("overwrite");
    let data = root.join("data");
    write(&game.join("base.txt"), "base");
    write(&layer.join("mod.txt"), "mod");
    fs::create_dir_all(&upper).unwrap();
    let work = make_work(&data, "session").unwrap();
    let session = serde_json::json!({
        "game": game.to_string_lossy(),
        "upper": upper.to_string_lossy(),
        "work": work.to_string_lossy(),
        "layers": [layer.to_string_lossy()],
        "startedAt": 1,
        "origins": {},
        "upperBefore": [],
        "mounts": [""],
    });
    fs::create_dir_all(data.join("overlay")).unwrap();
    fs::write(data.join("overlay/session.json"), serde_json::to_vec(&session).unwrap()).unwrap();
    // A fresh timestamp so the staleness check accepts the session.
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let text = fs::read_to_string(data.join("overlay/session.json")).unwrap().replace("\"startedAt\":1", &format!("\"startedAt\":{now}"));
    fs::write(data.join("overlay/session.json"), text).unwrap();

    let output = Command::new(BIN)
        .arg("overlay-session-exec")
        .args(["sh", "-c", "cat mod.txt base.txt > merged.txt; printf changed > base.txt"])
        .env("S2MM_DATA", &data)
        .current_dir(&game)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read_to_string(upper.join("merged.txt")).unwrap(), "modbase");
    assert_eq!(fs::read_to_string(upper.join("base.txt")).unwrap(), "changed");
    assert_eq!(fs::read_to_string(game.join("base.txt")).unwrap(), "base");

    // Without a session the wrapper behaves like the command itself.
    fs::remove_file(data.join("overlay/session.json")).unwrap();
    let pass = root.join("pass.txt");
    let output = Command::new(BIN)
        .arg("overlay-session-exec")
        .args(["sh", "-c", &format!("printf passthrough > {}", pass.display())])
        .env("S2MM_DATA", &data)
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(fs::read_to_string(&pass).unwrap(), "passthrough");

    assert!(remove_root(&root));
}

#[test]
fn session_exec_restores_the_callers_environment() {
    let root = temp("env-restore");
    let data = root.join("data");
    fs::create_dir_all(data.join("overlay")).unwrap();
    // The wrapper snapshots this before the AppImage runtime runs.
    fs::write(
        data.join("overlay/original-env"),
        b"PATH=/usr/bin:/bin\0HOME=/home/tester\0CUSTOM=kept\0",
    )
    .unwrap();
    let output = Command::new(BIN)
        .arg("overlay-session-exec")
        .args(["sh", "-c", "echo \"PH=${PYTHONHOME-unset}\"; echo \"LD=${LD_LIBRARY_PATH-unset}\"; echo \"PATH=$PATH\"; echo \"CUSTOM=$CUSTOM\""])
        .env("S2MM_DATA", &data)
        .env("PYTHONHOME", "/tmp/appimage/usr")
        .env("LD_LIBRARY_PATH", "/tmp/appimage/usr/lib")
        .env("CUSTOM", "overwritten")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(output.status.success());
    assert!(text.contains("PH=unset"), "{text}");
    assert!(text.contains("LD=unset"), "{text}");
    assert!(text.contains("PATH=/usr/bin:/bin"), "{text}");
    assert!(text.contains("CUSTOM=kept"), "{text}");
    assert!(!data.join("overlay/original-env").exists(), "snapshot is consumed");
    assert!(remove_root(&root));
}

#[test]
fn session_exec_restores_the_callers_working_directory() {
    let root = temp("cwd-restore");
    let data = root.join("data");
    let wanted = root.join("caller");
    fs::create_dir_all(data.join("overlay")).unwrap();
    fs::create_dir_all(&wanted).unwrap();
    fs::write(
        data.join("overlay/original-cwd"),
        wanted.to_string_lossy().as_bytes(),
    )
    .unwrap();
    let output = Command::new(BIN)
        .arg("overlay-session-exec")
        .args(["sh", "-c", "pwd -P"])
        .env("S2MM_DATA", &data)
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(output.status.success());
    let printed = String::from_utf8_lossy(&output.stdout).trim().to_string();
    assert_eq!(
        fs::canonicalize(&printed).unwrap(),
        fs::canonicalize(&wanted).unwrap(),
        "the wrapper must start the game from the caller's directory"
    );
    assert!(!data.join("overlay/original-cwd").exists(), "snapshot is consumed");
    assert!(remove_root(&root));
}

#[test]
fn session_exec_uses_the_callers_working_directory_inside_the_overlay() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
    let root = temp("cwd-overlay");
    let game = root.join("game");
    let layer = root.join("mods/001-low");
    let upper = root.join("overwrite");
    let data = root.join("data");
    let caller = root.join("caller");
    write(&game.join("base.txt"), "base");
    write(&layer.join("mod.txt"), "mod");
    fs::create_dir_all(&upper).unwrap();
    fs::create_dir_all(&caller).unwrap();
    let work = make_work(&data, "cwd").unwrap();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs();
    let session = serde_json::json!({
        "game": game.to_string_lossy(),
        "upper": upper.to_string_lossy(),
        "work": work.to_string_lossy(),
        "layers": [layer.to_string_lossy()],
        "startedAt": now,
        "origins": {},
        "upperBefore": [],
        "mounts": [""],
    });
    fs::create_dir_all(data.join("overlay")).unwrap();
    fs::write(data.join("overlay/session.json"), serde_json::to_vec(&session).unwrap()).unwrap();
    fs::write(
        data.join("overlay/original-cwd"),
        caller.to_string_lossy().as_bytes(),
    )
    .unwrap();

    let output = Command::new(BIN)
        .arg("overlay-session-exec")
        .args(["sh", "-c", "pwd -P"])
        .env("S2MM_DATA", &data)
        .current_dir(&root)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let printed = String::from_utf8_lossy(&output.stdout).trim().to_string();
    assert_eq!(
        fs::canonicalize(&printed).unwrap(),
        fs::canonicalize(&caller).unwrap(),
        "the game must start from the caller's directory, not the AppImage mount"
    );
    assert!(remove_root(&root));
}

#[test]
fn overlay_exec_applies_the_spec_environment() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
    let root = temp("spec-env");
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
        argv: vec!["sh".into(), "-c".into(), "printf %s \"$S2MM_TEST_VAR\"".into()],
        env: vec![("S2MM_TEST_VAR".into(), "hello".into())],
        mounts: vec![],
    };
    let output = helper(&spec).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "hello");
    assert!(remove_root(&root));
}

#[test]
fn overlay_exec_strips_the_appimage_environment() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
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
        mounts: vec![],
    };
    let output = ns::command_with(Path::new(BIN), &spec)
        .unwrap()
        .env("PYTHONHOME", "/tmp/.mount_S2MM_test/usr")
        .env("PATH", "/tmp/.mount_S2MM_test/usr/bin:/usr/bin:/bin")
        .output()
        .unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    let text = String::from_utf8_lossy(&output.stdout);
    assert!(text.contains("PH=unset"), "{text}");
    assert!(text.contains("PATH=/usr/bin:/bin"), "{text}");
    assert!(remove_root(&root));
}


#[test]
fn subdirectory_mounts_leave_the_game_root_real() {
    if !ns::user_namespaces_available() {
        eprintln!("skipped: unprivileged user namespaces are unavailable");
        return;
    }
    let root = temp("subdir-mount");
    let game = root.join("game");
    let layer = root.join("mods/001-low");
    let upper = root.join("overwrite");
    let data = root.join("data");
    write(&game.join("Stalker2/base.txt"), "base");
    write(&game.join("DLC1/info.txt"), "dlc");
    write(&layer.join("Stalker2/mod.txt"), "mod");
    fs::create_dir_all(&upper).unwrap();
    let work = make_work(&data, "subdir").unwrap();
    let spec = ExecSpec {
        game: game.to_string_lossy().into_owned(),
        upper: upper.to_string_lossy().into_owned(),
        work: work.to_string_lossy().into_owned(),
        layers: vec![layer.to_string_lossy().into_owned()],
        cwd: game.to_string_lossy().into_owned(),
        argv: vec![
            "sh".into(),
            "-c".into(),
            "printf changed > Stalker2/base.txt; cat Stalker2/mod.txt Stalker2/base.txt DLC1/info.txt; printf new > Stalker2/new.txt".into(),
        ],
        env: Vec::new(),
        mounts: vec!["Stalker2".into()],
    };
    let output = helper(&spec).output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert_eq!(String::from_utf8_lossy(&output.stdout), "modchangeddlc");
    assert!(upper.join("Stalker2/new.txt").is_file(), "writes go to the root's upper layer");
    assert_eq!(fs::read_to_string(upper.join("Stalker2/base.txt")).unwrap(), "changed");
    assert!(!upper.join("DLC1").exists(), "the game root must not be overlaid");
    assert_eq!(fs::read_to_string(game.join("Stalker2/base.txt")).unwrap(), "base");
    assert_eq!(fs::read_to_string(game.join("DLC1/info.txt")).unwrap(), "dlc");
    assert!(remove_root(&root));
}
