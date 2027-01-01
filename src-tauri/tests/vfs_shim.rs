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

const UPPER_ROOTS: &str =
    "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=Win64|=GameRoot";

fn storage_rel(virtual_rel: &str) -> String {
    let parts: Vec<&str> = virtual_rel.trim_start_matches('/').split('/').collect();
    let prefix = |expected: &[&str]| {
        parts.len() >= expected.len()
            && parts
                .iter()
                .zip(expected)
                .all(|(left, right)| left.eq_ignore_ascii_case(right))
    };
    if prefix(&["Stalker2", "Content", "Paks", "~mods"]) {
        if parts.len() == 4 {
            "~mods".to_string()
        } else {
            format!("~mods/{}", parts[4..].join("/"))
        }
    } else if prefix(&["Stalker2", "Binaries", "Win64"]) {
        if parts.len() == 3 {
            "Win64".to_string()
        } else {
            format!("Win64/{}", parts[3..].join("/"))
        }
    } else {
        format!("GameRoot/{}", parts.join("/"))
    }
}

fn upper_path(upper: &Path, virtual_rel: &str) -> PathBuf {
    upper.join(storage_rel(virtual_rel))
}

fn sha256(path: &Path) -> String {
    let output = Command::new("sha256sum")
        .arg(path)
        .output()
        .expect("run sha256sum");
    assert!(
        output.status.success(),
        "sha256sum {}: {}",
        path.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout)
        .split_whitespace()
        .next()
        .expect("sha256sum hash")
        .to_string()
}

fn tree(root: &Path) -> Vec<String> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<String>) {
        let mut entries: Vec<_> = fs::read_dir(dir)
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .collect();
        entries.sort();
        for path in entries {
            let rel = path
                .strip_prefix(base)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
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
        .env("S2MM_VFS_LAYER", layer)
        .env("S2MM_VFS_UPPER_ROOTS", UPPER_ROOTS);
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

fn probe_compile_command(
    compiler: &str,
    helper: &Path,
    source: &Path,
    extra_args: &[&str],
) -> Command {
    let mut command = Command::new(compiler);
    command.arg("-o").arg(helper).arg(source).args(extra_args);
    command
}

fn compile_c_probe_arch(dir: &Path, name: &str, source: &str, extra_args: &[&str]) -> PathBuf {
    let source_path = dir.join(format!("{name}.c"));
    let helper = dir.join(name);
    write(&source_path, source);
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for the VFS probe");
    let build = probe_compile_command(compiler, &helper, &source_path, extra_args)
        .output()
        .unwrap();
    assert!(
        build.status.success(),
        "compile C probe {name}: {}",
        String::from_utf8_lossy(&build.stderr)
    );
    helper
}

fn compile_c_probe(dir: &Path, name: &str, source: &str) -> PathBuf {
    compile_c_probe_arch(dir, name, source, &[])
}

#[test]
fn probe_compile_links_libraries_after_source() {
    let helper = Path::new("/tmp/libprobe.so");
    let source = Path::new("/tmp/probe.c");
    let command = probe_compile_command("cc", helper, source, &["-shared", "-fPIC", "-ldl"]);
    let args: Vec<_> = command.get_args().collect();
    let output_flag_pos = args.iter().position(|arg| *arg == "-o").unwrap();
    let source_pos = args.iter().position(|arg| *arg == source).unwrap();
    let libdl_pos = args.iter().position(|arg| *arg == "-ldl").unwrap();
    assert!(
        output_flag_pos < source_pos,
        "-o must precede source: {args:?}"
    );
    assert!(
        source_pos < libdl_pos,
        "library flags must follow source: {args:?}"
    );
}

// Test-only LD_PRELOAD library that fails every truncation entry point with
// EIO. Define both legacy and 64-bit symbol names because the symbol selected
// depends on the libc headers and target architecture. Preload the shim before
// this library: direct calls such as ftruncate resolve through global scope,
// while the shim's dlsym(RTLD_NEXT, "truncate") only searches libraries after it.
fn truncate_fault_lib(dir: &Path, name: &str) -> PathBuf {
    compile_c_probe_arch(
        dir,
        name,
        r#"#define _GNU_SOURCE
#include <errno.h>
#include <sys/types.h>
#include <unistd.h>

int ftruncate(int fd, off_t length) {
    (void)fd;
    (void)length;
    errno = EIO;
    return -1;
}

int ftruncate64(int fd, off64_t length) {
    (void)fd;
    (void)length;
    errno = EIO;
    return -1;
}

int truncate(const char *path, off_t length) {
    (void)path;
    (void)length;
    errno = EIO;
    return -1;
}

int truncate64(const char *path, off64_t length) {
    (void)path;
    (void)length;
    errno = EIO;
    return -1;
}
"#,
        &["-shared", "-fPIC"],
    )
}

// Test-only LD_PRELOAD library that fails unlink for paths containing
// S2MM_UNLINK_FAULT_MATCH with EIO and delegates all other unlinks to libc.
// Preload the shim before this library so the shim's dlsym(RTLD_NEXT, "unlink")
// resolves to the fault interposer.
fn unlink_fault_lib(dir: &Path, name: &str) -> PathBuf {
    compile_c_probe_arch(
        dir,
        name,
        r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <errno.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

typedef int (*unlink_fn)(const char *);

int unlink(const char *path) {
    const char *match = getenv("S2MM_UNLINK_FAULT_MATCH");
    if (match && path && strstr(path, match)) {
        errno = EIO;
        return -1;
    }
    unlink_fn real = (unlink_fn)dlsym(RTLD_NEXT, "unlink");
    if (!real) {
        errno = ENOSYS;
        return -1;
    }
    return real(path);
}
"#,
        &["-shared", "-fPIC", "-ldl"],
    )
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
[ "$(cat "$1/dir/mod.txt")" = relative-mod ]
echo relative-new > new-rel.txt
[ -f "$1/dir/new-rel.txt" ]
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
        fs::read_to_string(upper.join("GameRoot/dir/new-rel.txt")).unwrap(),
        "relative-new\n"
    );
    assert!(!upper.join("GameRoot/dir/mod.txt").exists());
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
R="$1"
[ "$(cat "$R/real.txt")" = "mod-real" ]
[ "$(cat "$R/mod-only.txt")" = "mod-only" ]
[ "$(cat "$R/dir/real.txt")" = "real-dir" ]
[ "$(cat "$R/dir/mod-dir.txt")" = "mod-dir" ]
[ "$(cat "$R/newdir/x.txt")" = "mod-newdir" ]

# Existing active mod file: modify the winning mod source in place, no Overwrite.
echo changed > "$R/real.txt"
[ "$(cat "$R/real.txt")" = changed ]

# Rename over an active mod file updates the winning mod source in place.
echo renamed > "$R/rename-src.txt"
mv -f "$R/rename-src.txt" "$R/rename-target.txt"
[ "$(cat "$R/rename-target.txt")" = renamed ]
if [ -e "$R/rename-src.txt" ]; then exit 1; fi

# Existing base-game-only file: copy-up, never modify the original.
echo base-copy > "$R/base-only.txt"
[ "$(cat "$R/base-only.txt")" = base-copy ]
echo base-copy-2 > "$R/base-only.txt"
[ "$(cat "$R/base-only.txt")" = base-copy-2 ]

# Nested base-game-only file and metadata copy-up.
echo base-dir > "$R/dir/real.txt"
[ "$(cat "$R/dir/real.txt")" = base-dir ]
chmod 600 "$R/dir/real2.txt"
[ "$(stat -c '%a' "$R/dir/real2.txt")" = 600 ]

# Existing Overwrite file update.
echo first > "$R/over.txt"
echo second > "$R/over.txt"
[ "$(cat "$R/over.txt")" = second ]

# Relative write to an active mod file.
cd "$R/dir"
echo mod-dir-changed > mod-dir.txt
[ "$(cat mod-dir.txt)" = mod-dir-changed ]
cd "$R"

# Delete-then-recreate an active mod file: whiteout, then update the layer file in place.
rm "$R/mod-only.txt"
if cat "$R/mod-only.txt" >/dev/null 2>&1; then exit 1; fi
echo recreated > "$R/mod-only.txt"
[ "$(cat "$R/mod-only.txt")" = recreated ]

# New nested shader cache, log and dump files always land in Overwrite.
echo cache-write > "$R/Stalker2/Binaries/Win64/vkd3d-proton.cache.write"
[ "$(cat "$R/Stalker2/Binaries/Win64/vkd3d-proton.cache.write")" = cache-write ]
echo game-log > "$R/Stalker2/Saved/Logs/Stalker2.log"
[ "$(cat "$R/Stalker2/Saved/Logs/Stalker2.log")" = game-log ]
echo crash-dump > "$R/Stalker2/Saved/Crashes/crash.dmp"
[ "$(cat "$R/Stalker2/Saved/Crashes/crash.dmp")" = crash-dump ]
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
        "recreated\n"
    );
    assert!(!upper.join("GameRoot/real.txt").exists());
    assert!(!upper.join("GameRoot/rename-target.txt").exists());
    assert!(!upper.join("GameRoot/rename-src.txt").exists());
    assert!(!upper.join("GameRoot/dir/mod-dir.txt").exists());
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/base-only.txt")).unwrap(),
        "base-copy-2\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/dir/real.txt")).unwrap(),
        "base-dir\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/over.txt")).unwrap(),
        "second\n"
    );
    assert!(!upper.join("GameRoot/mod-only.txt").exists());
    assert!(!upper.join(".s2mm-whiteout/mod-only.txt").exists());
    assert_eq!(
        fs::read_to_string(upper.join("Win64/vkd3d-proton.cache.write")).unwrap(),
        "cache-write\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Saved/Logs/Stalker2.log")).unwrap(),
        "game-log\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Saved/Crashes/crash.dmp")).unwrap(),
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
        fs::read_to_string(upper.join("Win64/vkd3d-proton.cache.write")).unwrap(),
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
        fs::read_to_string(upper.join("GameRoot/Stalker2/Saved/Logs/Stalker2.log")).unwrap(),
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
    let low_src = dir.join("mods/low/Stalker2/Content/Paks/a.pak");
    let high_src = dir.join("mods/high/Stalker2/Content/Paks/a.pak");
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
    assert!(!upper.join("GameRoot/Stalker2/Content/Paks/a.pak").exists());
}

#[test]
fn isl_temp_write_rename_updates_active_layer_pak_in_place() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("isl-rename");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let pak_rel = "Stalker2/Content/Paks/Medicine.pak";
    let mod_src = dir.join("mods/medicine/files").join(pak_rel);
    let old: String = "old-pak-content\n".repeat(256);
    assert_eq!(old.len(), 4096);
    write(&mod_src, &old);
    let layer_pak = layer.join(pak_rel);
    fs::create_dir_all(layer_pak.parent().unwrap()).unwrap();
    fs::hard_link(&mod_src, &layer_pak).unwrap();
    let old_ino = fs::metadata(&mod_src).unwrap().ino();
    let old_sha = sha256(&mod_src);
    shim(&dir);

    let probe = compile_c_probe(
        &dir,
        "isl_probe",
        r#"#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int write_all(const char *path, const void *data, size_t len) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    const char *p = (const char *)data;
    while (len > 0) {
        ssize_t n = write(fd, p, len);
        if (n <= 0) {
            close(fd);
            return -1;
        }
        p += n;
        len -= (size_t)n;
    }
    return close(fd) == 0 ? 0 : -1;
}

static int read_all(const char *path, char *buf, size_t cap, ssize_t *out) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    ssize_t n = read(fd, buf, cap);
    close(fd);
    if (n < 0) return -1;
    *out = n;
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    enum { NEW_LEN = 8191 };
    static char newdata[NEW_LEN];
    static char buf[16384];
    for (size_t i = 0; i < (size_t)NEW_LEN; i++) newdata[i] = (char)('a' + (int)(i % 26));
    char pak[4096], tmp[4096], bak[4096];
    snprintf(pak, sizeof pak, "%s/Stalker2/Content/Paks/Medicine.pak", root);
    snprintf(tmp, sizeof tmp, "%s.tmp", pak);
    snprintf(bak, sizeof bak, "%s.bak", pak);
    ssize_t n = 0;
    if (read_all(pak, buf, sizeof buf, &n) != 0 || n <= 0) return 10;
    if (write_all(bak, "backup-old-pak", 14) != 0) return 11;
    if (write_all(tmp, newdata, (size_t)NEW_LEN) != 0) return 12;
    if (unlink(pak) != 0) return 13;
    errno = 0;
    if (open(pak, O_RDONLY) >= 0) return 14;
    if (errno != ENOENT) return 15;
    if (rename(tmp, pak) != 0) return 16;
    if (read_all(pak, buf, sizeof buf, &n) != 0) return 17;
    if ((size_t)n != (size_t)NEW_LEN || memcmp(buf, newdata, (size_t)NEW_LEN) != 0) return 18;
    if (read_all(bak, buf, sizeof buf, &n) != 0) return 19;
    if (n != 14 || memcmp(buf, "backup-old-pak", 14) != 0) return 20;
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    let new_bytes: Vec<u8> = (0..8191).map(|i| b'a' + (i % 26) as u8).collect();
    let expected = dir.join("expected-new-pak");
    fs::write(&expected, &new_bytes).unwrap();
    let new_sha = sha256(&expected);
    assert_ne!(new_sha, old_sha);

    assert_eq!(fs::metadata(&mod_src).unwrap().ino(), old_ino);
    assert_eq!(fs::metadata(&layer_pak).unwrap().ino(), old_ino);
    assert_eq!(fs::read(&mod_src).unwrap(), new_bytes);
    assert_eq!(fs::read(&layer_pak).unwrap(), new_bytes);
    assert_eq!(fs::metadata(&mod_src).unwrap().len(), 8191);
    assert_eq!(sha256(&mod_src), new_sha);
    assert_eq!(sha256(&layer_pak), new_sha);

    assert!(
        !upper_path(&upper, pak_rel).exists(),
        "pak landed in Overwrite"
    );
    assert!(
        !upper
            .join("Stalker2/Content/Paks/Medicine.pak.tmp")
            .exists(),
        "temp file stayed in Overwrite"
    );
    assert!(
        !layer
            .join("Stalker2/Content/Paks/Medicine.pak.tmp")
            .exists(),
        "temp file stayed in layer"
    );
    assert!(
        !upper.join(".s2mm-whiteout").join(pak_rel).exists(),
        "whiteout marker survived rename recreate"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Content/Paks/Medicine.pak.bak")).unwrap(),
        "backup-old-pak"
    );
    assert!(!root.join(pak_rel).exists(), "real pak was created");
    assert!(!root.join("Stalker2").exists(), "real folder was modified");
}

#[test]
fn recreate_and_rename_matrix_updates_layer_and_preserves_routing() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("recreate-matrix");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let mods = dir.join("mods/m/files");
    write(&root.join("base/rename-base.txt"), "base-orig");

    let entries = [
        ("temp-rename.txt", "old-temp"),
        ("whiteout-rename.txt", "old-whiteout"),
        ("layer-src.txt", "layer-source"),
        ("layer-from.txt", "layer-from-content"),
        ("layer-to.txt", "layer-dest-old"),
        ("open-recreate.txt", "old-open-long-content"),
        ("failed-rplus.txt", "failed-source"),
        ("delete-only.txt", "delete-source"),
    ];
    for (rel, content) in entries {
        let src = mods.join(rel);
        write(&src, content);
        let dst = layer.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::hard_link(&src, &dst).unwrap();
    }
    let inode = |rel: &str| fs::metadata(mods.join(rel)).unwrap().ino();
    let before = [
        inode("temp-rename.txt"),
        inode("whiteout-rename.txt"),
        inode("layer-src.txt"),
        inode("layer-from.txt"),
        inode("layer-to.txt"),
        inode("open-recreate.txt"),
        inode("failed-rplus.txt"),
        inode("delete-only.txt"),
    ];
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    shim(&dir);

    let probe = compile_c_probe(
        &dir,
        "recreate_matrix_probe",
        r#"#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "recreate_matrix_probe: %s\n", stage);
    return 1;
}

static int write_all(const char *path, const char *data, size_t len) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n <= 0) {
            close(fd);
            return -1;
        }
        off += (size_t)n;
    }
    return close(fd) == 0 ? 0 : -1;
}

static int check_read(const char *path, const char *expected, size_t len) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    char buf[256];
    ssize_t n = read(fd, buf, sizeof buf);
    close(fd);
    if (n < 0 || (size_t)n != len) return -1;
    return memcmp(buf, expected, len) == 0 ? 0 : -1;
}

static int check_enoent(const char *path) {
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    return errno == ENOENT ? 1 : 0;
}

