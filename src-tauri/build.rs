use std::path::Path;

fn main() {
    tauri_build::build();
    build_vfs();
}

fn build_vfs() {
    use std::path::PathBuf;
    use std::process::Command;

    let manifest = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let source = manifest.join("src/vfs/shim.c");

    println!("cargo:rerun-if-changed={}", source.display());

    let compiler = ["cc", "gcc", "clang"]
        .into_iter()
        .find(|candidate| Command::new(candidate).arg("--version").output().is_ok())
        .unwrap_or("cc");

    build_shim(compiler, &source, &out.join("s2mm-vfs.so"), &[], "64-bit");
    build_shim(
        compiler,
        &source,
        &out.join("s2mm-vfs32.so"),
        &["-m32"],
        "32-bit",
    );
}

fn build_shim(compiler: &str, source: &Path, target: &Path, extra_args: &[&str], label: &str) {
    let status = std::process::Command::new(compiler)
        .args(extra_args)
        .args(["-shared", "-fPIC", "-O2", "-o"])
        .arg(target)
        .arg(source)
        .args(["-ldl", "-lpthread"])
        .status()
        .unwrap_or_else(|error| panic!("cannot run {compiler} for the {label} VFS shim: {error}"));
    assert!(status.success(), "building the {label} VFS shim failed");
}
