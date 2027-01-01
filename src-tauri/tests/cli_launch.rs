use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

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
        "version": 2,
        "settings": {
            "gamePath": game.to_string_lossy(),
            "platform": platform,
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
            }
        },
        "mods": [],
        "activeProfile": "Default",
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

fn assert_no_steam_save_dir(fixture: &LaunchFixture, label: &str) {
    let steam_saves = fixture
        .wine_prefix
        .join("drive_c/users/steamuser/AppData/Local/Stalker2/Saved/STEAM/SaveGames");
    assert!(
        !steam_saves.exists(),
        "{label}: dry-run must not create {}",
        steam_saves.display()
    );
}

fn preload(data: &Path) -> String {
    format!(
        "{}:{}",
        data.join("vfs/s2mm-vfs.so").display(),
        data.join("vfs/s2mm-vfs32.so").display()
    )
}

fn assert_vfs_spec(spec: &serde_json::Value, fixture: &LaunchFixture, label: &str) {
    let env = &spec["env"];
    let path = |path: &Path| path.to_string_lossy().into_owned();

    assert_eq!(
        env["WINEPREFIX"],
        path(&fixture.wine_prefix),
        "{label} prefix"
    );
    assert_eq!(env["PROTONPATH"], path(&fixture.runner), "{label} runner");
    assert_eq!(env["PROTON_VERB"], "waitforexitandrun", "{label} verb");
    assert_eq!(
        env["LD_PRELOAD"],
        preload(&fixture.data),
        "{label} VFS preload"
    );
    assert_eq!(
        env["S2MM_VFS_ROOT"],
        path(&fixture.game),
        "{label} VFS root"
    );
    assert_eq!(
        env["S2MM_VFS_LAYER"],
        path(&fixture.data.join("vfs/layers/merged")),
        "{label} VFS layer"
    );
    assert_eq!(
        env["S2MM_VFS_UPPER"],
        path(&fixture.data.join("overwrite")),
        "{label} VFS upper"
    );
    assert_eq!(
        env["S2MM_VFS_UPPER_ROOTS"],
        "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot",
        "{label} VFS upper roots"
    );
    assert!(
        env["S2MM_VFS_ALIAS"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        "{label} VFS alias"
    );
    assert!(
        env.get("S2MM_VFS_PASSTHROUGH").is_none(),
        "{label} passthrough must not be configured"
    );
    let shared = env["PRESSURE_VESSEL_FILESYSTEMS_RW"]
        .as_str()
        .expect("shared paths");
    assert!(
        shared.split(':').any(|entry| entry == path(&fixture.data)),
        "{label} shared paths: {shared}"
    );
    assert!(
        shared.split(':').any(|entry| entry == path(&fixture.game)),
        "{label} shared paths: {shared}"
    );
    assert_eq!(
        spec["argv"],
        serde_json::json!([path(&fixture.umu), path(&fixture.exe), "--selftest"]),
        "{label} argv"
    );
    assert_eq!(spec["cwd"], path(&fixture.game), "{label} cwd");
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
    assert_eq!(
        env["S2MM_VFS_UPPER_ROOTS"],
        "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
    );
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
    assert_no_steam_save_dir(&fixture, "steam explicit proton");
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn stale_launch_methods_do_not_affect_vfs_dry_run() {
    for method in ["auto", "proton", "steam", "direct", "lutris"] {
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
        assert_no_steam_save_dir(&fixture, method);
        std::fs::remove_dir_all(&fixture.root).unwrap();
    }
}

#[test]
fn launch_and_vfs_launch_dry_runs_use_vfs_for_steam_gog_and_lutris_settings() {
    for (label, platform, lutris) in [
        ("steam", "steam", false),
        ("gog", "gog", false),
        ("lutris", "gog", true),
    ] {
        for legacy in [None, Some(true), Some(false)] {
            let fixture = launch_fixture(platform);
            rewrite_state(&fixture, |state| {
                if lutris {
                    state["settings"]["gameProfile"]["lutrisId"] = serde_json::json!(42);
                }
                if let Some(value) = legacy {
                    state["settings"]["vfsStaging"] = serde_json::json!(value);
                } else {
                    state["settings"]
                        .as_object_mut()
                        .unwrap()
                        .remove("vfsStaging");
                }
            });
            let label = format!("{label} legacy={legacy:?}");
            let (success, stdout, stderr) = dry_run(&fixture, &["launch", "--dry-run"]);
            assert!(success, "{label} launch --dry-run failed: {stderr}");
            let spec: serde_json::Value = serde_json::from_str(&stdout).unwrap();
            assert_vfs_spec(&spec, &fixture, &label);
            if platform == "steam" {
                assert_eq!(spec["env"]["GAMEID"], "umu-1643320", "{label} GAMEID");
            } else {
                for key in [
                    "GAMEID",
                    "STEAM_COMPAT_CLIENT_INSTALL_PATH",
                    "SteamClientLaunch",
                    "SteamAppId",
                    "SteamGameId",
                ] {
                    assert!(
                        spec["env"].get(key).is_none(),
                        "{label}: {key} must not be set"
                    );
                }
            }
            let (vfs_success, vfs_stdout, vfs_stderr) =
                dry_run(&fixture, &["vfs", "launch", "--dry-run"]);
            assert!(
                vfs_success,
                "{label} vfs launch --dry-run failed: {vfs_stderr}"
            );
            let vfs_spec: serde_json::Value = serde_json::from_str(&vfs_stdout).unwrap();
            assert_eq!(vfs_spec, spec, "{label} launch and vfs launch must match");
            assert_no_steam_save_dir(&fixture, &label);
            std::fs::remove_dir_all(&fixture.root).unwrap();
        }
    }
}

#[test]
fn steam_missing_profile_dry_run_is_actionable_and_never_opens_steam() {
    for method in ["auto", "proton", "steam", "direct", "lutris"] {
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
        assert_no_steam_save_dir(&fixture, method);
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
    assert_eq!(env["S2MM_VFS_UPPER_ROOTS"], "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot", "{method} VFS upper roots");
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
fn enabled_mangohud_dry_runs_report_env_without_writing_config() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["mangohud"] = serde_json::json!({ "enabled": true });
    });
    let config = fixture.data.join("mangohud.conf");
    let mut before: Vec<String> = std::fs::read_dir(&fixture.data)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    before.sort();

    for args in [
        &["launch", "--dry-run"][..],
        &["vfs", "launch", "--dry-run"][..],
    ] {
        let (success, stdout, stderr) = dry_run(&fixture, args);
        assert!(success, "{args:?} failed: {stderr}");
        let spec: serde_json::Value = serde_json::from_str(&stdout).unwrap();
        assert_eq!(spec["env"]["MANGOHUD"], "1", "{args:?}");
        assert_eq!(
            spec["env"]["MANGOHUD_CONFIGFILE"],
            serde_json::json!(config.to_string_lossy()),
            "{args:?}"
        );
        assert!(
            !config.exists(),
            "{args:?} must not write {}",
            config.display()
        );
    }

    let mut after: Vec<String> = std::fs::read_dir(&fixture.data)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    after.sort();
    assert_eq!(
        after, before,
        "dry-run must not create or write MangoHud data artifacts"
    );
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn steam_dry_runs_never_touch_steam_config_or_launch_script() {
    let fixture = launch_fixture("steam");
    let loginusers = "\"users\"\n{\n\t\"222\"\n\t{\n\t\t\"MostRecent\"\t\t\"1\"\n\t\t\"Timestamp\"\t\t\"100\"\n\t\t\"WantsOfflineMode\"\t\t\"0\"\n\t}\n}\n";
    let config_dir = fixture.steam_root.join("config");
    std::fs::create_dir_all(&config_dir).unwrap();
    let config_path = config_dir.join("loginusers.vdf");
    std::fs::write(&config_path, loginusers).unwrap();
    let marker = fixture.root.join("steam-script-ran");
    write_executable(
        &fixture.steam_root.join("steam.sh"),
        &format!("#!/bin/sh\necho \"$@\" >> '{}'\n", marker.display()),
    );
    rewrite_state(&fixture, |state| {
        state["settings"]["steamAutoStartOffline"] = serde_json::json!(true);
        state["settings"]["steamStartMinimized"] = serde_json::json!(true);
    });

    for args in [
        &["launch", "--dry-run"][..],
        &["vfs", "launch", "--dry-run"][..],
    ] {
        let (success, _stdout, stderr) = dry_run(&fixture, args);
        assert!(success, "{args:?} failed: {stderr}");
        assert!(
            !marker.exists(),
            "{args:?} must not run the Steam launch script"
        );
        assert_eq!(
            std::fs::read_to_string(&config_path).unwrap(),
            loginusers,
            "{args:?} must not change loginusers.vdf"
        );
        assert!(
            !fixture.data.join("steam-backups").exists(),
            "{args:?} must not create Steam backups"
        );
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn enabled_mangohud_launch_writes_config_before_spawn_check() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["mangohud"] = serde_json::json!({ "enabled": true });
    });
    let empty_bin = fixture.home.join("empty-bin");
    std::fs::create_dir_all(&empty_bin).unwrap();

    let output = fixture_command(&fixture, &["vfs", "launch"])
        .env("PATH", &empty_bin)
        .output()
        .unwrap();
    assert!(
        !output.status.success(),
        "launch must fail without a systemd user session"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("systemd"),
        "failure must come from the scope manager check: {stderr}"
    );
    let config = fixture.data.join("mangohud.conf");
    assert!(
        config.is_file(),
        "enabled launch must write the MangoHud config before spawning"
    );
    let content = std::fs::read_to_string(&config).unwrap();
    assert!(
        content.lines().any(|line| line == "fps"),
        "generated config must include default metrics: {content}"
    );
    for path in ["staging/run.json", "staging/lock", "vfs/session.json"] {
        assert!(
            !fixture.data.join(path).exists(),
            "{path} must not be left behind"
        );
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn enabled_mangohud_config_write_failure_leaves_no_run_state() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["mangohud"] = serde_json::json!({ "enabled": true });
    });
    let config = fixture.data.join("mangohud.conf");
    std::fs::create_dir(&config).unwrap();

    let output = run_fixture(&fixture, &["vfs", "launch"]);
    assert!(
        !output.status.success(),
        "config write failure must fail launch"
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("MangoHud") && stderr.contains(&config.display().to_string()),
        "config write error must name the path: {stderr}"
    );
    for path in ["staging/run.json", "staging/lock", "vfs/session.json"] {
        assert!(
            !fixture.data.join(path).exists(),
            "{path} must not be created on config write failure"
        );
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn launch_dry_runs_do_not_create_a_data_directory() {
    let data = std::env::temp_dir().join(format!("s2mm-dry-run-{}", uuid::Uuid::new_v4()));
    let mut created_by = Vec::new();
    for args in [&["launch", "--dry-run"][..], &["vfs", "launch", "--dry-run"][..], &["vfs", "run", "--dry-run", "--", "/bin/true"][..]] {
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
fn help_output_lists_vfs_commands_including_run() {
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
        "s2mm vfs run",
        "s2mm vfs session",
        "s2mm vfs finish",
    ] {
        assert!(
            lines.iter().any(|line| line.starts_with(command)),
            "help must list `{command}`: {stdout}"
        );
    }
    for removed in ["s2mm apply", "s2mm verify", "s2mm staging"] {
        assert!(
            !lines.iter().any(|line| line.starts_with(removed)),
            "help must not list removed `{removed}`: {stdout}"
        );
    }
    assert!(
        !stdout.contains("Real apply requires --yes"),
        "help must not describe the removed apply command: {stdout}"
    );
    assert!(
        !data.exists(),
        "help must not create the data directory: {}",
        data.display()
    );
}

#[test]
fn removed_non_vfs_cli_commands_fail_with_explicit_vfs_only_errors() {
    let fixture = launch_fixture("gog");
    for args in [
        &["apply"][..],
        &["apply", "--yes"][..],
        &["verify"][..],
        &["staging", "status"][..],
        &["staging", "recover"][..],
    ] {
        let output = run_fixture(&fixture, args);
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !output.status.success(),
            "{args:?} must exit non-zero\nstdout: {}\nstderr: {stderr}",
            String::from_utf8_lossy(&output.stdout)
        );
        assert!(
            stderr.contains("VFS is the only launch mode"),
            "{args:?} error must explain that VFS is the only launch mode: {stderr}"
        );
        assert!(
            !stderr.to_lowercase().contains("staging recover"),
            "{args:?} must not mention staging recover: {stderr}"
        );
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

fn apply_fixture_env(command: &mut Command, fixture: &LaunchFixture) {
    command
        .env("S2MM_DATA", &fixture.data)
        .env("HOME", &fixture.home)
        .env("PATH", "/usr/bin:/bin")
        .env_remove("APPIMAGE")
        .env_remove("APPDIR")
        .env_remove("XDG_CURRENT_DESKTOP")
        .env_remove("XDG_SESSION_DESKTOP")
        .env_remove("PRESSURE_VESSEL_FILESYSTEMS_RW")
        .env_remove("LD_PRELOAD");
}

fn fixture_command(fixture: &LaunchFixture, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_stalker2mm"));
    command.args(args);
    apply_fixture_env(&mut command, fixture);
    command
}

fn run_fixture(fixture: &LaunchFixture, args: &[&str]) -> std::process::Output {
    fixture_command(fixture, args).output().unwrap()
}

fn add_fixture_mod(fixture: &LaunchFixture) {
    let content = fixture.data.join("mods/fixture");
    std::fs::create_dir_all(&content).unwrap();
    std::fs::write(content.join("mod.txt"), "from merged mod").unwrap();
    let profile_dir = fixture.data.join("profiles/Default");
    std::fs::create_dir_all(&profile_dir).unwrap();
    std::fs::write(
        profile_dir.join("modlist.txt"),
        "# This file was automatically generated by Mod Organizer.\r\n+fixture\r\n",
    )
    .unwrap();
    rewrite_state(fixture, |state| {
        state["mods"] = serde_json::json!([{
            "id": "fixture",
            "name": "fixture",
            "version": null,
            "author": null,
            "summary": null,
            "installedAt": 0,
            "updatedAt": 0,
            "archiveName": null,
            "nexus": null,
            "pictureUrl": null,
            "layout": {
                "root": "",
                "fomod": false,
                "base": [
                    {"src": "mod.txt", "dest": "Stalker2/Content/Paks/mod.txt"}
                ],
                "groups": []
            }
        }]);
    });
}

#[test]
fn launch_dry_run_reads_unmigrated_legacy_overwrite_without_mutating_it() {
    let fixture = launch_fixture("gog");
    let overwrite = fixture.data.join("overwrite");
    let legacy_dll = overwrite.join("Stalker2/Binaries/Win64/dwmapi.dll");
    std::fs::create_dir_all(legacy_dll.parent().unwrap()).unwrap();
    std::fs::write(&legacy_dll, b"MZ").unwrap();
    let (success, stdout, stderr) = launch_dry_run(&fixture);
    assert!(
        success,
        "vfs launch --dry-run failed: {stderr}"
    );
    let spec: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let overrides = spec["env"]["WINEDLLOVERRIDES"]
        .as_str()
        .unwrap_or("");
    assert!(
        overrides.split(';').any(|entry| entry.contains("dwmapi") && entry.contains("n,b")),
        "legacy Overwrite DLL must reach dry-run WINEDLLOVERRIDES: {overrides}"
    );
    assert_eq!(std::fs::read(&legacy_dll).unwrap(), b"MZ");
    assert!(!overwrite.join("Win64/dwmapi.dll").exists());
    assert!(!overwrite.join("GameRoot").exists());
    assert!(!overwrite.join(".s2mm-layout").exists());
    assert!(!fixture.data.join("staging").exists());
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn overwrite_cli_migrates_old_layout_and_reports_logical_paths() {
    let fixture = launch_fixture("gog");
    let overwrite = fixture.data.join("overwrite");
    for (rel, bytes) in [
        ("Stalker2/Content/Paks/~mods/Old.pak", b"pak".as_slice()),
        ("Stalker2/Binaries/Win64/X.dll", b"dll".as_slice()),
        ("Custom/Readme.txt", b"readme".as_slice()),
        (".s2mm-whiteout/Stalker2/Config/engine.ini", b"".as_slice()),
    ] {
        let path = overwrite.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
    }
    let output = run_fixture(&fixture, &["overwrite", "list", "--json"]);
    assert!(
        output.status.success(),
        "overwrite list failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["files"],
        serde_json::json!([
            "Custom/Readme.txt",
            "Stalker2/Binaries/Win64/X.dll",
            "Stalker2/Content/Paks/~mods/Old.pak",
        ])
    );
    assert_eq!(
        std::fs::read(overwrite.join("~mods/Old.pak")).unwrap(),
        b"pak"
    );
    assert_eq!(
        std::fs::read(overwrite.join("Win64/X.dll")).unwrap(),
        b"dll"
    );
    assert_eq!(
        std::fs::read(overwrite.join("GameRoot/Custom/Readme.txt")).unwrap(),
        b"readme"
    );
    assert!(overwrite.join(".s2mm-layout").is_file());
    assert!(!overwrite.join("Stalker2").exists());
    assert!(!overwrite.join("Custom").exists());
    assert!(overwrite
        .join(".s2mm-whiteout/Stalker2/Config/engine.ini")
        .is_file());
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn overwrite_cli_migration_collision_fails_without_changes() {
    let fixture = launch_fixture("gog");
    let overwrite = fixture.data.join("overwrite");
    let old = overwrite.join("Stalker2/Content/Paks/~mods/Old.pak");
    let existing = overwrite.join("~mods/Old.pak");
    std::fs::create_dir_all(old.parent().unwrap()).unwrap();
    std::fs::create_dir_all(existing.parent().unwrap()).unwrap();
    std::fs::write(&old, b"old").unwrap();
    std::fs::write(&existing, b"existing").unwrap();
    let output = run_fixture(&fixture, &["overwrite", "list"]);
    assert!(!output.status.success(), "collision must refuse migration");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("migration collision"),
        "collision error must be clear: {stderr}"
    );
    assert_eq!(std::fs::read(&old).unwrap(), b"old");
    assert_eq!(std::fs::read(&existing).unwrap(), b"existing");
    assert!(!overwrite.join(".s2mm-layout").exists());
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn cli_mod_and_state_use_folder_names_and_skip_separators() {
    let fixture = launch_fixture("gog");
    let mods_root = fixture.data.join("mods");
    let mod_dir = mods_root.join("My Mod");
    std::fs::create_dir_all(&mod_dir).unwrap();
    std::fs::write(mod_dir.join("MyMod_P.pak"), b"pak").unwrap();
    let sep = mods_root.join("Group_separator");
    std::fs::create_dir_all(&sep).unwrap();
    std::fs::write(sep.join("meta.ini"), "[General]\r\n").unwrap();
    let profile_dir = fixture.data.join("profiles/Default");
    std::fs::create_dir_all(&profile_dir).unwrap();
    std::fs::write(
        profile_dir.join("modlist.txt"),
        "# This file was automatically generated by Mod Organizer.\r\n+My Mod\r\n+Group_separator\r\n",
    )
    .unwrap();
    std::fs::write(profile_dir.join("settings.ini"), "").unwrap();
    rewrite_state(&fixture, |state| {
        state["mods"] = serde_json::json!([{
            "id": "My Mod",
            "name": "My Mod",
            "installedAt": 0,
            "updatedAt": 0,
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }]);
    });

    let output = run_fixture(&fixture, &["mod", "list", "--json"]);
    assert!(
        output.status.success(),
        "mod list failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        value["mods"],
        serde_json::json!([{ "id": "My Mod", "name": "My Mod", "enabled": true }])
    );

    let output = run_fixture(&fixture, &["mod", "disable", "My Mod"]);
    assert!(
        output.status.success(),
        "mod disable failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let modlist = std::fs::read_to_string(profile_dir.join("modlist.txt")).unwrap();
    assert!(modlist.contains("-My Mod\r\n"), "{modlist}");
    assert!(modlist.contains("+Group_separator\r\n"), "{modlist}");

    let output = run_fixture(&fixture, &["state", "--json"]);
    assert!(
        output.status.success(),
        "state failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let value: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(value["profile"], "Default");
    assert_eq!(value["mods"], 1);
    assert_eq!(value["enabled"], 0);
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn vfs_run_dry_run_prints_command_cwd_and_vfs_env_without_staging() {
    let fixture = launch_fixture("gog");
    let (success, stdout, stderr) = dry_run(
        &fixture,
        &["vfs", "run", "--dry-run", "--", "/bin/echo", "hello world"],
    );
    assert!(success, "vfs run --dry-run failed: {stderr}");
    let spec: serde_json::Value = serde_json::from_str(&stdout).unwrap();
    let env = &spec["env"];
    let path = |path: &Path| path.to_string_lossy().into_owned();

    assert_eq!(
        spec["argv"],
        serde_json::json!(["/bin/echo", "hello world"])
    );
    assert_eq!(
        spec["cwd"],
        serde_json::json!(path(&std::env::current_dir().unwrap()))
    );
    let preload = env["LD_PRELOAD"].as_str().expect("LD_PRELOAD");
    assert_eq!(preload, path(&fixture.data.join("vfs/s2mm-vfs.so")));
    assert!(
        !preload.contains("s2mm-vfs32.so"),
        "native command must preload only the host 64-bit shim: {preload}"
    );
    assert_eq!(env["S2MM_VFS_ROOT"], path(&fixture.game));
    assert_eq!(env["S2MM_VFS_UPPER"], path(&fixture.data.join("overwrite")));
    assert_eq!(
        env["S2MM_VFS_UPPER_ROOTS"],
        "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot"
    );
    assert_eq!(
        env["S2MM_VFS_LAYER"],
        path(&fixture.data.join("vfs/layers/merged"))
    );
    assert!(
        env["S2MM_VFS_ALIAS"]
            .as_str()
            .is_some_and(|value| !value.is_empty()),
        "S2MM_VFS_ALIAS must be present and non-empty with a saved profile"
    );
    assert!(
        env.get("S2MM_VFS_REDIRECTS").is_none(),
        "vfs run must not set S2MM_VFS_REDIRECTS"
    );
    assert_eq!(
        spec["removed_env"],
        serde_json::json!(["S2MM_VFS_REDIRECTS"]),
        "vfs run must list inherited S2MM_VFS_REDIRECTS in removed_env"
    );
    for dir in ["staging", "vfs", "overwrite"] {
        assert!(
            !fixture.data.join(dir).exists(),
            "dry-run must not stage {dir}"
        );
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn vfs_run_runs_native_command_through_vfs_without_profile_and_cleans_up() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["gameProfile"] = serde_json::Value::Null;
    });
    std::fs::remove_file(&fixture.umu).unwrap();
    let overwrite = fixture.data.join("overwrite");
    std::fs::create_dir_all(&overwrite).unwrap();
    std::fs::write(overwrite.join(".s2mm-layout"), b"v2\n").unwrap();
    let paks = overwrite.join("GameRoot/Stalker2/Content/Paks");
    std::fs::create_dir_all(&paks).unwrap();
    std::fs::write(paks.join("overlay.txt"), "from overwrite").unwrap();
    add_fixture_mod(&fixture);

    let script = r#"printf 'visible-out\n'
if [ ! -f "$S2MM_DATA/staging/lock" ] || [ ! -f "$S2MM_DATA/staging/run.json" ] || [ ! -f "$S2MM_DATA/vfs/session.json" ]; then
  printf 'session missing\n' >&2
  exit 9
fi
printf 'session=active\n'
IFS= read -r value < "$S2MM_VFS_ROOT/Stalker2/Content/Paks/overlay.txt"
printf 'read=%s\n' "$value"
IFS= read -r mod_value < "$S2MM_VFS_ROOT/Stalker2/Content/Paks/mod.txt"
printf 'mod=%s\n' "$mod_value"
printf 'new-file\n' > "$S2MM_VFS_ROOT/Stalker2/Content/Paks/created.txt"
printf 'root=%s\n' "$S2MM_VFS_ROOT"
printf 'upper=%s\n' "$S2MM_VFS_UPPER"
printf 'layer=%s\n' "$S2MM_VFS_LAYER"
printf 'alias=%s\n' "$S2MM_VFS_ALIAS"
printf 'preload=%s\n' "$LD_PRELOAD"
"#;
    let output = run_fixture(&fixture, &["vfs", "run", "--", "/bin/sh", "-c", script]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "vfs run failed\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        stdout.contains("visible-out"),
        "stdio must stay visible: {stdout}"
    );
    assert!(
        stdout.contains("session=active"),
        "VFS session and lock must exist during the run: {stdout}"
    );
    assert!(
        stdout.contains("read=from overwrite"),
        "command must see Overwrite: {stdout}"
    );
    assert!(
        stdout.contains("mod=from merged mod"),
        "command must see the merged farm layer: {stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "preload={}",
            fixture.data.join("vfs/s2mm-vfs.so").display()
        )),
        "LD_PRELOAD must point at the host shim: {stdout}"
    );
    assert!(
        stdout.contains(&format!("root={}", fixture.game.display())),
        "S2MM_VFS_ROOT: {stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "upper={}",
            fixture.data.join("overwrite").display()
        )),
        "S2MM_VFS_UPPER: {stdout}"
    );
    assert!(
        stdout.contains(&format!(
            "layer={}",
            fixture.data.join("vfs/layers/merged").display()
        )),
        "S2MM_VFS_LAYER: {stdout}"
    );
    assert!(
        stdout.contains("alias="),
        "S2MM_VFS_ALIAS must be set: {stdout}"
    );
    assert_eq!(
        std::fs::read_to_string(paks.join("created.txt")).unwrap(),
        "new-file\n"
    );
    assert!(
        !fixture
            .game
            .join("Stalker2/Content/Paks/created.txt")
            .exists(),
        "VFS writes must land in Overwrite, not the game folder"
    );
    assert!(!fixture.data.join("staging/run.json").exists());
    assert!(!fixture.data.join("staging/lock").exists());
    assert!(!fixture.data.join("vfs/session.json").exists());
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn vfs_run_propagates_exit_status_and_cleans_up_on_failure() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["gameProfile"] = serde_json::Value::Null;
    });
    std::fs::remove_file(&fixture.umu).unwrap();
    let output = run_fixture(
        &fixture,
        &[
            "vfs",
            "run",
            "--",
            "/bin/sh",
            "-c",
            "printf 'command stderr\\n' >&2; exit 7",
        ],
    );
    assert_eq!(
        output.status.code(),
        Some(7),
        "exit status must propagate\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        String::from_utf8_lossy(&output.stderr).contains("command stderr"),
        "command stderr must stay visible"
    );
    assert!(!fixture.data.join("staging/run.json").exists());
    assert!(!fixture.data.join("staging/lock").exists());
    assert!(!fixture.data.join("vfs/session.json").exists());
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn vfs_run_spawn_failure_cleans_up_staging_state() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["gameProfile"] = serde_json::Value::Null;
    });
    let output = run_fixture(
        &fixture,
        &["vfs", "run", "--", "/nonexistent/s2mm-vfs-command"],
    );
    assert!(!output.status.success(), "missing program must fail");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        stderr.contains("s2mm-vfs-command"),
        "spawn failure must name the program: {stderr}"
    );
    assert!(!fixture.data.join("staging/run.json").exists());
    assert!(!fixture.data.join("staging/lock").exists());
    assert!(!fixture.data.join("vfs/session.json").exists());
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn vfs_run_rejects_missing_command_and_unsupported_forms() {
    let fixture = launch_fixture("gog");
    for args in [
        &["vfs", "run"][..],
        &["vfs", "run", "--dry-run"][..],
        &["vfs", "run", "--"][..],
        &["vfs", "run", "--dry-run", "--"][..],
        &["vfs", "run", "/bin/true"][..],
        &["vfs", "run", "--unknown", "--", "/bin/true"][..],
    ] {
        let (success, stdout, stderr) = dry_run(&fixture, args);
        assert!(!success, "{args:?} must fail");
        let combined = format!("{stdout}\n{stderr}");
        assert!(
            combined.contains("usage: s2mm vfs run [--dry-run] -- <program> [args...]"),
            "{args:?} must print explicit usage: {combined}"
        );
    }
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

struct ProcessGroupGuard(u32);

impl Drop for ProcessGroupGuard {
    fn drop(&mut self) {
        if self.0 > 0 {
            unsafe {
                libc::kill(-(self.0 as i32), libc::SIGKILL);
            }
        }
    }
}

fn process_group_alive(pgid: u32) -> bool {
    unsafe { libc::kill(-(pgid as i32), 0) == 0 }
}

fn wait_for_child_pid(path: &Path) -> u32 {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(path) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                return pid;
            }
        }
        assert!(Instant::now() < deadline, "child pid file was not written");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_run_state_pid(fixture: &LaunchFixture) -> (u32, serde_json::Value) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Ok(text) = std::fs::read_to_string(fixture.data.join("staging/run.json")) {
            if let Ok(state) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(pid) = state["pid"].as_u64() {
                    return (pid as u32, state);
                }
            }
        }
        assert!(
            Instant::now() < deadline,
            "vfs run did not record its child pid"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_process_group_gone(pgid: u32) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while process_group_alive(pgid) {
        assert!(
            Instant::now() < deadline,
            "process group {pgid} is still alive"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_cli_exit(child: &mut std::process::Child, label: &str) -> std::process::ExitStatus {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if Instant::now() >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("{label} did not exit in time");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn long_running_vfs_run(fixture: &LaunchFixture, pid_file: &Path) -> std::process::Child {
    let script = "echo $$ > \"$S2MM_TEST_CHILD_PID_FILE\"\nexec sleep 30\n";
    fixture_command(fixture, &["vfs", "run", "--", "/bin/sh", "-c", script])
        .env("S2MM_TEST_CHILD_PID_FILE", pid_file)
        .spawn()
        .unwrap()
}

#[test]
fn vfs_run_forwards_sigint_and_sigterm_and_cleans_up() {
    for (signal, name) in [(libc::SIGINT, "SIGINT"), (libc::SIGTERM, "SIGTERM")] {
        let fixture = launch_fixture("gog");
        rewrite_state(&fixture, |state| {
            state["settings"]["gameProfile"] = serde_json::Value::Null;
        });
        std::fs::remove_file(&fixture.umu).unwrap();
        let pid_file = fixture.root.join("child.pid");
        let mut parent = long_running_vfs_run(&fixture, &pid_file);
        let (state_pid, state) = wait_for_run_state_pid(&fixture);
        let child_pid = wait_for_child_pid(&pid_file);
        let _guard = ProcessGroupGuard(child_pid);
        assert_eq!(state_pid, child_pid, "{name}: recorded child pid");
        assert_eq!(state["kind"], "tool", "{name}: run kind");
        assert_eq!(state["toolName"], "s2mm vfs run", "{name}: run label");
        assert_eq!(state["mode"], "vfs", "{name}: run mode");
        let work_root = fixture.data.join("vfs/work");
        assert!(
            std::fs::read_dir(&work_root).unwrap().count() > 0,
            "{name}: per-run work directory must exist during the run"
        );

        unsafe {
            assert_eq!(libc::kill(parent.id() as i32, signal), 0);
        }
        let status = wait_for_cli_exit(&mut parent, &format!("vfs run parent ({name})"));
        assert_eq!(
            status.code(),
            Some(128 + signal),
            "{name}: interrupted CLI must exit with the signal status"
        );
        wait_for_process_group_gone(child_pid);
        for path in ["staging/run.json", "staging/lock", "vfs/session.json"] {
            assert!(
                !fixture.data.join(path).exists(),
                "{name}: {path} must be cleaned up"
            );
        }
        assert_eq!(
            std::fs::read_dir(&work_root)
                .map(|dir| dir.count())
                .unwrap_or(0),
            0,
            "{name}: per-run work directory must be removed"
        );
        drop(_guard);
        std::fs::remove_dir_all(&fixture.root).unwrap();
    }
}

#[test]
fn vfs_run_recovery_waits_for_a_live_child_after_parent_death() {
    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["gameProfile"] = serde_json::Value::Null;
    });
    std::fs::remove_file(&fixture.umu).unwrap();
    let pid_file = fixture.root.join("child.pid");
    let mut parent = long_running_vfs_run(&fixture, &pid_file);
    let (state_pid, state) = wait_for_run_state_pid(&fixture);
    let child_pid = wait_for_child_pid(&pid_file);
    let _guard = ProcessGroupGuard(child_pid);
    assert_eq!(state_pid, child_pid, "recorded child pid");
    assert_eq!(
        state["kind"], "tool",
        "run kind must not be reported as a game"
    );
    assert_eq!(state["toolName"], "s2mm vfs run", "run label");
    let session_path = fixture.data.join("vfs/session.json");
    assert!(
        session_path.is_file(),
        "session must be active during the run"
    );

    unsafe {
        assert_eq!(libc::kill(parent.id() as i32, libc::SIGKILL), 0);
    }
    let status = wait_for_cli_exit(&mut parent, "vfs run parent");
    assert_eq!(status.signal(), Some(libc::SIGKILL));
    assert!(
        process_group_alive(child_pid),
        "the child must survive an abrupt parent death"
    );

    let refused = run_fixture(&fixture, &["vfs", "finish"]);
    let refused_stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        !refused.status.success(),
        "recovery must refuse while the child is alive\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&refused.stdout),
        refused_stderr
    );
    assert!(
        !refused_stderr.to_lowercase().contains("staging recover"),
        "vfs finish must not point at the removed staging recover command: {refused_stderr}"
    );
    assert!(fixture.data.join("staging/run.json").is_file());
    assert!(fixture.data.join("staging/lock").is_file());
    assert!(session_path.is_file());

    unsafe {
        assert_eq!(libc::kill(-(child_pid as i32), libc::SIGKILL), 0);
    }
    wait_for_process_group_gone(child_pid);
    let recovered = run_fixture(&fixture, &["vfs", "finish"]);
    assert!(
        recovered.status.success(),
        "recovery must finish after the child exits\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&recovered.stdout),
        String::from_utf8_lossy(&recovered.stderr)
    );
    assert!(!fixture.data.join("staging/run.json").exists());
    assert!(!fixture.data.join("staging/lock").exists());
    assert!(!session_path.exists());
    assert_eq!(
        std::fs::read_dir(fixture.data.join("vfs/work"))
            .map(|dir| dir.count())
            .unwrap_or(0),
        0,
        "per-run work directory must be removed"
    );
    drop(_guard);
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

#[test]
fn vfs_finish_clears_a_stale_lock_without_a_run_file() {
    let fixture = launch_fixture("gog");
    let lock = fixture.data.join("staging/lock");
    std::fs::create_dir_all(lock.parent().unwrap()).unwrap();
    std::fs::write(&lock, b"stale").unwrap();
    assert!(lock.is_file(), "fixture must start with a stale lock");

    let output = run_fixture(&fixture, &["vfs", "finish"]);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        output.status.success(),
        "vfs finish must clear a stale lock\nstdout: {stdout}\nstderr: {stderr}"
    );
    assert!(
        !lock.exists(),
        "vfs finish must remove the stale staging lock: {stdout}{stderr}"
    );
    assert_eq!(stdout.trim(), "finished", "vfs finish must report success");
    let json_output = run_fixture(&fixture, &["vfs", "finish", "--json"]);
    let json_stdout = String::from_utf8_lossy(&json_output.stdout);
    assert!(
        json_output.status.success(),
        "vfs finish --json failed: {}",
        String::from_utf8_lossy(&json_output.stderr)
    );
    let value: serde_json::Value = serde_json::from_str(&json_stdout).unwrap();
    assert_eq!(value, serde_json::json!({ "finished": true }));
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

fn open_pty_pair() -> (std::fs::File, std::fs::File) {
    use std::os::unix::io::FromRawFd;
    unsafe {
        let master = libc::posix_openpt(libc::O_RDWR | libc::O_NOCTTY);
        assert!(
            master >= 0,
            "posix_openpt failed: {}",
            std::io::Error::last_os_error()
        );
        assert_eq!(
            libc::grantpt(master),
            0,
            "grantpt failed: {}",
            std::io::Error::last_os_error()
        );
        assert_eq!(
            libc::unlockpt(master),
            0,
            "unlockpt failed: {}",
            std::io::Error::last_os_error()
        );
        let name = libc::ptsname(master);
        assert!(
            !name.is_null(),
            "ptsname failed: {}",
            std::io::Error::last_os_error()
        );
        let pts = std::ffi::CStr::from_ptr(name)
            .to_string_lossy()
            .into_owned();
        let c_pts = std::ffi::CString::new(pts).unwrap();
        let slave = libc::open(c_pts.as_ptr(), libc::O_RDWR | libc::O_NOCTTY);
        assert!(
            slave >= 0,
            "open pty slave failed: {}",
            std::io::Error::last_os_error()
        );
        (
            std::fs::File::from_raw_fd(master),
            std::fs::File::from_raw_fd(slave),
        )
    }
}

fn kill_fixture_run(fixture: &LaunchFixture, child: &mut std::process::Child) {
    if let Ok(text) = std::fs::read_to_string(fixture.data.join("staging/run.json")) {
        if let Ok(state) = serde_json::from_str::<serde_json::Value>(&text) {
            if let Some(pid) = state["pid"].as_u64() {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
        }
    }
    let _ = child.kill();
    let _ = child.wait();
    let _ = std::fs::remove_dir_all(&fixture.root);
}

fn wait_for_pty_output(
    rx: &std::sync::mpsc::Receiver<String>,
    seen: &mut String,
    needle: &str,
    fixture: &LaunchFixture,
    child: &mut std::process::Child,
) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while !seen.contains(needle) {
        if Instant::now() >= deadline {
            kill_fixture_run(fixture, child);
            panic!("timed out waiting for {needle:?}; output: {seen:?}");
        }
        match rx.recv_timeout(Duration::from_millis(50)) {
            Ok(line) => {
                seen.push_str(&line);
                seen.push('\n');
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                if !seen.contains(needle) {
                    kill_fixture_run(fixture, child);
                    panic!("output closed before {needle:?}; output: {seen:?}");
                }
            }
        }
    }
}

#[test]
fn vfs_run_interactive_pty_stdin_and_ctrl_c_cleanup() {
    use std::io::{BufRead, BufReader, Write};
    use std::os::unix::process::CommandExt;
    use std::sync::mpsc;

    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["gameProfile"] = serde_json::Value::Null;
    });
    std::fs::remove_file(&fixture.umu).unwrap();
    let script = fixture.root.join("interactive.sh");
    let pid_file = fixture.root.join("child.pid");
    std::fs::write(
        &script,
        r#"#!/bin/sh
printf 'ready\n'
stty -echo || exit 4
IFS= read -r line || exit 5
printf 'GOT:%s\n' "$line"
echo $$ > "$S2MM_TEST_CHILD_PID_FILE"
IFS= read -r second || exit 6
printf 'SECOND:%s\n' "$second"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (mut master, slave) = open_pty_pair();
    let script_arg = script.to_string_lossy().into_owned();
    let mut command = fixture_command(&fixture, &["vfs", "run", "--", &script_arg]);
    command
        .env("S2MM_TEST_CHILD_PID_FILE", &pid_file)
        .stdin(std::process::Stdio::from(slave))
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped());
    unsafe {
        command.pre_exec(|| {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut child = command.spawn().unwrap();
    drop(command);
    let stdout = child.stdout.take().unwrap();
    let stderr = child.stderr.take().unwrap();
    let (tx, rx) = mpsc::channel::<String>();
    let tx_err = tx.clone();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            match line {
                Ok(line) => {
                    let _ = tx.send(format!("out:{line}"));
                }
                Err(_) => break,
            }
        }
    });
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines() {
            match line {
                Ok(line) => {
                    let _ = tx_err.send(format!("err:{line}"));
                }
                Err(_) => break,
            }
        }
    });

    let mut seen = String::new();
    wait_for_pty_output(&rx, &mut seen, "ready", &fixture, &mut child);
    master.write_all(b"hello\n").unwrap();
    master.flush().unwrap();
    wait_for_pty_output(&rx, &mut seen, "GOT:hello", &fixture, &mut child);

    let child_pid = wait_for_child_pid(&pid_file);
    let _guard = ProcessGroupGuard(child_pid);
    master.write_all(&[3]).unwrap();
    master.flush().unwrap();
    let status = wait_for_cli_exit(&mut child, "interactive vfs run");
    assert_eq!(
        status.code(),
        Some(128 + libc::SIGINT),
        "Ctrl-C must interrupt the interactive child\noutput: {seen}"
    );
    wait_for_process_group_gone(child_pid);
    for path in ["staging/run.json", "staging/lock", "vfs/session.json"] {
        assert!(
            !fixture.data.join(path).exists(),
            "Ctrl-C must clean up {path}"
        );
    }
    assert_eq!(
        std::fs::read_dir(fixture.data.join("vfs/work"))
            .map(|dir| dir.count())
            .unwrap_or(0),
        0,
        "Ctrl-C must remove the per-run work directory"
    );
    drop(_guard);
    std::fs::remove_dir_all(&fixture.root).unwrap();
}

