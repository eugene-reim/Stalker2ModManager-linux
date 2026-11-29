//! The deployment manifest: what S2MM put into the game for the current run.

use crate::model::Deployment;
use crate::plan::Plan;
use crate::tr;
use crate::util::{now, write_json};
use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

pub(crate) const MANIFEST_VERSION: u32 = 1;

/// One file that S2MM placed into the game folder.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManifestEntry {
    /// Game-relative path with forward slashes.
    pub target: String,
    /// Library mod that provided the file.
    pub mod_id: String,
    /// Absolute path of the deployed source file (library file or Overwrite
    /// file). Used to write runtime config changes back to the owning mod.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub size: u64,
    pub mtime: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Absolute path of the original game file that was moved aside before the
    /// deployment overwrote it. Needed to restore the game after a run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup: Option<String>,
}

fn manifest_version() -> u32 {
    MANIFEST_VERSION
}

/// Serializable record of what S2MM deployed for the current launch.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Manifest {
    #[serde(default = "manifest_version")]
    pub version: u32,
    pub game_path: String,
    pub fingerprint: String,
    pub created_at: u64,
    pub files: Vec<ManifestEntry>,
}

impl Default for Manifest {
    fn default() -> Self {
        Manifest {
            version: MANIFEST_VERSION,
            game_path: String::new(),
            fingerprint: String::new(),
            created_at: 0,
            files: Vec::new(),
        }
    }
}

impl Manifest {
    /// Builds a manifest from the winners of the current plan.
    pub fn from_plan(plan: &Plan, game_path: impl Into<String>) -> Self {
        let mut files: Vec<ManifestEntry> = plan
            .files
            .iter()
            .map(|f| ManifestEntry {
                target: f.target.clone(),
                mod_id: f.mod_id.clone(),
                source: Some(f.src.to_string_lossy().into_owned()),
                size: f.size,
                mtime: f.mtime,
                hash: None,
                backup: None,
            })
            .collect();
        sort_manifests(&mut files);
        Manifest {
            version: MANIFEST_VERSION,
            game_path: game_path.into(),
            fingerprint: plan.fingerprint.clone(),
            created_at: now(),
            files,
        }
    }

    /// Builds a manifest from an already applied deployment, including backups.
    pub fn from_deployment(deployment: &Deployment) -> Self {
        let mut files: Vec<ManifestEntry> = deployment
            .files
            .iter()
            .map(|f| ManifestEntry {
                target: f.target.clone(),
                mod_id: f.mod_id.clone(),
                source: Some(f.source.clone()),
                size: f.size,
                mtime: f.mtime,
                hash: None,
                backup: f.backup.clone(),
            })
            .collect();
        sort_manifests(&mut files);
        Manifest {
            version: MANIFEST_VERSION,
            game_path: deployment.game_path.clone(),
            fingerprint: deployment.fingerprint.clone(),
            created_at: now(),
            files,
        }
    }

    /// Builds a manifest from the plan and keeps backups recorded by the previous
    /// deployment for files that are still deployed at the same target.
    pub fn from_plan_and_deployment(plan: &Plan, deployment: &Deployment) -> Self {
        let mut manifest = Manifest::from_plan(plan, deployment.game_path.clone());
        for file in &mut manifest.files {
            if let Some(old) = deployment.files.iter().find(|old| old.target.eq_ignore_ascii_case(&file.target)) {
                file.backup = old.backup.clone();
            }
        }
        manifest
    }

    /// Case-insensitive lookup, matching Windows path semantics.
    pub fn find(&self, target: &str) -> Option<&ManifestEntry> {
        self.files.iter().find(|file| file.target.eq_ignore_ascii_case(target))
    }

    /// Reads a manifest; a missing file is an empty manifest.
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Manifest::default());
        }
        let data = std::fs::read(path).with_context(|| tr!("{} lesen", "Reading {}", "Чтение {}", path.display()))?;
        serde_json::from_slice(&data).with_context(|| tr!("{} ist beschädigt", "{} is damaged", "{} повреждён", path.display()))
    }

    /// Writes the manifest atomically (unique temp file + rename, see `util::write_json`).
    pub fn save(&self, path: &Path) -> Result<()> {
        write_json(path, self)
    }
}

