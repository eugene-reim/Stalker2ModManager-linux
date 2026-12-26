//! A per-process overlay over the game folder.
//!
//! Enabled mods become one hardlink farm (the layer), Overwrite is the writable
//! upper layer and the real game folder is the bottom layer. The `LD_PRELOAD`
//! shim in [`vfs`] resolves every path below the game root as
//! Overwrite > layer > real game folder, so the running game sees the merged
//! files while the real folder stays untouched. Existing mod files are written
//! in place, base-game files copy up into Overwrite, new paths go to Overwrite,
//! and deletes become whiteouts.
//!
//! The layer builder is pure file-system work and testable without a running
//! game. The mount path in [`ns`] is only used when a spec carries mounts;
//! `overlay run` passes no mounts and no environment.

use crate::plan::{Plan, OVERWRITE_MOD_ID};
use crate::util::slugify;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

pub mod launch;
pub mod ns;
pub mod session;
pub mod vfs;

/// One mod's contribution to the overlay, in ascending load order.
#[derive(Debug, Clone)]
pub struct LayerSpec {
    pub mod_id: String,
    pub files: Vec<LayerFile>,
    pub dirs: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct LayerFile {
    pub src: PathBuf,
    pub target: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LayerInfo {
    pub mod_id: String,
    pub dir: PathBuf,
    pub files: usize,
}

/// Everything the namespace helper needs. Serialized into the child process.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExecSpec {
    /// Game root, also the overlay mount point inside the namespace.
    pub game: String,
    /// Overwrite directory; the writable upper layer.
    pub upper: String,
    pub work: String,
    /// Layer directories in ascending load order (lowest priority first).
    pub layers: Vec<String>,
    pub cwd: String,
    pub argv: Vec<String>,
    /// Variables set in the child before `exec` (direct launches).
    #[serde(default)]
    pub env: Vec<(String, String)>,
    /// Game-relative roots to overlay (`Stalker2`, `Engine`, ...). Empty means
    /// the whole game root.
    #[serde(default)]
    pub mounts: Vec<String>,
}

pub fn layers_root(data: &Path) -> PathBuf {
    data.join("overlay").join("layers")
}

pub fn work_root(data: &Path) -> PathBuf {
    data.join("overlay").join("work")
}

/// Groups the resolved plan by mod, following the profile's load order.
pub fn specs_from_plan(plan: &Plan, db: &crate::model::Db) -> Vec<LayerSpec> {
    let mut files: HashMap<&str, Vec<LayerFile>> = HashMap::new();
    for file in &plan.files {
        if file.mod_id == OVERWRITE_MOD_ID {
            continue;
        }
        files.entry(file.mod_id.as_str()).or_default().push(LayerFile {
            src: file.src.clone(),
            target: file.target.clone(),
        });
    }
    let mut specs = Vec::new();
    for pm in &db.profile().mods {
        if !pm.enabled {
            continue;
        }
        let mod_files = files.remove(pm.id.as_str()).unwrap_or_default();
        let dirs: Vec<String> = plan.dirs.iter().filter(|d| d.mod_id == pm.id).map(|d| d.target.clone()).collect();
        if mod_files.is_empty() && dirs.is_empty() {
            continue;
        }
        specs.push(LayerSpec {
            mod_id: pm.id.clone(),
            files: mod_files,
            dirs,
        });
    }
    specs
}

/// Rejects absolute paths, `..`, drive prefixes and empty results.
pub fn sanitize_target(target: &str) -> Option<String> {
    let normalized = target.replace('\\', "/");
    let mut parts = Vec::new();
    for part in normalized.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || part.contains(':') {
            return None;
        }
        parts.push(part);
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Top-level game-relative directories touched by the plan. Mounting only
/// these keeps the game root (`DLC1`, `goggame-*.info`) on the real volume.
pub fn mount_roots(plan: &Plan) -> Vec<String> {
    let mut roots = std::collections::BTreeSet::new();
    let mut whole_root = false;
    for target in plan
        .files
        .iter()
        .map(|file| file.target.as_str())
        .chain(plan.dirs.iter().map(|dir| dir.target.as_str()))
    {
        let target = target.replace('\\', "/");
        let mut parts = target.split('/').filter(|part| !part.is_empty());
        match (parts.next(), parts.next()) {
            (Some(root), Some(_)) => {
                roots.insert(root.to_string());
            }
            (Some(_), None) => whole_root = true,
            _ => {}
        }
    }
    if whole_root {
        return vec![String::new()];
    }
    roots.into_iter().collect()
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DeployedFile {
    /// Game-relative path written into the game folder.
    pub target: String,
    /// Backup of the file that was replaced, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
}

/// Splits the plan into directories that can be overlaid and files that live
/// directly in (or above) the executable's directory. Those must be deployed
/// physically: overlaying the exe directory makes GOG report missing DLC.
pub fn plan_layout(plan: &Plan, exe_dir: Option<&str>) -> (Vec<String>, Vec<LayerFile>) {
    let exe: Vec<&str> = exe_dir.map(|dir| dir.split('/').filter(|part| !part.is_empty()).collect()).unwrap_or_default();
    let mut roots = std::collections::BTreeSet::new();
    let mut deploy = Vec::new();
    for file in &plan.files {
        let target = file.target.replace('\\', "/");
        let parts: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
        if parts.is_empty() {
            continue;
        }
        let parent = &parts[..parts.len().saturating_sub(1)];
        if parent.is_empty() || exe.starts_with(parent) {
            deploy.push(LayerFile {
                src: file.src.clone(),
                target,
            });
            continue;
        }
        roots.insert(parent.join("/"));
    }
    for dir in &plan.dirs {
        let target = dir.target.replace('\\', "/");
        let parts: Vec<&str> = target.split('/').filter(|part| !part.is_empty()).collect();
        if parts.is_empty() || exe.starts_with(&parts) {
            continue;
        }
        roots.insert(parts.join("/"));
    }
    // Drop nested roots: the parent mount already covers them.
    let mut minimal: Vec<String> = Vec::new();
    for root in roots {
        if minimal.iter().any(|parent| root == *parent || root.starts_with(&format!("{parent}/"))) {
            continue;
        }
        minimal.retain(|child| !child.starts_with(&format!("{root}/")));
        minimal.push(root);
    }
    minimal.sort();
    (minimal, deploy)
}

/// Copies files that cannot be overlaid into the game folder, keeping backups.
pub fn deploy_files(game: &Path, files: &[LayerFile], backup_root: &Path) -> Result<Vec<DeployedFile>> {
    let mut deployed = Vec::new();
    for file in files {
        let target = crate::util::join_rel(game, &file.target);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let backup = if target.is_file() {
            let path = crate::util::join_rel(backup_root, &file.target);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent)?;
            }
            fs::copy(&target, &path).with_context(|| format!("backup {}", target.display()))?;
            Some(path.to_string_lossy().into_owned())
        } else {
            None
        };
        // Always copy: a hardlink would let the game write into the mod library.
        fs::copy(&file.src, &target).with_context(|| format!("deploy {}", target.display()))?;
        deployed.push(DeployedFile {
            target: file.target.clone(),
            backup,
        });
    }
    Ok(deployed)
}

/// Removes deployed files and restores their backups.
pub fn restore_deployed(game: &Path, deployed: &[DeployedFile]) {
    for file in deployed {
        let target = crate::util::join_rel(game, &file.target);
        let _ = fs::remove_file(&target);
        if let Some(backup) = &file.backup {
            let backup = Path::new(backup);
            if backup.is_file() {
                if let Some(parent) = target.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let _ = fs::copy(backup, &target);
                let _ = fs::remove_file(backup);
            }
        }
    }
}

/// Builds the merged lower layer.
///
/// The resolved plan already contains only winning files, so one merged
/// directory is functionally identical to per-mod layers, and the shim takes a
/// single `S2MM_VFS_LAYER` path.
pub fn build_layers(specs: &[LayerSpec], root: &Path) -> Result<Vec<LayerInfo>> {
    if root.exists() {
        fs::remove_dir_all(root).with_context(|| format!("clear overlay layers {}", root.display()))?;
    }
    let dir = root.join("merged");
    fs::create_dir_all(&dir)?;

    // lower-case target -> (winning layer index, exact target)
    let mut winners: HashMap<String, (usize, String)> = HashMap::new();
    for (index, spec) in specs.iter().enumerate() {
        for file in &spec.files {
            if let Some(target) = sanitize_target(&file.target) {
                winners.insert(target.to_lowercase(), (index, target));
            }
        }
    }

    let mut files = 0usize;
    for (index, spec) in specs.iter().enumerate() {
        for file in &spec.files {
            let Some(target) = sanitize_target(&file.target) else { continue };
            if winners.get(&target.to_lowercase()) != Some(&(index, target.clone())) {
                continue;
            }
            let destination = crate::util::join_rel(&dir, &target);
            let Some(parent) = destination.parent() else { continue };
            fs::create_dir_all(parent)?;
            if destination.exists() {
                continue;
            }
            // The shim writes through layer entries to the winning mod source,
            // so a copied layer file would silently break in-place mod writes.
            fs::hard_link(&file.src, &destination).with_context(|| {
                format!(
                    "hard-link {} -> {} (hardlinks are required for in-place mod writes)",
                    file.src.display(),
                    destination.display()
                )
            })?;
            files += 1;
        }
    }
    for spec in specs {
        for target in &spec.dirs {
            if let Some(target) = sanitize_target(target) {
                fs::create_dir_all(crate::util::join_rel(&dir, &target))?;
            }
        }
    }
    Ok(vec![LayerInfo {
        mod_id: "merged".into(),
        dir,
        files,
    }])
}

/// `lowerdir` value: highest-priority mod layer first, real game folder last.
#[allow(dead_code)]
pub fn lowerdir(layers: &[LayerInfo], game: &Path) -> Result<String> {
    let paths: Vec<String> = layers.iter().map(|layer| layer.dir.to_string_lossy().into_owned()).collect();
    lowerdir_from_paths(&paths, game)
}

/// Same as [`lowerdir`] for plain paths (used by the namespace helper).
pub fn lowerdir_from_paths(layers: &[String], game: &Path) -> Result<String> {
    let mut dirs: Vec<String> = layers.iter().rev().cloned().collect();
    dirs.push(game.to_string_lossy().into_owned());
    for dir in &dirs {
        if dir.contains(':') || dir.contains(',') {
            bail!("overlay path contains a reserved character (':' or ','): {dir}");
        }
    }
    Ok(dirs.join(":"))
}

/// Creates a fresh per-run work directory. The VFS run never reads it.
pub fn make_work(data: &Path, tag: &str) -> Result<PathBuf> {
    let root = work_root(data);
    fs::create_dir_all(&root)?;
    let dir = root.join(format!("{}-{}", slugify(tag, 24), uuid::Uuid::new_v4()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Removes stale work directories, keeping the one currently in use.
pub fn reap_work(data: &Path, keep: Option<&Path>) -> usize {
    let root = work_root(data);
    let Ok(entries) = fs::read_dir(&root) else { return 0 };
    let mut removed = 0;
    for entry in entries.flatten() {
        let path = entry.path();
        if keep.is_some_and(|keep| keep == path) {
            continue;
        }
        if entry.file_type().map(|t| t.is_dir()).unwrap_or(false) && remove_work(&path) {
            removed += 1;
        }
    }
    removed
}

/// Overlayfs leaves its own `work` directory with mode 000 behind, so a plain
/// `remove_dir_all` fails with EACCES. Make the tree traversable first.
pub fn remove_work(path: &Path) -> bool {
    fn unlock(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::symlink_metadata(path) else { return };
        if !meta.is_dir() {
            return;
        }
        let _ = fs::set_permissions(path, fs::Permissions::from_mode(0o700));
        if let Ok(entries) = fs::read_dir(path) {
            for entry in entries.flatten() {
                unlock(&entry.path());
            }
        }
    }
    unlock(path);
    fs::remove_dir_all(path).is_ok()
}

/// Renders the plan summary used by the CLI and debugging output.
pub fn describe(layers: &[LayerInfo], game: &Path, upper: &Path) -> String {
    let mut text = String::new();
    for layer in layers {
        text.push_str(&format!("layer {}: {} files -> {}\n", layer.mod_id, layer.files, layer.dir.display()));
    }
    text.push_str(&format!("upper: {}\n", upper.display()));
    text.push_str(&format!("game:  {}\n", game.display()));
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("s2mm-overlay-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn mount_roots_follow_the_plan() {
        use crate::layout::TargetKind;
        let plan = Plan {
            files: vec![
                crate::plan::PlannedFile {
                    mod_id: "m".into(),
                    src: PathBuf::from("/m/a"),
                    logical: "a".into(),
                    target: "Stalker2/Content/Paks/a.pak".into(),
                    kind: TargetKind::Pak,
                    size: 1,
                    mtime: 1,
                },
                crate::plan::PlannedFile {
                    mod_id: "m".into(),
                    src: PathBuf::from("/m/b"),
                    logical: "b".into(),
                    target: "Engine/Config/Base.ini".into(),
                    kind: TargetKind::GameFile,
                    size: 1,
                    mtime: 1,
                },
            ],
            ..Plan::default()
        };
        assert_eq!(mount_roots(&plan), vec!["Engine".to_string(), "Stalker2".to_string()]);
        let root_file = Plan {
            files: vec![crate::plan::PlannedFile {
                mod_id: "m".into(),
                src: PathBuf::from("/m/c"),
                logical: "c".into(),
                target: "EULA.txt".into(),
                kind: TargetKind::GameFile,
                size: 1,
                mtime: 1,
            }],
            ..Plan::default()
        };
        assert_eq!(mount_roots(&root_file), vec![String::new()]);
    }

    #[test]
    fn plan_layout_keeps_the_executable_directory_real() {
        use crate::layout::TargetKind;
        let file = |target: &str| crate::plan::PlannedFile {
            mod_id: "m".into(),
            src: PathBuf::from("/mods/m/files/x"),
            logical: "x".into(),
            target: target.into(),
            kind: TargetKind::Pak,
            size: 1,
            mtime: 1,
        };
        let plan = Plan {
            files: vec![
                file("Stalker2/Content/Paks/~mods/a.pak"),
                file("Stalker2/Content/Paks/b.pak"),
                file("Stalker2/Mods/Name/c.pak"),
                file("Stalker2/Binaries/Win64/ue4ss/Mods/d.pak"),
                file("Stalker2/Binaries/Win64/ue4ss/UE4SS.dll"),
                file("Stalker2/Binaries/Win64/version.dll"),
            ],
            ..Plan::default()
        };
        let (mounts, deploy) = plan_layout(&plan, Some("Stalker2/Binaries/Win64"));
        assert_eq!(
            mounts,
            vec![
                "Stalker2/Binaries/Win64/ue4ss".to_string(),
                "Stalker2/Content/Paks".to_string(),
                "Stalker2/Mods/Name".to_string(),
            ]
        );
        assert_eq!(deploy.len(), 1);
        assert_eq!(deploy[0].target, "Stalker2/Binaries/Win64/version.dll");
    }

    #[test]
    fn deployed_files_are_backed_up_and_restored() {
        let root = temp("deploy");
        let game = root.join("game");
        let layer = root.join("layer");
        let backup = root.join("backup");
        let target = "Stalker2/Binaries/Win64/version.dll";
        write(&game.join(target), "vanilla");
        write(&layer.join(target), "modded");
        let file = LayerFile { src: layer.join(target), target: target.into() };
        let deployed = deploy_files(&game, std::slice::from_ref(&file), &backup).unwrap();
        assert_eq!(fs::read_to_string(game.join(target)).unwrap(), "modded");
        assert!(deployed[0].backup.is_some());
        restore_deployed(&game, &deployed);
        assert_eq!(fs::read_to_string(game.join(target)).unwrap(), "vanilla");
    }

    #[test]
    fn rejects_unsafe_targets() {
        assert_eq!(sanitize_target("Stalker2/Content/a.pak").as_deref(), Some("Stalker2/Content/a.pak"));
        assert_eq!(sanitize_target("Stalker2\\Content\\a.pak").as_deref(), Some("Stalker2/Content/a.pak"));
        assert_eq!(sanitize_target("../escape").as_deref(), None);
        assert_eq!(sanitize_target("/abs").as_deref(), Some("abs"));
        assert_eq!(sanitize_target("C:/game/file").as_deref(), None);
        assert_eq!(sanitize_target("").as_deref(), None);
    }

    #[test]
    fn layers_are_hardlinks_in_load_order() {
        let root = temp("farm");
        let mods = temp("farm-mods");
        let low = mods.join("low.pak");
        let high = mods.join("high.pak");
        write(&low, "low");
        write(&high, "high");

        let layers = build_layers(
            &[
                LayerSpec {
                    mod_id: "low".into(),
                    files: vec![LayerFile { src: low.clone(), target: "Stalker2/Content/Paks/~mods/a.pak".into() }],
                    dirs: vec![],
                },
                LayerSpec {
                    mod_id: "high".into(),
                    files: vec![LayerFile { src: high.clone(), target: "Stalker2/Content/Paks/~mods/b.pak".into() }],
                    dirs: vec!["Stalker2/Mods/Empty".into()],
                },
            ],
            &root,
        )
        .unwrap();

        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].files, 2);
        assert_eq!(layers[0].mod_id, "merged");
        let a = layers[0].dir.join("Stalker2/Content/Paks/~mods/a.pak");
        let b = layers[0].dir.join("Stalker2/Content/Paks/~mods/b.pak");
        assert_eq!(fs::metadata(&a).unwrap().ino(), fs::metadata(&low).unwrap().ino(), "farm must hardlink, not copy");
        assert_eq!(fs::metadata(&b).unwrap().ino(), fs::metadata(&high).unwrap().ino());
        assert!(layers[0].dir.join("Stalker2/Mods/Empty").is_dir());
        assert!(lowerdir(&layers, Path::new("/game")).unwrap().ends_with("/game"));
    }

    #[test]
    fn layer_build_fails_when_hardlinks_are_unavailable() {
        let root = temp("hardlink-fail");
        let mods = temp("hardlink-fail-mods");
        let directory = mods.join("not-a-file");
        fs::create_dir_all(&directory).unwrap();
        let err = build_layers(
            &[LayerSpec {
                mod_id: "m".into(),
                files: vec![LayerFile { src: directory, target: "Stalker2/Content/Paks/a.pak".into() }],
                dirs: vec![],
            }],
            &root,
        )
        .unwrap_err();
        let message = format!("{err:#}");
        assert!(message.contains("hard-link"), "hardlink failure must be explicit: {message}");
        assert!(!root.join("merged/Stalker2/Content/Paks/a.pak").exists());
    }

    #[test]
    fn case_only_conflicts_keep_the_higher_priority_file() {
        let root = temp("case");
        let mods = temp("case-mods");
        let low = mods.join("low.pak");
        let high = mods.join("high.pak");
        write(&low, "low");
        write(&high, "high");

        let layers = build_layers(
            &[
                LayerSpec {
                    mod_id: "low".into(),
                    files: vec![LayerFile { src: low, target: "Stalker2/Content/Paks/~mods/Same.pak".into() }],
                    dirs: vec![],
                },
                LayerSpec {
                    mod_id: "high".into(),
                    files: vec![LayerFile { src: high, target: "Stalker2/Content/Paks/~mods/same.pak".into() }],
                    dirs: vec![],
                },
            ],
            &root,
        )
        .unwrap();

        assert_eq!(layers.len(), 1);
        assert_eq!(layers[0].files, 1, "the shadowed case variant must be dropped");
        assert_eq!(
            fs::read_to_string(layers[0].dir.join("Stalker2/Content/Paks/~mods/same.pak")).unwrap(),
            "high"
        );
        assert!(!layers[0].dir.join("Stalker2/Content/Paks/~mods/Same.pak").exists());
    }

    #[test]
    fn rebuild_replaces_previous_layers() {
        let root = temp("rebuild");
        let mods = temp("rebuild-mods");
        let file = mods.join("a.pak");
        write(&file, "a");
        let spec = LayerSpec {
            mod_id: "m".into(),
            files: vec![LayerFile { src: file, target: "a.pak".into() }],
            dirs: vec![],
        };
        build_layers(std::slice::from_ref(&spec), &root).unwrap();
        build_layers(std::slice::from_ref(&spec), &root).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 1);
    }

    #[test]
    fn work_dirs_are_reaped_but_the_active_one_survives() {
        let data = temp("work");
        let first = make_work(&data, "run").unwrap();
        let second = make_work(&data, "run").unwrap();
        assert_eq!(reap_work(&data, Some(&second)), 1);
        assert!(!first.exists());
        assert!(second.is_dir());
    }
}
