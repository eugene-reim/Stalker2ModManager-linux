//! MO2-style virtual filesystem for S2MM runs.
//!
//! A tiny `LD_PRELOAD` shim (built from `shim.c` by `build.rs`) intercepts the
//! libc file calls of the Wine process. Paths below the game root are resolved
//! as Overwrite > merged mod layer > real game folder. Existing mod files are
//! written through to the winning source, base-game files copy up into
//! Overwrite, new paths are created in Overwrite and deletions become whiteouts.
//! Nothing is mounted or copied into the game folder, so GOG keeps seeing the
//! real volume and DLC stays owned.

use anyhow::{anyhow, Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Compiled 64-bit and 32-bit shims, embedded into the S2MM binary at build time.
const SHIM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/s2mm-vfs.so"));
const SHIM32: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/s2mm-vfs32.so"));

pub fn shim_bytes() -> &'static [u8] {
    SHIM
}

pub fn shim32_bytes() -> &'static [u8] {
    SHIM32
}

pub fn shim_path(data: &Path) -> PathBuf {
    data.join("vfs").join("s2mm-vfs.so")
}

pub fn shim32_path(data: &Path) -> PathBuf {
    data.join("vfs").join("s2mm-vfs32.so")
}

/// `LD_PRELOAD` value that lets each Wine process load its ELF class shim.
///
/// The loader prints a harmless "wrong ELF class" warning for the other shim;
/// loader log suppression remains issue #70.
pub fn shim_preload(data: &Path) -> String {
    format!(
        "{}:{}",
        shim_path(data).display(),
        shim32_path(data).display()
    )
}

fn write_if_stale(path: &Path, bytes: &[u8]) -> Result<()> {
    let outdated = fs::read(path)
        .map(|current| current != bytes)
        .unwrap_or(true);
    if outdated {
        fs::write(path, bytes).with_context(|| format!("write VFS shim {}", path.display()))?;
    }
    Ok(())
}

/// Writes both shims next to the S2MM data and returns the 64-bit path.
pub fn ensure_shim(data: &Path) -> Result<PathBuf> {
    let path = shim_path(data);
    let path32 = shim32_path(data);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    write_if_stale(&path, SHIM)?;
    write_if_stale(&path32, SHIM32)?;
    Ok(path)
}

/// Prefixes Wine may use for the game directory.
///
/// Wine can address the game through `C:` when it lives in `drive_c`, and
/// through `Z:` for host paths. Proton may spell either path through `pfx`.
pub fn aliases(prefix: &Path, game: &Path) -> Vec<String> {
    let prefix = crate::game::effective_prefix(prefix);
    let mut bases = vec![prefix.clone()];
    if prefix.file_name().and_then(|name| name.to_str()) != Some("pfx") {
        bases.push(prefix.join("pfx"));
    }
    let mut result = Vec::new();
    for (drive, relative) in [
        ("c:", game.strip_prefix(prefix.join("drive_c"))),
        ("z:", game.strip_prefix("/")),
    ] {
        if let Ok(relative) = relative {
            for base in &bases {
                result.push(base.join("dosdevices").join(drive).join(relative).to_string_lossy().into_owned());
            }
        }
    }
    result
}

/// Windows path Proton's `run` should start.
pub fn windows_exe(prefix: &Path, exe: &Path) -> String {
    let prefix = crate::game::effective_prefix(prefix);
    if let Ok(relative) = exe.strip_prefix(prefix.join("drive_c")) {
        format!("C:\\{}", relative.to_string_lossy().replace('/', "\\"))
    } else {
        format!("Z:\\{}", exe.to_string_lossy().trim_start_matches('/').replace('/', "\\"))
    }
}

/// Resolves symlinks in the existing prefix of a path so redirect entries use
/// the same real path the shim sees for dosdevices/realpath spellings.
fn canonical_for_redirect(path: &Path) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(path) {
        return canonical;
    }
    let mut missing = Vec::new();
    let mut current = path;
    while let Some(parent) = current.parent() {
        if let Some(name) = current.file_name() {
            missing.push(name.to_os_string());
        }
        if let Ok(mut canonical) = std::fs::canonicalize(parent) {
            for component in missing.iter().rev() {
                canonical.push(component);
            }
            return canonical;
        }
        current = parent;
    }
    path.to_path_buf()
}

