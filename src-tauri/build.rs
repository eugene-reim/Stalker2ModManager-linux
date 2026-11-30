fn main() {
    tauri_build::build();
    #[cfg(target_os = "linux")]
    build_vfs();
}

#[cfg(target_os = "linux")]
fn build_vfs() {
    use std::path::PathBuf;
    use std::process::Command;

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let source = manifest.join("src/overlay/vfs.c");
    let target = out.join("s2mm-vfs.so");

    println!("cargo:rerun-if-changed={}", source.display());

    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .unwrap_or("cc");

    let status = Command::new(compiler)
        .args(["-shared", "-fPIC", "-O2", "-o"])
        .arg(&target)
        .arg(&source)
        .args(["-ldl", "-lpthread"])
        .status()
        .unwrap_or_else(|error| panic!("cannot run {compiler} for the VFS shim: {error}"));
    assert!(status.success(), "building the VFS shim failed");
}
