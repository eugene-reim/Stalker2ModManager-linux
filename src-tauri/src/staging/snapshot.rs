//! Game-tree snapshots and baseline/current diff classification.

use super::manifest::Manifest;
use crate::tr;
use crate::util::{file_meta, now, rel_path};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// One file in a directory-tree snapshot.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotEntry {
    /// Path relative to the snapshot root, with forward slashes.
    pub path: String,
    pub size: u64,
    pub mtime: u64,
}

/// Cheap stat-only snapshot of a directory tree.
#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct Snapshot {
    pub root: String,
    pub taken_at: u64,
    pub files: Vec<SnapshotEntry>,
}

/// Which subtrees and file names a snapshot must not enter.
#[derive(Clone, Debug, Default)]
pub struct SnapshotOptions {
    /// Absolute directories ignored together with all children (data, staging,
    /// overwrite). Useful when those live inside the game root.
    pub ignored_dirs: Vec<PathBuf>,
    /// Root-relative directory prefixes ignored case-insensitively (`overwrite`, `mods`, …).
    pub ignored_prefixes: Vec<String>,
    /// File suffixes ignored case-insensitively (`.log`, `.dmp`, …).
    pub ignored_suffixes: Vec<String>,
}

impl SnapshotOptions {
    pub fn new() -> Self {
        Self::default()
    }

    /// Ignores the S2MM data directory, the staging library, the Overwrite layer
    /// and runtime output that must never be captured as a mod.
    ///
    /// The defaults are deliberately conservative: saves, logs, crash dumps and
    /// temporary/cache files stay in the game folder. Mod locations (`~mods`,
    /// `Stalker2/Mods`, `Binaries/Win64`) are not ignored, so unmanaged paks and
    /// DLLs still reach Overwrite.
    pub fn for_s2mm(data: &Path, staging: &Path, overwrite: &Path) -> Self {
        SnapshotOptions {
            ignored_dirs: vec![data.to_path_buf(), staging.to_path_buf(), overwrite.to_path_buf()],
            ignored_prefixes: [
                "Stalker2/Saved",
                "Stalker2/Logs",
                "Stalker2/Crashes",
                "Stalker2/Binaries/Win64/ue4ss/Logs",
            ]
            .into_iter()
            .map(normalize_prefix)
            .collect(),
            ignored_suffixes: [".log", ".dmp", ".tmp", ".cache"].into_iter().map(normalize_suffix).collect(),
        }
    }

    pub fn ignore_dir(mut self, dir: impl Into<PathBuf>) -> Self {
        self.ignored_dirs.push(dir.into());
        self
    }

    pub fn ignore_relative(mut self, prefix: impl AsRef<str>) -> Self {
        let prefix = normalize_prefix(prefix.as_ref());
        if !prefix.is_empty() && !self.ignored_prefixes.contains(&prefix) {
            self.ignored_prefixes.push(prefix);
        }
        self
    }

    pub fn ignore_suffix(mut self, suffix: impl AsRef<str>) -> Self {
        let suffix = normalize_suffix(suffix.as_ref());
        if !suffix.is_empty() && !self.ignored_suffixes.contains(&suffix) {
            self.ignored_suffixes.push(suffix);
        }
        self
    }

    fn is_ignored(&self, abs: &Path, rel: &str, is_dir: bool) -> bool {
        if self.ignored_dirs.iter().any(|dir| abs.starts_with(dir)) {
            return true;
        }
        let key = normalize_prefix(rel);
        let under_prefix = self
            .ignored_prefixes
            .iter()
            .any(|prefix| key == *prefix || key.starts_with(&format!("{prefix}/")));
        if under_prefix {
            return true;
        }
        !is_dir && self.ignored_suffixes.iter().any(|suffix| key.ends_with(suffix))
    }
}

fn normalize_prefix(value: &str) -> String {
    value.replace('\\', "/").trim_matches('/').to_lowercase()
}

fn normalize_suffix(value: &str) -> String {
    let value = value.trim().to_lowercase();
    if value.is_empty() {
        return value;
    }
    if value.starts_with('.') {
        value
    } else {
        format!(".{value}")
    }
}

