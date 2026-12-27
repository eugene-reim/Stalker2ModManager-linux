use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

struct LaunchFixture {
    root: PathBuf,
    data: PathBuf,
    home: PathBuf,
    game: PathBuf,
    wine_prefix: PathBuf,
    runner: PathBuf,
    steam_root: PathBuf,
    umu: PathBuf,
    exe: PathBuf,
}

fn write_executable(path: &Path, contents: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, contents).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
}

fn launch_fixture(platform: &str) -> LaunchFixture {
    let root = std::env::temp_dir().join(format!("s2mm-steam-launch-{}", uuid::Uuid::new_v4()));
    let data = root.join("data");
    let home = root.join("home");
    let library = home.join("Games/SteamLibrary");
    let game = library.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
    std::fs::create_dir_all(game.join("Stalker2/Content/Paks")).unwrap();
    let exe = game.join("Stalker2.exe");
    std::fs::write(&exe, b"").unwrap();
    let steam_root = home.join(".local/share/Steam");
    std::fs::create_dir_all(steam_root.join("steamapps")).unwrap();
    std::fs::write(
        steam_root.join("steamapps/libraryfolders.vdf"),
        format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{}\"\n\t}}\n}}\n", library.display()),
    )
    .unwrap();
    let prefix = library.join("steamapps/compatdata/1643320");
    let wine_prefix = if platform == "steam" {
        std::fs::create_dir_all(prefix.join("pfx/drive_c")).unwrap();
        prefix.join("pfx")
    } else {
        std::fs::create_dir_all(prefix.join("drive_c")).unwrap();
        prefix.clone()
    };
    let runner = root.join("GE-Proton11-12");
    write_executable(&runner.join("proton"), "#!/bin/sh\nexit 0\n");
    let umu = home.join(".local/bin/umu-run");
    write_executable(&umu, "#!/bin/sh\nexit 0\n");
    let state = serde_json::json!({
        "version": 1,
        "settings": {
            "gamePath": game.to_string_lossy(),
            "platform": platform,
            "launchMethod": "proton",
            "launchArgs": "--selftest",
            "gameProfile": {
                "root": game.to_string_lossy(),
                "prefix": prefix.to_string_lossy(),
                "runner": runner.to_string_lossy(),
                "wine": "",
                "exe": exe.to_string_lossy(),
                "env": {},
                "overrides": {},
                "lutrisId": null,
                "importedAt": 0
            },
            "vfsStaging": true
        },
        "mods": [],
        "profiles": [
            {"id": "default", "name": "Default", "mods": []}
        ],
        "activeProfile": "default",
        "tools": []
    });
    std::fs::create_dir_all(&data).unwrap();
    std::fs::write(data.join("state.json"), serde_json::to_vec_pretty(&state).unwrap()).unwrap();
    LaunchFixture { root, data, home, game, wine_prefix, runner, steam_root, umu, exe }
}

