#[test]
fn launch_dry_runs_do_not_create_a_data_directory() {
    let data = std::env::temp_dir().join(format!("s2mm-dry-run-{}", uuid::Uuid::new_v4()));
    let mut created_by = Vec::new();
    for args in [&["launch", "--dry-run"][..], &["overlay", "launch", "--dry-run"][..]] {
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
