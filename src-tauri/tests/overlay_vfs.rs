//! End-to-end checks for the LD_PRELOAD VFS shim.
//!
//! The test runs real host processes with the embedded shim preloaded and
//! checks MO2/USVFS write routing: Overwrite > active mod layer > real game
//! folder, with the real game folder never modified.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn temp(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("s2mm-vfs-it-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("root/dir")).unwrap();
    fs::create_dir_all(dir.join("layer/dir")).unwrap();
    fs::create_dir_all(dir.join("layer/newdir")).unwrap();
    fs::create_dir_all(dir.join("upper")).unwrap();
    dir
}

fn write(path: &Path, text: &str) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).unwrap();
    }
    fs::write(path, text).unwrap();
}

fn shim(dir: &Path) -> PathBuf {
    let shim = dir.join("vfs.so");
    fs::write(&shim, stalker2mm_lib::overlay::vfs::shim_bytes()).unwrap();
    shim
}

fn run_sh(
    script: &str,
    dir: &Path,
    game: &Path,
    upper: &Path,
    layer: &Path,
    extra_env: &[(&str, &str)],
) -> Output {
    let shim = dir.join("vfs.so");
    let mut command = Command::new("/bin/sh");
    command
        .arg("-c")
        .arg(script)
        .arg("sh")
        .arg(game)
        .arg(upper)
        .arg(layer)
        .env("LD_PRELOAD", &shim)
        .env("S2MM_VFS_ROOT", game)
        .env("S2MM_VFS_UPPER", upper)
        .env("S2MM_VFS_LAYER", layer);
    for (key, value) in extra_env {
        command.env(key, value);
    }
    command.output().expect("run sh with the VFS shim")
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn relative_enumeration_with_symlinked_root_includes_overlay() {
    let dir = temp("symlink");
    let root = dir.join("root");
    let link = dir.join("game-link");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    std::os::unix::fs::symlink(&root, &link).unwrap();
    write(&root.join("dir/real.txt"), "real");
    write(&layer.join("dir/mod.txt"), "mod");
    shim(&dir);
    let output = Command::new("/bin/sh")
        .args([
            "-c",
            r#"
set -eu
[ "$(ls "$1/dir" | LC_ALL=C sort | tr '\n' ' ')" = "mod.txt real.txt " ]
[ "$(ls "$2/dir" | LC_ALL=C sort | tr '\n' ' ')" = "mod.txt real.txt " ]
cd "$1/dir"
[ "$(ls . | LC_ALL=C sort | tr '\n' ' ')" = "mod.txt real.txt " ]
[ "$(cat mod.txt)" = "mod" ]
echo relative-mod > mod.txt
[ "$(cat "$3/dir/mod.txt")" = relative-mod ]
if [ -e "$4/dir/mod.txt" ]; then exit 1; fi
echo relative-new > new-rel.txt
[ -f "$4/dir/new-rel.txt" ]
"#,
            "sh",
        ])
        .arg(&link)
        .arg(&root)
        .arg(&layer)
        .arg(&upper)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &link)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        fs::read_to_string(root.join("dir/real.txt")).unwrap(),
        "real"
    );
    assert_eq!(
        fs::read_to_string(layer.join("dir/mod.txt")).unwrap(),
        "relative-mod\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("dir/new-rel.txt")).unwrap(),
        "relative-new\n"
    );
    assert!(!root.join("dir/new-rel.txt").exists());
}