static int dir_contains(const char *dir, const char *name) {
    DIR *d = opendir(dir);
    if (!d) return -1;
    int found = 0;
    struct dirent *e;
    while ((e = readdir(d))) {
        if (!strcmp(e->d_name, name)) {
            found = 1;
            break;
        }
    }
    closedir(d);
    return found;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char p[4096], tmp[4096], src[4096], dst[4096];

    snprintf(p, sizeof p, "%s/temp-rename.txt", root);
    snprintf(tmp, sizeof tmp, "%s.tmp", p);
    if (write_all(tmp, "temp-renamed", 12) != 0) return fail("create temp-rename tmp");
    if (rename(tmp, p) != 0) return fail("rename temp-rename");
    if (check_read(p, "temp-renamed", 12) != 0) return fail("read temp-rename");

    snprintf(p, sizeof p, "%s/whiteout-rename.txt", root);
    snprintf(tmp, sizeof tmp, "%s.tmp", p);
    if (unlink(p) != 0) return fail("unlink whiteout-rename");
    if (!check_enoent(p)) return fail("whiteout-rename still visible");
    if (write_all(tmp, "whiteout-renamed", 16) != 0) return fail("create whiteout-rename tmp");
    if (rename(tmp, p) != 0) return fail("rename whiteout-rename");
    if (check_read(p, "whiteout-renamed", 16) != 0) return fail("read whiteout-rename");

    snprintf(p, sizeof p, "%s/base/rename-base.txt", root);
    snprintf(tmp, sizeof tmp, "%s.tmp", p);
    if (write_all(tmp, "base-renamed", 12) != 0) return fail("create base tmp");
    if (rename(tmp, p) != 0) return fail("rename base");
    if (check_read(p, "base-renamed", 12) != 0) return fail("read base");

    snprintf(src, sizeof src, "%s/layer-src.txt", root);
    snprintf(dst, sizeof dst, "%s/layer-src.bak", root);
    if (rename(src, dst) != 0) return fail("rename layer-src to backup");
    if (check_read(dst, "layer-source", 12) != 0) return fail("read layer-src backup");
    if (!check_enoent(src)) return fail("layer-src source still visible");

    snprintf(src, sizeof src, "%s/layer-from.txt", root);
    snprintf(dst, sizeof dst, "%s/layer-to.txt", root);
    if (rename(src, dst) != 0) return fail("rename layer-from to layer-to");
    if (check_read(dst, "layer-from-content", 18) != 0) return fail("read layer-to");
    if (!check_enoent(src)) return fail("layer-from source still visible");

    snprintf(p, sizeof p, "%s/open-recreate.txt", root);
    if (unlink(p) != 0) return fail("unlink open-recreate");
    if (!check_enoent(p)) return fail("open-recreate still visible");
    {
        int fd = open(p, O_WRONLY | O_CREAT, 0644);
        if (fd < 0) return fail("open O_CREAT open-recreate");
        if (write(fd, "short", 5) != 5) {
            close(fd);
            return fail("write open-recreate");
        }
        if (close(fd) != 0) return fail("close open-recreate");
    }
    if (check_read(p, "short", 5) != 0) return fail("read open-recreate");

    snprintf(p, sizeof p, "%s/failed-rplus.txt", root);
    if (unlink(p) != 0) return fail("unlink failed-rplus");
    errno = 0;
    {
        int fd = open(p, O_RDWR);
        if (fd >= 0) {
            close(fd);
            return fail("rplus unexpectedly opened");
        }
        if (errno != ENOENT) return fail("rplus errno not ENOENT");
    }
    if (!check_enoent(p)) return fail("failed-rplus not hidden");

    snprintf(p, sizeof p, "%s/delete-only.txt", root);
    if (unlink(p) != 0) return fail("unlink delete-only");
    if (!check_enoent(p)) return fail("delete-only still readable");
    {
        int seen = dir_contains(root, "delete-only.txt");
        if (seen < 0) return fail("opendir root");
        if (seen) return fail("delete-only visible in readdir");
    }
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    let src_inode = |rel: &str| fs::metadata(mods.join(rel)).unwrap().ino();
    let layer_inode = |rel: &str| fs::metadata(layer.join(rel)).unwrap().ino();

    assert_eq!(tree(&root), before_root, "matrix probe changed root");
    assert_eq!(
        tree(&layer),
        before_layer,
        "matrix probe changed layer entries"
    );

    assert_eq!(
        fs::read_to_string(mods.join("temp-rename.txt")).unwrap(),
        "temp-renamed"
    );
    assert_eq!(src_inode("temp-rename.txt"), before[0]);
    assert_eq!(layer_inode("temp-rename.txt"), before[0]);
    assert_eq!(
        fs::read_to_string(layer.join("temp-rename.txt")).unwrap(),
        "temp-renamed"
    );
    assert!(!upper.join("GameRoot/temp-rename.txt").exists());

    assert_eq!(
        fs::read_to_string(mods.join("whiteout-rename.txt")).unwrap(),
        "whiteout-renamed"
    );
    assert_eq!(src_inode("whiteout-rename.txt"), before[1]);
    assert_eq!(layer_inode("whiteout-rename.txt"), before[1]);
    assert!(!upper.join("GameRoot/whiteout-rename.txt").exists());
    assert!(!upper.join(".s2mm-whiteout/whiteout-rename.txt").exists());

    assert_eq!(
        fs::read_to_string(root.join("base/rename-base.txt")).unwrap(),
        "base-orig"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/base/rename-base.txt")).unwrap(),
        "base-renamed"
    );
    assert!(!upper.join("GameRoot/base/rename-base.txt.tmp").exists());

    assert_eq!(
        fs::read_to_string(mods.join("layer-src.txt")).unwrap(),
        "layer-source"
    );
    assert_eq!(src_inode("layer-src.txt"), before[2]);
    assert_eq!(layer_inode("layer-src.txt"), before[2]);
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/layer-src.bak")).unwrap(),
        "layer-source"
    );
    assert!(!layer.join("layer-src.bak").exists());
    assert!(upper.join(".s2mm-whiteout/layer-src.txt").is_file());

    assert_eq!(
        fs::read_to_string(mods.join("layer-from.txt")).unwrap(),
        "layer-from-content"
    );
    assert_eq!(src_inode("layer-from.txt"), before[3]);
    assert_eq!(
        fs::read_to_string(mods.join("layer-to.txt")).unwrap(),
        "layer-from-content"
    );
    assert_eq!(src_inode("layer-to.txt"), before[4]);
    assert_eq!(layer_inode("layer-to.txt"), before[4]);
    assert_eq!(
        fs::read_to_string(layer.join("layer-to.txt")).unwrap(),
        "layer-from-content"
    );
    assert!(!upper.join("GameRoot/layer-to.txt").exists());
    assert!(upper.join(".s2mm-whiteout/layer-from.txt").is_file());

    assert_eq!(
        fs::read_to_string(mods.join("open-recreate.txt")).unwrap(),
        "short"
    );
    assert_eq!(src_inode("open-recreate.txt"), before[5]);
    assert_eq!(layer_inode("open-recreate.txt"), before[5]);
    assert_eq!(
        fs::metadata(mods.join("open-recreate.txt")).unwrap().len(),
        5
    );
    assert!(!upper.join("GameRoot/open-recreate.txt").exists());
    assert!(!upper.join(".s2mm-whiteout/open-recreate.txt").exists());

    assert_eq!(
        fs::read_to_string(mods.join("failed-rplus.txt")).unwrap(),
        "failed-source"
    );
    assert_eq!(src_inode("failed-rplus.txt"), before[6]);
    assert_eq!(layer_inode("failed-rplus.txt"), before[6]);
    assert!(!upper.join("GameRoot/failed-rplus.txt").exists());
    assert!(upper.join(".s2mm-whiteout/failed-rplus.txt").is_file());

    assert_eq!(
        fs::read_to_string(mods.join("delete-only.txt")).unwrap(),
        "delete-source"
    );
    assert_eq!(src_inode("delete-only.txt"), before[7]);
    assert_eq!(layer_inode("delete-only.txt"), before[7]);
    assert!(!upper.join("GameRoot/delete-only.txt").exists());
    assert!(upper.join(".s2mm-whiteout/delete-only.txt").is_file());
}

#[test]
fn exclusive_recreate_and_readonly_create_update_whiteouted_layer_source() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("recreate-edge");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let mods = dir.join("mods/m/files");
    write(&root.join("base.txt"), "base-orig");

    let cases = [
        ("open-excl.txt", "old-open-excl", "open-excl-new"),
        ("openat-excl.txt", "old-openat-excl", "openat-excl-new"),
        (
            "openat-rel-excl.txt",
            "old-openat-rel-excl",
            "openat-rel-excl-new",
        ),
        ("fopen-wx.txt", "old-fopen-wx", "fopen-wx-new"),
        ("freopen-wx.txt", "old-freopen-wx", "freopen-wx-new"),
        ("open-ro.txt", "old-open-ro", ""),
        ("openat-ro.txt", "old-openat-ro", ""),
        ("openat-rel-ro.txt", "old-openat-rel-ro", ""),
    ];
    let mut before = Vec::new();
    for (rel, old, _) in cases {
        let src = mods.join(rel);
        write(&src, old);
        let dst = layer.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::hard_link(&src, &dst).unwrap();
        before.push(fs::metadata(&src).unwrap().ino());
    }
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    shim(&dir);

    let probe = compile_c_probe(
        &dir,
        "recreate_edge_probe",
        r#"#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "recreate_edge_probe: %s\n", stage);
    return 1;
}

static int hide(const char *path) {
    if (unlink(path) != 0) return -1;
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return -1;
    }
    return errno == ENOENT ? 0 : -1;
}

static int write_fd(int fd, const char *data) {
    size_t len = strlen(data);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n <= 0) return -1;
        off += (size_t)n;
    }
    return 0;
}

static int write_stream(FILE *file, const char *data) {
    if (fputs(data, file) < 0) return -1;
    if (fflush(file) != 0) return -1;
    return ferror(file) ? -1 : 0;
}

static int expect_empty(const char *path) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    char buf[8];
    ssize_t n = read(fd, buf, sizeof buf);
    close(fd);
    return n == 0 ? 0 : -1;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char p[4096];

    snprintf(p, sizeof p, "%s/open-excl.txt", root);
    if (hide(p) != 0) return fail("hide open-excl");
    int fd = open(p, O_WRONLY | O_CREAT | O_EXCL, 0644);
    if (fd < 0) return fail("open O_EXCL recreate");
    if (write_fd(fd, "open-excl-new") != 0) return fail("write open-excl");
    if (close(fd) != 0) return fail("close open-excl");

    snprintf(p, sizeof p, "%s/openat-excl.txt", root);
    if (hide(p) != 0) return fail("hide openat-excl");
    fd = openat(AT_FDCWD, p, O_WRONLY | O_CREAT | O_EXCL, 0644);
    if (fd < 0) return fail("openat abs O_EXCL recreate");
    if (write_fd(fd, "openat-excl-new") != 0) return fail("write openat-excl");
    if (close(fd) != 0) return fail("close openat-excl");

    snprintf(p, sizeof p, "%s/openat-rel-excl.txt", root);
    if (hide(p) != 0) return fail("hide openat-rel-excl");
    int dfd = open(root, O_RDONLY | O_DIRECTORY);
    if (dfd < 0) return fail("open root dirfd openat-rel-excl");
    fd = openat(dfd, "openat-rel-excl.txt", O_WRONLY | O_CREAT | O_EXCL, 0644);
    if (fd < 0) {
        close(dfd);
        return fail("openat rel O_EXCL recreate");
    }
    if (write_fd(fd, "openat-rel-excl-new") != 0) {
        close(fd);
        close(dfd);
        return fail("write openat-rel-excl");
    }
    if (close(fd) != 0) {
        close(dfd);
        return fail("close openat-rel-excl");
    }
    close(dfd);

    snprintf(p, sizeof p, "%s/fopen-wx.txt", root);
    if (hide(p) != 0) return fail("hide fopen-wx");
    FILE *file = fopen(p, "wx");
    if (!file) return fail("fopen wx recreate");
    if (write_stream(file, "fopen-wx-new") != 0) {
        fclose(file);
        return fail("write fopen-wx");
    }
    if (fclose(file) != 0) return fail("close fopen-wx");

    snprintf(p, sizeof p, "%s/freopen-wx.txt", root);
    if (hide(p) != 0) return fail("hide freopen-wx");
    FILE *stream = fopen("/dev/null", "r");
    if (!stream) return fail("open /dev/null for freopen");
    file = freopen(p, "wx", stream);
    if (!file) return fail("freopen wx recreate");
    if (write_stream(file, "freopen-wx-new") != 0) {
        fclose(file);
        return fail("write freopen-wx");
    }
    if (fclose(file) != 0) return fail("close freopen-wx");

    snprintf(p, sizeof p, "%s/open-ro.txt", root);
    if (hide(p) != 0) return fail("hide open-ro");
    fd = open(p, O_RDONLY | O_CREAT, 0644);
    if (fd < 0) return fail("open O_RDONLY|O_CREAT recreate");
    if (close(fd) != 0) return fail("close open-ro");
    if (expect_empty(p) != 0) return fail("open-ro recreate did not truncate");

    snprintf(p, sizeof p, "%s/openat-ro.txt", root);
    if (hide(p) != 0) return fail("hide openat-ro");
    fd = openat(AT_FDCWD, p, O_RDONLY | O_CREAT, 0644);
    if (fd < 0) return fail("openat abs O_RDONLY|O_CREAT recreate");
    if (close(fd) != 0) return fail("close openat-ro");
    if (expect_empty(p) != 0) return fail("openat-ro recreate did not truncate");

    snprintf(p, sizeof p, "%s/openat-rel-ro.txt", root);
    if (hide(p) != 0) return fail("hide openat-rel-ro");
    dfd = open(root, O_RDONLY | O_DIRECTORY);
    if (dfd < 0) return fail("open root dirfd openat-rel-ro");
    fd = openat(dfd, "openat-rel-ro.txt", O_RDONLY | O_CREAT, 0644);
    if (fd < 0) {
        close(dfd);
        return fail("openat rel O_RDONLY|O_CREAT recreate");
    }
    if (close(fd) != 0) {
        close(dfd);
        return fail("close openat-rel-ro");
    }
    close(dfd);
    if (expect_empty(p) != 0) return fail("openat-rel-ro recreate did not truncate");
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    for (i, (rel, _, new)) in cases.iter().enumerate() {
        assert_eq!(
            fs::read_to_string(mods.join(rel)).unwrap(),
            *new,
            "mod source mismatch for {rel}"
        );
        assert_eq!(
            fs::read_to_string(layer.join(rel)).unwrap(),
            *new,
            "layer link mismatch for {rel}"
        );
        assert_eq!(fs::metadata(mods.join(rel)).unwrap().ino(), before[i]);
        assert_eq!(
            fs::metadata(layer.join(rel)).unwrap().ino(),
            before[i],
            "layer entry inode changed for {rel}"
        );
        assert!(
            !upper_path(&upper, rel).exists(),
            "recreate created an Overwrite shadow for {rel}"
        );
        assert!(
            !upper.join(".s2mm-whiteout").join(rel).exists(),
            "whiteout survived recreate for {rel}"
        );
    }
    assert_eq!(tree(&root), before_root);
    assert_eq!(tree(&layer), before_layer);
    assert_eq!(
        fs::read_to_string(root.join("base.txt")).unwrap(),
        "base-orig"
    );
}

#[test]
fn stdio_recreate_and_renameat_update_layer_source() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("stdio-renameat");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let mods = dir.join("mods/m/files");

    let stdio_cases = [
        ("fopen-w.txt", "old-fopen-w", "fopen-w-new"),
        ("freopen-w.txt", "old-freopen-w", "freopen-w-new"),
        ("fopen-a.txt", "old-fopen-a", "fopen-a-new"),
        ("freopen-a.txt", "old-freopen-a", "freopen-a-new"),
        ("fopen-wx.txt", "old-fopen-wx", "fopen-wx-new"),
        ("freopen-wx.txt", "old-freopen-wx", "freopen-wx-new"),
    ];
    let rename_cases = [
        ("renameat-src.txt", "renameat-source"),
        ("renameat-dest.txt", "renameat-dest-old"),
        ("renameat2-dest.txt", "renameat2-dest-old"),
    ];
    let mut before = Vec::new();
    for (rel, old, _) in stdio_cases {
        let src = mods.join(rel);
        write(&src, old);
        let dst = layer.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::hard_link(&src, &dst).unwrap();
        before.push(fs::metadata(&src).unwrap().ino());
    }
    let mut rename_before = Vec::new();
    for (rel, old) in rename_cases {
        let src = mods.join(rel);
        write(&src, old);
        let dst = layer.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::hard_link(&src, &dst).unwrap();
        rename_before.push(fs::metadata(&src).unwrap().ino());
    }
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    shim(&dir);

    let probe = compile_c_probe(
        &dir,
        "stdio_renameat_probe",
        r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "stdio_renameat_probe: %s\n", stage);
    return 1;
}

static int hide(const char *path) {
    if (unlink(path) != 0) return -1;
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return -1;
    }
    return errno == ENOENT ? 0 : -1;
}

static int write_fd(int fd, const char *data) {
    size_t len = strlen(data);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n <= 0) return -1;
        off += (size_t)n;
    }
    return 0;
}

static int write_stream(FILE *file, const char *data) {
    if (fputs(data, file) < 0) return -1;
    if (fflush(file) != 0) return -1;
    return ferror(file) ? -1 : 0;
}

static int stdio_recreate(const char *path, const char *mode, int use_freopen,
                          const char *data) {
    FILE *file;
    if (use_freopen) {
        FILE *stream = fopen("/dev/null", "r");
        if (!stream) return -1;
        file = freopen(path, mode, stream);
    } else {
        file = fopen(path, mode);
    }
    if (!file) return -1;
    if (write_stream(file, data) != 0) {
        fclose(file);
        return -1;
    }
    return fclose(file) == 0 ? 0 : -1;
}

static int create_temp(const char *path, const char *data) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    if (write_fd(fd, data) != 0) {
        close(fd);
        return -1;
    }
    return close(fd) == 0 ? 0 : -1;
}

