//! MO2-style virtual filesystem for overlay runs.
//!
//! A tiny `LD_PRELOAD` shim (built from `vfs.c` by `build.rs`) intercepts the
//! libc file calls of the Wine process. Paths below the game root are resolved
//! as Overwrite > merged mod layer > real game folder; writes are copied up into
//! Overwrite and deletions become whiteouts. Nothing is mounted or copied into
//! the game folder, so GOG keeps seeing the real volume and DLC stays owned.

use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Compiled shim, embedded into the S2MM binary at build time.
const SHIM: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/s2mm-vfs.so"));

pub fn shim_bytes() -> &'static [u8] {
    SHIM
}

pub fn shim_path(data: &Path) -> PathBuf {
    data.join("vfs").join("s2mm-vfs.so")
}

/// Writes the shim next to the S2MM data and returns its absolute path.
pub fn ensure_shim(data: &Path) -> Result<PathBuf> {
    let path = shim_path(data);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let outdated = fs::read(&path).map(|current| current != SHIM).unwrap_or(true);
    if outdated {
        fs::write(&path, SHIM).with_context(|| format!("write VFS shim {}", path.display()))?;
    }
    Ok(path)
}

/// Prefixes Wine may use for the game directory.
///
/// Wine addresses `C:` through `<prefix>/dosdevices/c:` and, when Proton sets
/// `WINEPREFIX` to `<prefix>/pfx/`, through `<prefix>/pfx/dosdevices/c:`.
/// Both are aliases of the same real game root; the shim maps them to the same
/// relative paths and never resolves the symlink itself.
pub fn aliases(prefix: &Path, game: &Path) -> Vec<String> {
    let Ok(relative) = game.strip_prefix(prefix.join("drive_c")) else {
        return Vec::new();
    };
    let relative = relative.to_string_lossy().replace('\\', "/");
    let mut result = Vec::new();
    for base in [
        prefix.join("dosdevices").join("c:"),
        prefix.join("pfx").join("dosdevices").join("c:"),
    ] {
        let alias = format!("{}/{}", base.to_string_lossy(), relative);
        if !result.iter().any(|existing| existing == &alias) {
            result.push(alias);
        }
    }
    result
}

/// Windows path Proton's `run` should start.
pub fn windows_exe(prefix: &Path, exe: &Path) -> String {
    if let Ok(relative) = exe.strip_prefix(prefix.join("drive_c")) {
        format!("C:\\{}", relative.to_string_lossy().replace('/', "\\"))
    } else {
        format!("Z:\\{}", exe.to_string_lossy().trim_start_matches('/').replace('/', "\\"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
            ]
        );
    }

    #[test]
    fn game_outside_drive_c_has_no_c_alias_but_uses_z() {
        let prefix = Path::new("/mnt/games/Stalker 2");
        let game = Path::new("/mnt/data/STALKER2");
        assert!(aliases(prefix, game).is_empty());
        assert_eq!(
            windows_exe(prefix, Path::new("/mnt/data/STALKER2/Stalker2.exe")),
            "Z:\\mnt\\data\\STALKER2\\Stalker2.exe"
        );
    }
}
