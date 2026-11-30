//! Overlay run sessions: what the lower layers were, and which mod owns each
//! target path. Used after the game exits to write mod-owned config changes
//! back into the mod library (MO2 behaviour) while everything else stays in
//! Overwrite.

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
pub struct OverlaySession {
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
    /// Game-relative roots that were overlaid for this run.
    #[serde(default)]
    pub mounts: Vec<String>,
    /// Files copied into the game folder because their directory cannot be
    /// overlaid (the executable lives there).
    #[serde(default)]
    pub deployed: Vec<crate::overlay::DeployedFile>,
    /// True when the run used the LD_PRELOAD VFS: writes are already in
    /// Overwrite and must not be written back into the mod library.
    #[serde(default)]
    pub vfs: bool,
}

#[derive(Default, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FinishReport {
    /// Config files written back into the mod library and removed from upper.
    pub captured: usize,
    /// Files left in Overwrite.
    pub kept: usize,
    /// Files removed from upper after capture.
    pub removed: usize,
}

impl OverlaySession {
    pub fn path(data: &Path) -> PathBuf {
        data.join("overlay").join(SESSION_FILE)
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
        let text = fs::read_to_string(&path).with_context(|| format!("read overlay session {}", path.display()))?;
        Ok(Some(serde_json::from_str(&text).with_context(|| format!("parse overlay session {}", path.display()))?))
    }

    pub fn clear(data: &Path) -> Result<()> {
        let path = Self::path(data);
        if path.exists() {
            fs::remove_file(&path).with_context(|| format!("remove overlay session {}", path.display()))?;
        }
        Ok(())
    }
}