static int hidden_from(const int dfd, const char *name) {
    errno = 0;
    int fd = openat(dfd, name, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    return errno == ENOENT ? 1 : 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char p[4096];

    snprintf(p, sizeof p, "%s/fopen-w.txt", root);
    if (hide(p) != 0) return fail("hide fopen-w");
    if (stdio_recreate(p, "w", 0, "fopen-w-new") != 0) return fail("fopen w recreate");

    snprintf(p, sizeof p, "%s/freopen-w.txt", root);
    if (hide(p) != 0) return fail("hide freopen-w");
    if (stdio_recreate(p, "w", 1, "freopen-w-new") != 0) return fail("freopen w recreate");

    snprintf(p, sizeof p, "%s/fopen-a.txt", root);
    if (hide(p) != 0) return fail("hide fopen-a");
    if (stdio_recreate(p, "a", 0, "fopen-a-new") != 0) return fail("fopen a recreate");

    snprintf(p, sizeof p, "%s/freopen-a.txt", root);
    if (hide(p) != 0) return fail("hide freopen-a");
    if (stdio_recreate(p, "a", 1, "freopen-a-new") != 0) return fail("freopen a recreate");

    snprintf(p, sizeof p, "%s/fopen-wx.txt", root);
    if (hide(p) != 0) return fail("hide fopen-wx");
    if (stdio_recreate(p, "wx", 0, "fopen-wx-new") != 0) return fail("fopen wx recreate");

    snprintf(p, sizeof p, "%s/freopen-wx.txt", root);
    if (hide(p) != 0) return fail("hide freopen-wx");
    if (stdio_recreate(p, "wx", 1, "freopen-wx-new") != 0) return fail("freopen wx recreate");

    int dfd = open(root, O_RDONLY | O_DIRECTORY);
    if (dfd < 0) return fail("open root dirfd");

    snprintf(p, sizeof p, "%s/renameat.tmp", root);
    if (create_temp(p, "renameat-replaced") != 0) return fail("create renameat temp");
    if (renameat(dfd, "renameat.tmp", dfd, "renameat-dest.txt") != 0) {
        close(dfd);
        return fail("renameat replace active layer dest");
    }
    if (!hidden_from(dfd, "renameat.tmp")) {
        close(dfd);
        return fail("renameat temp still visible");
    }

    snprintf(p, sizeof p, "%s/renameat2.tmp", root);
    if (create_temp(p, "renameat2-replaced") != 0) return fail("create renameat2 temp");
    snprintf(p, sizeof p, "%s/renameat2-dest.txt", root);
    if (hide(p) != 0) {
        close(dfd);
        return fail("hide renameat2 dest");
    }
    if (renameat2(dfd, "renameat2.tmp", dfd, "renameat2-dest.txt", 0) != 0) {
        close(dfd);
        return fail("renameat2 replace whiteouted active layer dest");
    }
    if (!hidden_from(dfd, "renameat2.tmp")) {
        close(dfd);
        return fail("renameat2 temp still visible");
    }

    if (renameat(dfd, "renameat-src.txt", dfd, "renameat-src.bak") != 0) {
        close(dfd);
        return fail("renameat layer source to backup");
    }
    if (!hidden_from(dfd, "renameat-src.txt")) {
        close(dfd);
        return fail("renameat source still visible");
    }
    close(dfd);
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    for (i, (rel, _, new)) in stdio_cases.iter().enumerate() {
        assert_eq!(
            fs::read_to_string(mods.join(rel)).unwrap(),
            *new,
            "mod source mismatch for {rel}"
        );
        assert_eq!(
            fs::read_to_string(layer.join(rel)).unwrap(),
            *new,
            "layer link mismatch for {rel}"
        );
        assert_eq!(fs::metadata(mods.join(rel)).unwrap().ino(), before[i]);
        assert_eq!(
            fs::metadata(layer.join(rel)).unwrap().ino(),
            before[i],
            "layer entry inode changed for {rel}"
        );
        assert!(
            !upper_path(&upper, rel).exists(),
            "Overwrite shadow for {rel}"
        );
        assert!(
            !upper.join(".s2mm-whiteout").join(rel).exists(),
            "whiteout survived stdio recreate for {rel}"
        );
    }

    assert_eq!(
        fs::read_to_string(mods.join("renameat-dest.txt")).unwrap(),
        "renameat-replaced"
    );
    assert_eq!(
        fs::metadata(mods.join("renameat-dest.txt")).unwrap().ino(),
        rename_before[1]
    );
    assert_eq!(
        fs::metadata(layer.join("renameat-dest.txt")).unwrap().ino(),
        rename_before[1]
    );
    assert_eq!(
        fs::read_to_string(layer.join("renameat-dest.txt")).unwrap(),
        "renameat-replaced"
    );
    assert!(!upper.join("GameRoot/renameat-dest.txt").exists());
    assert!(!upper.join("GameRoot/renameat.tmp").exists());
    assert!(!upper.join(".s2mm-whiteout/renameat-dest.txt").exists());

    assert_eq!(
        fs::read_to_string(mods.join("renameat2-dest.txt")).unwrap(),
        "renameat2-replaced"
    );
    assert_eq!(
        fs::metadata(mods.join("renameat2-dest.txt")).unwrap().ino(),
        rename_before[2]
    );
    assert_eq!(
        fs::metadata(layer.join("renameat2-dest.txt"))
            .unwrap()
            .ino(),
        rename_before[2]
    );
    assert_eq!(
        fs::read_to_string(layer.join("renameat2-dest.txt")).unwrap(),
        "renameat2-replaced"
    );
    assert!(!upper.join("GameRoot/renameat2-dest.txt").exists());
    assert!(!upper.join("GameRoot/renameat2.tmp").exists());
    assert!(!upper.join(".s2mm-whiteout/renameat2-dest.txt").exists());

    assert_eq!(
        fs::read_to_string(mods.join("renameat-src.txt")).unwrap(),
        "renameat-source"
    );
    assert_eq!(
        fs::metadata(mods.join("renameat-src.txt")).unwrap().ino(),
        rename_before[0]
    );
    assert_eq!(
        fs::metadata(layer.join("renameat-src.txt")).unwrap().ino(),
        rename_before[0]
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/renameat-src.bak")).unwrap(),
        "renameat-source"
    );
    assert!(!layer.join("renameat-src.bak").exists());
    assert!(upper.join(".s2mm-whiteout/renameat-src.txt").is_file());
    assert_eq!(tree(&root), before_root);
    assert_eq!(tree(&layer), before_layer);
}

#[test]
fn failed_stdio_recreate_truncate_keeps_whiteout() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("truncate-fail");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let mods = dir.join("mods/m/files");
    let cases = [
        ("fopen-fail.txt", "fopen-fail-old"),
        ("freopen-fail.txt", "freopen-fail-old"),
    ];
    let mut before = Vec::new();
    for (rel, old) in cases {
        let src = mods.join(rel);
        write(&src, old);
        let dst = layer.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::hard_link(&src, &dst).unwrap();
        before.push(fs::metadata(&src).unwrap().ino());
    }
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    shim(&dir);
    let fault = truncate_fault_lib(&dir, "ftruncate_fail");
    let probe = compile_c_probe(
        &dir,
        "truncate_fail_probe",
        r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "truncate_fail_probe: %s\n", stage);
    return 1;
}

static int still_hidden(const char *path) {
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    return errno == ENOENT ? 1 : 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char p[4096];

    snprintf(p, sizeof p, "%s/fopen-fail.txt", root);
    if (unlink(p) != 0) return fail("hide fopen-fail");
    errno = 0;
    FILE *file = fopen(p, "a");
    if (file) {
        fclose(file);
        return fail("fopen append unexpectedly succeeded");
    }
    if (errno != EIO) return fail("fopen append errno");
    if (!still_hidden(p)) return fail("fopen-fail no longer whiteouted");

    snprintf(p, sizeof p, "%s/freopen-fail.txt", root);
    if (unlink(p) != 0) return fail("hide freopen-fail");
    FILE *stream = fopen("/dev/null", "r");
    if (!stream) return fail("open /dev/null for freopen-fail");
    errno = 0;
    file = freopen(p, "a", stream);
    if (file) {
        fclose(file);
        return fail("freopen append unexpectedly succeeded");
    }
    if (errno != EIO) return fail("freopen append errno");
    if (!still_hidden(p)) return fail("freopen-fail no longer whiteouted");
    return 0;
}
"#,
    );
    let preload = format!("{}:{}", dir.join("vfs.so").display(), fault.display());
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    for (i, (rel, old)) in cases.iter().enumerate() {
        assert_eq!(fs::read_to_string(mods.join(rel)).unwrap(), *old);
        assert_eq!(fs::read_to_string(layer.join(rel)).unwrap(), *old);
        assert_eq!(fs::metadata(mods.join(rel)).unwrap().ino(), before[i]);
        assert_eq!(fs::metadata(layer.join(rel)).unwrap().ino(), before[i]);
        assert!(!upper_path(&upper, rel).exists());
        assert!(
            upper.join(".s2mm-whiteout").join(rel).is_file(),
            "failed recreate truncate cleared the whiteout for {rel}"
        );
    }
    assert_eq!(tree(&root), before_root);
    assert_eq!(tree(&layer), before_layer);
}

#[test]
fn failed_readonly_recreate_truncate_keeps_whiteout_and_closes_fd() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("truncate-ro-fail");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let mods = dir.join("mods/m/files");
    let cases = [
        ("open-ro-fail.txt", "open-ro-fail-old"),
        ("openat-ro-fail.txt", "openat-ro-fail-old"),
        ("openat-rel-ro-fail.txt", "openat-rel-ro-fail-old"),
    ];
    let mut before = Vec::new();
    for (rel, old) in cases {
        let src = mods.join(rel);
        write(&src, old);
        let dst = layer.join(rel);
        fs::create_dir_all(dst.parent().unwrap()).unwrap();
        fs::hard_link(&src, &dst).unwrap();
        before.push(fs::metadata(&src).unwrap().ino());
    }
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    shim(&dir);
    let fault = truncate_fault_lib(&dir, "truncate_ro_fail");
    let probe = compile_c_probe(
        &dir,
        "truncate_ro_fail_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "truncate_ro_fail_probe: %s\n", stage);
    return 1;
}

static int hide(const char *path) {
    if (unlink(path) != 0) return -1;
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return -1;
    }
    return errno == ENOENT ? 0 : -1;
}

static int still_hidden(const char *path) {
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    return errno == ENOENT ? 1 : 0;
}

static int open_fd_count(void) {
    DIR *dir = opendir("/proc/self/fd");
    if (!dir) return -1;
    int count = 0;
    struct dirent *entry;
    while ((entry = readdir(dir)) != NULL) {
        if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) continue;
        count++;
    }
    closedir(dir);
    return count;
}

static int expect_failure(const char *stage, int fd, int err, int before_fds) {
    if (fd >= 0) {
        close(fd);
        fprintf(stderr, "truncate_ro_fail_probe: %s unexpectedly succeeded\n", stage);
        return 1;
    }
    if (err != EIO) {
        fprintf(stderr, "truncate_ro_fail_probe: %s errno=%d\n", stage, err);
        return 1;
    }
    int after_fds = open_fd_count();
    if (after_fds < 0) {
        fprintf(stderr, "truncate_ro_fail_probe: %s count fds after\n", stage);
        return 1;
    }
    if (after_fds != before_fds) {
        fprintf(stderr, "truncate_ro_fail_probe: %s leaked fd (%d -> %d)\n",
                stage, before_fds, after_fds);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char p[4096];

    snprintf(p, sizeof p, "%s/open-ro-fail.txt", root);
    if (hide(p) != 0) return fail("hide open-ro-fail");
    int before_fds = open_fd_count();
    if (before_fds < 0) return fail("count fds open");
    errno = 0;
    int fd = open(p, O_RDONLY | O_CREAT, 0644);
    int err = errno;
    if (expect_failure("open RO recreate", fd, err, before_fds) != 0) return 1;
    if (!still_hidden(p)) return fail("open cleared whiteout");

    snprintf(p, sizeof p, "%s/openat-ro-fail.txt", root);
    if (hide(p) != 0) return fail("hide openat-ro-fail");
    before_fds = open_fd_count();
    if (before_fds < 0) return fail("count fds openat");
    errno = 0;
    fd = openat(AT_FDCWD, p, O_RDONLY | O_CREAT, 0644);
    err = errno;
    if (expect_failure("openat abs RO recreate", fd, err, before_fds) != 0) return 1;
    if (!still_hidden(p)) return fail("openat abs cleared whiteout");

    snprintf(p, sizeof p, "%s/openat-rel-ro-fail.txt", root);
    if (hide(p) != 0) return fail("hide openat-rel-ro-fail");
    int dfd = open(root, O_RDONLY | O_DIRECTORY);
    if (dfd < 0) return fail("open root dirfd openat-rel-ro-fail");
    before_fds = open_fd_count();
    if (before_fds < 0) {
        close(dfd);
        return fail("count fds openat rel");
    }
    errno = 0;
    fd = openat(dfd, "openat-rel-ro-fail.txt", O_RDONLY | O_CREAT, 0644);
    err = errno;
    if (expect_failure("openat rel RO recreate", fd, err, before_fds) != 0) {
        close(dfd);
        return 1;
    }
    if (!still_hidden(p)) {
        close(dfd);
        return fail("openat rel cleared whiteout");
    }
    close(dfd);
    return 0;
}
"#,
    );
    let preload = format!("{}:{}", dir.join("vfs.so").display(), fault.display());
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    for (i, (rel, old)) in cases.iter().enumerate() {
        assert_eq!(
            fs::read_to_string(mods.join(rel)).unwrap(),
            *old,
            "mod source changed by failed read-only recreate for {rel}"
        );
        assert_eq!(
            fs::read_to_string(layer.join(rel)).unwrap(),
            *old,
            "layer link changed by failed read-only recreate for {rel}"
        );
        assert_eq!(fs::metadata(mods.join(rel)).unwrap().ino(), before[i]);
        assert_eq!(
            fs::metadata(layer.join(rel)).unwrap().ino(),
            before[i],
            "layer entry inode changed for {rel}"
        );
        assert_eq!(
            fs::metadata(mods.join(rel)).unwrap().len(),
            old.len() as u64
        );
        assert!(!upper_path(&upper, rel).exists());
        assert!(
            upper.join(".s2mm-whiteout").join(rel).is_file(),
            "failed read-only recreate truncate cleared the whiteout for {rel}"
        );
    }
    assert_eq!(tree(&root), before_root);
    assert_eq!(tree(&layer), before_layer);
}

#[test]
fn failed_rename_unlink_keeps_destination_whiteout() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("rename-unlink-fail");
    let root = dir.join("root");
    let upper = dir.join("upper");
    let layer = dir.join("layer");
    let mods = dir.join("mods/m/files");
    let dst_rel = "rename-unlink-dst.txt";
    let src_rel = "rename-unlink-fail.tmp";
    let dst_src = mods.join(dst_rel);
    write(&dst_src, "dst-old");
    let dst_layer = layer.join(dst_rel);
    fs::create_dir_all(dst_layer.parent().unwrap()).unwrap();
    fs::hard_link(&dst_src, &dst_layer).unwrap();
    let dst_ino = fs::metadata(&dst_src).unwrap().ino();
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    shim(&dir);
    let fault = unlink_fault_lib(&dir, "rename_unlink_fail");
    let probe = compile_c_probe(
        &dir,
        "rename_unlink_fail_probe",
        r#"#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "rename_unlink_fail_probe: %s\n", stage);
    return 1;
}

static int write_all(const char *path, const char *data, size_t len) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n <= 0) {
            close(fd);
            return -1;
        }
        off += (size_t)n;
    }
    return close(fd) == 0 ? 0 : -1;
}

static int check_read(const char *path, const char *expected, size_t len) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    char buf[256];
    ssize_t n = read(fd, buf, sizeof buf);
    close(fd);
    if (n < 0 || (size_t)n != len) return -1;
    return memcmp(buf, expected, len) == 0 ? 0 : -1;
}

static int check_enoent(const char *path) {
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        return 0;
    }
    return errno == ENOENT ? 1 : 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char dst[4096], tmp[4096];

    snprintf(dst, sizeof dst, "%s/rename-unlink-dst.txt", root);
    if (unlink(dst) != 0) return fail("unlink destination");
    if (!check_enoent(dst)) return fail("destination still visible before rename");

    snprintf(tmp, sizeof tmp, "%s/rename-unlink-fail.tmp", root);
    if (write_all(tmp, "rename-new", 10) != 0) return fail("create rename temp");
    errno = 0;
    if (rename(tmp, dst) == 0) return fail("rename unexpectedly succeeded");
    if (errno != EIO) {
        fprintf(stderr, "rename_unlink_fail_probe: rename errno=%d\n", errno);
        return 1;
    }
    if (!check_enoent(dst)) return fail("failed rename cleared destination whiteout");
    if (check_read(tmp, "rename-new", 10) != 0) return fail("temp source lost after failed rename");
    return 0;
}
"#,
    );
    let preload = format!("{}:{}", dir.join("vfs.so").display(), fault.display());
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_UNLINK_FAULT_MATCH", src_rel)
        .output()
        .unwrap();
    assert_success(&output);

    assert!(
        upper.join(".s2mm-whiteout").join(dst_rel).is_file(),
        "failed rename unlink cleared the destination whiteout"
    );
    assert_eq!(
        fs::read_to_string(&dst_layer).unwrap(),
        "rename-new",
        "layer destination should have been updated in place before unlink failure"
    );
    assert_eq!(
        fs::read_to_string(&dst_src).unwrap(),
        "rename-new",
        "mod source should have been updated in place before unlink failure"
    );
    assert_eq!(fs::metadata(&dst_src).unwrap().ino(), dst_ino);
    assert_eq!(fs::metadata(&dst_layer).unwrap().ino(), dst_ino);
    assert_eq!(
        fs::read_to_string(upper_path(&upper, src_rel)).unwrap(),
        "rename-new",
        "failed rename should leave the Overwrite temp source behind"
    );
    assert!(
        !upper.join(".s2mm-whiteout").join(src_rel).exists(),
        "failed rename should not whiteout the surviving temp source"
    );
    assert_eq!(tree(&root), before_root);
    assert_eq!(tree(&layer), before_layer);
}