#[test]
fn write_routing_uses_overwrite_mod_source_and_protected_game_files() {
    let dir = temp("routing");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let mod_src = dir.join("mods/m/files");

    write(&root.join("real.txt"), "real");
    write(&root.join("dir/real.txt"), "real-dir");
    write(&root.join("dir/real2.txt"), "real2");
    write(&root.join("base-only.txt"), "base-only");
    write(&mod_src.join("real.txt"), "mod-real");
    write(&mod_src.join("rename-target.txt"), "rename-target");
    fs::create_dir_all(&layer).unwrap();
    fs::hard_link(&mod_src.join("real.txt"), &layer.join("real.txt")).unwrap();
    fs::hard_link(
        &mod_src.join("rename-target.txt"),
        &layer.join("rename-target.txt"),
    )
    .unwrap();
    write(&layer.join("mod-only.txt"), "mod-only");
    write(&layer.join("dir/mod-dir.txt"), "mod-dir");
    write(&layer.join("newdir/x.txt"), "mod-newdir");
    shim(&dir);

    let script = r#"
set -eu
R="$1"; U="$2"; L="$3"
[ "$(cat "$R/real.txt")" = "mod-real" ]
[ "$(cat "$R/mod-only.txt")" = "mod-only" ]
[ "$(cat "$R/dir/real.txt")" = "real-dir" ]
[ "$(cat "$R/dir/mod-dir.txt")" = "mod-dir" ]
[ "$(cat "$R/newdir/x.txt")" = "mod-newdir" ]

# Existing active mod file: modify the winning mod source in place, no Overwrite.
echo changed > "$R/real.txt"
[ "$(cat "$R/real.txt")" = changed ]
[ "$(cat "$L/real.txt")" = changed ]
if [ -e "$U/real.txt" ]; then exit 1; fi

# Rename over an active mod file updates the winning mod source in place.
echo renamed > "$R/rename-src.txt"
mv -f "$R/rename-src.txt" "$R/rename-target.txt"
[ "$(cat "$L/rename-target.txt")" = renamed ]
[ "$(cat "$R/rename-target.txt")" = renamed ]
if [ -e "$U/rename-target.txt" ]; then exit 1; fi
if [ -e "$R/rename-src.txt" ]; then exit 1; fi

# Existing base-game-only file: copy-up, never modify the original.
echo base-copy > "$R/base-only.txt"
[ -f "$U/base-only.txt" ]
echo base-copy-2 > "$R/base-only.txt"
[ "$(cat "$U/base-only.txt")" = base-copy-2 ]
[ "$(cat "$R/base-only.txt")" = base-copy-2 ]

# Nested base-game-only file and metadata copy-up.
echo base-dir > "$R/dir/real.txt"
[ -f "$U/dir/real.txt" ]
chmod 600 "$R/dir/real2.txt"
[ "$(stat -c '%a' "$R/dir/real2.txt")" = 600 ]

# Existing Overwrite file update.
echo first > "$R/over.txt"
echo second > "$R/over.txt"
[ "$(cat "$U/over.txt")" = second ]

# Relative write to an active mod file.
cd "$R/dir"
echo mod-dir-changed > mod-dir.txt
[ "$(cat "$L/dir/mod-dir.txt")" = mod-dir-changed ]
if [ -e "$U/dir/mod-dir.txt" ]; then exit 1; fi
cd "$R"

# Delete-then-recreate an active mod file: whiteout, then a new Overwrite object.
rm "$R/mod-only.txt"
if cat "$R/mod-only.txt" >/dev/null 2>&1; then exit 1; fi
[ -f "$U/.s2mm-whiteout/mod-only.txt" ]
[ "$(cat "$L/mod-only.txt")" = mod-only ]
echo recreated > "$R/mod-only.txt"
[ "$(cat "$R/mod-only.txt")" = recreated ]
[ -f "$U/mod-only.txt" ]
if [ -e "$U/.s2mm-whiteout/mod-only.txt" ]; then exit 1; fi
[ "$(cat "$L/mod-only.txt")" = mod-only ]

# New nested shader cache, log and dump files always land in Overwrite.
echo cache-write > "$R/Stalker2/Binaries/Win64/vkd3d-proton.cache.write"
[ -f "$U/Stalker2/Binaries/Win64/vkd3d-proton.cache.write" ]
echo game-log > "$R/Stalker2/Saved/Logs/Stalker2.log"
[ -f "$U/Stalker2/Saved/Logs/Stalker2.log" ]
echo crash-dump > "$R/Stalker2/Saved/Crashes/crash.dmp"
[ -f "$U/Stalker2/Saved/Crashes/crash.dmp" ]
"#;

    // A stale legacy passthrough variable must not reopen the log/dump bypass.
    let output = run_sh(
        script,
        &dir,
        &root,
        &upper,
        &layer,
        &[("S2MM_VFS_PASSTHROUGH", "*.log|*.dmp")],
    );
    assert_success(&output);

    assert_eq!(fs::read_to_string(root.join("real.txt")).unwrap(), "real");
    assert_eq!(
        fs::read_to_string(root.join("base-only.txt")).unwrap(),
        "base-only"
    );
    assert_eq!(
        fs::read_to_string(root.join("dir/real.txt")).unwrap(),
        "real-dir"
    );
    assert_eq!(
        fs::read_to_string(root.join("dir/real2.txt")).unwrap(),
        "real2"
    );
    assert_eq!(
        fs::read_to_string(&mod_src.join("real.txt")).unwrap(),
        "changed\n"
    );
    assert_eq!(
        fs::read_to_string(layer.join("real.txt")).unwrap(),
        "changed\n"
    );
    assert_eq!(
        fs::read_to_string(mod_src.join("rename-target.txt")).unwrap(),
        "renamed\n"
    );
    assert_eq!(
        fs::read_to_string(layer.join("rename-target.txt")).unwrap(),
        "renamed\n"
    );
    assert_eq!(
        fs::read_to_string(layer.join("dir/mod-dir.txt")).unwrap(),
        "mod-dir-changed\n"
    );
    assert_eq!(
        fs::read_to_string(layer.join("mod-only.txt")).unwrap(),
        "mod-only"
    );
    assert!(!upper.join("real.txt").exists());
    assert!(!upper.join("rename-target.txt").exists());
    assert!(!upper.join("rename-src.txt").exists());
    assert!(!upper.join("dir/mod-dir.txt").exists());
    assert_eq!(
        fs::read_to_string(upper.join("base-only.txt")).unwrap(),
        "base-copy-2\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("dir/real.txt")).unwrap(),
        "base-dir\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("over.txt")).unwrap(),
        "second\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("mod-only.txt")).unwrap(),
        "recreated\n"
    );
    assert!(!upper.join(".s2mm-whiteout/mod-only.txt").exists());
    assert_eq!(
        fs::read_to_string(upper.join("Stalker2/Binaries/Win64/vkd3d-proton.cache.write")).unwrap(),
        "cache-write\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("Stalker2/Saved/Logs/Stalker2.log")).unwrap(),
        "game-log\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("Stalker2/Saved/Crashes/crash.dmp")).unwrap(),
        "crash-dump\n"
    );
    for relative in [
        "Stalker2/Binaries/Win64/vkd3d-proton.cache.write",
        "Stalker2/Saved/Logs/Stalker2.log",
        "Stalker2/Saved/Crashes/crash.dmp",
    ] {
        assert!(
            !root.join(relative).exists(),
            "real folder leaked {relative}"
        );
    }
}