/// Lower-case game-relative paths currently present in the Overwrite layer.
pub fn upper_files(upper: &Path) -> std::collections::BTreeSet<String> {
    let mut files = std::collections::BTreeSet::new();
    if upper.is_dir() {
        for entry in walkdir::WalkDir::new(upper).into_iter().flatten() {
            if entry.file_type().is_file() {
                let rel = crate::util::rel_path(upper, entry.path()).replace('\\', "/");
                if !rel.is_empty() {
                    files.insert(rel.to_lowercase());
                }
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

/// Writes mod-owned config changes back into the mod library, removes them
/// from Overwrite, prunes the directories that became empty and clears the
/// session (including its work directory).
pub fn finish(data: &Path, upper: &Path) -> Result<FinishReport> {
    let Some(session) = OverlaySession::load(data)? else {
        return Ok(FinishReport::default());
    };
    let upper = if session.upper.is_empty() { upper.to_path_buf() } else { PathBuf::from(&session.upper) };
    let mut report = FinishReport::default();
    let mut captured = Vec::new();

    // Files deployed into the executable directory: write config changes back
    // to the owning mod, then restore the original game files. VFS sessions keep
    // every change in Overwrite, so there is nothing to commit or restore.
    let game = Path::new(&session.game);
    if !session.vfs {
        for file in &session.deployed {
            let target = crate::util::join_rel(game, &file.target);
            let ext = crate::util::ext_lower(&file.target);
            if crate::util::CONFIG_EXTS.contains(&ext.as_str()) && target.is_file() {
                if let Some(origin) = session.origins.get(&file.target.to_lowercase()) {
                    match crate::util::copy_atomic(&target, Path::new(&origin.source)) {
                        Ok(()) => report.captured += 1,
                        Err(error) => eprintln!("overlay: could not write {} back to mod {}: {error:#}", file.target, origin.mod_id),
                    }
                }
            }
        }
        crate::overlay::restore_deployed(game, &session.deployed);

        if upper.is_dir() {
            for entry in walkdir::WalkDir::new(&upper).into_iter().flatten() {
                if !entry.file_type().is_file() {
                    continue;
                }
                let rel = crate::util::rel_path(&upper, entry.path()).replace('\\', "/");
                if rel.is_empty() {
                    continue;
                }
                let ext = crate::util::ext_lower(&rel);
                if !crate::util::CONFIG_EXTS.contains(&ext.as_str()) {
                    report.kept += 1;
                    continue;
                }
                if session.upper_before.contains(&rel.to_lowercase()) {
                    // A pre-existing Overwrite file keeps winning over the mod.
                    report.kept += 1;
                    continue;
                }
                let Some(origin) = session.origins.get(&rel.to_lowercase()) else {
                    report.kept += 1;
                    continue;
                };
                let source = Path::new(&origin.source);
                // Never write back into Overwrite or into the game folder itself.
                if source.starts_with(&upper) {
                    report.kept += 1;
                    continue;
                }
                match crate::util::copy_atomic(entry.path(), source) {
                    Ok(()) => {
                        report.captured += 1;
                        captured.push(entry.path().to_path_buf());
                    }
                    Err(error) => {
                        eprintln!("overlay: could not write {} back to mod {}: {error:#}", rel, origin.mod_id);
                        report.kept += 1;
                    }
                }
            }
        }

        for path in &captured {
            if fs::remove_file(path).is_ok() {
                report.removed += 1;
            }
        }
    }
    prune_empty_dirs(&upper);
    if !session.work.is_empty() {
        crate::overlay::remove_work(Path::new(&session.work));
    }
    OverlaySession::clear(data)?;
    Ok(report)
}

/// Removes directories that the overlay created for copied-up files and that
/// are empty again. The Overwrite root itself is kept.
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
        let dir = std::env::temp_dir().join(format!("s2mm-session-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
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
    fn finish_writes_configs_back_and_keeps_the_rest() {
        let root = temp("finish");
        let data = root.join("data");
        let upper = root.join("overwrite");
        let library = root.join("mods/m/files/Stalker2/Config");
        let work = crate::overlay::make_work(&data, "session").unwrap();
        write(&upper.join("Stalker2/Config/engine.ini"), "changed");
        write(&upper.join("UE4SS.log"), "logs stay in the game folder");
        write(&upper.join("New.cfg"), "not owned by a mod");
        write(&library.join("engine.ini"), "original");

        let session = OverlaySession {
            game: root.join("game").to_string_lossy().into_owned(),
            upper: upper.to_string_lossy().into_owned(),
            work: work.to_string_lossy().into_owned(),
            layers: vec![],
            started_at: 1,
            origins: BTreeMap::from([(
                "stalker2/config/engine.ini".to_string(),
                Origin {
                    mod_id: "m".into(),
                    source: library.join("engine.ini").to_string_lossy().into_owned(),
                },
            )]),
            upper_before: std::collections::BTreeSet::new(),
            mounts: vec![],
            deployed: vec![],
            vfs: false,
        };
        session.save(&data).unwrap();

        let report = finish(&data, &upper).unwrap();
        assert_eq!(report.captured, 1);
        assert_eq!(report.removed, 1);
        assert_eq!(report.kept, 2);
        assert_eq!(fs::read_to_string(library.join("engine.ini")).unwrap(), "changed");
        assert!(!upper.join("Stalker2/Config/engine.ini").exists());
        assert!(upper.join("UE4SS.log").exists());
        assert!(upper.join("New.cfg").exists());
        assert!(!upper.join("Stalker2/Config").exists(), "empty copied-up folders are pruned");
        assert!(!work.exists());
        assert!(OverlaySession::load(&data).unwrap().is_none());
    }

    #[test]
    fn vfs_session_keeps_changes_in_overwrite() {
        let root = temp("vfs-finish");
        let data = root.join("data");
        let upper = root.join("overwrite");
        let source = root.join("mods/m/files/Stalker2/Config/engine.ini");
        write(&upper.join("Stalker2/Config/engine.ini"), "runtime");
        write(&source, "original");

        let session = OverlaySession {
            game: root.join("game").to_string_lossy().into_owned(),
            upper: upper.to_string_lossy().into_owned(),
            work: String::new(),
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
            mounts: vec![],
            deployed: vec![],
            vfs: true,
        };
        session.save(&data).unwrap();

        let report = finish(&data, &upper).unwrap();
        assert_eq!(report.captured, 0);
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");
        assert_eq!(
            fs::read_to_string(upper.join("Stalker2/Config/engine.ini")).unwrap(),
            "runtime"
        );
        assert!(OverlaySession::load(&data).unwrap().is_none());
    }

    #[test]
    fn preexisting_overwrite_file_is_not_committed_to_the_mod() {
        let root = temp("override");
        let data = root.join("data");
        let upper = root.join("overwrite");
        let source = root.join("mods/m/files/Stalker2/Config/engine.ini");
        write(&upper.join("Stalker2/Config/engine.ini"), "user override");
        write(&source, "original");

        let session = OverlaySession {
            game: root.join("game").to_string_lossy().into_owned(),
            upper: upper.to_string_lossy().into_owned(),
            work: String::new(),
            layers: vec![],
            started_at: 1,
            origins: BTreeMap::from([(
                "stalker2/config/engine.ini".to_string(),
                Origin {
                    mod_id: "m".into(),
                    source: source.to_string_lossy().into_owned(),
                },
            )]),
            upper_before: crate::overlay::session::upper_files(&upper),
            mounts: vec![],
            deployed: vec![],
            vfs: false,
        };
        session.save(&data).unwrap();

        let report = finish(&data, &upper).unwrap();
        assert_eq!(report.captured, 0);
        assert_eq!(report.kept, 1);
        assert_eq!(fs::read_to_string(&source).unwrap(), "original");
        assert_eq!(fs::read_to_string(upper.join("Stalker2/Config/engine.ini")).unwrap(), "user override");
    }

    #[test]
    fn finish_without_a_session_is_a_noop() {
        let data = temp("noop");
        assert_eq!(finish(&data, &data.join("overwrite")).unwrap(), FinishReport::default());
    }
}
