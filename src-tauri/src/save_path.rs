//! Platform-aware save path preparation for real game launches.
//!
//! Steam installs redirect `Saved/NULL/SaveGames` to `Saved/STEAM/SaveGames`
//! through the VFS shim. Before a real Steam launch, S2MM ensures the canonical
//! STEAM folder exists and performs a one-time safe adoption of legacy NULL
//! saves into it without modifying or deleting the original NULL directory.

use crate::model::Platform;
use crate::tr;
use anyhow::{anyhow, Context, Result};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Prepares save directories before a real non-dry-run game launch.
///
/// Non-Steam platforms are left untouched. For Steam, ensures the canonical
/// `Saved/STEAM/SaveGames` folder exists and adopts legacy NULL saves once.
pub fn prepare_launch_saves(
    platform: Platform,
    prefix: &Path,
    game_root: &Path,
    data: &Path,
) -> Result<()> {
    if platform != Platform::Steam {
        return Ok(());
    }
    prepare_steam(prefix, game_root, data).map_err(|error| {
        let detail = format!("{error:#}");
        anyhow!(tr!(
            "Could not prepare Steam saves: {detail}",
            "Не удалось подготовить сохранения Steam: {detail}",
            detail = detail
        ))
    })
}

fn prepare_steam(prefix: &Path, game_root: &Path, data: &Path) -> Result<()> {
    let local = crate::game::launch_local_appdata(prefix, game_root);
    let null_saves = crate::game::null_save_games(&local);
    let steam_saves = crate::game::steam_save_games(&local);
    let null_parent = null_saves
        .parent()
        .ok_or_else(|| anyhow!("invalid NULL save path {}", null_saves.display()))?
        .to_path_buf();
    let steam_parent = steam_saves
        .parent()
        .ok_or_else(|| anyhow!("invalid Steam save path {}", steam_saves.display()))?
        .to_path_buf();
    for existing in [&steam_parent, &steam_saves] {
        if let Ok(metadata) = fs::symlink_metadata(existing) {
            if !metadata.file_type().is_dir() {
                anyhow::bail!("{} is not a real directory", existing.display());
            }
        }
    }
    fs::create_dir_all(&steam_saves)
        .with_context(|| format!("create {}", steam_saves.display()))?;
    cleanup_stale_temps(&steam_saves)?;

    // Only adopt a real NULL directory tree; foreign symlinks are never
    // followed, replaced or removed.
    if !is_real_dir(&null_parent) || !is_real_dir(&null_saves) {
        return Ok(());
    }
    let files = collect_regular_files(&null_saves)?;
    if files.is_empty() {
        return Ok(());
    }
    let backup = backup_dir(data, &null_saves);
    if backup.join(".adopted").exists() {
        return Ok(());
    }
    fs::create_dir_all(&backup).with_context(|| format!("create backup {}", backup.display()))?;
    cleanup_stale_temps(&backup)?;

    // Snapshot the original NULL files before changing anything else.
    for rel in &files {
        copy_into_safe_root(
            &backup,
            &Path::new("NULL").join(rel),
            &null_saves.join(rel),
        )?;
    }

    for rel in &files {
        if !ensure_safe_parents(&steam_saves, rel)? {
            anyhow::bail!(
                "{} is not a safe directory under {}",
                rel.parent().unwrap_or(rel).display(),
                steam_saves.display()
            );
        }
        let src = null_saves.join(rel);
        let dst = steam_saves.join(rel);
        let metadata = match fs::symlink_metadata(&dst) {
            Ok(metadata) => metadata,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                copy_file(&src, &dst)?;
                continue;
            }
            Err(error) => {
                return Err(error).with_context(|| format!("inspect {}", dst.display()));
            }
        };
        if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
            // Preserve foreign symlinks/directories in the canonical folder;
            // the NULL snapshot already keeps the source copy safely.
            continue;
        }
        if files_identical(&src, &dst)? {
            continue;
        }
        let src_time = modified(&src)?;
        let dst_time = modified(&dst)?;
        if src_time > dst_time {
            // NULL is newer: keep it in canonical and preserve the overwritten
            // canonical copy in the backup.
            copy_into_safe_root(
                &backup,
                &Path::new("conflict/STEAM").join(rel),
                &dst,
            )?;
            copy_file(&src, &dst)?;
        } else {
            // Canonical is newer or tied: leave it and preserve the older or
            // conflicting NULL copy in the backup.
            copy_into_safe_root(
                &backup,
                &Path::new("conflict/NULL").join(rel),
                &src,
            )?;
        }
    }

    let marker = backup.join(".adopted");
    fs::write(&marker, b"adopted\n").with_context(|| format!("write {}", marker.display()))?;
    Ok(())
}

fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|metadata| metadata.file_type().is_dir())
        .unwrap_or(false)
}

/// Creates missing parent directories below `root` one component at a time
/// without following symlinks. Returns Ok(false) when an existing intermediate
/// component is a symlink or non-directory.
fn ensure_safe_parents(root: &Path, relative: &Path) -> Result<bool> {
    if !is_real_dir(root) {
        return Ok(false);
    }
    let Some(parent) = relative.parent() else {
        return Ok(true);
    };
    let mut current = root.to_path_buf();
    for component in parent.components() {
        let std::path::Component::Normal(name) = component else {
            return Ok(false);
        };
        current.push(name);
        match fs::symlink_metadata(&current) {
            Ok(metadata) => {
                if metadata.file_type().is_symlink() || !metadata.file_type().is_dir() {
                    return Ok(false);
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                match fs::create_dir(&current) {
                    Ok(()) => {}
                    Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {
                        let metadata = fs::symlink_metadata(&current)
                            .with_context(|| format!("inspect {}", current.display()))?;
                        if metadata.file_type().is_symlink()
                            || !metadata.file_type().is_dir()
                        {
                            return Ok(false);
                        }
                    }
                    Err(error) => {
                        return Err(error)
                            .with_context(|| format!("create {}", current.display()));
                    }
                }
            }
            Err(error) => {
                return Err(error).with_context(|| format!("inspect {}", current.display()));
            }
        }
    }
    Ok(true)
}

fn copy_into_safe_root(root: &Path, relative: &Path, src: &Path) -> Result<()> {
    if !ensure_safe_parents(root, relative)? {
        anyhow::bail!(
            "{} is not a safe directory under {}",
            relative.parent().unwrap_or(relative).display(),
            root.display()
        );
    }
    copy_file(src, &root.join(relative))
}

fn backup_dir(data: &Path, null_saves: &Path) -> PathBuf {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in null_saves.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    data.join("save-backups")
        .join(format!("steam-null-{hash:016x}"))
}

fn collect_regular_files(root: &Path) -> Result<Vec<PathBuf>> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .with_context(|| format!("read {}", dir.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .with_context(|| format!("list {}", dir.display()))?;
        entries.sort();
        for path in entries {
            let metadata = fs::symlink_metadata(&path)
                .with_context(|| format!("inspect {}", path.display()))?;
            if metadata.file_type().is_dir() {
                walk(base, &path, out)?;
            } else if metadata.file_type().is_file() {
                if let Ok(rel) = path.strip_prefix(base) {
                    out.push(rel.to_path_buf());
                }
            }
            // Symlinks and special files stay untouched and are not adopted.
        }
        Ok(())
    }
    let mut files = Vec::new();
    walk(root, root, &mut files)?;
    Ok(files)
}

fn modified(path: &Path) -> Result<SystemTime> {
    Ok(fs::metadata(path)
        .with_context(|| format!("inspect {}", path.display()))?
        .modified()
        .unwrap_or(SystemTime::UNIX_EPOCH))
}

fn copy_file(src: &Path, dst: &Path) -> Result<()> {
    let parent = dst
        .parent()
        .ok_or_else(|| anyhow!("invalid destination {}", dst.display()))?;
    if !is_real_dir(parent) {
        return Err(anyhow!("{} is not a real directory", parent.display()));
    }
    if dst.file_name().is_none() {
        return Err(anyhow!("invalid destination {}", dst.display()));
    }
    let tmp = parent.join(format!(".s2mm-tmp-{}", uuid::Uuid::new_v4()));
    let result = (|| -> Result<()> {
        let mut source =
            fs::File::open(src).with_context(|| format!("open {}", src.display()))?;
        let permissions = source
            .metadata()
            .with_context(|| format!("inspect {}", src.display()))?
            .permissions();
        let mut target = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .with_context(|| format!("create {}", tmp.display()))?;
        std::io::copy(&mut source, &mut target)
            .with_context(|| format!("copy {} to {}", src.display(), dst.display()))?;
        target
            .flush()
            .with_context(|| format!("flush {}", tmp.display()))?;
        target
            .sync_all()
            .with_context(|| format!("sync {}", tmp.display()))?;
        drop(target);
        fs::set_permissions(&tmp, permissions)
            .with_context(|| format!("set permissions on {}", tmp.display()))?;
        fs::rename(&tmp, dst)
            .with_context(|| format!("replace {}", dst.display()))?;
        Ok(())
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

fn is_owned_temp_name(name: &str) -> bool {
    let Some(suffix) = name.strip_prefix(".s2mm-tmp-") else {
        return false;
    };
    suffix.len() == 36
        && suffix.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

fn cleanup_stale_temps(root: &Path) -> Result<()> {
    if !is_real_dir(root) {
        return Ok(());
    }
    fn walk(dir: &Path) -> Result<()> {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir)
            .with_context(|| format!("read {}", dir.display()))?
            .map(|entry| entry.map(|entry| entry.path()))
            .collect::<std::io::Result<Vec<_>>>()
            .with_context(|| format!("list {}", dir.display()))?;
        entries.sort();
        for path in entries {
            let metadata = fs::symlink_metadata(&path)
                .with_context(|| format!("inspect {}", path.display()))?;
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("");
            if metadata.file_type().is_symlink() {
                continue;
            }
            if metadata.file_type().is_dir() {
                if is_owned_temp_name(name) {
                    fs::remove_dir_all(&path)
                        .with_context(|| format!("remove stale temp {}", path.display()))?;
                } else {
                    walk(&path)?;
                }
            } else if metadata.file_type().is_file() && is_owned_temp_name(name) {
                fs::remove_file(&path)
                    .with_context(|| format!("remove stale temp {}", path.display()))?;
            }
        }
        Ok(())
    }
    walk(root)
}

fn files_identical(a: &Path, b: &Path) -> Result<bool> {
    let mut file_a = fs::File::open(a).with_context(|| format!("open {}", a.display()))?;
    let mut file_b = fs::File::open(b).with_context(|| format!("open {}", b.display()))?;
    if file_a.metadata()?.len() != file_b.metadata()?.len() {
        return Ok(false);
    }
    let mut buf_a = [0u8; 8192];
    let mut buf_b = [0u8; 8192];
    loop {
        let len_a = read_block(&mut file_a, &mut buf_a)?;
        let len_b = read_block(&mut file_b, &mut buf_b)?;
        if len_a != len_b || buf_a[..len_a] != buf_b[..len_b] {
            return Ok(false);
        }
        if len_a == 0 {
            return Ok(true);
        }
    }
}

fn read_block(file: &mut fs::File, buf: &mut [u8]) -> Result<usize> {
    let mut filled = 0;
    while filled < buf.len() {
        let read = file.read(&mut buf[filled..])?;
        if read == 0 {
            break;
        }
        filled += read;
    }
    Ok(filled)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Platform;
    use std::fs;
    use std::path::{Path, PathBuf};
    use std::time::{Duration, SystemTime};

    struct Fixture {
        base: PathBuf,
        prefix: PathBuf,
        root: PathBuf,
        data: PathBuf,
        null: PathBuf,
        steam: PathBuf,
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.base);
        }
    }

    fn fixture(name: &str) -> Fixture {
        let base =
            std::env::temp_dir().join(format!("s2mm-save-path-{name}-{}", uuid::Uuid::new_v4()));
        let prefix = base.join("steamapps/compatdata/1643320");
        let root = base.join("steamapps/common/Game");
        let data = base.join("data");
        let local = prefix.join("pfx/drive_c/users/steamuser/AppData/Local");
        fs::create_dir_all(&local).unwrap();
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&data).unwrap();
        let null = crate::game::null_save_games(&local);
        let steam = crate::game::steam_save_games(&local);
        Fixture {
            base,
            prefix,
            root,
            data,
            null,
            steam,
        }
    }

    fn write(path: &Path, bytes: &[u8]) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, bytes).unwrap();
    }

    fn read(path: &Path) -> Vec<u8> {
        fs::read(path).unwrap_or_else(|error| panic!("read {}: {error}", path.display()))
    }

    fn set_mtime(path: &Path, secs: u64) {
        let file = fs::OpenOptions::new().write(true).open(path).unwrap();
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(secs);
        file.set_times(fs::FileTimes::new().set_modified(time))
            .unwrap();
    }

    fn tree(root: &Path) -> Vec<(String, Vec<u8>)> {
        fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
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
                    .into_owned();
                let meta = fs::symlink_metadata(&path).unwrap();
                if meta.file_type().is_dir() {
                    walk(base, &path, out);
                } else if meta.file_type().is_symlink() {
                    let target = fs::read_link(&path).unwrap();
                    out.push((rel, target.to_string_lossy().as_bytes().to_vec()));
                } else {
                    out.push((rel, fs::read(&path).unwrap()));
                }
            }
        }
        let mut out = Vec::new();
        if root.exists() {
            walk(root, root, &mut out);
        }
        out
    }

    fn backup_files(data: &Path) -> Vec<(String, Vec<u8>)> {
        tree(&data.join("save-backups"))
    }

    #[test]
    fn steam_preparation_creates_canonical_dir_and_merges_null_with_backup() {
        let f = fixture("merge");
        fs::create_dir_all(&f.null).unwrap();
        fs::create_dir_all(&f.steam).unwrap();
        write(&f.steam.join("same.sav"), b"same");
        write(&f.null.join("same.sav"), b"same");
        write(&f.null.join("missing.sav"), b"from-null");
        write(&f.null.join("nested/inner.sav"), b"nested");
        write(&f.steam.join("newer-steam.sav"), b"steam-new");
        write(&f.null.join("newer-steam.sav"), b"null-old");
        write(&f.steam.join("newer-null.sav"), b"steam-old");
        write(&f.null.join("newer-null.sav"), b"null-new");
        set_mtime(&f.steam.join("newer-steam.sav"), 2_000);
        set_mtime(&f.null.join("newer-steam.sav"), 1_000);
        set_mtime(&f.steam.join("newer-null.sav"), 1_000);
        set_mtime(&f.null.join("newer-null.sav"), 2_000);
        let null_before = tree(&f.null);

        prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap();

        assert_eq!(read(&f.steam.join("same.sav")), b"same");
        assert_eq!(read(&f.steam.join("missing.sav")), b"from-null");
        assert_eq!(read(&f.steam.join("nested/inner.sav")), b"nested");
        assert_eq!(read(&f.steam.join("newer-steam.sav")), b"steam-new");
        assert_eq!(read(&f.steam.join("newer-null.sav")), b"null-new");

        let backups = backup_files(&f.data);
        assert!(
            backups.iter().any(|(_, bytes)| bytes == b"from-null"),
            "backup must snapshot original NULL files: {backups:?}"
        );
        assert!(
            backups
                .iter()
                .any(|(name, bytes)| name.ends_with("newer-null.sav") && bytes == b"steam-old"),
            "backup must preserve the overwritten canonical copy: {backups:?}"
        );
        assert!(
            backups
                .iter()
                .any(|(name, bytes)| name.ends_with("newer-steam.sav") && bytes == b"null-old"),
            "backup must preserve the older conflicting copy: {backups:?}"
        );

        assert_eq!(
            tree(&f.null),
            null_before,
            "physical NULL save directory must remain untouched"
        );
        assert!(
            !fs::symlink_metadata(&f.null)
                .unwrap()
                .file_type()
                .is_symlink(),
            "preparation must not create symlinks"
        );
    }

    #[test]
    fn steam_preparation_is_idempotent_and_backups_once() {
        let f = fixture("idempotent");
        write(&f.null.join("a.sav"), b"null-a");
        write(&f.steam.join("b.sav"), b"steam-b");

        prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap();
        let steam_after_first = tree(&f.steam);
        let null_after_first = tree(&f.null);
        let backup_after_first = backup_files(&f.data);
        assert!(!backup_after_first.is_empty());
        assert_eq!(read(&f.steam.join("a.sav")), b"null-a");

        prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap();
        assert_eq!(tree(&f.steam), steam_after_first);
        assert_eq!(tree(&f.null), null_after_first);
        assert_eq!(backup_files(&f.data), backup_after_first);
    }

    #[test]
    fn non_steam_platforms_are_noop() {
        for platform in [
            Platform::Gog,
            Platform::GamePass,
            Platform::Epic,
            Platform::Unknown,
        ] {
            let f = fixture(&format!("noop-{platform:?}"));
            write(&f.null.join("legacy.sav"), b"legacy");
            prepare_launch_saves(platform, &f.prefix, &f.root, &f.data).unwrap();
            assert!(
                !f.steam.exists(),
                "{platform:?} must not create the Steam save directory"
            );
            assert!(
                !f.data.join("save-backups").exists(),
                "{platform:?} must not create save backups"
            );
            assert_eq!(read(&f.null.join("legacy.sav")), b"legacy");
            assert!(!f.null.parent().unwrap().join("STEAM").exists());
        }
    }

    #[test]
    fn steam_preparation_handles_missing_directories() {
        let f = fixture("missing");
        prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap();
        assert!(f.steam.is_dir());
        assert!(!f.null.exists());
        assert!(!f.data.join("save-backups").exists());
    }

    #[test]
    fn steam_preparation_preserves_foreign_symlinks() {
        let f = fixture("symlink");
        let external = f.base.join("external-saves");
        fs::create_dir_all(&external).unwrap();
        write(&external.join("foreign.sav"), b"foreign");
        fs::create_dir_all(f.null.parent().unwrap()).unwrap();
        std::os::unix::fs::symlink(&external, &f.null).unwrap();

        prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap();
        assert!(f.steam.is_dir());
        assert!(fs::symlink_metadata(&f.null)
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(fs::read_link(&f.null).unwrap(), external);
        assert_eq!(read(&external.join("foreign.sav")), b"foreign");
        assert!(!f.steam.join("foreign.sav").exists());
        assert!(!f.data.join("save-backups").exists());

        let g = fixture("symlink-entry");
        let external_file = g.base.join("outside.sav");
        write(&external_file, b"outside");
        write(&g.null.join("real.sav"), b"real");
        std::os::unix::fs::symlink(&external_file, g.null.join("link.sav")).unwrap();
        prepare_launch_saves(Platform::Steam, &g.prefix, &g.root, &g.data).unwrap();
        assert_eq!(read(&g.steam.join("real.sav")), b"real");
        assert!(!g.steam.join("link.sav").exists());
        assert!(fs::symlink_metadata(g.null.join("link.sav"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(read(&external_file), b"outside");
        assert_eq!(
            fs::read_link(g.null.join("link.sav")).unwrap(),
            external_file
        );
    }

    #[test]
    fn steam_preparation_failure_leaves_originals_intact_with_localized_error() {
        let f = fixture("failure");
        write(&f.null.join("a.sav"), b"null-a");
        write(&f.steam.join("a.sav"), b"steam-a");
        // Force backup creation to fail before any merge happens.
        write(&f.data.join("save-backups"), b"not-a-directory");
        let null_before = tree(&f.null);
        let steam_before = tree(&f.steam);
        let error = prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("Could not prepare Steam saves"),
            "expected localized error, got: {text}"
        );
        assert_eq!(tree(&f.null), null_before);
        assert_eq!(tree(&f.steam), steam_before);
    }

    #[test]
    fn steam_preparation_fails_when_canonical_path_is_not_a_directory() {
        let f = fixture("canonical-file");
        write(&f.steam, b"foreign-file");
        write(&f.null.join("a.sav"), b"null-a");
        let null_before = tree(&f.null);
        let error = prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("Could not prepare Steam saves"),
            "expected localized error, got: {text}"
        );
        assert_eq!(tree(&f.null), null_before);
        assert_eq!(read(&f.steam), b"foreign-file");
    }

    #[test]
    fn steam_preparation_mid_merge_failure_preserves_null_backup_and_recoverable_files() {
        let f = fixture("mid-merge-failure");
        write(&f.null.join("a.sav"), b"null-a");
        write(&f.null.join("nested/blocked.sav"), b"null-blocked");
        // Obstruct the canonical parent directory with a regular file so the
        // merge fails after the backup snapshot has been created.
        write(&f.steam.join("nested"), b"canonical-obstruction");
        let null_before = tree(&f.null);

        let error = prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap_err();
        let text = format!("{error:#}");
        assert!(
            text.contains("Could not prepare Steam saves"),
            "expected localized error, got: {text}"
        );
        assert_eq!(tree(&f.null), null_before);
        assert_eq!(
            read(&f.steam.join("nested")),
            b"canonical-obstruction",
            "canonical obstruction must remain untouched"
        );
        let backups = backup_files(&f.data);
        assert!(
            backups
                .iter()
                .any(|(name, bytes)| name.ends_with("a.sav") && bytes == b"null-a"),
            "backup must preserve NULL snapshot: {backups:?}"
        );
        assert!(
            backups.iter().any(|(name, bytes)| {
                name.ends_with("nested/blocked.sav") && bytes == b"null-blocked"
            }),
            "backup must preserve nested NULL file: {backups:?}"
        );
        assert!(
            !backups.iter().any(|(name, _)| name.ends_with(".adopted")),
            "failed adoption must not write the marker: {backups:?}"
        );
        // Files copied before the failure stay valid and recoverable.
        if f.steam.join("a.sav").exists() {
            assert_eq!(read(&f.steam.join("a.sav")), b"null-a");
        }
        let steam_files = tree(&f.steam);
        assert!(
            steam_files
                .iter()
                .all(|(name, _)| !name.contains(".s2mm-tmp-")),
            "temporary files must be cleaned up: {steam_files:?}"
        );
    }

    #[test]
    fn copy_file_handles_read_only_source() {
        use std::os::unix::fs::PermissionsExt;

        let f = fixture("readonly-copy");
        let src = f.base.join("readonly.sav");
        write(&src, b"readonly-content");
        fs::set_permissions(&src, fs::Permissions::from_mode(0o444)).unwrap();
        let dst = f.steam.join("readonly.sav");
        fs::create_dir_all(&f.steam).unwrap();
        copy_file(&src, &dst).unwrap();
        assert_eq!(read(&dst), b"readonly-content");
        let mode = fs::metadata(&dst).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o444, "destination must preserve source permissions");
    }

    #[test]
    fn steam_preparation_cleans_stale_owned_temps_only() {
        let f = fixture("stale-temp");
        let stale_file = format!(".s2mm-tmp-{}", uuid::Uuid::new_v4());
        let stale_dir = format!(".s2mm-tmp-{}", uuid::Uuid::new_v4());
        let stale_link = format!(".s2mm-tmp-{}", uuid::Uuid::new_v4());
        let stale_backup = format!(".s2mm-tmp-{}", uuid::Uuid::new_v4());
        write(&f.steam.join("keep.sav"), b"keep");
        write(&f.steam.join("game.s2mm-tmp-legit.sav"), b"middle-token");
        write(&f.steam.join(".s2mm-tmp-not-a-uuid"), b"non-uuid");
        write(&f.steam.join(&stale_file), b"stale-file");
        write(&f.steam.join(&stale_dir).join("inner"), b"stale-dir");
        let outside = f.base.join("outside.txt");
        write(&outside, b"outside");
        std::os::unix::fs::symlink(&outside, f.steam.join(&stale_link)).unwrap();
        let backup = backup_dir(&f.data, &f.null);
        write(&backup.join(&stale_backup), b"stale-backup");
        write(&f.null.join("a.sav"), b"null-a");

        prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap();

        assert_eq!(read(&f.steam.join("keep.sav")), b"keep");
        assert_eq!(read(&f.steam.join("game.s2mm-tmp-legit.sav")), b"middle-token");
        assert_eq!(read(&f.steam.join(".s2mm-tmp-not-a-uuid")), b"non-uuid");
        assert_eq!(read(&f.steam.join("a.sav")), b"null-a");
        assert!(!f.steam.join(&stale_file).exists());
        assert!(!f.steam.join(&stale_dir).exists());
        assert!(fs::symlink_metadata(f.steam.join(&stale_link))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(read(&outside), b"outside");
        assert!(!backup.join(&stale_backup).exists());

        let g = fixture("stale-temp-no-null");
        let g_stale = format!(".s2mm-tmp-{}", uuid::Uuid::new_v4());
        write(&g.steam.join(&g_stale), b"stale");
        prepare_launch_saves(Platform::Steam, &g.prefix, &g.root, &g.data).unwrap();
        assert!(!g.steam.join(&g_stale).exists());
    }

    #[test]
    fn steam_preparation_rejects_top_level_steam_symlinks_without_writes() {
        // STEAM directory itself is a symlink to a real directory.
        let f = fixture("steam-parent-symlink");
        let external = f.base.join("external-steam");
        fs::create_dir_all(&external).unwrap();
        write(&external.join("sentinel.sav"), b"sentinel");
        write(&f.null.join("a.sav"), b"null-a");
        let saved = f.steam.parent().unwrap().parent().unwrap().to_path_buf();
        std::os::unix::fs::symlink(&external, saved.join("STEAM")).unwrap();
        let null_before = tree(&f.null);
        let error = prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap_err();
        assert!(format!("{error:#}").contains("Could not prepare Steam saves"));
        assert!(fs::symlink_metadata(saved.join("STEAM"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(read(&external.join("sentinel.sav")), b"sentinel");
        assert!(!external.join("SaveGames").exists());
        assert_eq!(tree(&f.null), null_before);
        assert!(!f.data.join("save-backups").exists());

        // STEAM/SaveGames is a symlink to a real directory.
        let g = fixture("steam-savegames-symlink");
        let external = g.base.join("external-savegames");
        fs::create_dir_all(&external).unwrap();
        write(&external.join("sentinel.sav"), b"sentinel");
        write(&g.null.join("a.sav"), b"null-a");
        let saved = g.steam.parent().unwrap().parent().unwrap().to_path_buf();
        fs::create_dir_all(saved.join("STEAM")).unwrap();
        std::os::unix::fs::symlink(&external, saved.join("STEAM/SaveGames")).unwrap();
        let null_before = tree(&g.null);
        let error = prepare_launch_saves(Platform::Steam, &g.prefix, &g.root, &g.data).unwrap_err();
        assert!(format!("{error:#}").contains("Could not prepare Steam saves"));
        assert!(fs::symlink_metadata(saved.join("STEAM/SaveGames"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(read(&external.join("sentinel.sav")), b"sentinel");
        assert!(!external.join("a.sav").exists());
        assert_eq!(tree(&g.null), null_before);
        assert!(!g.data.join("save-backups").exists());
    }

    #[test]
    fn steam_preparation_refuses_symlinked_nested_directory_without_writes() {
        let f = fixture("nested-symlink");
        let external = f.base.join("external-nested");
        fs::create_dir_all(&external).unwrap();
        write(&external.join("sentinel.sav"), b"sentinel");
        fs::create_dir_all(&f.steam).unwrap();
        std::os::unix::fs::symlink(&external, f.steam.join("nested")).unwrap();
        write(&f.null.join("a.sav"), b"null-a");
        write(&f.null.join("nested/evil.sav"), b"evil");
        let null_before = tree(&f.null);

        let error = prepare_launch_saves(Platform::Steam, &f.prefix, &f.root, &f.data).unwrap_err();
        assert!(format!("{error:#}").contains("Could not prepare Steam saves"));
        assert!(!external.join("evil.sav").exists());
        assert_eq!(read(&external.join("sentinel.sav")), b"sentinel");
        assert!(fs::symlink_metadata(f.steam.join("nested"))
            .unwrap()
            .file_type()
            .is_symlink());
        assert_eq!(tree(&f.null), null_before);
        let backups = backup_files(&f.data);
        assert!(backups.iter().any(|(name, bytes)| {
            name.ends_with("nested/evil.sav") && bytes == b"evil"
        }));
        assert!(!backups.iter().any(|(name, _)| name.ends_with(".adopted")));
    }
}
