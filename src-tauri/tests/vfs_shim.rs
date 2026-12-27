//! End-to-end checks for the LD_PRELOAD VFS shim.
//!
//! The test runs real host processes with the embedded shim preloaded and
//! checks MO2/USVFS write routing: Overwrite > active mod layer > real game
//! folder, with the real game folder never modified.

use stalker2mm_lib::staging::farm::{build_layers, LayerFile, LayerSpec};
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

fn tree(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<_> = fs::read_dir(dir).unwrap().flatten().map(|entry| entry.path()).collect();
        entries.sort();
        for path in entries {
            let rel = path.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
            let is_dir = path.is_dir();
            out.push(format!("{rel}{}", if is_dir { "/" } else { "" }));
            if is_dir {
                walk(base, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out
}

fn shim(dir: &Path) -> PathBuf {
    let shim = dir.join("vfs.so");
    fs::write(&shim, stalker2mm_lib::vfs::shim::shim_bytes()).unwrap();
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

fn compile_c_probe(dir: &Path, name: &str, source: &str) -> PathBuf {
    let source_path = dir.join(format!("{name}.c"));
    let helper = dir.join(name);
    write(&source_path, source);
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for the VFS probe");
    let build = Command::new(compiler)
        .arg("-o")
        .arg(&helper)
        .arg(&source_path)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile C probe {name}: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    helper
}

#[test]
fn relative_enumeration_with_symlinked_root_includes_virtual_layer() {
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

#[test]
fn built_layer_writes_modify_winning_source_in_place() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("built-layer");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let low_src = dir.join("mods/low/files/Stalker2/Content/Paks/a.pak");
    let high_src = dir.join("mods/high/files/Stalker2/Content/Paks/a.pak");
    write(&low_src, "low");
    write(&high_src, "high");
    let layers = build_layers(
        &[
            LayerSpec {
                mod_id: "low".into(),
                files: vec![LayerFile {
                    src: low_src.clone(),
                    target: "Stalker2/Content/Paks/a.pak".into(),
                }],
                dirs: vec![],
            },
            LayerSpec {
                mod_id: "high".into(),
                files: vec![LayerFile {
                    src: high_src.clone(),
                    target: "Stalker2/Content/Paks/a.pak".into(),
                }],
                dirs: vec![],
            },
        ],
        &dir.join("layers"),
    )
    .unwrap();
    let layer = layers[0].dir.clone();
    assert_eq!(
        fs::metadata(layer.join("Stalker2/Content/Paks/a.pak"))
            .unwrap()
            .ino(),
        fs::metadata(&high_src).unwrap().ino(),
        "built layer must hardlink the winning mod source"
    );
    shim(&dir);
    let output = run_sh(
        "set -eu\nprintf 'edited' > \"$1/Stalker2/Content/Paks/a.pak\"\n",
        &dir,
        &root,
        &upper,
        &layer,
        &[],
    );
    assert_success(&output);
    assert_eq!(fs::read_to_string(&high_src).unwrap(), "edited");
    assert_eq!(fs::read_to_string(&low_src).unwrap(), "low");
    assert!(!upper.join("Stalker2/Content/Paks/a.pak").exists());
}

#[test]
fn failed_read_write_fopen_and_freopen_keep_whiteout() {
    let dir = temp("rplus");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("base-only.txt"), "base");
    write(&root.join("dir/base-dir.txt"), "base-dir");
    write(&layer.join("mod-only.txt"), "mod");
    write(&layer.join("dir/mod-dir.txt"), "mod-dir");
    shim(&dir);

    let output = run_sh(
        "set -eu\nrm \"$1/mod-only.txt\"\nrm \"$1/dir/mod-dir.txt\"\nrm \"$1/base-only.txt\"\nrm \"$1/dir/base-dir.txt\"\n",
        &dir,
        &root,
        &upper,
        &layer,
        &[],
    );
    assert_success(&output);
    for rel in [
        "mod-only.txt",
        "dir/mod-dir.txt",
        "base-only.txt",
        "dir/base-dir.txt",
    ] {
        assert!(upper.join(".s2mm-whiteout").join(rel).is_file(), "missing whiteout marker {rel}");
    }
    assert!(!upper.join("dir").exists());

    let helper = compile_c_probe(
        &dir,
        "rplus_probe",
        r#"#include <errno.h>
#include <stdio.h>
#include <string.h>
int main(int argc, char **argv) {
    if (argc != 3) return 2;
    const char *op = argv[1];
    const char *path = argv[2];
    if (!strcmp(op, "fopen-rplus")) {
        errno = 0;
        FILE *file = fopen(path, "r+");
        if (file) { fclose(file); return 10; }
        return errno == ENOENT ? 0 : 11;
    }
    if (!strcmp(op, "freopen-rplus")) {
        FILE *stream = fopen("/dev/null", "r");
        if (!stream) return 20;
        errno = 0;
        FILE *file = freopen(path, "r+", stream);
        if (file) { fclose(file); return 21; }
        return errno == ENOENT ? 0 : 22;
    }
    return 3;
}
"#,
    );
    for (op, rel) in [
        ("fopen-rplus", "mod-only.txt"),
        ("freopen-rplus", "dir/mod-dir.txt"),
        ("fopen-rplus", "base-only.txt"),
        ("freopen-rplus", "dir/base-dir.txt"),
    ] {
        let output = Command::new(&helper)
            .arg(op)
            .arg(root.join(rel))
            .env("LD_PRELOAD", dir.join("vfs.so"))
            .env("S2MM_VFS_ROOT", &root)
            .env("S2MM_VFS_UPPER", &upper)
            .env("S2MM_VFS_LAYER", &layer)
            .output()
            .unwrap();
        assert_success(&output);
        assert!(
            upper.join(".s2mm-whiteout").join(rel).is_file(),
            "failed {op} on {rel} cleared the whiteout"
        );
    }
    assert!(!upper.join("dir").exists(), "failed r+ probes created Overwrite parents");
    assert_eq!(fs::read_to_string(root.join("base-only.txt")).unwrap(), "base");
    assert_eq!(fs::read_to_string(root.join("dir/base-dir.txt")).unwrap(), "base-dir");
    assert_eq!(fs::read_to_string(layer.join("mod-only.txt")).unwrap(), "mod");
    assert_eq!(fs::read_to_string(layer.join("dir/mod-dir.txt")).unwrap(), "mod-dir");

    let output = run_sh(
        "set -eu\n[ ! -e \"$1/mod-only.txt\" ]\n[ ! -e \"$1/dir/mod-dir.txt\" ]\n[ ! -e \"$1/base-only.txt\" ]\n[ ! -e \"$1/dir/base-dir.txt\" ]\n",
        &dir,
        &root,
        &upper,
        &layer,
        &[],
    );
    assert_success(&output);

    let output = run_sh(
        "set -eu\nprintf 'recreated' > \"$1/mod-only.txt\"\n[ \"$(cat \"$1/mod-only.txt\")\" = recreated ]\n",
        &dir,
        &root,
        &upper,
        &layer,
        &[],
    );
    assert_success(&output);
    assert_eq!(fs::read_to_string(upper.join("mod-only.txt")).unwrap(), "recreated");
    assert!(!upper.join(".s2mm-whiteout/mod-only.txt").exists());
}

#[test]
fn exclusive_create_rejects_existing_virtual_paths_without_side_effects() {
    let dir = temp("exclusive");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("base-only.txt"), "base");
    write(&root.join("nested/base.txt"), "nested-base");
    write(&layer.join("mod-only.txt"), "mod");
    write(&upper.join("over.txt"), "over");
    fs::create_dir_all(upper.join(".s2mm-whiteout")).unwrap();
    fs::write(upper.join(".s2mm-whiteout/deleted.txt"), b"keep-marker").unwrap();
    shim(&dir);

    let helper = compile_c_probe(
        &dir,
        "exclusive_probe",
        r#"#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>
int main(int argc, char **argv) {
    if (argc != 3) return 2;
    const char *op = argv[1];
    const char *path = argv[2];
    errno = 0;
    if (!strcmp(op, "open-excl")) {
        int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0644);
        if (fd >= 0) { close(fd); return 10; }
        return errno == EEXIST ? 0 : 11;
    }
    if (!strcmp(op, "openat-excl")) {
        int fd = openat(AT_FDCWD, path, O_WRONLY | O_CREAT | O_EXCL, 0644);
        if (fd >= 0) { close(fd); return 12; }
        return errno == EEXIST ? 0 : 13;
    }
    if (!strcmp(op, "openat-rel-excl")) {
        char dir[4096];
        if (strlen(path) >= sizeof dir) return 14;
        strcpy(dir, path);
        char *slash = strrchr(dir, '/');
        if (!slash) return 15;
        *slash = 0;
        const char *base = slash + 1;
        int dfd = open(dir, O_RDONLY | O_DIRECTORY);
        if (dfd < 0) return 16;
        errno = 0;
        int fd = openat(dfd, base, O_WRONLY | O_CREAT | O_EXCL, 0644);
        if (fd >= 0) { close(fd); close(dfd); return 17; }
        int rc = errno == EEXIST ? 0 : 18;
        close(dfd);
        return rc;
    }
    if (!strcmp(op, "fopen-wx")) {
        FILE *file = fopen(path, "wx");
        if (file) { fclose(file); return 19; }
        return errno == EEXIST ? 0 : 20;
    }
    if (!strcmp(op, "freopen-wx")) {
        FILE *stream = fopen("/dev/null", "r");
        if (!stream) return 21;
        errno = 0;
        FILE *file = freopen(path, "wx", stream);
        if (file) { fclose(file); return 22; }
        return errno == EEXIST ? 0 : 23;
    }
    if (!strcmp(op, "create")) {
        int fd = open(path, O_WRONLY | O_CREAT | O_EXCL, 0644);
        if (fd < 0) return 24;
        ssize_t written = write(fd, "created", 7);
        if (written != 7) { close(fd); return 25; }
        if (close(fd) != 0) return 26;
        return 0;
    }
    return 3;
}
"#,
    );

    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);
    let targets = [
        root.join("base-only.txt"),
        root.join("nested/base.txt"),
        root.join("mod-only.txt"),
        root.join("over.txt"),
    ];
    for op in ["open-excl", "openat-excl", "openat-rel-excl", "fopen-wx", "freopen-wx"] {
        for path in &targets {
            let output = Command::new(&helper)
                .arg(op)
                .arg(path)
                .env("LD_PRELOAD", dir.join("vfs.so"))
                .env("S2MM_VFS_ROOT", &root)
                .env("S2MM_VFS_UPPER", &upper)
                .env("S2MM_VFS_LAYER", &layer)
                .output()
                .unwrap();
            assert_success(&output);
        }
    }
    assert_eq!(tree(&root), before_root, "exclusive failure changed the game root");
    assert_eq!(tree(&layer), before_layer, "exclusive failure changed the mod layer");
    assert_eq!(tree(&upper), before_upper, "exclusive failure changed Overwrite or whiteouts");
    assert_eq!(fs::read_to_string(root.join("base-only.txt")).unwrap(), "base");
    assert_eq!(fs::read_to_string(root.join("nested/base.txt")).unwrap(), "nested-base");
    assert_eq!(fs::read_to_string(layer.join("mod-only.txt")).unwrap(), "mod");
    assert_eq!(fs::read_to_string(upper.join("over.txt")).unwrap(), "over");
    assert_eq!(
        fs::read_to_string(upper.join(".s2mm-whiteout/deleted.txt")).unwrap(),
        "keep-marker"
    );

    let created = root.join("new-exclusive.txt");
    let output = Command::new(&helper)
        .arg("create")
        .arg(&created)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(fs::read_to_string(upper.join("new-exclusive.txt")).unwrap(), "created");
    assert!(!created.exists(), "exclusive create leaked into the real game root");

    let output = Command::new(&helper)
        .arg("open-excl")
        .arg(&created)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
}