struct PtyCleanupGuard {
    root: PathBuf,
    data: PathBuf,
    events: PathBuf,
    pid_file: PathBuf,
    supervisor: Option<u32>,
    pids: Vec<u32>,
}

impl PtyCleanupGuard {
    fn new(root: PathBuf, data: PathBuf, events: PathBuf, pid_file: PathBuf) -> Self {
        Self {
            root,
            data,
            events,
            pid_file,
            supervisor: None,
            pids: Vec::new(),
        }
    }

    fn watch(&mut self, pid: u32) {
        if pid > 0 && !self.pids.contains(&pid) {
            self.pids.push(pid);
        }
    }

    fn watch_supervisor(&mut self, pid: u32) {
        self.watch(pid);
        self.supervisor = Some(pid);
    }

    fn collect_process_groups(&self) -> Vec<u32> {
        let mut pids = self.pids.clone();
        if let Ok(text) = std::fs::read_to_string(&self.pid_file) {
            if let Ok(pid) = text.trim().parse::<u32>() {
                pids.push(pid);
            }
        }
        if let Ok(text) = std::fs::read_to_string(&self.events) {
            for line in text.lines() {
                let rest = line
                    .strip_prefix("spawned pid=")
                    .or_else(|| line.strip_prefix("started pid="));
                if let Some(rest) = rest {
                    if let Ok(pid) = rest.trim().parse::<u32>() {
                        pids.push(pid);
                    }
                }
            }
        }
        if let Ok(text) = std::fs::read_to_string(self.data.join("staging/run.json")) {
            if let Ok(state) = serde_json::from_str::<serde_json::Value>(&text) {
                if let Some(pid) = state["pid"].as_u64() {
                    pids.push(pid as u32);
                }
            }
        }
        pids.sort_unstable();
        pids.dedup();
        pids
    }
}

