//! VFS run sessions: what the lower layers were, and which mod owns each
//! target path. Used after the game exits to clean up per-run state while
//! writes stay in Overwrite.

use crate::plan::{Plan, OVERWRITE_MOD_ID};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const SESSION_FILE: &str = "session.json";

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Origin {
    pub mod_id: String,
    /// Absolute path of the library file the deployed target came from.
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
pub struct VfsSession {
    pub game: String,
    pub upper: String,
    pub work: String,
    pub layers: Vec<String>,
    pub started_at: u64,
    /// Lower-case game-relative target -> owning mod file.
    pub origins: BTreeMap<String, Origin>,
    /// Targets that already existed in Overwrite before the run. Those are
    /// user overrides and must stay in Overwrite instead of being committed
    /// into a mod.
    #[serde(default)]
    pub upper_before: std::collections::BTreeSet<String>,
}

impl VfsSession {
    pub fn path(data: &Path) -> PathBuf {
        data.join("vfs").join(SESSION_FILE)
    }

    pub fn save(&self, data: &Path) -> Result<()> {
        let path = Self::path(data);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        crate::util::write_json(&path, self)
    }

    pub fn load(data: &Path) -> Result<Option<Self>> {
        let path = Self::path(data);
        if !path.is_file() {
            return Ok(None);
        }
        let text = fs::read_to_string(&path)
            .with_context(|| format!("read VFS session {}", path.display()))?;
        Ok(Some(serde_json::from_str(&text).with_context(|| {
            format!("parse VFS session {}", path.display())
        })?))
    }

    pub fn clear(data: &Path) -> Result<()> {
        let path = Self::path(data);
        if path.exists() {
            fs::remove_file(&path)
                .with_context(|| format!("remove VFS session {}", path.display()))?;
        }
        Ok(())
    }
}

/// Lower-case game-relative paths currently present in the Overwrite layer.
pub fn upper_files(upper: &Path) -> std::collections::BTreeSet<String> {
    let mut files = std::collections::BTreeSet::new();
    if upper.is_dir() {
        for entry in walkdir::WalkDir::new(upper).into_iter().flatten() {
            if !entry.file_type().is_file() {
                continue;
            }
            let rel = crate::util::rel_path(upper, entry.path()).replace('\\', "/");
            if rel.is_empty()
                || rel
                    .split('/')
                    .any(|part| part.to_ascii_lowercase().starts_with(".s2mm-"))
            {
                continue;
            }
            if let Ok(virtual_rel) = crate::roots::overwrite_virtual(&rel) {
                files.insert(virtual_rel.to_lowercase());
            }
        }
    }
    files
}

/// Builds target -> origin from the resolved plan, skipping Overwrite.
pub fn origins_from_plan(plan: &Plan) -> BTreeMap<String, Origin> {
    let mut origins = BTreeMap::new();
    for file in &plan.files {
        if file.mod_id == OVERWRITE_MOD_ID {
            continue;
        }
        origins.insert(
            file.target.to_lowercase(),
            Origin {
                mod_id: file.mod_id.clone(),
                source: file.src.to_string_lossy().into_owned(),
            },
        );
    }
    origins
}

/// Finishes a VFS session: writes stay in Overwrite, empty copied-up folders
/// are pruned, the per-run work directory is removed and the session file is
/// cleared.
pub fn finish(data: &Path, upper: &Path) -> Result<()> {
    let Some(session) = VfsSession::load(data)? else {
        return Ok(());
    };
    let upper = if session.upper.is_empty() {
        upper.to_path_buf()
    } else {
        PathBuf::from(&session.upper)
    };
    prune_empty_dirs(&upper);
    if !session.work.is_empty() {
        crate::staging::farm::remove_work(Path::new(&session.work));
    }
    VfsSession::clear(data)?;
    Ok(())
}

/// Removes directories that the VFS created for copied-up files and that are
/// empty again. The Overwrite root itself is kept.
fn prune_empty_dirs(root: &Path) {
    let mut dirs: Vec<PathBuf> = walkdir::WalkDir::new(root)
        .contents_first(true)
        .into_iter()
        .flatten()
        .filter(|entry| entry.file_type().is_dir() && entry.path() != root)
        .map(|entry| entry.path().to_path_buf())
        .collect();
    dirs.sort_by_key(|dir| std::cmp::Reverse(dir.components().count()));
    for dir in dirs {
        let _ = fs::remove_dir(&dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::TargetKind;
    use crate::plan::PlannedFile;

    fn temp(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("s2mm-vfs-session-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn session_path_lives_under_the_vfs_data_directory() {
        let data = temp("path");
        assert_eq!(VfsSession::path(&data), data.join("vfs/session.json"));
    }

    #[test]
    fn origins_skip_the_overwrite_layer() {
        let plan = Plan {
            files: vec![
                PlannedFile {
                    mod_id: "m".into(),
                    src: PathBuf::from("/mods/m/files/Stalker2/Config/engine.ini"),
                    logical: "Stalker2/Config/engine.ini".into(),
                    target: "Stalker2/Config/engine.ini".into(),
                    kind: TargetKind::GameFile,
                    size: 1,
                    mtime: 1,
                },
                PlannedFile {
                    mod_id: OVERWRITE_MOD_ID.into(),
                    src: PathBuf::from("/data/overwrite/New.cfg"),
                    logical: "New.cfg".into(),
                    target: "New.cfg".into(),
                    kind: TargetKind::GameFile,
                    size: 1,
                    mtime: 1,
                },
            ],
            ..Plan::default()
        };
        let origins = origins_from_plan(&plan);
        assert_eq!(origins.len(), 1);
        let origin = origins.get("stalker2/config/engine.ini").unwrap();
        assert_eq!(origin.mod_id, "m");
    }

    #[test]
    fn vfs_session_keeps_changes_in_overwrite_and_cleans_up() {
        let root = temp("vfs-finish");
        let data = root.join("data");
        let upper = root.join("overwrite");
        let source = root.join("mods/m/files/Stalker2/Config/engine.ini");
        let work = crate::staging::farm::make_work(&data, "session").unwrap();
        write(
            &upper.join("GameRoot/Stalker2/Config/engine.ini"),
            "runtime",
        );
        write(&source, "original");

        let session = VfsSession {
            game: root.join("game").to_string_lossy().into_owned(),
            upper: upper.to_string_lossy().into_owned(),
            work: work.to_string_lossy().into_owned(),
            layers: vec![],
            started_at: 1,
            origins: BTreeMap::from([(
                "stalker2/config/engine.ini".to_string(),
                Origin {
                    mod_id: "m".into(),
                    source: source.to_string_lossy().into_owned(),
                },
            )]),
            upper_before: Default::default(),
        };
        session.save(&data).unwrap();
        assert!(VfsSession::path(&data).is_file());

        finish(&data, &upper).unwrap();
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");
        assert_eq!(
            fs::read_to_string(upper.join("GameRoot/Stalker2/Config/engine.ini")).unwrap(),
            "runtime"
        );
        assert!(!work.exists());
        assert!(VfsSession::load(&data).unwrap().is_none());
    }

    #[test]
    fn upper_files_returns_virtual_keys_and_skips_internal_metadata() {
        let upper = temp("upper-files");
        write(&upper.join("~mods/Foo.pak"), "pak");
        write(&upper.join("Win64/ue4ss/Mods/X/Scripts/main.lua"), "lua");
        write(&upper.join("GameRoot/Stalker2/Config/engine.ini"), "cfg");
        write(&upper.join(".s2mm-layout"), "v2\n");
        write(&upper.join(".s2mm-whiteout/Stalker2/Config/engine.ini"), "");
        write(&upper.join("UnknownRoot/stray.txt"), "stray");
        assert_eq!(
            upper_files(&upper),
            [
                "stalker2/binaries/win64/ue4ss/mods/x/scripts/main.lua".to_string(),
                "stalker2/config/engine.ini".to_string(),
                "stalker2/content/paks/~mods/foo.pak".to_string(),
            ]
            .into_iter()
            .collect()
        );
    }

    #[test]
    fn finish_prunes_empty_dirs_and_preserves_layout_marker() {
        let root = temp("finish-prune");
        let data = root.join("data");
        let upper = root.join("overwrite");
        let work = crate::staging::farm::make_work(&data, "prune").unwrap();
        write(&upper.join(".s2mm-layout"), "v2\n");
        fs::create_dir_all(upper.join("Win64/ue4ss/Mods/Empty")).unwrap();
        let session = VfsSession {
            game: root.join("game").to_string_lossy().into_owned(),
            upper: upper.to_string_lossy().into_owned(),
            work: work.to_string_lossy().into_owned(),
            layers: vec![],
            started_at: 1,
            origins: Default::default(),
            upper_before: Default::default(),
        };
        session.save(&data).unwrap();
        finish(&data, &upper).unwrap();
        assert!(upper.join(".s2mm-layout").is_file());
        assert!(!upper.join("Win64/ue4ss/Mods/Empty").exists());
        assert!(!work.exists());
    }

    #[test]
    fn finish_without_a_session_is_a_noop() {
        let data = temp("noop");
        finish(&data, &data.join("overwrite")).unwrap();
    }
}