#[test]
fn nested_cache_and_log_writes_through_unlisted_drive_symlink_land_in_overwrite() {
    let dir = temp("drive");
    let game = dir.join("SteamLibrary/steamapps/common/Game");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let prefix = dir.join("compatdata/1643320");
    fs::create_dir_all(game.join("Stalker2/Binaries/Win64")).unwrap();
    fs::create_dir_all(game.join("Stalker2/Saved/Logs")).unwrap();
    fs::create_dir_all(prefix.join("pfx/dosdevices")).unwrap();
    std::os::unix::fs::symlink(&dir, prefix.join("pfx/dosdevices/s:")).unwrap();
    let shim = shim(&dir);

    let drive = prefix.join("pfx/dosdevices/s:");
    let cache = drive.join(
        "SteamLibrary/steamapps/common/Game/Stalker2/Binaries/Win64/vkd3d-proton.cache.write",
    );
    let log = drive.join("SteamLibrary/steamapps/common/Game/Stalker2/Saved/Logs/Stalker2.log");

    let output = Command::new("/bin/sh")
        .args(["-c", "set -eu; printf 'cache-data' > \"$1\"", "sh"])
        .arg(&cache)
        .env("LD_PRELOAD", &shim)
        .env("S2MM_VFS_ROOT", &game)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_VFS_PASSTHROUGH", "*.log|*.dmp|*.cache*")
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        fs::read_to_string(upper.join("Stalker2/Binaries/Win64/vkd3d-proton.cache.write")).unwrap(),
        "cache-data"
    );
    assert!(!game
        .join("Stalker2/Binaries/Win64/vkd3d-proton.cache.write")
        .exists());

    let source = dir.join("fopen_writer.c");
    let helper = dir.join("fopen_writer");
    fs::write(
        &source,
        r#"#include <stdio.h>
int main(int argc, char **argv) {
    if (argc != 2) return 2;
    FILE *file = fopen(argv[1], "wb");
    if (!file) return 3;
    if (fputs("log-data", file) < 0) return 4;
    return fclose(file) == 0 ? 0 : 5;
}
"#,
    )
    .unwrap();
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for the VFS probe");
    let build = Command::new(compiler)
        .arg("-o")
        .arg(&helper)
        .arg(&source)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile VFS probe: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let output = Command::new(&helper)
        .arg(&log)
        .env("LD_PRELOAD", &shim)
        .env("S2MM_VFS_ROOT", &game)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_VFS_PASSTHROUGH", "*.log|*.dmp|*.cache*")
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        fs::read_to_string(upper.join("Stalker2/Saved/Logs/Stalker2.log")).unwrap(),
        "log-data"
    );
    assert!(!game.join("Stalker2/Saved/Logs/Stalker2.log").exists());
}
