//! Hardlink farm builder for the VFS mod layer.
//!
//! Enabled mods become one merged layer. Files are hardlinked so in-place mod
//! writes through the VFS shim reach the winning mod source, and the real game
//! folder stays untouched.

use crate::plan::{Plan, OVERWRITE_MOD_ID};
use crate::profiles::{ProfileData, ProfileEntry};
use crate::util::slugify;
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

/// One mod's contribution to the layer, in ascending load order.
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

pub fn layers_root(data: &Path) -> PathBuf {
    data.join("vfs").join("layers")
}

pub fn work_root(data: &Path) -> PathBuf {
    data.join("vfs").join("work")
}

/// Groups the resolved plan by mod, following the profile's load order.
pub fn specs_from_plan(plan: &Plan, profile: &ProfileData) -> Vec<LayerSpec> {
    let mut files: HashMap<&str, Vec<LayerFile>> = HashMap::new();
    for file in &plan.files {
        if file.mod_id == OVERWRITE_MOD_ID {
            continue;
        }
        files
            .entry(file.mod_id.as_str())
            .or_default()
            .push(LayerFile {
                src: file.src.clone(),
                target: file.target.clone(),
            });
    }
    let mut specs = Vec::new();
    for entry in &profile.entries {
        let ProfileEntry::Mod { id, enabled } = entry else {
            continue;
        };
        if !enabled {
            continue;
        }
        let mod_files = files.remove(id.as_str()).unwrap_or_default();
        let dirs: Vec<String> = plan
            .dirs
            .iter()
            .filter(|d| &d.mod_id == id)
            .map(|d| d.target.clone())
            .collect();
        if mod_files.is_empty() && dirs.is_empty() {
            continue;
        }
        specs.push(LayerSpec {
            mod_id: id.clone(),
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

/// Builds the merged layer.
///
/// The resolved plan already contains only winning files, so one merged
/// directory is functionally identical to per-mod layers, and the shim takes a
/// single `S2MM_VFS_LAYER` path.
pub fn build_layers(specs: &[LayerSpec], root: &Path) -> Result<Vec<LayerInfo>> {
    if root.exists() {
        fs::remove_dir_all(root).with_context(|| format!("clear VFS layers {}", root.display()))?;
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
            let Some(target) = sanitize_target(&file.target) else {
                continue;
            };
            if winners.get(&target.to_lowercase()) != Some(&(index, target.clone())) {
                continue;
            }
            let destination = crate::util::join_rel(&dir, &target);
            let Some(parent) = destination.parent() else {
                continue;
            };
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

/// Creates a fresh per-run work directory. VFS runs never read it.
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
    let Ok(entries) = fs::read_dir(&root) else {
        return 0;
    };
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

/// Removes a work directory. Makes the tree traversable first so restrictive
/// permissions cannot block cleanup.
pub fn remove_work(path: &Path) -> bool {
    fn unlock(path: &Path) {
        use std::os::unix::fs::PermissionsExt;
        let Ok(meta) = fs::symlink_metadata(path) else {
            return;
        };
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::MetadataExt;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("s2mm-vfs-farm-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn write(path: &Path, content: &str) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }

    #[test]
    fn roots_live_under_the_vfs_data_directory() {
        let data = temp("roots");
        assert_eq!(layers_root(&data), data.join("vfs/layers"));
        assert_eq!(work_root(&data), data.join("vfs/work"));
    }

    #[test]
    fn rejects_unsafe_targets() {
        assert_eq!(
            sanitize_target("Stalker2/Content/a.pak").as_deref(),
            Some("Stalker2/Content/a.pak")
        );
        assert_eq!(
            sanitize_target("Stalker2\\Content\\a.pak").as_deref(),
            Some("Stalker2/Content/a.pak")
        );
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
                    files: vec![LayerFile {
                        src: low.clone(),
                        target: "Stalker2/Content/Paks/~mods/a.pak".into(),
                    }],
                    dirs: vec![],
                },
                LayerSpec {
                    mod_id: "high".into(),
                    files: vec![LayerFile {
                        src: high.clone(),
                        target: "Stalker2/Content/Paks/~mods/b.pak".into(),
                    }],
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
        assert_eq!(
            fs::metadata(&a).unwrap().ino(),
            fs::metadata(&low).unwrap().ino(),
            "farm must hardlink, not copy"
        );
        assert_eq!(
            fs::metadata(&b).unwrap().ino(),
            fs::metadata(&high).unwrap().ino()
        );
        assert!(layers[0].dir.join("Stalker2/Mods/Empty").is_dir());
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
                files: vec![LayerFile {
                    src: directory,
                    target: "Stalker2/Content/Paks/a.pak".into(),
                }],
                dirs: vec![],
            }],
            &root,
        )
        .unwrap_err();
        let message = format!("{err:#}");
        assert!(
            message.contains("hard-link"),
            "hardlink failure must be explicit: {message}"
        );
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
                    files: vec![LayerFile {
                        src: low,
                        target: "Stalker2/Content/Paks/~mods/Same.pak".into(),
                    }],
                    dirs: vec![],
                },
                LayerSpec {
                    mod_id: "high".into(),
                    files: vec![LayerFile {
                        src: high,
                        target: "Stalker2/Content/Paks/~mods/same.pak".into(),
                    }],
                    dirs: vec![],
                },
            ],
            &root,
        )
        .unwrap();

        assert_eq!(layers.len(), 1);
        assert_eq!(
            layers[0].files, 1,
            "the shadowed case variant must be dropped"
        );
        assert_eq!(
            fs::read_to_string(layers[0].dir.join("Stalker2/Content/Paks/~mods/same.pak")).unwrap(),
            "high"
        );
        assert!(!layers[0]
            .dir
            .join("Stalker2/Content/Paks/~mods/Same.pak")
            .exists());
    }

    #[test]
    fn rebuild_replaces_previous_layers() {
        let root = temp("rebuild");
        let mods = temp("rebuild-mods");
        let file = mods.join("a.pak");
        write(&file, "a");
        let spec = LayerSpec {
            mod_id: "m".into(),
            files: vec![LayerFile {
                src: file,
                target: "a.pak".into(),
            }],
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
        assert!(first.starts_with(data.join("vfs/work")));
        assert_eq!(reap_work(&data, Some(&second)), 1);
        assert!(!first.exists());
        assert!(second.is_dir());
    }
}