#[test]
fn thirty_two_bit_isl_rename_and_truncate_update_layer_source_in_place() {
    use std::os::unix::fs::MetadataExt;

    let dir = temp("write-32");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let mods = dir.join("mods/m32/files");
    let pak_rel = "Stalker2/Content/Paks/Medicine32.pak";
    let pak_src = mods.join(pak_rel);
    write(&pak_src, &"old-32\n".repeat(1024));
    let pak_layer = layer.join(pak_rel);
    fs::create_dir_all(pak_layer.parent().unwrap()).unwrap();
    fs::hard_link(&pak_src, &pak_layer).unwrap();
    let trunc_rel = "direct-trunc.txt";
    let trunc_src = mods.join(trunc_rel);
    write(&trunc_src, "0123456789abcdef");
    let trunc_layer = layer.join(trunc_rel);
    fs::hard_link(&trunc_src, &trunc_layer).unwrap();
    let pak_ino = fs::metadata(&pak_src).unwrap().ino();
    let trunc_ino = fs::metadata(&trunc_src).unwrap().ino();
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();

    let probe = compile_c_probe_arch(
        &dir,
        "write_probe32",
        r#"#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "write_probe32: %s\n", stage);
    return 1;
}

static int write_all(const char *path, const char *data, size_t len) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n <= 0) {
            close(fd);
            return -1;
        }
        off += (size_t)n;
    }
    return close(fd) == 0 ? 0 : -1;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    enum { NEW_LEN = 3333 };
    char newdata[NEW_LEN];
    static char buf[8192];
    for (size_t i = 0; i < (size_t)NEW_LEN; i++) newdata[i] = (char)('A' + (int)(i % 26));
    char pak[4096], tmp[4096], trunc[4096];
    snprintf(pak, sizeof pak, "%s/Stalker2/Content/Paks/Medicine32.pak", root);
    snprintf(tmp, sizeof tmp, "%s.tmp", pak);
    snprintf(trunc, sizeof trunc, "%s/direct-trunc.txt", root);
    if (write_all(tmp, newdata, (size_t)NEW_LEN) != 0) return fail("write tmp");
    if (unlink(pak) != 0) return fail("unlink pak");
    errno = 0;
    {
        int pfd = open(pak, O_RDONLY);
        if (pfd >= 0) {
            close(pfd);
            return fail("whiteout did not hide pak");
        }
    }
    if (rename(tmp, pak) != 0) return fail("rename tmp over pak");
    int fd = open(pak, O_RDONLY);
    if (fd < 0) return fail("open pak after rename");
    ssize_t n = read(fd, buf, sizeof buf);
    close(fd);
    if (n != (ssize_t)NEW_LEN || memcmp(buf, newdata, (size_t)NEW_LEN) != 0)
        return fail("pak content");
    fd = open(trunc, O_WRONLY | O_TRUNC);
    if (fd < 0) return fail("open trunc");
    if (write(fd, "small", 5) != 5) {
        close(fd);
        return fail("write trunc");
    }
    if (close(fd) != 0) return fail("close trunc");
    fd = open(trunc, O_RDONLY);
    if (fd < 0) return fail("reopen trunc");
    n = read(fd, buf, sizeof buf);
    close(fd);
    if (n != 5 || memcmp(buf, "small", 5) != 0) return fail("trunc content");
    return 0;
}
"#,
        &["-m32"],
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", &shim32)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);

    let new_bytes: Vec<u8> = (0..3333).map(|i| b'A' + (i % 26) as u8).collect();
    assert_eq!(fs::read(&pak_src).unwrap(), new_bytes);
    assert_eq!(fs::read(&pak_layer).unwrap(), new_bytes);
    assert_eq!(fs::metadata(&pak_src).unwrap().ino(), pak_ino);
    assert_eq!(fs::metadata(&pak_layer).unwrap().ino(), pak_ino);
    assert_eq!(fs::metadata(&pak_src).unwrap().len(), 3333);
    assert!(!upper_path(&upper, pak_rel).exists());
    assert!(!upper
        .join("Stalker2/Content/Paks/Medicine32.pak.tmp")
        .exists());
    assert!(!upper.join(".s2mm-whiteout").join(pak_rel).exists());
    assert_eq!(fs::read_to_string(&trunc_src).unwrap(), "small");
    assert_eq!(fs::read_to_string(&trunc_layer).unwrap(), "small");
    assert_eq!(fs::metadata(&trunc_src).unwrap().ino(), trunc_ino);
    assert_eq!(fs::metadata(&trunc_layer).unwrap().ino(), trunc_ino);
    assert!(!upper_path(&upper, trunc_rel).exists());
    assert!(!root.join("Stalker2").exists());
    assert!(!root.join(trunc_rel).exists());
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
        assert!(
            upper.join(".s2mm-whiteout").join(rel).is_file(),
            "missing whiteout marker {rel}"
        );
    }
    assert!(!upper.join("GameRoot/dir").exists());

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
    assert!(
        !upper.join("GameRoot/dir").exists(),
        "failed r+ probes created Overwrite parents"
    );
    assert_eq!(
        fs::read_to_string(root.join("base-only.txt")).unwrap(),
        "base"
    );
    assert_eq!(
        fs::read_to_string(root.join("dir/base-dir.txt")).unwrap(),
        "base-dir"
    );
    assert_eq!(
        fs::read_to_string(layer.join("mod-only.txt")).unwrap(),
        "mod"
    );
    assert_eq!(
        fs::read_to_string(layer.join("dir/mod-dir.txt")).unwrap(),
        "mod-dir"
    );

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
    assert_eq!(
        fs::read_to_string(layer.join("mod-only.txt")).unwrap(),
        "recreated"
    );
    assert!(!upper.join("GameRoot/mod-only.txt").exists());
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
    write(&upper.join("GameRoot/over.txt"), "over");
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
    for op in [
        "open-excl",
        "openat-excl",
        "openat-rel-excl",
        "fopen-wx",
        "freopen-wx",
    ] {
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
    assert_eq!(
        tree(&root),
        before_root,
        "exclusive failure changed the game root"
    );
    assert_eq!(
        tree(&layer),
        before_layer,
        "exclusive failure changed the mod layer"
    );
    assert_eq!(
        tree(&upper),
        before_upper,
        "exclusive failure changed Overwrite or whiteouts"
    );
    assert_eq!(
        fs::read_to_string(root.join("base-only.txt")).unwrap(),
        "base"
    );
    assert_eq!(
        fs::read_to_string(root.join("nested/base.txt")).unwrap(),
        "nested-base"
    );
    assert_eq!(
        fs::read_to_string(layer.join("mod-only.txt")).unwrap(),
        "mod"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/over.txt")).unwrap(),
        "over"
    );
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
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/new-exclusive.txt")).unwrap(),
        "created"
    );
    assert!(
        !created.exists(),
        "exclusive create leaked into the real game root"
    );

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
    write(&upper.join("GameRoot/dir/over.txt"), "over");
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
        fs::read_to_string(upper.join("GameRoot/dir/over.txt")).unwrap(),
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
    write(&upper.join("GameRoot/dir/over.txt"), "over");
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
        .env(
            "S2MM_TEST_HIGH_INO_PATH",
            upper.join("GameRoot/dir/over.txt"),
        )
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
    write(&upper.join("GameRoot/dir/over.txt"), "over");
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

#[test]
fn wine_style_enumeration_merges_overwrite_and_hides_whiteouts() {
    let dir = temp("wine-enum");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    // Layer-backed directory without a real base: layer provides the dir,
    // Overwrite adds/overrides entries and hides one via a whiteout.
    write(&layer.join("laydir/mod.txt"), "mod");
    write(&layer.join("laydir/dup.txt"), "layer-dup");
    write(&layer.join("laydir/gone.txt"), "gone-layer");
    write(&upper.join("GameRoot/laydir/over.txt"), "over");
    write(&upper.join("GameRoot/laydir/dup.txt"), "upper-dup");
    write(&upper.join(".s2mm-whiteout/laydir/gone.txt"), "wo");
    // Base-existing directory.
    write(&root.join("basedir/real.txt"), "real");
    write(&root.join("basedir/gone.txt"), "gone-base");
    write(&layer.join("basedir/mod.txt"), "mod-base");
    write(&upper.join("GameRoot/basedir/over.txt"), "over-base");
    write(&upper.join(".s2mm-whiteout/basedir/gone.txt"), "wo");
    // Upper-only directory with an internal marker that must stay hidden.
    write(&upper.join("GameRoot/updir/up.txt"), "up");
    write(&upper.join("GameRoot/updir/.s2mm-internal"), "secret");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe(
        &dir,
        "wine_enum_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "wine_enum_probe: %s\n", stage);
    return 1;
}

static int has(char seen[][256], int n, const char *name) {
    for (int i = 0; i < n; i++) {
        if (!strcmp(seen[i], name)) return 1;
    }
    return 0;
}

static int collect(DIR *d, int use64, char seen[][256], int *nseen) {
    for (;;) {
        const char *name = NULL;
        if (use64) {
            struct dirent64 *e = readdir64(d);
            if (!e) break;
            name = e->d_name;
        } else {
            struct dirent *e = readdir(d);
            if (!e) break;
            name = e->d_name;
        }
        if (!strcmp(name, ".") || !strcmp(name, "..")) continue;
        if (!strncmp(name, ".s2mm-", 6)) return fail("internal entry exposed");
        if (has(seen, *nseen, name)) return fail("duplicate entry");
        if (*nseen >= 64) return fail("too many entries");
        snprintf(seen[*nseen], 256, "%s", name);
        (*nseen)++;
    }
    return 0;
}

static int check_set(char seen[][256], int nseen, const char **exp, int nexp,
                     const char **forb, int nforb) {
    if (nseen != nexp) {
        fprintf(stderr, "entry count %d expected %d\n", nseen, nexp);
        return 1;
    }
    for (int i = 0; i < nexp; i++) {
        if (!has(seen, nseen, exp[i])) {
            fprintf(stderr, "missing %s\n", exp[i]);
            return 1;
        }
    }
    for (int i = 0; i < nforb; i++) {
        if (has(seen, nseen, forb[i])) {
            fprintf(stderr, "forbidden %s\n", forb[i]);
            return 1;
        }
    }
    return 0;
}

static int wine_list(const char *path, int use64, const char **exp, int nexp,
                     const char **forb, int nforb) {
    int orig = open(".", O_RDONLY | O_DIRECTORY);
    if (orig < 0) return fail("open cwd");
    int fd = open(path, O_RDONLY | O_DIRECTORY);
    if (fd < 0) {
        close(orig);
        return fail("open virtual directory");
    }
    if (fchdir(fd) != 0) {
        close(fd);
        close(orig);
        return fail("fchdir");
    }
    DIR *d = opendir(".");
    if (!d) {
        close(fd);
        close(orig);
        return fail("opendir .");
    }
    char seen[64][256];
    int nseen = 0;
    int rc = collect(d, use64, seen, &nseen);
    closedir(d);
    if (fchdir(orig) != 0) {
        close(fd);
        close(orig);
        return fail("fchdir restore");
    }
    close(fd);
    close(orig);
    if (rc) return rc;
    return check_set(seen, nseen, exp, nexp, forb, nforb);
}

static int fd_list(const char *path, const char **exp, int nexp,
                   const char **forb, int nforb) {
    int fd = open(path, O_RDONLY | O_DIRECTORY);
    if (fd < 0) return fail("fdopendir open");
    DIR *d = fdopendir(fd);
    if (!d) {
        close(fd);
        return fail("fdopendir");
    }
    char seen[64][256];
    int nseen = 0;
    int rc = collect(d, 1, seen, &nseen);
    closedir(d);
    if (rc) return rc;
    return check_set(seen, nseen, exp, nexp, forb, nforb);
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char p[4096];
    const char *lay_exp[] = {"mod.txt", "dup.txt", "over.txt"};
    const char *lay_forb[] = {"gone.txt"};
    snprintf(p, sizeof p, "%s/laydir", argv[1]);
    if (wine_list(p, 0, lay_exp, 3, lay_forb, 1)) return 10;
    if (wine_list(p, 1, lay_exp, 3, lay_forb, 1)) return 11;
    if (fd_list(p, lay_exp, 3, lay_forb, 1)) return 12;

    const char *base_exp[] = {"real.txt", "mod.txt", "over.txt"};
    const char *base_forb[] = {"gone.txt"};
    snprintf(p, sizeof p, "%s/basedir", argv[1]);
    if (wine_list(p, 1, base_exp, 3, base_forb, 1)) return 20;
    if (fd_list(p, base_exp, 3, base_forb, 1)) return 21;

    const char *up_exp[] = {"up.txt"};
    const char *up_forb[] = {".s2mm-internal"};
    snprintf(p, sizeof p, "%s/updir", argv[1]);
    if (wine_list(p, 0, up_exp, 1, up_forb, 1)) return 30;
    if (wine_list(p, 1, up_exp, 1, up_forb, 1)) return 31;
    if (fd_list(p, up_exp, 1, up_forb, 1)) return 32;

    snprintf(p, sizeof p, "%s/.s2mm-whiteout", argv[1]);
    errno = 0;
    int ifd = open(p, O_RDONLY | O_DIRECTORY);
    if (ifd >= 0) {
        close(ifd);
        return fail("virtual whiteout directory exposed");
    }
    if (errno != ENOENT) return fail("virtual whiteout errno");
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        tree(&root),
        before_root,
        "enumeration changed the real root"
    );
    assert_eq!(
        tree(&layer),
        before_layer,
        "enumeration changed the mod layer"
    );
    assert_eq!(tree(&upper), before_upper, "enumeration changed Overwrite");
}

#[test]
fn dirfd_operations_from_layer_and_upper_directories_use_merged_semantics() {
    let dir = temp("dirfd-ops");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&layer.join("ldir/mod.txt"), "mod");
    write(&layer.join("ldir/shadow.txt"), "layer-shadow");
    write(&layer.join("ldir/gone.txt"), "gone-layer");
    write(&upper.join("GameRoot/ldir/over.txt"), "over");
    write(&upper.join("GameRoot/ldir/shadow.txt"), "upper-shadow");
    write(&upper.join(".s2mm-whiteout/ldir/gone.txt"), "wo");
    write(&upper.join("GameRoot/udir/up.txt"), "up");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);

    let probe = compile_c_probe(
        &dir,
        "dirfd_ops_probe",
        r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "dirfd_ops_probe: %s\n", stage);
    return 1;
}

static int expect_fd_content(int fd, const char *expected) {
    if (fd < 0) return fail("open content");
    char buf[128];
    ssize_t n = read(fd, buf, sizeof buf - 1);
    close(fd);
    if (n < 0) return fail("read content");
    buf[n] = 0;
    if (strcmp(buf, expected) != 0) {
        fprintf(stderr, "content %s expected %s\n", buf, expected);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char ldir[4096], udir[4096], path[4096];
    snprintf(ldir, sizeof ldir, "%s/ldir", argv[1]);
    snprintf(udir, sizeof udir, "%s/udir", argv[1]);

    int dfd = open(ldir, O_RDONLY | O_DIRECTORY);
    if (dfd < 0) return fail("open layer dir fd");
    if (expect_fd_content(openat(dfd, "over.txt", O_RDONLY), "over")) return 10;
    if (expect_fd_content(openat(dfd, "shadow.txt", O_RDONLY), "upper-shadow")) return 11;

    struct stat st;
    memset(&st, 0xAA, sizeof st);
    if (fstatat(dfd, "over.txt", &st, 0) != 0) return fail("fstatat over.txt");
    if (!S_ISREG(st.st_mode) || st.st_size != 4) return fail("fstatat over.txt stat");

    struct statx stx;
    memset(&stx, 0, sizeof stx);
    if (statx(dfd, "over.txt", 0, STATX_SIZE, &stx) != 0) return fail("statx over.txt");
    if (stx.stx_size != 4) return fail("statx over.txt size");

    if (faccessat(dfd, "over.txt", R_OK, 0) != 0) return fail("faccessat over.txt");
    if (openat(dfd, "gone.txt", O_RDONLY) >= 0) return fail("whiteouted openat visible");

    if (mkdirat(dfd, "made", 0755) != 0) return fail("mkdirat made");
    snprintf(path, sizeof path, "%s/made", ldir);
    int mfd = open(path, O_RDONLY | O_DIRECTORY);
    if (mfd < 0) return fail("virtual mkdirat dir missing");
    close(mfd);

    if (unlinkat(dfd, "mod.txt", 0) != 0) return fail("unlinkat mod.txt");
    snprintf(path, sizeof path, "%s/mod.txt", ldir);
    if (access(path, F_OK) == 0) return fail("unlinked mod.txt still visible");
    close(dfd);

    int udfd = open(udir, O_RDONLY | O_DIRECTORY);
    if (udfd < 0) return fail("open upper dir fd");
    if (expect_fd_content(openat(udfd, "up.txt", O_RDONLY), "up")) return 20;
    if (fstatat(udfd, "up.txt", &st, 0) != 0) return fail("fstatat up.txt");
    if (faccessat(udfd, "up.txt", R_OK, 0) != 0) return fail("faccessat up.txt");
    if (mkdirat(udfd, "umade", 0755) != 0) return fail("mkdirat umade");
    if (unlinkat(udfd, "up.txt", 0) != 0) return fail("unlinkat up.txt");
    if (openat(udfd, "up.txt", O_RDONLY) >= 0) return fail("unlinked upper file still opens");
    close(udfd);
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        tree(&root),
        before_root,
        "dirfd operations changed the real root"
    );
    assert_eq!(
        tree(&layer),
        before_layer,
        "dirfd operations leaked into the mod layer"
    );
    assert!(
        upper.join("GameRoot/ldir/made").is_dir(),
        "mkdirat did not create Overwrite dir"
    );
    assert_eq!(
        fs::read_to_string(layer.join("ldir/mod.txt")).unwrap(),
        "mod"
    );
    assert!(
        layer.join("ldir/gone.txt").is_file(),
        "layer source changed"
    );
    assert!(
        layer.join("ldir/shadow.txt").is_file(),
        "layer source changed"
    );
    assert_eq!(
        fs::read_to_string(layer.join("ldir/shadow.txt")).unwrap(),
        "layer-shadow"
    );
    assert!(
        upper.join(".s2mm-whiteout/ldir/mod.txt").is_file(),
        "unlinkat did not whiteout"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/ldir/over.txt")).unwrap(),
        "over"
    );
    assert!(
        upper.join("GameRoot/udir/umade").is_dir(),
        "upper mkdirat did not land in upper"
    );
    assert!(
        !upper.join("GameRoot/udir/up.txt").exists(),
        "upper unlinkat left the file"
    );
}

#[test]
fn rewinddir_rebuilds_merged_entries_after_new_overwrite_file() {
    let dir = temp("rewind");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("rdir/real.txt"), "real");
    write(&layer.join("rdir/mod.txt"), "mod");
    write(&upper.join("GameRoot/rdir/over.txt"), "over");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);

    let probe = compile_c_probe(
        &dir,
        "rewind_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "rewind_probe: %s\n", stage);
    return 1;
}