/// Host save-path redirects for the VFS shim (`from=to` entries).
///
/// Only Steam installs need a redirect so Steam-free Proton launches, which
/// write to `Saved/NULL/SaveGames`, land in the canonical Steam save folder.
/// Paths containing the `=` or `|` separators cannot be represented in the
/// shim env format and are rejected with a localized error instead of silently
/// disabling the shim.
pub fn redirects(
    prefix: &Path,
    game: &Path,
    platform: crate::model::Platform,
) -> Result<Vec<String>> {
    if platform != crate::model::Platform::Steam {
        return Ok(Vec::new());
    }
    let local = canonical_for_redirect(&crate::game::launch_local_appdata(prefix, game));
    let from = crate::game::null_save_games(&local);
    let to = crate::game::steam_save_games(&local);
    for path in [&from, &to] {
        let text = path.to_string_lossy();
        if text.contains('=') || text.contains('|') {
            return Err(anyhow!(crate::tr!(
                "Cannot prepare Steam save redirect because the prefix path contains '=' or '|': {path}",
                "Невозможно подготовить перенаправление сохранений Steam: путь префикса содержит '=' или '|': {path}",
                path = path.display()
            )));
        }
    }
    Ok(vec![format!("{}={}", from.display(), to.display())])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embeds_64_bit_and_32_bit_shims() {
        assert_eq!(shim_bytes().get(4), Some(&2), "64-bit ELF class");
        assert_eq!(shim32_bytes().get(4), Some(&1), "32-bit ELF class");
    }

    #[test]
    fn shim_paths_are_shared_vfs_files_and_preload_joins_both() {
        let data = Path::new("/data");
        assert_eq!(shim_path(data), PathBuf::from("/data/vfs/s2mm-vfs.so"));
        assert_eq!(shim32_path(data), PathBuf::from("/data/vfs/s2mm-vfs32.so"));
        assert_eq!(
            shim_preload(data),
            "/data/vfs/s2mm-vfs.so:/data/vfs/s2mm-vfs32.so"
        );
    }

    #[test]
    fn ensure_shim_writes_both_bitnesses_and_refreshes_stale_files() {
        let base = std::env::temp_dir().join(format!("s2mm-vfs-shims-{}", uuid::Uuid::new_v4()));
        let shim64 = shim_path(&base);
        let shim32 = shim32_path(&base);
        std::fs::create_dir_all(shim64.parent().unwrap()).unwrap();
        std::fs::write(&shim64, b"stale 64").unwrap();
        std::fs::write(&shim32, b"stale 32").unwrap();

        ensure_shim(&base).unwrap();
        assert_eq!(std::fs::read(&shim64).unwrap(), shim_bytes());
        assert_eq!(std::fs::read(&shim32).unwrap(), shim32_bytes());

        std::fs::write(&shim32, b"corrupt").unwrap();
        std::fs::remove_file(&shim64).unwrap();
        ensure_shim(&base).unwrap();
        assert_eq!(std::fs::read(&shim64).unwrap(), shim_bytes());
        assert_eq!(std::fs::read(&shim32).unwrap(), shim32_bytes());
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn alias_covers_both_wine_prefix_spellings() {
        let prefix = Path::new("/mnt/games/Stalker 2");
        let game = Path::new("/mnt/games/Stalker 2/drive_c/GOG Games/STALKER2");
        let aliases = aliases(prefix, game);
        assert_eq!(
            aliases,
            vec![
                "/mnt/games/Stalker 2/dosdevices/c:/GOG Games/STALKER2".to_string(),
                "/mnt/games/Stalker 2/pfx/dosdevices/c:/GOG Games/STALKER2".to_string(),
                "/mnt/games/Stalker 2/dosdevices/z:/mnt/games/Stalker 2/drive_c/GOG Games/STALKER2".to_string(),
                "/mnt/games/Stalker 2/pfx/dosdevices/z:/mnt/games/Stalker 2/drive_c/GOG Games/STALKER2".to_string(),
            ]
        );
    }

    #[test]
    fn compatdata_prefix_aliases_use_effective_wine_root() {
        let base = std::env::temp_dir().join(format!("s2mm-vfs-aliases-{}", uuid::Uuid::new_v4()));
        let compat = base.join("steamapps/compatdata/1643320");
        let game = compat.join("pfx/drive_c/Games/STALKER2");
        std::fs::create_dir_all(&game).unwrap();
        let effective = compat.join("pfx");
        let aliases = aliases(&compat, &game);
        let expected = format!("{}/dosdevices/c:/Games/STALKER2", effective.display());
        assert_eq!(aliases.len(), 2, "aliases: {aliases:?}");
        assert!(aliases.contains(&expected), "missing {expected} in {aliases:?}");
        assert!(
            aliases.iter().all(|alias| alias.starts_with(&format!("{}/dosdevices/", effective.display()))),
            "aliases escaped the effective prefix: {aliases:?}"
        );
        assert!(
            aliases.iter().all(|alias| !alias.contains("/pfx/pfx/")),
            "duplicated pfx spelling: {aliases:?}"
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn steam_redirects_resolve_symlinked_prefix_paths() {
        let base =
            std::env::temp_dir().join(format!("s2mm-vfs-redirects-link-{}", uuid::Uuid::new_v4()));
        let real_prefix = base.join("real/compatdata/1643320");
        let local = real_prefix.join("pfx/drive_c/users/steamuser/AppData/Local");
        std::fs::create_dir_all(&local).unwrap();
        let real_local = std::fs::canonicalize(&local).unwrap();
        let link_prefix = base.join("prefix-link");
        std::os::unix::fs::symlink(&real_prefix, &link_prefix).unwrap();
        let game = base.join("steamapps/common/Game");
        let expected = format!(
            "{}={}",
            crate::game::null_save_games(&real_local).display(),
            crate::game::steam_save_games(&real_local).display()
        );
        assert_eq!(
            redirects(&link_prefix, &game, crate::model::Platform::Steam).unwrap(),
            vec![expected]
        );
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn game_outside_drive_c_has_z_aliases_and_uses_z() {
        let prefix = Path::new("/mnt/games/Stalker 2");
        let game = Path::new("/mnt/data/STALKER2");
        assert_eq!(
            aliases(prefix, game),
            [
                "/mnt/games/Stalker 2/dosdevices/z:/mnt/data/STALKER2",
                "/mnt/games/Stalker 2/pfx/dosdevices/z:/mnt/data/STALKER2",
            ]
        );
        assert_eq!(
            windows_exe(prefix, Path::new("/mnt/data/STALKER2/Stalker2.exe")),
            "Z:\\mnt\\data\\STALKER2\\Stalker2.exe"
        );
    }

    #[test]
    fn steam_redirects_null_save_games_to_steam_using_resolved_prefix() {
        let base =
            std::env::temp_dir().join(format!("s2mm-vfs-redirects-{}", uuid::Uuid::new_v4()));
        let compat = base.join("steamapps/compatdata/1643320");
        let local = compat.join("pfx/drive_c/users/steamuser/AppData/Local");
        let game = base.join("steamapps/common/S.T.A.L.K.E.R. 2 Heart of Chornobyl");
        std::fs::create_dir_all(&local).unwrap();
        let saved = crate::game::saved_dir_at(&local);
        let expected = format!(
            "{}={}",
            crate::game::null_save_games(&local).display(),
            crate::game::steam_save_games(&local).display()
        );
        assert_eq!(
            redirects(&compat, &game, crate::model::Platform::Steam).unwrap(),
            vec![expected]
        );
        assert!(
            !saved.exists(),
            "redirect computation must not create directories"
        );
        for platform in [
            crate::model::Platform::Gog,
            crate::model::Platform::GamePass,
            crate::model::Platform::Epic,
            crate::model::Platform::Unknown,
        ] {
            assert!(
                redirects(&compat, &game, platform).unwrap().is_empty(),
                "non-Steam platform {platform:?} must have no save redirects"
            );
        }
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn steam_redirects_reject_prefix_paths_with_redirect_separators() {
        for (label, token) in [("equals", "="), ("pipe", "|")] {
            let base = std::env::temp_dir().join(format!(
                "s2mm-vfs-redirects-sep-{label}-{}",
                uuid::Uuid::new_v4()
            ));
            let prefix = base.join(format!("prefix{token}bad"));
            let local = prefix.join("drive_c/users/steamuser/AppData/Local");
            std::fs::create_dir_all(&local).unwrap();
            let game = base.join("game");
            std::fs::create_dir_all(&game).unwrap();
            let error = redirects(&prefix, &game, crate::model::Platform::Steam).unwrap_err();
            let text = format!("{error:#}");
            assert!(
                text.contains("Cannot prepare Steam save redirect"),
                "{label}: expected localized redirect error, got: {text}"
            );
            assert!(text.contains(token), "{label}: error should identify path: {text}");
            std::fs::remove_dir_all(&base).unwrap();
        }
    }
}
