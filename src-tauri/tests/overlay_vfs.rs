#![cfg(target_os = "linux")]

//! End-to-end checks for the LD_PRELOAD VFS shim.
//!
//! The test runs a real `/bin/sh` with the embedded shim preloaded and checks
//! the MO2 semantics: union reads, copy-up on write, whiteouts on delete and
//! passthrough for log files.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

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

#[test]
fn union_copy_up_whiteout_and_passthrough() {
    let dir = temp("basic");
    let root = dir.join("root");
    let layer = dir.join("layer");
    let upper = dir.join("upper");

    write(&root.join("real.txt"), "real");
    write(&root.join("dir/real.txt"), "real-dir");
    write(&root.join("dir/real2.txt"), "real2");
    write(&layer.join("real.txt"), "mod-real");
    write(&layer.join("mod-only.txt"), "mod-only");
    write(&layer.join("dir/mod-dir.txt"), "mod-dir");
    write(&layer.join("newdir/x.txt"), "mod-newdir");

    let shim = dir.join("vfs.so");
    fs::write(&shim, stalker2mm_lib::overlay::vfs::shim_bytes()).unwrap();

    let script = r#"
set -eu
R="$1"; U="$2"; L="$3"
[ "$(cat "$R/real.txt")" = "mod-real" ]
[ "$(cat "$R/mod-only.txt")" = "mod-only" ]
[ "$(cat "$R/dir/real.txt")" = "real-dir" ]
[ "$(cat "$R/dir/mod-dir.txt")" = "mod-dir" ]
[ "$(cat "$R/newdir/x.txt")" = "mod-newdir" ]
[ "$(ls "$R" | sort | tr '\n' ' ')" = "dir mod-only.txt newdir real.txt " ]

echo changed > "$R/real.txt"
[ "$(cat "$R/real.txt")" = "changed" ]
[ "$(cat "$L/real.txt")" = "mod-real" ]
[ "$(cat "$U/real.txt")" = "changed" ]

rm "$R/mod-only.txt"
if cat "$R/mod-only.txt" >/dev/null 2>&1; then exit 1; fi
[ -f "$U/.s2mm-whiteout/mod-only.txt" ]
[ -f "$L/mod-only.txt" ]

echo new > "$R/new.txt"
[ -f "$U/new.txt" ]

chmod 600 "$R/dir/real2.txt"
[ "$(stat -c '%a' "$R/dir/real2.txt")" = "600" ]

echo game-log > "$R/game.log"
[ -f "$R/game.log" ]
if [ -e "$U/game.log" ]; then exit 1; fi
"#;

    let output = Command::new("/bin/sh")
        .arg("-c")
        .arg(script)
        .arg("sh")
        .arg(&root)
        .arg(&upper)
        .arg(&layer)
        .env("LD_PRELOAD", &shim)
        .env("S2MM_VFS_ROOT", &root)
        .env("S2MM_VFS_UPPER", &upper)
        .env("S2MM_VFS_LAYER", &layer)
        .env("S2MM_VFS_PASSTHROUGH", "*.log")
        .output()
        .expect("run sh with the VFS shim");
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert_eq!(fs::read_to_string(root.join("real.txt")).unwrap(), "real");
    assert_eq!(fs::read_to_string(root.join("dir/real2.txt")).unwrap(), "real2");
    assert_eq!(fs::read_to_string(layer.join("mod-only.txt")).unwrap(), "mod-only");
    assert_eq!(fs::read_to_string(upper.join("real.txt")).unwrap(), "changed\n");
    assert_eq!(fs::read_to_string(upper.join("new.txt")).unwrap(), "new\n");
    assert!(upper.join(".s2mm-whiteout/mod-only.txt").is_file());
    assert!(root.join("game.log").is_file());
    assert!(!upper.join("game.log").exists());
}