static int has(char seen[][256], int n, const char *name) {
    for (int i = 0; i < n; i++) {
        if (!strcmp(seen[i], name)) return 1;
    }
    return 0;
}

static int expect_entries(DIR *d, int want_new) {
    char seen[64][256];
    int nseen = 0;
    struct dirent64 *e;
    while ((e = readdir64(d))) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        if (has(seen, nseen, e->d_name)) return fail("duplicate entry");
        if (nseen >= 64) return fail("too many entries");
        snprintf(seen[nseen], 256, "%s", e->d_name);
        nseen++;
    }
    int want = want_new ? 4 : 3;
    if (nseen != want) {
        fprintf(stderr, "entry count %d expected %d\n", nseen, want);
        return 1;
    }
    const char *names[] = {"real.txt", "mod.txt", "over.txt", "new.txt"};
    for (int i = 0; i < want; i++) {
        if (!has(seen, nseen, names[i])) {
            fprintf(stderr, "missing %s\n", names[i]);
            return 1;
        }
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char dirp[4096], newp[4096];
    snprintf(dirp, sizeof dirp, "%s/rdir", argv[1]);
    snprintf(newp, sizeof newp, "%s/rdir/new.txt", argv[1]);
    DIR *d = opendir(dirp);
    if (!d) return fail("opendir");
    if (expect_entries(d, 0)) return 10;
    int fd = open(newp, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return fail("create new.txt");
    if (write(fd, "new", 3) != 3) return fail("write new.txt");
    close(fd);
    rewinddir(d);
    if (expect_entries(d, 1)) return 11;
    closedir(d);
    DIR *fresh = opendir(dirp);
    if (!fresh) return fail("fresh opendir");
    if (expect_entries(fresh, 1)) return 12;
    closedir(fresh);
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/rdir/new.txt")).unwrap(),
        "new"
    );
    assert_eq!(
        tree(&root),
        before_root,
        "rewind probe changed the real root"
    );
    assert_eq!(
        tree(&layer),
        before_layer,
        "rewind probe changed the mod layer"
    );
}

#[test]
fn wine_style_enumeration_works_with_symlinked_layer_and_upper() {
    let dir = temp("symlink-backing");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let layer_link = dir.join("layer-link");
    let upper_link = dir.join("upper-link");
    std::os::unix::fs::symlink(&layer, &layer_link).unwrap();
    std::os::unix::fs::symlink(&upper, &upper_link).unwrap();
    write(&layer.join("sdir/mod.txt"), "mod");
    write(&layer.join("sdir/gone.txt"), "gone-layer");
    write(&upper.join("GameRoot/sdir/over.txt"), "over");
    write(&upper.join(".s2mm-whiteout/sdir/gone.txt"), "wo");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe(
        &dir,
        "symlink_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "symlink_probe: %s\n", stage);
    return 1;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    int orig = open(".", O_RDONLY | O_DIRECTORY);
    if (orig < 0) return fail("open cwd");
    int fd = open(argv[1], O_RDONLY | O_DIRECTORY);
    if (fd < 0) return fail("open virtual dir");
    if (fchdir(fd) != 0) return fail("fchdir");
    DIR *d = opendir(".");
    if (!d) return fail("opendir .");
    int mod = 0, over = 0, bad = 0;
    struct dirent64 *e;
    while ((e = readdir64(d))) {
        if (!strcmp(e->d_name, "mod.txt")) mod++;
        else if (!strcmp(e->d_name, "over.txt")) over++;
        else if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        else bad = 1;
    }
    closedir(d);
    if (fchdir(orig) != 0) return fail("fchdir restore");
    close(fd);
    close(orig);
    if (mod != 1 || over != 1) {
        fprintf(stderr, "mod=%d over=%d\n", mod, over);
        return 3;
    }
    return bad ? 4 : 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(root.join("sdir"))
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper_link)
        .env("S2MM_VFS_LAYER", &layer_link)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(tree(&root), before_root, "symlink enumeration changed root");
    assert_eq!(
        tree(&layer),
        before_layer,
        "symlink enumeration changed layer"
    );
    assert_eq!(
        tree(&upper),
        before_upper,
        "symlink enumeration changed upper"
    );
}