/// Stats every file below `root`, skipping ignored directories and prefixes.
/// A missing root produces an empty snapshot.
pub fn snapshot(root: &Path, options: &SnapshotOptions) -> Result<Snapshot> {
    let mut files = Vec::new();
    if !root.is_dir() {
        return Ok(Snapshot {
            root: root.to_string_lossy().into_owned(),
            taken_at: now(),
            files,
        });
    }
    let walker = walkdir::WalkDir::new(root).follow_links(false).into_iter().filter_entry(|entry| {
        if entry.depth() == 0 {
            return true;
        }
        let rel = rel_path(root, entry.path());
        !options.is_ignored(entry.path(), &rel, entry.file_type().is_dir())
    });
    for entry in walker {
        let entry = entry.with_context(|| tr!("{} lesen", "Reading {}", "Чтение {}", root.display()))?;
        if !entry.file_type().is_file() {
            continue;
        }
        let rel = rel_path(root, entry.path());
        let (size, mtime) = file_meta(entry.path());
        files.push(SnapshotEntry { path: rel, size, mtime });
    }
    files.sort_by(|a, b| a.path.to_lowercase().cmp(&b.path.to_lowercase()));
    Ok(Snapshot {
        root: root.to_string_lossy().into_owned(),
        taken_at: now(),
        files,
    })
}

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DiffKind {
    Unchanged,
    Modified,
    Added,
    Deleted,
}

/// One path in the baseline/current comparison.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DiffEntry {
    pub path: String,
    pub kind: DiffKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub baseline: Option<SnapshotEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub current: Option<SnapshotEntry>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Diff {
    pub entries: Vec<DiffEntry>,
}

impl Diff {
    pub fn by_kind(&self, kind: DiffKind) -> impl Iterator<Item = &DiffEntry> {
        self.entries.iter().filter(move |entry| entry.kind == kind)
    }
}

/// Compares two snapshots by case-insensitive path. Size or mtime changes count
/// as modified; there is no hashing yet.
pub fn diff(baseline: &Snapshot, current: &Snapshot) -> Diff {
    let mut index: BTreeMap<String, (Option<SnapshotEntry>, Option<SnapshotEntry>)> = BTreeMap::new();
    for entry in &baseline.files {
        index.entry(entry.path.to_lowercase()).or_default().0 = Some(entry.clone());
    }
    for entry in &current.files {
        index.entry(entry.path.to_lowercase()).or_default().1 = Some(entry.clone());
    }
    let entries = index
        .into_values()
        .map(|(base, cur)| {
            let kind = match (&base, &cur) {
                (None, Some(_)) => DiffKind::Added,
                (Some(_), None) => DiffKind::Deleted,
                (Some(a), Some(b)) if a.size == b.size && a.mtime == b.mtime => DiffKind::Unchanged,
                (Some(_), Some(_)) => DiffKind::Modified,
                (None, None) => DiffKind::Unchanged,
            };
            let path = cur
                .as_ref()
                .map(|e| e.path.clone())
                .or_else(|| base.as_ref().map(|e| e.path.clone()))
                .unwrap_or_default();
            DiffEntry { path, kind, baseline: base, current: cur }
        })
        .collect();
    Diff { entries }
}

/// Who owns a changed path after a run.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum ChangeOwner {
    /// New or modified file not owned by S2MM: preserve it in Overwrite.
    Overwrite,
    /// Path listed in the deployment manifest: restore/remove it after the run.
    Deployment,
    /// Pre-existing game file, untouched or deleted by the game/tool.
    Baseline,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ClassifiedChange {
    pub path: String,
    pub kind: DiffKind,
    pub owner: ChangeOwner,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mod_id: Option<String>,
    pub baseline: Option<SnapshotEntry>,
    pub current: Option<SnapshotEntry>,
}