fn dry_run(fixture: &LaunchFixture, args: &[&str]) -> (bool, String, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_stalker2mm"))
        .args(args)
        .env("S2MM_DATA", &fixture.data)
        .env("HOME", &fixture.home)
        .env("PATH", fixture.home.join(".local/bin"))
        .env_remove("APPIMAGE")
        .env_remove("XDG_CURRENT_DESKTOP")
        .env_remove("XDG_SESSION_DESKTOP")
        .env_remove("PRESSURE_VESSEL_FILESYSTEMS_RW")
        .output()
        .unwrap();
    (
        output.status.success(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

fn launch_dry_run(fixture: &LaunchFixture) -> (bool, String, String) {
    dry_run(fixture, &["vfs", "launch", "--dry-run"])
}

fn rewrite_state(fixture: &LaunchFixture, update: impl FnOnce(&mut serde_json::Value)) {
    let path = fixture.data.join("state.json");
    let mut state: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
    update(&mut state);
    std::fs::write(&path, serde_json::to_vec_pretty(&state).unwrap()).unwrap();
}

fn spec_json(fixture: &LaunchFixture) -> serde_json::Value {
    let (success, stdout, stderr) = launch_dry_run(fixture);
    assert!(success, "vfs launch --dry-run failed: {stderr}");
    serde_json::from_str(&stdout).unwrap()
}

fn preload(data: &Path) -> String {
    format!(
        "{}:{}",
        data.join("vfs/s2mm-vfs.so").display(),
        data.join("vfs/s2mm-vfs32.so").display()
    )
}

#[test]
fn steam_explicit_proton_dry_run_adds_umu_app_id_context_and_keeps_vfs() {
    let fixture = launch_fixture("steam");
    let spec = spec_json(&fixture);
    let env = &spec["env"];
    let path = |path: &Path| path.to_string_lossy().into_owned();

    assert_eq!(env["GAMEID"], "umu-1643320");
    assert_eq!(env["STEAM_COMPAT_CLIENT_INSTALL_PATH"], path(&fixture.steam_root));
    assert_eq!(env["WINEPREFIX"], path(&fixture.wine_prefix));
    assert_eq!(env["PROTONPATH"], path(&fixture.runner));
    assert_eq!(env["PROTON_VERB"], "waitforexitandrun");
    assert_eq!(env["LD_PRELOAD"], preload(&fixture.data));
    assert_eq!(env["S2MM_VFS_ROOT"], path(&fixture.game));
    assert_eq!(env["S2MM_VFS_LAYER"], path(&fixture.data.join("vfs/layers/merged")));
    assert_eq!(env["S2MM_VFS_UPPER"], path(&fixture.data.join("overwrite")));
    assert!(env["S2MM_VFS_ALIAS"].as_str().is_some_and(|value| !value.is_empty()));
    assert!(env.get("S2MM_VFS_PASSTHROUGH").is_none(), "log/dump passthrough must not be configured");
    let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"].as_str().expect("shared paths");
    assert!(shared.split(':').any(|entry| entry == path(&fixture.data)), "shared paths: {shared}");
    assert!(shared.split(':').any(|entry| entry == path(&fixture.game)), "shared paths: {shared}");
    assert_eq!(spec["argv"], serde_json::json!([path(&fixture.umu), path(&fixture.exe), "--selftest"]));
    assert_eq!(spec["cwd"], path(&fixture.game));
    assert!(!serde_json::to_string(&spec["argv"]).unwrap().contains("steam://"));
    assert!(!serde_json::to_string(&spec["argv"]).unwrap().contains("xdg-open"));
    for key in ["SteamClientLaunch", "SteamAppId", "SteamGameId"] {
        assert!(env.get(key).is_none(), "{key} must not be injected");
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn steam_auto_and_legacy_steam_dry_runs_require_vfs_and_never_open_steam() {
    for method in ["auto", "steam"] {
        let fixture = launch_fixture("steam");
        rewrite_state(&fixture, |state| {
            state["settings"]["launchMethod"] = serde_json::json!(method);
            state["settings"]["vfsStaging"] = serde_json::json!(false);
        });
        let (success, stdout, stderr) = dry_run(&fixture, &["launch", "--dry-run"]);
        assert!(success, "{method} launch --dry-run failed: {stderr}");
        let spec: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_steam_vfs_spec(&spec, &fixture, method);

        let (vfs_success, vfs_stdout, vfs_stderr) = dry_run(&fixture, &["vfs", "launch", "--dry-run"]);
        assert!(vfs_success, "{method} vfs launch --dry-run failed: {vfs_stderr}");
        let vfs_spec: serde_json::Value = serde_json::from_str(&vfs_stdout).unwrap();
        assert_eq!(vfs_spec, spec, "{method} dry-run launch specs must match");
        std::fs::remove_dir_all(&fixture.root).unwrap();
    }
}

#[test]
fn steam_missing_profile_dry_run_is_actionable_and_never_opens_steam() {
    for method in ["auto", "proton", "steam"] {
        let fixture = launch_fixture("steam");
        rewrite_state(&fixture, |state| {
            state["settings"]["launchMethod"] = serde_json::json!(method);
            state["settings"]["gameProfile"] = serde_json::Value::Null;
        });
        let (success, stdout, stderr) = dry_run(&fixture, &["launch", "--dry-run"]);
        let combined = format!("{stdout}\n{stderr}");
        assert!(!success, "{method} must require a saved profile");
        assert!(
            stderr.contains("Set up a Proton profile in Launch settings."),
            "{method} error must be actionable: {stderr}"
        );
        assert!(!combined.contains("steam://"), "Steam URL must never be produced: {combined}");
        assert!(!combined.contains("xdg-open"), "Steam dispatch must never be produced: {combined}");
        std::fs::remove_dir_all(&fixture.root).unwrap();
    }
}

fn assert_steam_vfs_spec(spec: &serde_json::Value, fixture: &LaunchFixture, method: &str) {
    let env = &spec["env"];
    let path = |path: &Path| path.to_string_lossy().into_owned();

    assert_eq!(env["GAMEID"], "umu-1643320", "{method} GAMEID");
    assert_eq!(env["STEAM_COMPAT_CLIENT_INSTALL_PATH"], path(&fixture.steam_root), "{method} client root");
    assert_eq!(env["WINEPREFIX"], path(&fixture.wine_prefix), "{method} prefix");
    assert_eq!(env["PROTONPATH"], path(&fixture.runner), "{method} runner");
    assert_eq!(env["PROTON_VERB"], "waitforexitandrun", "{method} verb");
    assert_eq!(env["LD_PRELOAD"], preload(&fixture.data), "{method} VFS preload");
    assert_eq!(env["S2MM_VFS_ROOT"], path(&fixture.game), "{method} VFS root");
    assert_eq!(env["S2MM_VFS_LAYER"], path(&fixture.data.join("vfs/layers/merged")), "{method} VFS layer");
    assert_eq!(env["S2MM_VFS_UPPER"], path(&fixture.data.join("overwrite")), "{method} VFS upper");
    assert!(env["S2MM_VFS_ALIAS"].as_str().is_some_and(|value| !value.is_empty()), "{method} VFS alias");
    assert!(env.get("S2MM_VFS_PASSTHROUGH").is_none(), "{method} passthrough must not be configured");
    let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"].as_str().expect("shared paths");
    assert!(shared.split(':').any(|entry| entry == path(&fixture.data)), "{method} shared paths: {shared}");
    assert!(shared.split(':').any(|entry| entry == path(&fixture.game)), "{method} shared paths: {shared}");
    assert_eq!(spec["argv"], serde_json::json!([path(&fixture.umu), path(&fixture.exe), "--selftest"]), "{method} argv");
    assert_eq!(spec["cwd"], path(&fixture.game), "{method} cwd");
    let serialized = serde_json::to_string(spec).unwrap();
    assert!(!serialized.contains("steam://"), "{method} must not contain a Steam URL");
    assert!(!serialized.contains("xdg-open"), "{method} must not contain xdg-open");
    for key in ["SteamClientLaunch", "SteamAppId", "SteamGameId"] {
        assert!(env.get(key).is_none(), "{method}: {key} must not be injected");
    }
}

#[test]
fn non_steam_explicit_proton_dry_run_keeps_vfs_without_steam_app_id_env() {
    let fixture = launch_fixture("gog");
    let spec = spec_json(&fixture);
    let env = &spec["env"];

    for key in ["GAMEID", "STEAM_COMPAT_CLIENT_INSTALL_PATH", "SteamClientLaunch", "SteamAppId", "SteamGameId"] {
        assert!(env.get(key).is_none(), "{key} must not be set for a non-Steam launch");
    }
    assert_eq!(env["WINEPREFIX"], fixture.wine_prefix.to_string_lossy().as_ref());
    assert_eq!(env["LD_PRELOAD"], preload(&fixture.data));
    assert_eq!(spec["argv"], serde_json::json!([
        fixture.umu.to_string_lossy(),
        fixture.exe.to_string_lossy(),
        "--selftest"
    ]));
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn launch_dry_runs_do_not_create_a_data_directory() {
    let data = std::env::temp_dir().join(format!("s2mm-dry-run-{}", uuid::Uuid::new_v4()));
    let mut created_by = Vec::new();
    for args in [&["launch", "--dry-run"][..], &["vfs", "launch", "--dry-run"][..]] {
        let output = std::process::Command::new(env!("CARGO_BIN_EXE_stalker2mm"))
            .args(args)
            .env("S2MM_DATA", &data)
            .env_remove("APPIMAGE")
            .output()
            .unwrap();
        if data.exists() {
            std::fs::remove_dir_all(&data).unwrap();
            created_by.push(args);
        }
        assert!(!output.status.success());
        assert!(String::from_utf8_lossy(&output.stderr).contains("No game folder set"));
    }
    assert!(created_by.is_empty(), "dry-run created the data directory: {created_by:?}");
}

#[test]
fn help_output_lists_vfs_commands_and_no_run_command() {
    let data = std::env::temp_dir().join(format!("s2mm-help-{}", uuid::Uuid::new_v4()));
    let output = Command::new(env!("CARGO_BIN_EXE_stalker2mm"))
        .arg("help")
        .env("S2MM_DATA", &data)
        .env_remove("APPIMAGE")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "help failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines: Vec<&str> = stdout.lines().map(str::trim).collect();
    for command in [
        "s2mm vfs farm",
        "s2mm vfs launch",
        "s2mm vfs session",
        "s2mm vfs finish",
    ] {
        assert!(
            lines.iter().any(|line| line.starts_with(command)),
            "help must list `{command}`: {stdout}"
        );
    }
    assert!(
        !lines.iter().any(|line| line.starts_with("s2mm vfs run")),
        "help must not list `s2mm vfs run`: {stdout}"
    );
    assert!(
        !data.exists(),
        "help must not create the data directory: {}",
        data.display()
    );
}