#[test]
fn readdir64_reports_high_inodes_for_layer_and_base_entries_on_32_bit_shim() {
    let dir = temp("high-inode-layers-32");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("highdir/real.txt"), "real");
    write(&layer.join("highdir/mod.txt"), "mod");
    write(&upper.join("GameRoot/highdir/over.txt"), "over");
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();

    let fake = compile_c_probe_arch(
        &dir,
        "fake_ino32",
        r#"#define _GNU_SOURCE
#include <dlfcn.h>
#include <stdlib.h>
#include <string.h>
#include <sys/stat.h>

typedef int (*lstat64_fn)(const char *, struct stat64 *);

static int is_path(const char *path, const char *key) {
    const char *target = getenv(key);
    return target && strcmp(path, target) == 0;
}

int lstat64(const char *path, struct stat64 *st) {
    static lstat64_fn real;
    if (!real) real = (lstat64_fn)dlsym(RTLD_NEXT, "lstat64");
    int rc = real(path, st);
    if (rc != 0) return rc;
    if (is_path(path, "S2MM_TEST_HIGH_INO_LAYER"))
        st->st_ino = (ino64_t)0x123456789ULL;
    if (is_path(path, "S2MM_TEST_HIGH_INO_ROOT"))
        st->st_ino = (ino64_t)0x23456789AULL;
    return rc;
}
"#,
        &["-m32", "-shared", "-fPIC"],
    );
    let probe = compile_c_probe_arch(
        &dir,
        "layer_ino_probe32",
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
    int seen_mod = 0, seen_real = 0, seen_over = 0;
    int rc = 0;
    while ((entry = readdir64(d))) {
        if (!strcmp(entry->d_name, "mod.txt")) {
            seen_mod = 1;
            if (entry->d_ino != (ino64_t)0x123456789ULL) {
                fprintf(stderr, "mod.txt d_ino=%llu\n",
                        (unsigned long long)entry->d_ino);
                rc = 4;
                break;
            }
        } else if (!strcmp(entry->d_name, "real.txt")) {
            seen_real = 1;
            if (entry->d_ino != (ino64_t)0x23456789AULL) {
                fprintf(stderr, "real.txt d_ino=%llu\n",
                        (unsigned long long)entry->d_ino);
                rc = 5;
                break;
            }
        } else if (!strcmp(entry->d_name, "over.txt")) {
            seen_over = 1;
        }
    }
    closedir(d);
    if (rc) return rc;
    if (!seen_mod || !seen_real || !seen_over) return 6;

    DIR *legacy = opendir(argv[1]);
    if (!legacy) return 7;
    struct dirent *old;
    int saw_high = 0;
    errno = 0;
    while ((old = readdir(legacy))) {
        if (!strcmp(old->d_name, "mod.txt") || !strcmp(old->d_name, "real.txt"))
            saw_high = 1;
    }
    int legacy_errno = errno;
    closedir(legacy);
    if (saw_high) {
        fprintf(stderr, "legacy readdir returned a high-inode entry\n");
        return 8;
    }
    if (legacy_errno != EOVERFLOW) {
        fprintf(stderr, "legacy readdir errno=%d expected EOVERFLOW\n", legacy_errno);
        return 9;
    }
    return 0;
}
"#,
        &["-m32"],
    );
    let preload = format!("{}:{}", shim32.display(), fake.display());
    let output = Command::new(&probe)
        .arg(root.join("highdir"))
        .env("LD_PRELOAD", &preload)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_TEST_HIGH_INO_LAYER", layer.join("highdir/mod.txt"))
        .env("S2MM_TEST_HIGH_INO_ROOT", root.join("highdir/real.txt"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "32-bit layer/base inode probe failed with {:?}: {}",
        output.status.code(),
        String::from_utf8_lossy(&output.stderr)
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn thirty_two_bit_wine_style_enumeration_and_fstatat64_merge_overwrite() {
    let dir = temp("wine-enum-32");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&layer.join("l32/mod.txt"), "mod");
    write(&layer.join("l32/shadow.txt"), "layer-shadow");
    write(&layer.join("l32/gone.txt"), "gone-layer");
    write(&upper.join("GameRoot/l32/over.txt"), "over");
    write(&upper.join("GameRoot/l32/shadow.txt"), "upper-shadow");
    write(&upper.join(".s2mm-whiteout/l32/gone.txt"), "wo");
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe_arch(
        &dir,
        "wine_enum_probe32",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "wine_enum_probe32: %s\n", stage);
    return 1;
}

static int has(char seen[][256], int n, const char *name) {
    for (int i = 0; i < n; i++) {
        if (!strcmp(seen[i], name)) return 1;
    }
    return 0;
}

static int collect(DIR *d, char seen[][256], int *nseen) {
    struct dirent64 *e;
    while ((e = readdir64(d))) {
        const char *name = e->d_name;
        if (!strcmp(name, ".") || !strcmp(name, "..")) continue;
        if (!strncmp(name, ".s2mm-", 6)) return fail("internal entry exposed");
        if (has(seen, *nseen, name)) return fail("duplicate entry");
        if (*nseen >= 64) return fail("too many entries");
        snprintf(seen[*nseen], 256, "%s", name);
        (*nseen)++;
    }
    return 0;
}

static int check_set(char seen[][256], int nseen, int expected_count) {
    const char *exp[] = {"mod.txt", "shadow.txt", "over.txt"};
    const char *forb[] = {"gone.txt"};
    if (nseen != expected_count) {
        fprintf(stderr, "entry count %d expected %d\n", nseen, expected_count);
        return 1;
    }
    for (int i = 0; i < 3; i++) {
        if (!has(seen, nseen, exp[i])) {
            fprintf(stderr, "missing %s\n", exp[i]);
            return 1;
        }
    }
    if (has(seen, nseen, forb[0])) {
        fprintf(stderr, "forbidden %s\n", forb[0]);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char dirp[4096], buf[64];
    snprintf(dirp, sizeof dirp, "%s/l32", argv[1]);
    int orig = open(".", O_RDONLY | O_DIRECTORY);
    if (orig < 0) return fail("open cwd");
    int fd = open(dirp, O_RDONLY | O_DIRECTORY);
    if (fd < 0) {
        close(orig);
        return fail("open virtual dir");
    }
    if (fchdir(fd) != 0) return fail("fchdir");
    DIR *d = opendir(".");
    if (!d) return fail("opendir .");
    char seen[64][256];
    int nseen = 0;
    int rc = collect(d, seen, &nseen);
    closedir(d);
    if (fchdir(orig) != 0) return fail("fchdir restore");
    if (rc) return rc;
    if (check_set(seen, nseen, 3)) return 10;

    struct stat64 st;
    memset(&st, 0xAA, sizeof st);
    if (fstatat64(fd, "over.txt", &st, 0) != 0) return fail("fstatat64 over.txt");
    if (!S_ISREG(st.st_mode) || st.st_size != 4) return fail("fstatat64 over.txt stat");

    int ofd = openat(fd, "over.txt", O_RDONLY);
    if (ofd < 0) return fail("openat over.txt");
    ssize_t n = read(ofd, buf, sizeof buf);
    close(ofd);
    if (n != 4 || memcmp(buf, "over", 4) != 0) return fail("openat over.txt content");

    ofd = openat(fd, "shadow.txt", O_RDONLY);
    if (ofd < 0) return fail("openat shadow.txt");
    n = read(ofd, buf, sizeof buf);
    close(ofd);
    const char *shadow = "upper-shadow";
    size_t slen = strlen(shadow);
    if (n != (ssize_t)slen || memcmp(buf, shadow, slen) != 0)
        return fail("openat shadow.txt content");

    DIR *fd_dir = fdopendir(fd);
    if (!fd_dir) return fail("fdopendir");
    memset(seen, 0, sizeof seen);
    nseen = 0;
    rc = collect(fd_dir, seen, &nseen);
    closedir(fd_dir);
    close(orig);
    if (rc) return rc;
    if (check_set(seen, nseen, 3)) return 20;
    return 0;
}
"#,
        &["-m32"],
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", &shim32)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(tree(&root), before_root, "32-bit enumeration changed root");
    assert_eq!(
        tree(&layer),
        before_layer,
        "32-bit enumeration changed layer"
    );
    assert_eq!(
        tree(&upper),
        before_upper,
        "32-bit enumeration changed upper"
    );
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn backing_paths_use_virtual_semantics() {
    use std::os::unix::fs::symlink;

    let dir = temp("backing-paths");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let layer_link = dir.join("layer-link");
    let upper_link = dir.join("upper-link");
    symlink(&layer, &layer_link).unwrap();
    symlink(&upper, &upper_link).unwrap();
    write(&layer.join("laydir/mod.txt"), "layer-mod");
    write(&layer.join("laydir/shadow.txt"), "layer-shadow");
    write(&layer.join("laydir/gone.txt"), "layer-gone");
    symlink("shadow.txt", layer.join("laydir/link-shadow")).unwrap();
    write(&layer.join("only-layer.txt"), "layer-only");
    write(&upper.join("GameRoot/laydir/shadow.txt"), "upper-shadow");
    write(&upper.join("GameRoot/updir/up.txt"), "up");
    write(&upper.join(".s2mm-whiteout/laydir/gone.txt"), "wo");
    write(&upper.join(".s2mm-whiteout/laydir/link-shadow"), "wo");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe(
        &dir,
        "backing_paths_probe",
        r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <unistd.h>

static int fail(const char *stage, const char *path) {
    fprintf(stderr, "backing_paths_probe: %s: %s\n", stage, path);
    return 1;
}

static int check_content(const char *path, const char *expected) {
    int fd = open(path, O_RDONLY);
    if (fd < 0) return fail("open", path);
    char buf[256];
    ssize_t n = read(fd, buf, sizeof buf - 1);
    close(fd);
    if (n < 0) return fail("read", path);
    buf[n] = 0;
    if (strcmp(buf, expected) != 0) {
        fprintf(stderr, "backing_paths_probe: %s content %s expected %s\n",
                path, buf, expected);
        return 1;
    }
    return 0;
}

static int check_enoent(const char *path) {
    errno = 0;
    int fd = open(path, O_RDONLY);
    if (fd >= 0) {
        close(fd);
        fprintf(stderr, "backing_paths_probe: open unexpectedly succeeded: %s\n", path);
        return 1;
    }
    if (errno != ENOENT) {
        fprintf(stderr, "backing_paths_probe: open %s errno=%d expected ENOENT\n",
                path, errno);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 6) return 2;
    const char *root = argv[1];
    const char *layer = argv[2];
    const char *upper = argv[3];
    const char *layer_link = argv[4];
    const char *upper_link = argv[5];
    char p[4096];

    const char *layer_bases[] = {layer, layer_link};
    for (int i = 0; i < 2; i++) {
        snprintf(p, sizeof p, "%s/laydir/shadow.txt", layer_bases[i]);
        if (check_content(p, "upper-shadow")) return 10 + i;
    }
    const char *upper_bases[] = {upper, upper_link};
    for (int i = 0; i < 2; i++) {
        snprintf(p, sizeof p, "%s/GameRoot/laydir/shadow.txt", upper_bases[i]);
        if (check_content(p, "upper-shadow")) return 12 + i;
    }
    snprintf(p, sizeof p, "%s/laydir/gone.txt", layer);
    if (check_enoent(p)) return 20;
    snprintf(p, sizeof p, "%s/laydir/gone.txt", layer_link);
    if (check_enoent(p)) return 21;
    snprintf(p, sizeof p, "%s/laydir/link-shadow", layer);
    if (check_enoent(p)) return 22;
    snprintf(p, sizeof p, "%s/laydir/link-shadow", layer_link);
    if (check_enoent(p)) return 23;
    snprintf(p, sizeof p, "%s/only-layer.txt", layer);
    if (check_content(p, "layer-only")) return 24;
    snprintf(p, sizeof p, "%s/only-layer.txt", layer_link);
    if (check_content(p, "layer-only")) return 25;
    snprintf(p, sizeof p, "%s/GameRoot/updir/up.txt", upper);
    if (check_content(p, "up")) return 26;
    snprintf(p, sizeof p, "%s/GameRoot/updir/up.txt", upper_link);
    if (check_content(p, "up")) return 27;

    snprintf(p, sizeof p, "%s/laydir/shadow.txt", root);
    if (check_content(p, "upper-shadow")) return 30;

    char resolved[4096];
    snprintf(p, sizeof p, "%s/laydir", root);
    if (!realpath(p, resolved)) return fail("realpath", p);
    snprintf(p, sizeof p, "%s/shadow.txt", resolved);
    if (check_content(p, "upper-shadow")) return 31;
    snprintf(p, sizeof p, "%s/gone.txt", resolved);
    if (check_enoent(p)) return 32;
    snprintf(p, sizeof p, "%s/mod.txt", resolved);
    if (check_content(p, "layer-mod")) return 33;

    if (chdir(resolved) != 0) return fail("chdir realpath", resolved);
    char cwd[4096];
    if (!getcwd(cwd, sizeof cwd)) return fail("getcwd", resolved);
    snprintf(p, sizeof p, "%s/shadow.txt", cwd);
    if (check_content(p, "upper-shadow")) return 34;
    snprintf(p, sizeof p, "%s/gone.txt", cwd);
    if (check_enoent(p)) return 35;
    if (check_content("shadow.txt", "upper-shadow")) return 36;
    if (check_enoent("gone.txt")) return 37;
    if (check_content("mod.txt", "layer-mod")) return 38;
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .arg(&layer)
        .arg(&upper)
        .arg(&layer_link)
        .arg(&upper_link)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper_link)
        .env("S2MM_VFS_LAYER", &layer_link)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(tree(&root), before_root, "backing path probe changed root");
    assert_eq!(
        tree(&layer),
        before_layer,
        "backing path probe changed layer"
    );
    assert_eq!(
        tree(&upper),
        before_upper,
        "backing path probe changed upper"
    );
}

#[test]
fn relative_parent_from_backing_dirfd_stays_in_merged_root() {
    let dir = temp("parent-root");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("root_file.txt"), "root");
    write(&layer.join("lydir/inside.txt"), "l-inside");
    write(&layer.join("layer_root.txt"), "l-root");
    write(&layer.join("gone.txt"), "gone");
    write(&layer.join("lydir/.s2mm-inner"), "secret");
    write(&upper.join("GameRoot/updir/inside.txt"), "u-inside");
    write(&upper.join("GameRoot/upper_root.txt"), "u-root");
    write(&upper.join(".s2mm-whiteout/gone.txt"), "wo");
    write(&upper.join("GameRoot/updir/.s2mm-upper-inner"), "secret");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe(
        &dir,
        "parent_root_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "parent_root_probe: %s\n", stage);
    return 1;
}

static int expected_name(const char *name) {
    const char *expected[] = {"dir", "newdir", "root_file.txt", "lydir",
                              "layer_root.txt", "updir", "upper_root.txt"};
    for (int i = 0; i < 7; i++) {
        if (!strcmp(expected[i], name)) return 1;
    }
    return 0;
}

static int check_root_dir(DIR *d, const char *tag) {
    char seen[8][128];
    int n = 0;
    struct dirent64 *e;
    while ((e = readdir64(d))) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        if (!strncmp(e->d_name, ".s2mm-", 6)) {
            fprintf(stderr, "parent_root_probe: %s exposed %s\n", tag, e->d_name);
            return 1;
        }
        if (!expected_name(e->d_name)) {
            fprintf(stderr, "parent_root_probe: %s unexpected %s\n", tag, e->d_name);
            return 1;
        }
        for (int i = 0; i < n; i++) {
            if (!strcmp(seen[i], e->d_name)) {
                fprintf(stderr, "parent_root_probe: %s duplicate %s\n", tag, e->d_name);
                return 1;
            }
        }
        if (n >= 8) return fail("too many root entries");
        snprintf(seen[n], sizeof seen[n], "%s", e->d_name);
        n++;
    }
    if (n != 7) {
        fprintf(stderr, "parent_root_probe: %s count %d expected 7\n", tag, n);
        return 1;
    }
    return 0;
}

static int expect_enoent(int rc, const char *stage) {
    if (rc >= 0) {
        close(rc);
        fprintf(stderr, "parent_root_probe: %s unexpectedly succeeded\n", stage);
        return 1;
    }
    if (errno != ENOENT) {
        fprintf(stderr, "parent_root_probe: %s errno=%d expected ENOENT\n", stage, errno);
        return 1;
    }
    return 0;
}

static int check_dirfd_parent(const char *dirpath, const char *tag,
                              struct stat *root_st) {
    int fd = open(dirpath, O_RDONLY | O_DIRECTORY);
    if (fd < 0) return fail("open backing dir");
    struct stat st;
    if (fstatat(fd, "..", &st, 0) != 0) return fail("fstatat parent");
    if (st.st_dev != root_st->st_dev || st.st_ino != root_st->st_ino) {
        fprintf(stderr, "parent_root_probe: %s parent stat is not merged root\n", tag);
        return 1;
    }
    if (expect_enoent(openat(fd, ".s2mm-inner", O_RDONLY),
                      "openat .s2mm-inner")) return 1;
    if (!strcmp(tag, "upper")) {
        if (expect_enoent(openat(fd, "../.s2mm-whiteout/gone.txt", O_RDONLY),
                          "upper relative whiteout")) return 1;
        if (expect_enoent(openat(fd, ".s2mm-upper-inner", O_RDONLY),
                          "upper .s2mm sentinel")) return 1;
    }
    if (openat(fd, "..", O_WRONLY | O_CREAT, 0644) >= 0)
        return fail("write openat parent succeeded");
    if (mkdirat(fd, "..", 0755) == 0) return fail("mkdirat parent succeeded");
    if (unlinkat(fd, "..", AT_REMOVEDIR) == 0) return fail("unlinkat parent succeeded");
    int pfd = openat(fd, "..", O_RDONLY | O_DIRECTORY);
    if (pfd < 0) return fail("openat parent");
    DIR *d = fdopendir(pfd);
    if (!d) {
        close(pfd);
        return fail("fdopendir parent");
    }
    int rc = check_root_dir(d, tag);
    closedir(d);
    close(fd);
    return rc;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char ldir[4096], udir[4096];
    snprintf(ldir, sizeof ldir, "%s/lydir", argv[1]);
    snprintf(udir, sizeof udir, "%s/updir", argv[1]);
    struct stat root_st;
    if (stat(argv[1], &root_st) != 0) return fail("stat root");
    if (check_dirfd_parent(ldir, "layer", &root_st)) return 10;
    if (check_dirfd_parent(udir, "upper", &root_st)) return 20;

    int fd = open(ldir, O_RDONLY | O_DIRECTORY);
    if (fd < 0) return fail("reopen layer dir");
    if (expect_enoent(openat(fd, "../.s2mm-whiteout/gone.txt", O_RDONLY),
                      "layer relative whiteout")) return 30;
    close(fd);
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(tree(&root), before_root, "parent probe changed root");
    assert_eq!(tree(&layer), before_layer, "parent probe changed layer");
    assert_eq!(tree(&upper), before_upper, "parent probe changed upper");
}

#[test]
fn internal_paths_are_rejected_even_when_physical_files_exist() {
    let dir = temp("internal");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join(".s2mm-root-sentinel"), "root-secret");
    write(&root.join(".s2mm-root-dir/secret"), "root-dir-secret");
    write(&layer.join(".s2mm-layer-sentinel"), "layer-secret");
    write(&layer.join("ldir/.s2mm-inner"), "inner-secret");
    write(
        &upper.join("GameRoot/udir/.s2mm-upper-sentinel"),
        "upper-secret",
    );
    write(&upper.join(".s2mm-whiteout/target.txt"), "wo");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe(
        &dir,
        "internal_paths_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <unistd.h>

static int fail(const char *stage) {
    fprintf(stderr, "internal_paths_probe: %s\n", stage);
    return 1;
}

static int check_enoint(int rc, const char *stage) {
    if (rc >= 0) {
        close(rc);
        fprintf(stderr, "internal_paths_probe: %s unexpectedly succeeded\n", stage);
        return 1;
    }
    if (errno != ENOENT) {
        fprintf(stderr, "internal_paths_probe: %s errno=%d expected ENOENT\n",
                stage, errno);
        return 1;
    }
    return 0;
}

static int check_open_enoent(const char *path, const char *stage) {
    return check_enoint(open(path, O_RDONLY), stage);
}

int main(int argc, char **argv) {
    if (argc != 4) return 2;
    const char *root = argv[1];
    const char *layer = argv[2];
    const char *upper = argv[3];
    char p[4096];
    struct stat st;

    snprintf(p, sizeof p, "%s/.s2mm-root-sentinel", root);
    if (check_open_enoent(p, "root sentinel open")) return 10;
    errno = 0;
    if (stat(p, &st) == 0 || errno != ENOENT) return fail("root sentinel stat");
    errno = 0;
    if (access(p, F_OK) == 0 || errno != ENOENT) return fail("root sentinel access");
    snprintf(p, sizeof p, "%s/.s2mm-root-dir", root);
    errno = 0;
    DIR *d = opendir(p);
    if (d) {
        closedir(d);
        return fail("root sentinel dir visible");
    }
    if (errno != ENOENT) return fail("root sentinel dir errno");
    snprintf(p, sizeof p, "%s/.s2mm-whiteout/target.txt", root);
    if (check_open_enoent(p, "virtual whiteout target")) return 11;
    snprintf(p, sizeof p, "%s/.s2mm-layer-sentinel", layer);
    if (check_open_enoent(p, "layer sentinel backing")) return 12;

    int rfd = open(root, O_RDONLY | O_DIRECTORY);
    if (rfd < 0) return fail("open root fd");
    if (check_enoint(openat(rfd, ".s2mm-root-sentinel", O_RDONLY),
                     "root dirfd sentinel")) return 13;
    close(rfd);

    snprintf(p, sizeof p, "%s/ldir", root);
    int lfd = open(p, O_RDONLY | O_DIRECTORY);
    if (lfd < 0) return fail("open layer dirfd");
    if (check_enoint(openat(lfd, ".s2mm-inner", O_RDONLY),
                     "layer dirfd openat internal")) return 14;
    errno = 0;
    if (fstatat(lfd, ".s2mm-inner", &st, 0) == 0 || errno != ENOENT)
        return fail("layer dirfd fstatat internal");
    errno = 0;
    if (faccessat(lfd, ".s2mm-inner", F_OK, 0) == 0 || errno != ENOENT)
        return fail("layer dirfd faccessat internal");
    close(lfd);

    snprintf(p, sizeof p, "%s/udir", root);
    int ufd = open(p, O_RDONLY | O_DIRECTORY);
    if (ufd < 0) return fail("open upper dirfd");
    if (check_enoint(openat(ufd, ".s2mm-upper-sentinel", O_RDONLY),
                     "upper dirfd sentinel")) return 15;
    errno = 0;
    if (fstatat(ufd, ".s2mm-upper-sentinel", &st, 0) == 0 || errno != ENOENT)
        return fail("upper dirfd fstatat sentinel");
    if (check_enoint(openat(ufd, "../.s2mm-whiteout/target.txt", O_RDONLY),
                     "upper dirfd relative whiteout")) return 16;
    close(ufd);
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .arg(&layer)
        .arg(&upper)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(tree(&root), before_root, "internal probe changed root");
    assert_eq!(tree(&layer), before_layer, "internal probe changed layer");
    assert_eq!(tree(&upper), before_upper, "internal probe changed upper");
}

#[test]
fn non_directory_and_empty_dirfd_operations_keep_kernel_semantics() {
    let dir = temp("dirfd-semantics");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&layer.join("regdir/layer.txt"), "layer-data");
    write(&layer.join("regdir/shadow.txt"), "layer-shadow");
    write(&upper.join("GameRoot/regdir/upper.txt"), "upper-data");
    write(&upper.join("GameRoot/regdir/shadow.txt"), "upper-shadow");
    shim(&dir);
    let before_root = tree(&root);
    let before_layer = tree(&layer);
    let before_upper = tree(&upper);

    let probe = compile_c_probe(
        &dir,
        "dirfd_semantics_probe",
        r#"#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/syscall.h>
#include <unistd.h>

#ifndef AT_EMPTY_PATH
#define AT_EMPTY_PATH 0x1000
#endif

static int fail(const char *stage) {
    fprintf(stderr, "dirfd_semantics_probe: %s\n", stage);
    return 1;
}

static int check_openat_errno(int fd, const char *path, int expected,
                              const char *stage) {
    errno = 0;
    int rc = openat(fd, path, O_RDONLY);
    if (rc >= 0) {
        close(rc);
        fprintf(stderr, "dirfd_semantics_probe: %s openat succeeded\n", stage);
        return 1;
    }
    if (errno != expected) {
        fprintf(stderr, "dirfd_semantics_probe: %s errno=%d expected %d\n",
                stage, errno, expected);
        return 1;
    }
    return 0;
}

static int check_fstatat_errno(int fd, const char *path, int flags,
                               int expected, const char *stage) {
    struct stat st;
    errno = 0;
    if (fstatat(fd, path, &st, flags) == 0) {
        fprintf(stderr, "dirfd_semantics_probe: %s fstatat succeeded\n", stage);
        return 1;
    }
    if (errno != expected) {
        fprintf(stderr, "dirfd_semantics_probe: %s errno=%d expected %d\n",
                stage, errno, expected);
        return 1;
    }
    return 0;
}

static int check_regular_fd(int fd, size_t expected_size, const char *tag) {
    char stage[128];
    snprintf(stage, sizeof stage, "%s openat relative", tag);
    if (check_openat_errno(fd, "x", ENOTDIR, stage)) return 1;
    snprintf(stage, sizeof stage, "%s fstatat relative", tag);
    if (check_fstatat_errno(fd, "x", 0, ENOTDIR, stage)) return 1;
    snprintf(stage, sizeof stage, "%s openat empty", tag);
    if (check_openat_errno(fd, "", ENOENT, stage)) return 1;
    snprintf(stage, sizeof stage, "%s fstatat empty", tag);
    if (check_fstatat_errno(fd, "", 0, ENOENT, stage)) return 1;

    errno = 0;
    struct stat st;
    if (faccessat(fd, "x", F_OK, 0) == 0 || errno != ENOTDIR)
        return fail("faccessat relative expected ENOTDIR");

    struct stat fst;
    if (fstat(fd, &fst) != 0) return fail("fstat fd");
    memset(&st, 0xAA, sizeof st);
    if (fstatat(fd, "", &st, AT_EMPTY_PATH) != 0)
        return fail("fstatat AT_EMPTY_PATH");
    if (st.st_ino != fst.st_ino || st.st_dev != fst.st_dev ||
        st.st_size != (off_t)expected_size) {
        fprintf(stderr,
                "dirfd_semantics_probe: %s empty path stat mismatch ino %llu/%llu size %lld/%zu\n",
                tag, (unsigned long long)st.st_ino, (unsigned long long)fst.st_ino,
                (long long)st.st_size, expected_size);
        return 1;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 3) return 2;
    const char *root = argv[1];
    const char *layer = argv[2];
    char p[4096];

    snprintf(p, sizeof p, "%s/regdir/upper.txt", root);
    int ufd = open(p, O_RDONLY);
    if (ufd < 0) return fail("open upper file");
    if (check_regular_fd(ufd, 10, "upper file")) return 10;
    close(ufd);

    snprintf(p, sizeof p, "%s/regdir/layer.txt", root);
    int lfd = open(p, O_RDONLY);
    if (lfd < 0) return fail("open layer file");
    if (check_regular_fd(lfd, 10, "layer file")) return 20;
    close(lfd);

    snprintf(p, sizeof p, "%s/regdir/shadow.txt", root);
    int sfd = open(p, O_RDONLY);
    if (sfd < 0) return fail("open shadow file");
    if (check_regular_fd(sfd, 12, "shadow file")) return 30;
    close(sfd);

    snprintf(p, sizeof p, "%s/regdir/shadow.txt", layer);
    int raw = (int)syscall(SYS_openat, AT_FDCWD, p, O_RDONLY, 0);
    if (raw < 0) return fail("raw open layer shadow");
    struct stat rawst;
    if (fstat(raw, &rawst) != 0) return fail("raw fstat");
    if (rawst.st_size != 12) return fail("raw layer shadow size");
    if (check_regular_fd(raw, 12, "raw layer file")) return 40;
    close(raw);
    return 0;
}
"#,
    );
    let output = Command::new(&probe)
        .arg(&root)
        .arg(&layer)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
    assert_eq!(
        tree(&root),
        before_root,
        "dirfd semantics probe changed root"
    );
    assert_eq!(
        tree(&layer),
        before_layer,
        "dirfd semantics probe changed layer"
    );
    assert_eq!(
        tree(&upper),
        before_upper,
        "dirfd semantics probe changed upper"
    );
}

#[test]
fn concurrent_readdir_and_rewinddir_are_safe() {
    let dir = temp("vdir-race");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("rdir/r0"), "r0");
    write(&root.join("rdir/r1"), "r1");
    write(&layer.join("rdir/m0"), "m0");
    write(&layer.join("rdir/m1"), "m1");
    write(&upper.join("GameRoot/rdir/o0"), "o0");
    write(&upper.join("GameRoot/rdir/o1"), "o1");
    shim(&dir);

    let probe = compile_c_probe_arch(
        &dir,
        "vdir_race_probe",
        r#"#define _GNU_SOURCE
#include <dirent.h>
#include <pthread.h>
#include <sched.h>
#include <stdio.h>
#include <string.h>

static DIR *g_dir;
static volatile int g_done;
static const char *g_expected[] = {"r0", "r1", "m0", "m1", "o0", "o1"};

static int valid_name(const char *name) {
    if (!strncmp(name, ".s2mm-", 6)) return 0;
    for (int i = 0; i < 6; i++) {
        if (!strcmp(name, g_expected[i])) return 1;
    }
    return 0;
}

static void *rewriter(void *arg) {
    (void)arg;
    for (int i = 0; i < 30000; i++) {
        rewinddir(g_dir);
        if ((i & 31) == 0) sched_yield();
    }
    g_done = 1;
    return NULL;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    char p[4096];
    snprintf(p, sizeof p, "%s/rdir", argv[1]);
    DIR *d = opendir(p);
    if (!d) return 3;
    g_dir = d;
    struct dirent64 *e = readdir64(d);
    if (!e) return 4;

    pthread_t thread;
    if (pthread_create(&thread, NULL, rewriter, NULL) != 0) return 5;
    long calls = 0;
    while (!g_done && calls < 3000000) {
        e = readdir64(d);
        if (e) {
            if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
            calls++;
            if (!valid_name(e->d_name)) {
                fprintf(stderr, "vdir_race_probe: invalid entry %s\n", e->d_name);
                g_done = 1;
                pthread_join(thread, NULL);
                closedir(d);
                return 6;
            }
        } else {
            sched_yield();
        }
    }
    pthread_join(thread, NULL);

    rewinddir(d);
    int seen[6] = {0};
    while ((e = readdir64(d))) {
        if (!strcmp(e->d_name, ".") || !strcmp(e->d_name, "..")) continue;
        int idx = -1;
        for (int i = 0; i < 6; i++) {
            if (!strcmp(g_expected[i], e->d_name)) idx = i;
        }
        if (idx < 0 || seen[idx]) {
            fprintf(stderr, "vdir_race_probe: final enumeration invalid %s\n", e->d_name);
            closedir(d);
            return 7;
        }
        seen[idx] = 1;
    }
    for (int i = 0; i < 6; i++) {
        if (!seen[i]) {
            fprintf(stderr, "vdir_race_probe: missing %s\n", g_expected[i]);
            closedir(d);
            return 8;
        }
    }
    closedir(d);
    return 0;
}
"#,
        &["-pthread"],
    );
    let output = Command::new(&probe)
        .arg(&root)
        .env("LD_PRELOAD", dir.join("vfs.so"))
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .output()
        .unwrap();
    assert_success(&output);
}

#[test]
fn root_layout_maps_read_write_copyup_whiteout_rename_and_listing_across_all_roots() {
    let dir = temp("root-layout");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");

    // Real-shaped base game tree.
    write(&root.join("Stalker2/Content/Paks/base.pak"), "base-pak");
    write(
        &root.join("Stalker2/Content/Paks/~mods/BaseDel.pak"),
        "base-del-pak",
    );
    write(&root.join("Stalker2/Binaries/Win64/base.dll"), "base-dll");
    write(
        &root.join("Stalker2/Binaries/Win64/base-del.dll"),
        "base-del-dll",
    );
    write(&root.join("Stalker2/Config/engine.ini"), "base-cfg");
    write(
        &root.join("Stalker2/Content/Paks/base-link.pak"),
        "base-link",
    );
    fs::create_dir_all(root.join("Stalker2/Content/Paks/~mods")).unwrap();
    fs::create_dir_all(root.join("Stalker2/Binaries/Win64")).unwrap();

    // Multi-root upper files and a layer file, plus hidden layout metadata.
    write(&upper.join("~mods/Pre.pak"), "upper-pak");
    write(
        &upper.join("Win64/ue4ss/Mods/Pre/Scripts/main.lua"),
        "upper-lua",
    );
    write(&upper.join("GameRoot/Stalker2/Config/pre.ini"), "upper-cfg");
    write(&upper.join(".s2mm-layout"), "v2\n");
    write(
        &layer.join("Stalker2/Content/Paks/~mods/Layer.pak"),
        "layer-pak",
    );
    write(
        &layer.join("Stalker2/Binaries/Win64/ue4ss/Mods/Layer/Scripts/main.lua"),
        "layer-lua",
    );
    write(&layer.join("Stalker2/Config/layer.ini"), "layer-cfg");
    shim(&dir);

    let script = r#"
set -eu
R="$1"
# Reads from all three mapped roots and hidden marker.
[ "$(cat "$R/Stalker2/Content/Paks/~mods/Pre.pak")" = upper-pak ]
[ "$(cat "$R/Stalker2/Binaries/Win64/ue4ss/Mods/Pre/Scripts/main.lua")" = upper-lua ]
[ "$(cat "$R/Stalker2/Config/pre.ini")" = upper-cfg ]
[ ! -e "$R/.s2mm-layout" ]
! ls -A "$R" | grep -q '^\.s2mm-'
! ls -A "$R" | grep -q '^GameRoot$'
! ls -A "$R" | grep -q '^Win64$'
! ls -A "$R" | grep -q '^~mods$'

# New writes land in each root.
echo new-pak > "$R/Stalker2/Content/Paks/~mods/New.pak"
echo new-lua > "$R/Stalker2/Binaries/Win64/ue4ss/Mods/New/Scripts/main.lua"
echo new-cfg > "$R/Stalker2/Config/new.ini"
[ "$(cat "$R/Stalker2/Content/Paks/~mods/New.pak")" = new-pak ]
[ "$(cat "$R/Stalker2/Binaries/Win64/ue4ss/Mods/New/Scripts/main.lua")" = new-lua ]
[ "$(cat "$R/Stalker2/Config/new.ini")" = new-cfg ]
# Direct backing paths under the upper root map back to virtual semantics.
U="$2"
[ "$(cat "$U/~mods/New.pak")" = new-pak ]
[ "$(cat "$U/Win64/ue4ss/Mods/New/Scripts/main.lua")" = new-lua ]
[ "$(cat "$U/GameRoot/Stalker2/Config/new.ini")" = new-cfg ]
printf 'direct-cfg\n' > "$U/GameRoot/Stalker2/Config/direct.ini"
[ "$(cat "$R/Stalker2/Config/direct.ini")" = direct-cfg ]

# Copy-up from base game stays out of the real game folder.
echo changed-pak > "$R/Stalker2/Content/Paks/base.pak"
echo changed-dll > "$R/Stalker2/Binaries/Win64/base.dll"
echo changed-cfg > "$R/Stalker2/Config/engine.ini"
[ "$(cat "$R/Stalker2/Content/Paks/base.pak")" = changed-pak ]
[ "$(cat "$R/Stalker2/Binaries/Win64/base.dll")" = changed-dll ]
[ "$(cat "$R/Stalker2/Config/engine.ini")" = changed-cfg ]

# Delete a base file in Win64: whiteout key stays full virtual.
rm "$R/Stalker2/Binaries/Win64/base-del.dll"
[ ! -e "$R/Stalker2/Binaries/Win64/base-del.dll" ]

# Delete and recreate under ~mods and GameRoot clears whiteouts.
rm "$R/Stalker2/Content/Paks/~mods/BaseDel.pak"
[ ! -e "$R/Stalker2/Content/Paks/~mods/BaseDel.pak" ]
echo back-pak > "$R/Stalker2/Content/Paks/~mods/BaseDel.pak"
[ "$(cat "$R/Stalker2/Content/Paks/~mods/BaseDel.pak")" = back-pak ]

# Rename inside ~mods, and across roots from Win64 to GameRoot.
mv "$R/Stalker2/Content/Paks/~mods/Pre.pak" "$R/Stalker2/Content/Paks/~mods/Renamed.pak"
[ ! -e "$R/Stalker2/Content/Paks/~mods/Pre.pak" ]
[ "$(cat "$R/Stalker2/Content/Paks/~mods/Renamed.pak")" = upper-pak ]
mv "$R/Stalker2/Binaries/Win64/ue4ss/Mods/Pre/Scripts/main.lua" "$R/Stalker2/Config/moved.lua"
[ ! -e "$R/Stalker2/Binaries/Win64/ue4ss/Mods/Pre/Scripts/main.lua" ]
[ "$(cat "$R/Stalker2/Config/moved.lua")" = upper-lua ]

# Copy between roots through the virtual view.
cp "$R/Stalker2/Config/engine.ini" "$R/Stalker2/Config/copy.ini"
[ "$(cat "$R/Stalker2/Config/copy.ini")" = changed-cfg ]

# Symlink and mkdir resolve through the mapped upper root.
ln -s "$R/Stalker2/Content/Paks/base-link.pak" "$R/Stalker2/Config/link.ini"
[ "$(readlink "$R/Stalker2/Config/link.ini")" = "$R/Stalker2/Content/Paks/base-link.pak" ]
[ "$(cat "$R/Stalker2/Config/link.ini")" = base-link ]
mkdir "$R/Stalker2/Config/EmptyDir"

# Read-only listing merges all roots without exposing physical root folders.
[ "$(ls "$R/Stalker2/Content/Paks/~mods" | LC_ALL=C sort | tr '\n' ' ')" = "BaseDel.pak Layer.pak New.pak Renamed.pak " ]
[ "$(ls "$R/Stalker2/Binaries/Win64/ue4ss/Mods" | LC_ALL=C sort | tr '\n' ' ')" = "Layer New Pre " ]
[ "$(ls "$R/Stalker2/Config" | LC_ALL=C sort | tr '\n' ' ')" = "EmptyDir copy.ini direct.ini engine.ini layer.ini link.ini moved.lua new.ini pre.ini " ]
"#;
    let output = run_sh(script, &dir, &root, &upper, &layer, &[]);
    assert_success(&output);

    // Physical upper root layout.
    assert_eq!(
        fs::read_to_string(upper.join("~mods/New.pak")).unwrap(),
        "new-pak\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("~mods/Renamed.pak")).unwrap(),
        "upper-pak"
    );
    assert!(!upper.join("~mods/Pre.pak").exists());
    assert_eq!(
        fs::read_to_string(upper.join("~mods/BaseDel.pak")).unwrap(),
        "back-pak\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("Win64/ue4ss/Mods/New/Scripts/main.lua")).unwrap(),
        "new-lua\n"
    );
    assert!(!upper.join("Win64/ue4ss/Mods/Pre/Scripts/main.lua").exists());
    assert_eq!(
        fs::read_to_string(upper.join("Win64/base.dll")).unwrap(),
        "changed-dll\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Content/Paks/base.pak")).unwrap(),
        "changed-pak\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Config/engine.ini")).unwrap(),
        "changed-cfg\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Config/moved.lua")).unwrap(),
        "upper-lua"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Config/copy.ini")).unwrap(),
        "changed-cfg\n"
    );
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Config/direct.ini")).unwrap(),
        "direct-cfg\n"
    );
    assert!(upper.join("GameRoot/Stalker2/Config/EmptyDir").is_dir());
    assert_eq!(
        fs::read_link(upper.join("GameRoot/Stalker2/Config/link.ini")).unwrap(),
        root.join("Stalker2/Content/Paks/base-link.pak")
    );

    // Whiteout keys remain full virtual game-relative paths.
    assert!(upper
        .join(".s2mm-whiteout/Stalker2/Binaries/Win64/base-del.dll")
        .is_file());
    assert!(!upper
        .join(".s2mm-whiteout/Stalker2/Content/Paks/~mods/BaseDel.pak")
        .exists());
    assert!(upper.join(".s2mm-layout").is_file());

    // No flat legacy layout and the real game folder is untouched.
    assert!(!upper.join("Stalker2").exists());
    assert_eq!(
        fs::read_to_string(root.join("Stalker2/Content/Paks/base.pak")).unwrap(),
        "base-pak"
    );
    assert_eq!(
        fs::read_to_string(root.join("Stalker2/Binaries/Win64/base.dll")).unwrap(),
        "base-dll"
    );
    assert_eq!(
        fs::read_to_string(root.join("Stalker2/Config/engine.ini")).unwrap(),
        "base-cfg"
    );
    assert!(root.join("Stalker2/Binaries/Win64/base-del.dll").is_file());
    assert!(!root.join("Stalker2/Config/new.ini").exists());
}