#[test]
fn both_shim_bitnesses_load_for_matching_process_classes() {
    let dir = temp("both-classes");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("dir/real.txt"), "real");
    write(&layer.join("dir/mod.txt"), "mod");
    write(&upper.join("dir/over.txt"), "over");
    let shim64 = dir.join("s2mm-vfs.so");
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim64, stalker2mm_lib::vfs::shim::shim_bytes()).unwrap();
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();
    let preload = format!("{}:{}", shim64.display(), shim32.display());
    let source = dir.join("class_probe.c");
    fs::write(
        &source,
        r#"#include <fcntl.h>
#include <unistd.h>
int main(int argc, char **argv) {
    char buf[64];
    if (argc != 2) return 2;
    int fd = open(argv[1], O_RDONLY);
    if (fd < 0) return 3;
    ssize_t n = read(fd, buf, sizeof buf);
    if (n <= 0) return 4;
    if (write(1, buf, (size_t)n) != n) return 5;
    return 0;
}
"#,
    )
    .unwrap();
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for the VFS class probe");

    for (name, arch_flags) in [("probe64", Vec::<&str>::new()), ("probe32", vec!["-m32"])] {
        let helper = dir.join(name);
        let build = Command::new(compiler)
            .args(&arch_flags)
            .arg("-o")
            .arg(&helper)
            .arg(&source)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "compile {name}: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let output = Command::new(&helper)
            .arg(root.join("dir/mod.txt"))
            .env("LD_PRELOAD", &preload)
            .env("S2MM_VFS_ROOT", &root)
            .env("S2MM_VFS_UPPER", &upper)
            .env("S2MM_VFS_LAYER", &layer)
            .output()
            .unwrap();
        // The mismatched-class preload only makes ld.so print a harmless
        // "wrong ELF class" warning to stderr; loader log suppression is #70.
        assert_success(&output);
        assert_eq!(
            String::from_utf8_lossy(&output.stdout),
            "mod",
            "{name} must load its matching shim; stderr: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
    let meta_source = dir.join("meta_probe32.c");
    fs::write(
        &meta_source,
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "failed: %s\n", stage);
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char path[4096];
    struct stat64 st;
    memset(&st, 0xAA, sizeof st);
    snprintf(path, sizeof path, "%s/dir/mod.txt", root);
    if (stat64(path, &st) != 0) return fail("stat64 path");
    if (st.st_size != 3) return fail("stat64 size");
    if (st.st_ino == 0 || st.st_ino == 0xAAAAAAAAAAAAAAAAULL) return fail("stat64 inode layout");
    if (st.st_blksize < 512) return fail("stat64 blksize layout");
    memset(&st, 0xAA, sizeof st);
    if (lstat64(path, &st) != 0) return fail("lstat64 path");
    if (st.st_ino == 0 || st.st_ino == 0xAAAAAAAAAAAAAAAAULL) return fail("lstat64 inode layout");
    memset(&st, 0xAA, sizeof st);
    snprintf(path, sizeof path, "%s/dir/over.txt", root);
    if (fstatat64(AT_FDCWD, path, &st, 0) != 0) return fail("fstatat64 path");
    if (st.st_size != 4) return fail("fstatat64 size");
    if (st.st_ino == 0 || st.st_ino == 0xAAAAAAAAAAAAAAAAULL) return fail("fstatat64 inode layout");
    if (st.st_blksize < 512) return fail("fstatat64 blksize layout");

    snprintf(path, sizeof path, "%s/dir", root);
    DIR *d = opendir(path);
    if (!d) return fail("opendir");
    int seen_mod = 0, seen_real = 0, seen_over = 0;
    struct dirent64 *entry;
    while ((entry = readdir64(d))) {
        if (!strcmp(entry->d_name, "mod.txt")) seen_mod = 1;
        if (!strcmp(entry->d_name, "real.txt")) seen_real = 1;
        if (!strcmp(entry->d_name, "over.txt")) seen_over = 1;
    }
    closedir(d);
    if (!seen_mod || !seen_real || !seen_over) return fail("readdir64 merged entries");

    snprintf(path, sizeof path, "%s/dir/over.txt", root);
    if (truncate64(path, (off64_t)4294967298LL) != 0) return fail("truncate64 grow");
    memset(&st, 0xAA, sizeof st);
    if (stat64(path, &st) != 0) return fail("stat64 after truncate");
    if (st.st_size != (off64_t)4294967298LL) return fail("truncate64 kept 64-bit length");
    if (truncate64(path, 2) != 0) return fail("truncate64 shrink");
    memset(&st, 0xAA, sizeof st);
    if (stat64(path, &st) != 0) return fail("stat64 after shrink");
    if (st.st_size != 2) return fail("truncate64 shrink size");
    return 0;
}
"#,
    )
    .unwrap();
    let meta = dir.join("meta_probe32");
    let build = Command::new(compiler)
        .arg("-m32")
        .arg("-o")
        .arg(&meta)
        .arg(&meta_source)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile meta_probe32: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let output = Command::new(&meta)
        .arg(&root)
        .env("LD_PRELOAD", &preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "32-bit metadata probe failed with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(
        fs::read_to_string(upper.join("dir/over.txt")).unwrap(),
        "ov"
    );
    assert_eq!(
        fs::read_to_string(root.join("dir/real.txt")).unwrap(),
        "real"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn readdir64_preserves_high_inodes_on_32_bit_shim() {
    let dir = temp("high-inode-32");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("dir/real.txt"), "real");
    write(&layer.join("dir/mod.txt"), "mod");
    write(&upper.join("dir/over.txt"), "over");
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for the 32-bit inode probe");
    let fake_source = dir.join("fake_stat32.c");
    fs::write(
        &fake_source,
        r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

typedef int (*lstat64_fn)(const char *, struct stat64 *);

int lstat64(const char *path, struct stat64 *st) {
    static lstat64_fn real;
    if (!real) real = (lstat64_fn)dlsym(RTLD_NEXT, "lstat64");
    int rc = real(path, st);
    if (rc != 0) return rc;
    const char *target = getenv("S2MM_TEST_HIGH_INO_PATH");
    if (target && strcmp(path, target) == 0) st->st_ino = (ino64_t)0x123456789ULL;
    return rc;
}
"#,
    )
    .unwrap();
    let fake = dir.join("fake_stat32.so");
    let build = Command::new(compiler)
        .args(["-m32", "-shared", "-fPIC", "-o"])
        .arg(&fake)
        .arg(&fake_source)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile fake_stat32: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let probe_source = dir.join("ino_probe32.c");
    fs::write(
        &probe_source,
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <stdio.h>
#include <string.h>
#include <sys/types.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    DIR *d = opendir(argv[1]);
    if (!d) return 3;
    struct dirent64 *entry;
    int found = 0;
    int rc = 0;
    while ((entry = readdir64(d))) {
        if (!strcmp(entry->d_name, "over.txt")) {
            found = 1;
            if (entry->d_ino != (ino64_t)0x123456789ULL) {
                fprintf(stderr, "d_ino=%llu expected=%llu\n",
                        (unsigned long long)entry->d_ino,
                        (unsigned long long)0x123456789ULL);
                rc = 4;
                break;
            }
        }
    }
    closedir(d);
    if (rc != 0) return rc;
    if (!found) return 5;

    DIR *legacy = opendir(argv[1]);
    if (!legacy) return 6;
    struct dirent *old;
    int saw_legacy_over = 0;
    errno = 0;
    while ((old = readdir(legacy))) {
        if (!strcmp(old->d_name, "over.txt")) saw_legacy_over = 1;
    }
    int legacy_errno = errno;
    closedir(legacy);
    if (saw_legacy_over) {
        fprintf(stderr, "legacy readdir returned over.txt with a truncated inode\n");
        return 7;
    }
    if (legacy_errno != EOVERFLOW) {
        fprintf(stderr, "legacy readdir errno=%d expected EOVERFLOW\n", legacy_errno);
        return 8;
    }
    return 0;
}
"#,
    )
    .unwrap();
    let probe = dir.join("ino_probe32");
    let build = Command::new(compiler)
        .args(["-m32", "-o"])
        .arg(&probe)
        .arg(&probe_source)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile ino_probe32: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let preload = format!("{}:{}", shim32.display(), fake.display());
    let output = Command::new(&probe)
        .arg(root.join("dir"))
        .env("LD_PRELOAD", &preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_TEST_HIGH_INO_PATH", upper.join("dir/over.txt"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "32-bit readdir64 inode probe failed with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn internal_scans_and_whiteouts_survive_legacy_readdir_eoverflow_on_32_bit_shim() {
    let dir = temp("legacy-eoverflow-32");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("dir/real.txt"), "real");
    write(&root.join("dir/deleted.txt"), "deleted");
    write(&layer.join("dir/mod.txt"), "mod");
    write(&upper.join("dir/over.txt"), "over");
    write(&upper.join(".s2mm-whiteout/dir/mod.txt"), "wo");
    write(&upper.join(".s2mm-whiteout/dir/deleted.txt"), "wo");
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for the legacy readdir probe");
    let fake_source = dir.join("fake_legacy_readdir32.c");
    fs::write(
        &fake_source,
        r##"#define _GNU_SOURCE
#include <dirent.h>
#include <dlfcn.h>
#include <errno.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/syscall.h>
#include <unistd.h>

typedef struct dirent *(*readdir_fn)(DIR *);

static int is_target_dir(DIR *dir) {
    char link[64];
    char path[4096];
    int fd = dirfd(dir);
    if (fd < 0) return 0;
    snprintf(link, sizeof link, "/proc/self/fd/%d", fd);
    ssize_t n = syscall(SYS_readlink, link, path, sizeof path - 1);
    if (n <= 0) return 0;
    path[n] = 0;
    size_t len = strlen(path);
    if (len >= 4 && strcmp(path + len - 4, "/dir") == 0) return 1;
    const char *suffix = "/.s2mm-whiteout";
    size_t slen = strlen(suffix);
    if (len >= slen && strcmp(path + len - slen, suffix) == 0) return 1;
    return 0;
}

struct dirent *readdir(DIR *dir) {
    static readdir_fn real;
    if (!real) real = (readdir_fn)dlsym(RTLD_NEXT, "readdir");
    if (getenv("S2MM_TEST_LEGACY_EOVERFLOW") && is_target_dir(dir)) {
        errno = EOVERFLOW;
        return NULL;
    }
    return real(dir);
}
"##,
    )
    .unwrap();
    let fake = dir.join("fake_legacy_readdir32.so");
    let build = Command::new(compiler)
        .args(["-m32", "-shared", "-fPIC", "-o"])
        .arg(&fake)
        .arg(&fake_source)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile fake_legacy_readdir32: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let probe_source = dir.join("legacy_eoverflow_probe32.c");
    fs::write(
        &probe_source,
        r##"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char dir[4096], mod[4096];
    snprintf(dir, sizeof dir, "%s/dir", argv[1]);
    snprintf(mod, sizeof mod, "%s/dir/mod.txt", argv[1]);
    errno = 0;
    int fd = open(mod, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        fprintf(stderr, "whiteouted mod.txt is still readable\n");
        return 3;
    }
    if (errno != ENOENT) {
        fprintf(stderr, "open errno=%d expected ENOENT\n", errno);
        return 4;
    }
    DIR *d = opendir(dir);
    if (!d) return 5;
    struct dirent64 *entry;
    int seen_real = 0, seen_over = 0, seen_mod = 0, seen_deleted = 0;
    while ((entry = readdir64(d))) {
        if (!strcmp(entry->d_name, "real.txt")) seen_real = 1;
        if (!strcmp(entry->d_name, "over.txt")) seen_over = 1;
        if (!strcmp(entry->d_name, "mod.txt")) seen_mod = 1;
        if (!strcmp(entry->d_name, "deleted.txt")) seen_deleted = 1;
    }
    closedir(d);
    if (!seen_real || !seen_over) {
        fprintf(stderr, "merged entries missing: real=%d over=%d\n", seen_real, seen_over);
        return 6;
    }
    if (seen_mod || seen_deleted) {
        fprintf(stderr, "whiteouted entries visible: mod=%d deleted=%d\n", seen_mod, seen_deleted);
        return 7;
    }
    return 0;
}
"##,
    )
    .unwrap();
    let probe = dir.join("legacy_eoverflow_probe32");
    let build = Command::new(compiler)
        .args(["-m32", "-o"])
        .arg(&probe)
        .arg(&probe_source)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile legacy_eoverflow_probe32: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    let preload = format!("{}:{}", shim32.display(), fake.display());
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", &preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_TEST_LEGACY_EOVERFLOW", "1")
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "32-bit internal scan probe failed with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}