fn sort_manifests(files: &mut [ManifestEntry]) {
    files.sort_by(|a, b| a.target.to_lowercase().cmp(&b.target.to_lowercase()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::TargetKind;
    use crate::plan::PlannedFile;
    use std::path::PathBuf;

    fn entry(target: &str, backup: Option<&str>) -> ManifestEntry {
        ManifestEntry {
            target: target.into(),
            mod_id: "mod".into(),
            source: None,
            size: 10,
            mtime: 100,
            hash: Some("abc".into()),
            backup: backup.map(Into::into),
        }
    }

    #[test]
    fn manifest_json_round_trip() {
        let manifest = Manifest {
            version: MANIFEST_VERSION,
            game_path: "/games/Stalker2".into(),
            fingerprint: "fingerprint".into(),
            created_at: 1234,
            files: vec![
                entry("Stalker2/Content/Paks/~mods/a_P.pak", Some("/data/backups/a_P.pak")),
                ManifestEntry {
                    target: "Stalker2/Binaries/Win64/dwmapi.dll".into(),
                    mod_id: "ue4ss".into(),
                    source: None,
                    size: 42,
                    mtime: 99,
                    hash: None,
                    backup: None,
                },
            ],
        };
        let json = serde_json::to_string_pretty(&manifest).unwrap();
        assert!(json.contains("\"gamePath\""), "camelCase fields expected: {json}");
        assert!(json.contains("\"modId\""));
        assert!(!json.contains("\"mod_id\""));
        let parsed: Manifest = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed, manifest);

        let root = std::env::temp_dir().join(format!("s2mm-staging-manifest-{}", uuid::Uuid::new_v4()));
        let path = root.join("staging-manifest.json");
        manifest.save(&path).unwrap();
        assert_eq!(Manifest::load(&path).unwrap(), manifest);
        assert!(Manifest::load(&root.join("missing.json")).unwrap().files.is_empty());
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn manifest_builds_from_plan_and_deployment() {
        let plan = Plan {
            files: vec![PlannedFile {
                mod_id: "m".into(),
                src: PathBuf::from("/mods/m/files/a.pak"),
                logical: "a.pak".into(),
                target: "Stalker2/Content/Paks/~mods/a.pak".into(),
                kind: TargetKind::Pak,
                size: 7,
                mtime: 8,
            }],
            fingerprint: "fp".into(),
            ..Plan::default()
        };
        let manifest = Manifest::from_plan(&plan, "/game");
        assert_eq!(manifest.files.len(), 1);
        assert_eq!(manifest.files[0].target, "Stalker2/Content/Paks/~mods/a.pak");
        assert_eq!(manifest.files[0].mod_id, "m");
        assert_eq!(manifest.fingerprint, "fp");
        assert!(manifest.files[0].backup.is_none());
        assert!(manifest.find("stalker2/content/paks/~mods/A.PAK").is_some(), "lookup is case-insensitive");

        let deployment = Deployment {
            game_path: "/game".into(),
            fingerprint: "fp".into(),
            applied_at: 0,
            game_build: None,
            files: vec![crate::model::DeployedFile {
                target: "Stalker2/Content/Paks/~mods/a.pak".into(),
                source: "/mods/m/files/a.pak".into(),
                mod_id: "m".into(),
                size: 7,
                mtime: 8,
                backup: Some("/data/backups/a.pak".into()),
            }],
            dirs: Vec::new(),
        };
        let rebuilt = Manifest::from_plan_and_deployment(&plan, &deployment);
        assert_eq!(rebuilt.files[0].backup.as_deref(), Some("/data/backups/a.pak"));
        assert_eq!(Manifest::from_deployment(&deployment).files[0].backup, rebuilt.files[0].backup);
    }
}