#[test]
fn root_layout_upper_mapping_works_in_both_64_and_32_bit_shims() {
    let dir = temp("root-layout-bitness");
    let root = dir.join("root");
    let layer = dir.join("layer");
    write(&root.join("Stalker2/Binaries/Win64/del.dll"), "base-del");
    write(
        &root.join("Stalker2/Content/Paks/~mods/Base.pak"),
        "base-pak",
    );

    let source = r#"#define _GNU_SOURCE
#include <fcntl.h>
#include <stdio.h>
#include <string.h>
#include <unistd.h>

static int write_all(const char *path, const char *data) {
    int fd = open(path, O_WRONLY | O_CREAT | O_TRUNC, 0644);
    if (fd < 0) return -1;
    size_t len = strlen(data);
    size_t off = 0;
    while (off < len) {
        ssize_t n = write(fd, data + off, len - off);
        if (n <= 0) { close(fd); return -1; }
        off += (size_t)n;
    }
    return close(fd);
}

static int read_is(const char *path, const char *expected) {
    char buf[128];
    int fd = open(path, O_RDONLY);
    if (fd < 0) return -1;
    ssize_t n = read(fd, buf, sizeof buf - 1);
    close(fd);
    if (n < 0) return -1;
    buf[n] = 0;
    return strcmp(buf, expected) ? -1 : 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 2;
    const char *root = argv[1];
    char p[4096], q[4096];
    snprintf(p, sizeof p, "%s/Stalker2/Content/Paks/~mods/Read.pak", root);
    if (read_is(p, "read-pak") != 0) return 10;
    snprintf(p, sizeof p, "%s/Stalker2/Binaries/Win64/Read.dll", root);
    if (read_is(p, "read-dll") != 0) return 11;
    snprintf(p, sizeof p, "%s/Stalker2/Config/read.ini", root);
    if (read_is(p, "read-cfg") != 0) return 12;

    snprintf(p, sizeof p, "%s/Stalker2/Content/Paks/~mods/Written.pak", root);
    if (write_all(p, "written-pak") != 0) return 20;
    snprintf(p, sizeof p, "%s/Stalker2/Binaries/Win64/Written.dll", root);
    if (write_all(p, "written-dll") != 0) return 21;
    snprintf(p, sizeof p, "%s/Stalker2/Config/written.ini", root);
    if (write_all(p, "written-cfg") != 0) return 22;

    snprintf(p, sizeof p, "%s/Stalker2/Binaries/Win64/del.dll", root);
    if (unlink(p) != 0) return 30;
    if (access(p, F_OK) == 0) return 31;

    snprintf(p, sizeof p, "%s/Stalker2/Content/Paks/~mods/Base.pak", root);
    if (read_is(p, "base-pak") != 0) return 32;
    snprintf(q, sizeof q, "%s/Stalker2/Content/Paks/~mods/Moved.pak", root);
    if (rename(p, q) != 0) return 33;
    if (read_is(q, "base-pak") != 0) return 34;
    if (access(p, F_OK) == 0) return 35;
    return 0;
}
"#;
    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .expect("C compiler for root layout bitness probe");
    let source_path = dir.join("root_layout_probe.c");
    fs::write(&source_path, source).unwrap();

    for (label, arch_flags, shim_bytes) in [
        (
            "64",
            Vec::<&str>::new(),
            stalker2mm_lib::vfs::shim::shim_bytes(),
        ),
        (
            "32",
            vec!["-m32"],
            stalker2mm_lib::vfs::shim::shim32_bytes(),
        ),
    ] {
        let upper = dir.join(format!("upper-{label}"));
        fs::create_dir_all(&upper).unwrap();
        write(&upper.join("~mods/Read.pak"), "read-pak");
        write(&upper.join("Win64/Read.dll"), "read-dll");
        write(&upper.join("GameRoot/Stalker2/Config/read.ini"), "read-cfg");
        write(&upper.join(".s2mm-layout"), "v2\n");
        let shim = dir.join(format!("vfs-{label}.so"));
        fs::write(&shim, shim_bytes).unwrap();
        let probe = dir.join(format!("probe-{label}"));
        let build = Command::new(compiler)
            .args(&arch_flags)
            .arg("-o")
            .arg(&probe)
            .arg(&source_path)
            .output()
            .unwrap();
        assert!(
            build.status.success(),
            "compile {label}-bit root layout probe: {}",
            String::from_utf8_lossy(&build.stderr)
        );
        let output = Command::new(&probe)
            .arg(&root)
            .env("LD_PRELOAD", &shim)
            .env("S2MM_VFS_ROOT", &root)
            .env("S2MM_VFS_UPPER", &upper)
            .env("S2MM_VFS_LAYER", &layer)
            .env("S2MM_VFS_UPPER_ROOTS", UPPER_ROOTS)
            .output()
            .unwrap();
        assert_success(&output);
        assert_eq!(
            fs::read_to_string(upper.join("~mods/Written.pak")).unwrap(),
            "written-pak",
            "{label}-bit ~mods write"
        );
        assert_eq!(
            fs::read_to_string(upper.join("Win64/Written.dll")).unwrap(),
            "written-dll",
            "{label}-bit Win64 write"
        );
        assert_eq!(
            fs::read_to_string(upper.join("GameRoot/Stalker2/Config/written.ini")).unwrap(),
            "written-cfg",
            "{label}-bit GameRoot write"
        );
        assert_eq!(
            fs::read_to_string(upper.join("~mods/Moved.pak")).unwrap(),
            "base-pak",
            "{label}-bit copy-up and rename"
        );
        assert!(upper
            .join(".s2mm-whiteout/Stalker2/Binaries/Win64/del.dll")
            .is_file());
        assert!(root.join("Stalker2/Binaries/Win64/del.dll").is_file());
        assert!(!upper.join("Stalker2").exists(), "{label}-bit flat layout");
    }
}

#[test]
fn migrated_old_overwrite_fixture_is_visible_through_the_vfs_shim() {
    let dir = temp("migrated-old-overwrite");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");

    write(&root.join("Stalker2/Config/old-base.ini"), "base-old");
    write(&root.join("Stalker2/Content/Paks/base.pak"), "base-pak");
    for (old_rel, content) in [
        ("Stalker2/Content/Paks/~mods/Old.pak", "old-pak"),
        (
            "Stalker2/Binaries/Win64/ue4ss/Mods/Old/Scripts/main.lua",
            "old-lua",
        ),
        ("Stalker2/Config/old.ini", "old-cfg"),
        (".s2mm-whiteout/Stalker2/Config/old-base.ini", ""),
    ] {
        write(&upper.join(old_rel), content);
    }

    assert_eq!(
        stalker2mm_lib::roots::migrate_overwrite(&upper).unwrap(),
        stalker2mm_lib::roots::OverwriteMigration::Migrated { files: 3 }
    );
    assert!(upper
        .join(stalker2mm_lib::roots::OVERWRITE_LAYOUT_MARKER)
        .is_file());
    assert_eq!(
        fs::read_to_string(upper.join("~mods/Old.pak")).unwrap(),
        "old-pak"
    );
    shim(&dir);

    let script = r#"
set -eu
R="$1"
[ "$(cat "$R/Stalker2/Content/Paks/~mods/Old.pak")" = old-pak ]
[ "$(cat "$R/Stalker2/Binaries/Win64/ue4ss/Mods/Old/Scripts/main.lua")" = old-lua ]
[ "$(cat "$R/Stalker2/Config/old.ini")" = old-cfg ]
[ ! -e "$R/Stalker2/Config/old-base.ini" ]
! ls -A "$R" | grep -q '^GameRoot$'
! ls -A "$R" | grep -q '^Win64$'
! ls -A "$R" | grep -q '^~mods$'
echo new-cfg > "$R/Stalker2/Config/new.ini"
[ "$(cat "$R/Stalker2/Config/new.ini")" = new-cfg ]
"#;
    let output = run_sh(script, &dir, &root, &upper, &layer, &[]);
    assert_success(&output);
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/Stalker2/Config/new.ini")).unwrap(),
        "new-cfg\n"
    );
    assert!(upper
        .join(".s2mm-whiteout/Stalker2/Config/old-base.ini")
        .is_file());
    assert!(!upper.join("Stalker2").exists());
    assert_eq!(
        fs::read_to_string(root.join("Stalker2/Config/old-base.ini")).unwrap(),
        "base-old"
    );
    assert_eq!(
        fs::read_to_string(root.join("Stalker2/Content/Paks/base.pak")).unwrap(),
        "base-pak"
    );
}