impl Drop for PtyCleanupGuard {
    fn drop(&mut self) {
        for pid in self.collect_process_groups() {
            if pid > 0 {
                unsafe {
                    libc::kill(-(pid as i32), libc::SIGKILL);
                }
            }
        }
        if let Some(pid) = self.supervisor {
            let mut status: libc::c_int = 0;
            let deadline = Instant::now() + Duration::from_secs(2);
            loop {
                let waited = unsafe { libc::waitpid(pid as i32, &mut status, libc::WNOHANG) };
                if waited == pid as i32 {
                    break;
                }
                if waited == -1 {
                    let raw = std::io::Error::last_os_error().raw_os_error();
                    if raw == Some(libc::EINTR) {
                        if Instant::now() >= deadline {
                            break;
                        }
                        continue;
                    }
                    break;
                }
                if Instant::now() >= deadline {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
        }
        let _ = std::fs::remove_dir_all(&self.root);
    }
}

fn read_file_lossy(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_default()
}

fn wait_for_file_contains(path: &Path, needle: &str, label: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let text = read_file_lossy(path);
        if text.contains(needle) {
            return text;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {label} ({needle:?}) in {}: {text:?}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_event(path: &Path, matches: impl Fn(&str) -> bool, label: &str) -> String {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let text = read_file_lossy(path);
        if let Some(line) = text.lines().find(|line| matches(line)) {
            return line.to_string();
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {label} in {}: {text:?}",
            path.display()
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn event_fields(line: &str) -> std::collections::BTreeMap<&str, &str> {
    line.split_whitespace()
        .skip(1)
        .filter_map(|part| part.split_once('='))
        .collect()
}

fn wait_for_proc_state(pid: u32, expected: char, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let text = std::fs::read_to_string(format!("/proc/{pid}/status")).unwrap_or_default();
        let state = text
            .lines()
            .find_map(|line| line.strip_prefix("State:"))
            .and_then(|rest| rest.trim().chars().next());
        if state == Some(expected) {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "{label} process {pid} did not enter state {expected}: {text:?}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn wait_for_tcgetpgrp(fd: i32, expected: i32, label: &str) {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        let fg = unsafe { libc::tcgetpgrp(fd) };
        if fg == expected {
            return;
        }
        assert!(
            Instant::now() < deadline,
            "timed out waiting for {label}: tcgetpgrp={fg}, expected {expected}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn append_pty_event(path: &Path, line: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .unwrap();
    writeln!(file, "{line}").unwrap();
    file.flush().unwrap();
}

fn reset_signal_default(signal: libc::c_int) {
    unsafe {
        let mut action: libc::sigaction = std::mem::zeroed();
        action.sa_sigaction = libc::SIG_DFL;
        libc::sigemptyset(&mut action.sa_mask);
        action.sa_flags = 0;
        libc::sigaction(signal, &action, std::ptr::null_mut());
    }
}

fn with_sigttou_blocked<T>(f: impl FnOnce() -> T) -> T {
    unsafe {
        let mut blocked: libc::sigset_t = std::mem::zeroed();
        let mut previous: libc::sigset_t = std::mem::zeroed();
        libc::sigemptyset(&mut blocked);
        libc::sigaddset(&mut blocked, libc::SIGTTOU);
        libc::sigprocmask(libc::SIG_BLOCK, &blocked, &mut previous);
        let result = f();
        libc::sigprocmask(libc::SIG_SETMASK, &previous, std::ptr::null_mut());
        result
    }
}

fn set_terminal_foreground(pgid: libc::pid_t) -> libc::c_int {
    with_sigttou_blocked(|| unsafe { libc::tcsetpgrp(0, pgid) })
}

fn read_control_line() -> String {
    let mut bytes = Vec::new();
    let mut byte = 0u8;
    loop {
        let read = unsafe { libc::read(3, &mut byte as *mut u8 as *mut libc::c_void, 1) };
        if read < 0 {
            if std::io::Error::last_os_error().raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            break;
        }
        if read == 0 || byte == b'\n' {
            break;
        }
        bytes.push(byte);
    }
    String::from_utf8_lossy(&bytes).trim().to_string()
}

#[test]
fn vfs_run_pty_supervisor_helper() {
    if std::env::var("S2MM_PTY_SUPERVISOR").ok().as_deref() != Some("1") {
        return;
    }
    use std::os::unix::process::CommandExt;

    if unsafe { libc::fcntl(3, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
        panic!(
            "mark control fd close-on-exec failed: {}",
            std::io::Error::last_os_error()
        );
    }
    for signal in [libc::SIGTSTP, libc::SIGCONT, libc::SIGCHLD] {
        reset_signal_default(signal);
    }
    let events_path = PathBuf::from(std::env::var("S2MM_PTY_EVENTS").unwrap());
    let script = std::env::var("S2MM_PTY_SCRIPT").unwrap();
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg("kill -STOP $$; exec \"$@\"")
        .arg("sh")
        .arg(env!("CARGO_BIN_EXE_stalker2mm"))
        .arg("vfs")
        .arg("run")
        .arg("--")
        .arg(&script)
        .stdin(std::process::Stdio::inherit())
        .stdout(std::process::Stdio::inherit())
        .stderr(std::process::Stdio::inherit())
        .process_group(0);
    let child = command.spawn().expect("spawn s2mm in PTY supervisor");
    let pid = child.id() as libc::pid_t;
    append_pty_event(&events_path, &format!("spawned pid={pid}"));
    let mut status: libc::c_int = 0;
    loop {
        let waited = unsafe { libc::waitpid(pid, &mut status, libc::WUNTRACED) };
        if waited == -1 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            panic!("initial waitpid failed: {error}");
        }
        break;
    }
    assert!(
        libc::WIFSTOPPED(status),
        "expected initial SIGSTOP, raw status: {status}"
    );
    assert_eq!(
        set_terminal_foreground(pid),
        0,
        "initial tcsetpgrp failed: {}",
        std::io::Error::last_os_error()
    );
    assert_eq!(
        unsafe { libc::kill(-pid, libc::SIGCONT) },
        0,
        "initial SIGCONT failed: {}",
        std::io::Error::last_os_error()
    );
    append_pty_event(&events_path, &format!("started pid={pid}"));

    loop {
        let waited = unsafe { libc::waitpid(pid, &mut status, libc::WUNTRACED) };
        if waited == -1 {
            let error = std::io::Error::last_os_error();
            if error.raw_os_error() == Some(libc::EINTR) {
                continue;
            }
            let fg = unsafe { libc::tcgetpgrp(0) };
            append_pty_event(&events_path, &format!("exited code=-1 signal=0 fg={fg}"));
            panic!("waitpid failed: {error}");
        }
        if libc::WIFSTOPPED(status) {
            let stop_signal = libc::WSTOPSIG(status);
            let fg = unsafe { libc::tcgetpgrp(0) };
            append_pty_event(
                &events_path,
                &format!("stopped raw={status} sig={stop_signal} fg={fg}"),
            );
            let line = read_control_line();
            if line == "fg" {
                assert_eq!(
                    set_terminal_foreground(pid),
                    0,
                    "tcsetpgrp on fg failed: {}",
                    std::io::Error::last_os_error()
                );
                assert_eq!(
                    unsafe { libc::kill(-pid, libc::SIGCONT) },
                    0,
                    "SIGCONT on fg failed: {}",
                    std::io::Error::last_os_error()
                );
            } else {
                panic!("unexpected control line: {line:?}");
            }
            continue;
        }
        let code = if libc::WIFEXITED(status) {
            libc::WEXITSTATUS(status)
        } else {
            -1
        };
        let signal = if libc::WIFSIGNALED(status) {
            libc::WTERMSIG(status)
        } else {
            0
        };
        let fg = unsafe { libc::tcgetpgrp(0) };
        append_pty_event(
            &events_path,
            &format!("exited code={code} signal={signal} fg={fg}"),
        );
        drop(child);
        return;
    }
}

#[test]
fn vfs_run_interactive_pty_ctrl_z_restores_terminal_and_resumes() {
    use std::io::Write;
    use std::os::unix::io::{AsRawFd, FromRawFd};
    use std::os::unix::process::CommandExt;

    let fixture = launch_fixture("gog");
    rewrite_state(&fixture, |state| {
        state["settings"]["gameProfile"] = serde_json::Value::Null;
    });
    std::fs::remove_file(&fixture.umu).unwrap();
    let script = fixture.root.join("interactive.sh");
    let pid_file = fixture.root.join("child.pid");
    std::fs::write(
        &script,
        r#"#!/bin/sh
printf 'ready\n'
stty -echo || exit 4
IFS= read -r line || exit 5
printf 'GOT:%s\n' "$line"
echo $$ > "$S2MM_TEST_CHILD_PID_FILE"
IFS= read -r second || exit 6
printf 'SECOND:%s\n' "$second"
"#,
    )
    .unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();

    let (mut master, slave) = open_pty_pair();
    let master_fd = master.as_raw_fd();
    let log_path = fixture.root.join("pty.log");
    let events_path = fixture.root.join("events.log");
    let log = std::fs::File::create(&log_path).unwrap();
    let log_err = log.try_clone().unwrap();

    let mut pipe_fds = [-1; 2];
    assert_eq!(
        unsafe { libc::pipe2(pipe_fds.as_mut_ptr(), libc::O_CLOEXEC) },
        0,
        "pipe2 failed: {}",
        std::io::Error::last_os_error()
    );
    let control_read = pipe_fds[0];
    let mut control_write = unsafe { std::fs::File::from_raw_fd(pipe_fds[1]) };

    let script_arg = script.to_string_lossy().into_owned();
    let mut command = Command::new(std::env::current_exe().unwrap());
    command
        .args([
            "--exact",
            "vfs_run_pty_supervisor_helper",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("S2MM_PTY_SUPERVISOR", "1")
        .env("S2MM_PTY_EVENTS", &events_path)
        .env("S2MM_PTY_SCRIPT", &script_arg)
        .env("S2MM_TEST_CHILD_PID_FILE", &pid_file)
        .stdin(std::process::Stdio::from(slave))
        .stdout(std::process::Stdio::from(log))
        .stderr(std::process::Stdio::from(log_err));
    apply_fixture_env(&mut command, &fixture);
    unsafe {
        command.pre_exec(move || {
            if libc::setsid() < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::ioctl(libc::STDIN_FILENO, libc::TIOCSCTTY, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if control_read != 3 && libc::dup2(control_read, 3) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            if libc::fcntl(3, libc::F_SETFD, 0) < 0 {
                return Err(std::io::Error::last_os_error());
            }
            Ok(())
        });
    }
    let mut supervisor = command.spawn().unwrap();
    drop(command);
    unsafe {
        libc::close(control_read);
    }
    let supervisor_pid = supervisor.id();
    let mut cleanup = PtyCleanupGuard::new(
        fixture.root.clone(),
        fixture.data.clone(),
        events_path.clone(),
        pid_file.clone(),
    );
    cleanup.watch_supervisor(supervisor_pid);

    wait_for_file_contains(&log_path, "ready", "interactive script ready");
    master.write_all(b"hello\n").unwrap();
    master.flush().unwrap();
    wait_for_file_contains(&log_path, "GOT:hello", "GOT:hello output");
    let child_pid = wait_for_child_pid(&pid_file);
    cleanup.watch(child_pid);

    let started = wait_for_event(
        &events_path,
        |line| line.starts_with("started pid="),
        "started event",
    );
    let started_fields = event_fields(&started);
    let s2mm_pid: u32 = started_fields["pid"].parse().unwrap();
    cleanup.watch(s2mm_pid);
    assert_eq!(
        unsafe { libc::tcgetpgrp(master_fd) },
        child_pid as i32,
        "initial terminal handoff must give the foreground to the child"
    );

    master.write_all(&[0x1a]).unwrap();
    master.flush().unwrap();
    let stopped = wait_for_event(
        &events_path,
        |line| line.starts_with("stopped "),
        "stopped event",
    );
    let stopped_fields = event_fields(&stopped);
    let raw: i32 = stopped_fields["raw"].parse().unwrap();
    let sig: i32 = stopped_fields["sig"].parse().unwrap();
    let fg: i32 = stopped_fields["fg"].parse().unwrap();
    assert!(
        libc::WIFSTOPPED(raw),
        "supervisor must see WIFSTOPPED: {stopped}"
    );
    assert_eq!(sig, libc::SIGTSTP, "parent stop signal: {stopped}");
    assert_eq!(
        fg, s2mm_pid as i32,
        "stop must restore the invoking pgrp: {stopped}"
    );
    assert_eq!(
        unsafe { libc::tcgetpgrp(master_fd) },
        s2mm_pid as i32,
        "terminal foreground must be restored to the invoking pgrp"
    );
    wait_for_proc_state(s2mm_pid, 'T', "s2mm");
    wait_for_proc_state(child_pid, 'T', "interactive child");
    for path in ["staging/run.json", "staging/lock", "vfs/session.json"] {
        assert!(
            fixture.data.join(path).exists(),
            "paused run must keep {path}"
        );
    }

    control_write.write_all(b"fg\n").unwrap();
    control_write.flush().unwrap();
    wait_for_tcgetpgrp(
        master_fd,
        child_pid as i32,
        "terminal re-handed to the child on fg",
    );
    master.write_all(b"second\n").unwrap();
    master.flush().unwrap();
    wait_for_file_contains(&log_path, "SECOND:second", "SECOND:second output");
    let exited = wait_for_event(
        &events_path,
        |line| line.starts_with("exited "),
        "exited event",
    );
    let exited_fields = event_fields(&exited);
    assert_eq!(exited_fields["code"], "0", "s2mm exit code: {exited}");
    assert_eq!(exited_fields["signal"], "0", "s2mm exit signal: {exited}");
    let status = wait_for_cli_exit(&mut supervisor, "pty supervisor");
    assert!(
        status.success(),
        "pty supervisor must exit successfully: {status:?}"
    );

    for path in ["staging/run.json", "staging/lock", "vfs/session.json"] {
        assert!(
            !fixture.data.join(path).exists(),
            "resumed run must clean up {path}"
        );
    }
    assert_eq!(
        std::fs::read_dir(fixture.data.join("vfs/work"))
            .map(|dir| dir.count())
            .unwrap_or(0),
        0,
        "resumed run must remove the per-run work directory"
    );
    wait_for_process_group_gone(child_pid);
    wait_for_process_group_gone(s2mm_pid);
    wait_for_process_group_gone(supervisor_pid);
    drop(cleanup);
}