/// Classifies diff entries into Overwrite candidates and S2MM deployment files.
/// Manifest membership always wins, so a game change to a deployed file does not
/// get captured as Overwrite content.
pub fn classify(diff: &Diff, manifest: &Manifest) -> Vec<ClassifiedChange> {
    diff.entries
        .iter()
        .map(|entry| {
            let owned = manifest.find(&entry.path);
            let (owner, mod_id) = match owned {
                Some(file) => (ChangeOwner::Deployment, Some(file.mod_id.clone())),
                None => match entry.kind {
                    DiffKind::Added | DiffKind::Modified => (ChangeOwner::Overwrite, None),
                    DiffKind::Unchanged | DiffKind::Deleted => (ChangeOwner::Baseline, None),
                },
            };
            ClassifiedChange {
                path: entry.path.clone(),
                kind: entry.kind,
                owner,
                mod_id,
                baseline: entry.baseline.clone(),
                current: entry.current.clone(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::staging::manifest::{Manifest, ManifestEntry, MANIFEST_VERSION};
    use std::path::Path;

    fn temp_root(tag: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("s2mm-staging-{tag}-{}", uuid::Uuid::new_v4()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        root
    }

    fn write(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let path = crate::util::join_rel(root, rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(&path, bytes).unwrap();
        path
    }

    fn entry(path: &str, size: u64, mtime: u64) -> SnapshotEntry {
        SnapshotEntry { path: path.into(), size, mtime }
    }

    fn manifest_entry(target: &str) -> ManifestEntry {
        ManifestEntry {
            target: target.into(),
            mod_id: "mod".into(),
            source: None,
            size: 10,
            mtime: 100,
            hash: Some("abc".into()),
            backup: None,
        }
    }

    #[test]
    fn snapshot_ignores_staging_overwrite_and_data() {
        let root = temp_root("snapshot");
        write(&root, "Stalker2/Content/Paks/game.pak", b"game");
        write(&root, "Stalker2/Content/Paks/~mods/mod.pak", b"mod");
        write(&root, "overwrite/generated.pak", b"generated");
        write(&root, "mods/m/files/staged.pak", b"staged");
        write(&root, "data/state.json", b"{}");
        write(&root, "Stalker2/Logs/ignored.log", b"log");

        let options = SnapshotOptions::for_s2mm(&root.join("data"), &root.join("mods"), &root.join("overwrite"))
            .ignore_relative("Stalker2/Logs");
        let snap = snapshot(&root, &options).unwrap();
        let paths: Vec<&str> = snap.files.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths, vec!["Stalker2/Content/Paks/game.pak", "Stalker2/Content/Paks/~mods/mod.pak"]);
        assert!(snap.files.iter().all(|entry| entry.size > 0));
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_ignores_runtime_output_but_keeps_mod_locations() {
        let root = temp_root("runtime-ignore");
        // Runtime output that must never become a mod.
        write(&root, "Stalker2/Saved/user.sav", b"save");
        write(&root, "Stalker2/Saved/Config/engine.ini", b"config");
        write(&root, "Stalker2/Logs/game.log", b"log");
        write(&root, "Stalker2/Crashes/crash.dmp", b"dump");
        write(&root, "Stalker2/Binaries/Win64/ue4ss/Logs/ue4ss.log", b"log");
        write(&root, "foo.log", b"log");
        write(&root, "UPPER.LOG", b"log");
        write(&root, "bar.dmp", b"dump");
        write(&root, "nested/temp.tmp", b"tmp");
        write(&root, "nested/data.cache", b"cache");

        // Actual mod locations and normal game files must still be captured.
        write(&root, "Stalker2/Content/Paks/game.pak", b"game");
        write(&root, "Stalker2/Content/Paks/~mods/new.pak", b"mod");
        write(&root, "Stalker2/Mods/zone/Content/Paks/Windows/zone.pak", b"zone");
        write(&root, "Stalker2/Binaries/Win64/tool.dll", b"dll");
        write(&root, "Stalker2/Binaries/Win64/ue4ss/Mods/tool.lua", b"lua");
        write(&root, "Stalker2/Config/game.ini", b"ini");

        let options = SnapshotOptions::for_s2mm(&root.join("data"), &root.join("mods"), &root.join("overwrite"));
        let snap = snapshot(&root, &options).unwrap();
        let paths: Vec<&str> = snap.files.iter().map(|entry| entry.path.as_str()).collect();
        let mut expected = vec![
            "Stalker2/Binaries/Win64/tool.dll",
            "Stalker2/Binaries/Win64/ue4ss/Mods/tool.lua",
            "Stalker2/Config/game.ini",
            "Stalker2/Content/Paks/game.pak",
            "Stalker2/Content/Paks/~mods/new.pak",
            "Stalker2/Mods/zone/Content/Paks/Windows/zone.pak",
        ];
        expected.sort_by_key(|path| path.to_lowercase());
        assert_eq!(paths, expected);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn suffix_ignore_is_case_insensitive_and_builder_is_optional() {
        let root = temp_root("suffix");
        write(&root, "A.LOG", b"log");
        write(&root, "b.Dmp", b"dump");
        write(&root, "keep.txt", b"text");
        let options = SnapshotOptions::new().ignore_suffix("LOG").ignore_suffix(".DMP").ignore_suffix(".cache");
        let snap = snapshot(&root, &options).unwrap();
        let paths: Vec<&str> = snap.files.iter().map(|entry| entry.path.as_str()).collect();
        assert_eq!(paths, vec!["keep.txt"]);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn snapshot_missing_root_is_empty() {
        let missing = std::env::temp_dir().join(format!("s2mm-staging-missing-{}", uuid::Uuid::new_v4()));
        let snap = snapshot(&missing, &SnapshotOptions::new()).unwrap();
        assert!(snap.files.is_empty());
    }

    #[test]
    fn diff_classifies_unchanged_modified_added_deleted() {
        let baseline = Snapshot {
            root: "/game".into(),
            taken_at: 1,
            files: vec![entry("a.pak", 1, 10), entry("b.ini", 2, 20), entry("gone.cfg", 3, 30)],
        };
        let current = Snapshot {
            root: "/game".into(),
            taken_at: 2,
            files: vec![entry("a.pak", 1, 10), entry("b.ini", 5, 20), entry("new.log", 4, 40)],
        };
        let result = diff(&baseline, &current);
        let kind = |path: &str| result.entries.iter().find(|entry| entry.path == path).unwrap().kind;
        assert_eq!(kind("a.pak"), DiffKind::Unchanged);
        assert_eq!(kind("b.ini"), DiffKind::Modified);
        assert_eq!(kind("new.log"), DiffKind::Added);
        assert_eq!(kind("gone.cfg"), DiffKind::Deleted);
        assert_eq!(result.by_kind(DiffKind::Added).count(), 1);
        assert!(result.by_kind(DiffKind::Deleted).next().unwrap().current.is_none());
    }

    #[test]
    fn classification_prefers_manifest_and_identifies_overwrite() {
        let baseline = Snapshot {
            root: "/game".into(),
            taken_at: 1,
            files: vec![entry("Stalker2/Content/Paks/game.pak", 1, 10), entry("Stalker2/Config/game.ini", 2, 20)],
        };
        let current = Snapshot {
            root: "/game".into(),
            taken_at: 2,
            files: vec![
                entry("Stalker2/Content/Paks/game.pak", 1, 10),
                entry("Stalker2/Config/game.ini", 9, 20),
                entry("Stalker2/Content/Paks/~mods/deployed.pak", 3, 30),
                entry("Stalker2/Content/Paks/~mods/new.pak", 4, 40),
            ],
        };
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            game_path: "/game".into(),
            fingerprint: String::new(),
            created_at: 0,
            files: vec![manifest_entry("Stalker2/Content/Paks/~mods/deployed.pak")],
        };
        let changes = classify(&diff(&baseline, &current), &manifest);
        let owner = |path: &str| changes.iter().find(|entry| entry.path == path).unwrap().owner;
        assert_eq!(owner("Stalker2/Content/Paks/game.pak"), ChangeOwner::Baseline);
        assert_eq!(owner("Stalker2/Config/game.ini"), ChangeOwner::Overwrite);
        assert_eq!(owner("Stalker2/Content/Paks/~mods/deployed.pak"), ChangeOwner::Deployment);
        assert_eq!(owner("Stalker2/Content/Paks/~mods/new.pak"), ChangeOwner::Overwrite);
        assert_eq!(
            changes.iter().find(|entry| entry.path.ends_with("deployed.pak")).unwrap().mod_id.as_deref(),
            Some("mod")
        );
    }
}