#[test]
fn case_variant_internal_names_are_hidden_from_merged_listing() {
    let dir = temp("case-internal");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("dir/real.txt"), "real");
    write(&upper.join("GameRoot/dir/visible.txt"), "visible");
    write(&upper.join("GameRoot/dir/.S2MM-internal"), "secret");
    shim(&dir);

    let script = r#"
set -eu
R="$1"
U="$2"
[ "$(ls -A "$R/dir" | LC_ALL=C sort | tr '\n' ' ')" = "real.txt visible.txt " ]
[ ! -e "$R/dir/.S2MM-internal" ]
! cat "$R/dir/.S2MM-internal" >/dev/null 2>&1
! cat "$U/GameRoot/dir/.S2MM-internal" >/dev/null 2>&1
"#;
    let output = run_sh(script, &dir, &root, &upper, &layer, &[]);
    assert_success(&output);
    assert_eq!(
        fs::read_to_string(upper.join("GameRoot/dir/.S2MM-internal")).unwrap(),
        "secret"
    );
}

fn assert_malformed_upper_roots_disables_shim(label: &str, roots: &str) {
    let dir = temp(&format!("bad-roots-{label}"));
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    write(&root.join("dir/real.txt"), "base");
    write(&upper.join("GameRoot/dir/real.txt"), "upper");
    shim(&dir);
    let script = r#"
set -eu
R="$1"
[ "$(cat "$R/dir/real.txt")" = base ]
"#;
    let output = run_sh(
        script,
        &dir,
        &root,
        &upper,
        &layer,
        &[("S2MM_VFS_UPPER_ROOTS", roots)],
    );
    assert_success(&output);
}

#[test]
fn malformed_or_reserved_upper_roots_env_disables_shim() {
    let too_long_phys = format!("Stalker2/Content/Paks/~mods={}|=GameRoot", "a".repeat(200));
    let too_long_value = format!("Stalker2/Content/Paks/~mods={}", "a".repeat(18000));
    let too_many = format!(
        "{}|=GameRoot",
        (0..8)
            .map(|i| format!("Stalker2/A{i}=R{i}"))
            .collect::<Vec<_>>()
            .join("|")
    );
    for (label, roots) in [
        ("missing-equals", "Stalker2/Content/Paks/~mods"),
        (
            "reserved-physical",
            "Stalker2/Content/Paks/~mods=.s2mm-root|=GameRoot",
        ),
        (
            "reserved-physical-case",
            "Stalker2/Content/Paks/~mods=.S2MM-root|=GameRoot",
        ),
        ("reserved-virtual", "Stalker2/.s2mm-root=~mods|=GameRoot"),
        (
            "nested-physical",
            "Stalker2/Content/Paks/~mods=a/b|=GameRoot",
        ),
        ("duplicate-fallback", "|=GameRoot|=Other"),
        (
            "trailing-virtual-slash",
            "Stalker2/Content/Paks/~mods/=~mods|=GameRoot",
        ),
        (
            "duplicate-physical",
            "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=~mods|=GameRoot",
        ),
        (
            "duplicate-physical-case",
            "Stalker2/Content/Paks/~mods=~mods|Stalker2/Binaries/Win64=~MODS|=GameRoot",
        ),
        (
            "duplicate-virtual",
            "Stalker2/Content/Paks/~mods=~mods|stalker2/content/paks/~mods=Win64|=GameRoot",
        ),
        (
            "duplicate-auto-fallback-physical",
            "Stalker2/Content/Paks/~mods=GameRoot",
        ),
        ("too-long-physical", too_long_phys.as_str()),
        ("too-long-value", too_long_value.as_str()),
        ("too-many-rules", too_many.as_str()),
    ] {
        assert_malformed_upper_roots_disables_shim(label, roots);
    }
}

#[test]
fn readdir_inodes_match_stat_for_root_ancestor_directories() {
    let dir = temp("root-ancestor-inodes");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    fs::create_dir_all(root.join("Stalker2/Content/Paks/~mods")).unwrap();
    fs::create_dir_all(root.join("Stalker2/Binaries/Win64")).unwrap();
    write(&upper.join("~mods/Foo.pak"), "pak");
    write(&upper.join("Win64/Bar.dll"), "dll");
    let shim64 = dir.join("s2mm-vfs64.so");
    let shim32 = dir.join("s2mm-vfs32.so");
    fs::write(&shim64, stalker2mm_lib::vfs::shim::shim_bytes()).unwrap();
    fs::write(&shim32, stalker2mm_lib::vfs::shim::shim32_bytes()).unwrap();

    let source = r#"#define _GNU_SOURCE
#include <dirent.h>
#include <stdio.h>
#include <string.h>
#include <sys/stat.h>
#include <sys/types.h>
#include <unistd.h>

static int find_ino(const char *dir, const char *name, ino64_t *ino) {
    DIR *d = opendir(dir);
    if (!d) return -1;
    struct dirent64 *entry;
    while ((entry = readdir64(d))) {
        if (!strcmp(entry->d_name, ".") || !strcmp(entry->d_name, "..")) continue;
        if (!strcmp(entry->d_name, name)) {
            *ino = entry->d_ino;
            closedir(d);
            return 0;
        }
    }
    closedir(d);
    return -1;
}

static int check(const char *root, const char *parent, const char *name) {
    char dir_path[4096], full[4096];
    if (*parent) {
        snprintf(dir_path, sizeof dir_path, "%s/%s", root, parent);
        snprintf(full, sizeof full, "%s/%s/%s", root, parent, name);
    } else {
        snprintf(dir_path, sizeof dir_path, "%s", root);
        snprintf(full, sizeof full, "%s/%s", root, name);
    }
    ino64_t dirent_ino = 0;
    if (find_ino(dir_path, name, &dirent_ino) != 0) {
        fprintf(stderr, "missing %s in %s\n", name, dir_path);
        return 1;
    }
    struct stat64 st;
    if (stat64(full, &st) != 0) {
        perror(full);
        return 2;
    }
    if ((ino64_t)st.st_ino != dirent_ino) {
        fprintf(stderr, "inode mismatch %s: d_ino=%llu stat=%llu\n", full,
                (unsigned long long)dirent_ino,
                (unsigned long long)st.st_ino);
        return 3;
    }
    return 0;
}

int main(int argc, char **argv) {
    if (argc != 2) return 10;
    const char *root = argv[1];
    int rc;
    if ((rc = check(root, "", "Stalker2")) != 0) return 11;
    if ((rc = check(root, "Stalker2", "Content")) != 0) return 12;
    if ((rc = check(root, "Stalker2/Content", "Paks")) != 0) return 13;
    if ((rc = check(root, "Stalker2/Content/Paks", "~mods")) != 0) return 14;
    if ((rc = check(root, "Stalker2", "Binaries")) != 0) return 15;
    if ((rc = check(root, "Stalker2/Binaries", "Win64")) != 0) return 16;
    return 0;
}
"#;

    for (label, arch_flags, shim_path) in [
        ("64", Vec::<&str>::new(), &shim64),
        ("32", vec!["-m32"], &shim32),
    ] {
        let probe = compile_c_probe_arch(
            &dir,
            &format!("ancestor_ino_probe{label}"),
            source,
            &arch_flags,
        );
        let output = Command::new(&probe)
            .arg(&root)
            .env("LD_PRELOAD", shim_path)
            .env("S2MM_VFS_ROOT", &root)
            .env("S2MM_VFS_UPPER", &upper)
            .env("S2MM_VFS_LAYER", &layer)
            .env("S2MM_VFS_UPPER_ROOTS", UPPER_ROOTS)
            .output()
            .unwrap();
        assert_success(&output);
    }
}

#[test]
fn redirect_map_rewrites_host_save_paths_for_all_intercepted_operations() {
    let dir = temp("redirect");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let saved = dir.join("prefix/drive_c/users/steamuser/AppData/Local/Stalker2/Saved");
    let null = saved.join("NULL/SaveGames");
    let null_parent = saved.join("NULL");
    let steam = saved.join("STEAM/SaveGames");
    let outside = dir.join("outside");
    let dosdevices = dir
        .join("prefix/dosdevices/c:/users/steamuser/AppData/Local/Stalker2/Saved/NULL/SaveGames");
    fs::create_dir_all(&steam).unwrap();
    fs::create_dir_all(&null).unwrap();
    fs::create_dir_all(&outside).unwrap();
    fs::create_dir_all(dir.join("prefix/dosdevices")).unwrap();
    std::os::unix::fs::symlink("../drive_c", dir.join("prefix/dosdevices/c:")).unwrap();
    write(&null.join("legacy.sav"), "legacy");
    write(&steam.join("existing.sav"), "steam-existing");
    write(&outside.join("plain.txt"), "outside");
    shim(&dir);

    let redirects = format!("{}={}", null.display(), steam.display());
    let script = format!(
        r#"
set -eu
N='{null}'
P='{null_parent}'
S='{steam}'
O='{outside}'
D='{dosdevices}'
[ -f "$N/existing.sav" ]
[ "$(cat "$N/existing.sav")" = "steam-existing" ]
[ "$(cat "$D/existing.sav")" = "steam-existing" ]
if [ -e "$N/legacy.sav" ]; then exit 1; fi

# writes through the redirected path land in the target, never the physical source
echo save-data > "$N/created.sav"
[ "$(cat "$S/created.sav")" = "save-data" ]
[ "$(cat "$N/created.sav")" = "save-data" ]

# openat relative to the source directory resolves through the redirect map
( cd "$P" && cat SaveGames/existing.sav ) | grep -q steam-existing

# mkdir through the redirected path creates the target directory
mkdir "$N/NewDir"
[ -d "$S/NewDir" ]

# rename within the redirected path
mv "$N/created.sav" "$N/renamed.sav"
[ ! -e "$S/created.sav" ]
[ "$(cat "$S/renamed.sav")" = "save-data" ]

# stat/lstat/access through the redirected path
[ -f "$N/renamed.sav" ]
[ ! -L "$N/renamed.sav" ]
[ -r "$N/renamed.sav" ]

# readdir/opendir sees the target listing, not the source listing
[ "$(ls -A "$N" | LC_ALL=C sort | tr '\n' ' ')" = "NewDir existing.sav renamed.sav " ]
[ "$(ls -A "$S" | LC_ALL=C sort | tr '\n' ' ')" = "NewDir existing.sav renamed.sav " ]

# unlink and rmdir through the redirected path
rm "$N/renamed.sav"
[ ! -e "$S/renamed.sav" ]
rmdir "$N/NewDir"
[ ! -d "$S/NewDir" ]

# paths outside the redirect source are unaffected
echo plain-changed > "$O/plain.txt"
[ "$(cat "$O/plain.txt")" = "plain-changed" ]
"#,
        null = null.display(),
        null_parent = null_parent.display(),
        steam = steam.display(),
        outside = outside.display(),
        dosdevices = dosdevices.display()
    );
    let output = run_sh(
        &script,
        &dir,
        &root,
        &upper,
        &layer,
        &[("S2MM_VFS_REDIRECTS", &redirects)],
    );
    assert_success(&output);

    assert_eq!(
        fs::read_to_string(null.join("legacy.sav")).unwrap(),
        "legacy"
    );
    assert_eq!(
        fs::read_to_string(steam.join("existing.sav")).unwrap(),
        "steam-existing"
    );
    assert!(!null.join("created.sav").exists());
    assert!(!null.join("renamed.sav").exists());
    assert!(!null.join("NewDir").exists());
    assert_eq!(
        fs::read_to_string(outside.join("plain.txt")).unwrap(),
        "plain-changed\n"
    );
}

#[test]
fn redirect_canonical_overflow_disables_shim() {
    let dir = temp("redirect-overflow");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let mut deep = dir.join("deep");
    for _ in 0..12 {
        deep = deep.join("d".repeat(200));
    }
    fs::create_dir_all(&deep).unwrap();
    let link = dir.join("link");
    std::os::unix::fs::symlink(&deep, &link).unwrap();
    let canonical = fs::canonicalize(&link).unwrap();
    let canonical_len = canonical.to_string_lossy().len();
    let mut suffix = String::new();
    while canonical_len + suffix.len() < 8200 {
        suffix.push('/');
        suffix.push_str(&"a".repeat(200));
    }
    let raw_from = format!("{}{}", link.display(), suffix);
    assert!(
        raw_from.len() < 8192,
        "raw normalized source must stay below PMAX, got {}",
        raw_from.len()
    );
    assert!(
        canonical_len + suffix.len() >= 8192,
        "canonical expansion must overflow PMAX: canonical {canonical_len} + suffix {}",
        suffix.len()
    );

    write(&root.join("dir/real.txt"), "base");
    write(&upper.join("GameRoot/dir/real.txt"), "upper");
    shim(&dir);
    let redirects = format!("{raw_from}=/tmp/redirect-overflow-target");
    let script = r#"
set -eu
R="$1"
[ "$(cat "$R/dir/real.txt")" = base ]
"#;
    let output = run_sh(
        script,
        &dir,
        &root,
        &upper,
        &layer,
        &[("S2MM_VFS_REDIRECTS", &redirects)],
    );
    assert_success(&output);
}

#[test]
fn malformed_redirect_env_disables_shim() {
    let too_many = (0..9)
        .map(|i| format!("/tmp/from{i}=/tmp/to{i}"))
        .collect::<Vec<_>>()
        .join("|");
    let duplicate = "/tmp/a=/tmp/b|/tmp/a=/tmp/c";
    let too_long = format!("/{}=/tmp/to", "a".repeat(9000));
    for (label, value) in [
        ("no-source-slash", "relative=/tmp/b"),
        ("no-target-slash", "/tmp/a=relative"),
        ("empty-source", "=/tmp/b"),
        ("empty-target", "/tmp/a="),
        ("missing-equals", "/tmp/a"),
        ("extra-equals", "/tmp/a=/tmp/b=/tmp/c"),
        ("root-source", "/=/tmp/b"),
        ("root-target", "/tmp/a=/"),
        ("self-map", "/tmp/a=/tmp/a"),
        ("duplicate-source", duplicate),
        ("too-many", too_many.as_str()),
        ("too-long-source", too_long.as_str()),
        ("valid-plus-malformed", "/tmp/a=/tmp/b|broken"),
    ] {
        let dir = temp(&format!("bad-redirect-{label}"));
        let root = dir.join("root");
        let layer = dir.join("layer");
        let upper = dir.join("upper");
        write(&root.join("dir/real.txt"), "base");
        write(&upper.join("GameRoot/dir/real.txt"), "upper");
        shim(&dir);
        let script = r#"
set -eu
R="$1"
[ "$(cat "$R/dir/real.txt")" = base ]
"#;
        let output = run_sh(
            script,
            &dir,
            &root,
            &upper,
            &layer,
            &[("S2MM_VFS_REDIRECTS", value)],
        );
        assert_success(&output);
    }
}

#[test]
fn redirect_map_matches_symlinked_prefix_and_dosdevices_spelling() {
    let dir = temp("redirect-symlink");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");
    let real_prefix = dir.join("real/prefix");
    let local = real_prefix.join("drive_c/users/steamuser/AppData/Local");
    let saved = local.join("Stalker2/Saved");
    let null = saved.join("NULL/SaveGames");
    let steam = saved.join("STEAM/SaveGames");
    fs::create_dir_all(&steam).unwrap();
    fs::create_dir_all(&null).unwrap();
    fs::create_dir_all(real_prefix.join("dosdevices")).unwrap();
    std::os::unix::fs::symlink("../drive_c", real_prefix.join("dosdevices/c:")).unwrap();
    write(&null.join("legacy.sav"), "legacy");
    write(&steam.join("existing.sav"), "steam-existing");
    let link_prefix = dir.join("prefix-link");
    std::os::unix::fs::symlink(&real_prefix, &link_prefix).unwrap();
    shim(&dir);

    // Redirect entries use the symlinked prefix spelling, as a raw profile
    // path would produce; the shim must match canonical and dosdevices paths.
    let raw_saved = link_prefix.join("drive_c/users/steamuser/AppData/Local/Stalker2/Saved");
    let raw_null = raw_saved.join("NULL/SaveGames");
    let raw_steam = raw_saved.join("STEAM/SaveGames");
    let redirects = format!("{}={}", raw_null.display(), raw_steam.display());
    let dosdevices = link_prefix.join(
        "dosdevices/c:/users/steamuser/AppData/Local/Stalker2/Saved/NULL/SaveGames",
    );
    let script = format!(
        r#"
set -eu
N='{raw_null}'
S='{raw_steam}'
C='{canonical_null}'
D='{dosdevices}'
[ "$(cat "$N/existing.sav")" = "steam-existing" ]
[ "$(cat "$C/existing.sav")" = "steam-existing" ]
[ "$(cat "$D/existing.sav")" = "steam-existing" ]
echo symlinked > "$D/created.sav"
[ "$(cat "$S/created.sav")" = "symlinked" ]
[ "$(cat "$C/created.sav")" = "symlinked" ]
"#,
        raw_null = raw_null.display(),
        raw_steam = raw_steam.display(),
        canonical_null = null.display(),
        dosdevices = dosdevices.display()
    );
    let output = run_sh(
        &script,
        &dir,
        &root,
        &upper,
        &layer,
        &[("S2MM_VFS_REDIRECTS", &redirects)],
    );
    assert_success(&output);
    assert_eq!(fs::read_to_string(null.join("legacy.sav")).unwrap(), "legacy");
    assert_eq!(
        fs::read_to_string(steam.join("existing.sav")).unwrap(),
        "steam-existing"
    );
    assert!(!null.join("created.sav").exists());
    assert_eq!(
        fs::read_to_string(steam.join("created.sav")).unwrap(),
        "symlinked\n"
    );
}
