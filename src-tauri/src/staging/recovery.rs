//! Pure crash-recovery planning for mode C. No files are touched here.

use super::manifest::Manifest;
use super::snapshot::{Snapshot, SnapshotEntry};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Why a recovery step intentionally does nothing.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LeaveReason {
    /// Pre-existing game file with the same size and mtime as in the baseline.
    UnchangedGameFile,
    /// Pre-existing game file the game/tool deleted. S2MM never deletes it.
    DeletedGameFile,
    /// A deployment file is already gone and there is no original to restore.
    AlreadyMissing,
    /// No usable baseline, so unknown files cannot be attributed to Overwrite.
    NoBaseline,
}

/// One pure recovery decision. Execution is intentionally not implemented yet.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "camelCase", tag = "action", rename_all_fields = "camelCase")]
pub enum RecoveryAction {
    /// Remove an S2MM-deployed file that replaced nothing.
    Remove { target: String, mod_id: String },
    /// Put the original game file back and drop the deployed copy.
    Restore { target: String, mod_id: String, backup: String },
    /// Preserve a new/changed non-deployment file in the Overwrite layer.
    MoveToOverwrite { target: String },
    /// Keep the file untouched.
    LeaveAlone { target: String, reason: LeaveReason },
}

impl RecoveryAction {
    pub fn target(&self) -> &str {
        match self {
            RecoveryAction::Remove { target, .. }
            | RecoveryAction::Restore { target, .. }
            | RecoveryAction::MoveToOverwrite { target }
            | RecoveryAction::LeaveAlone { target, .. } => target,
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryPlan {
    pub game_path: String,
    pub actions: Vec<RecoveryAction>,
}

/// Produces the post-run/crash-recovery actions from the manifest, the baseline
/// snapshot taken before deployment and the current disk state.
///
/// An empty baseline is treated as unknown: non-deployment files are left alone
/// instead of being moved into Overwrite, which would capture the whole game.
pub fn recovery_plan(manifest: &Manifest, baseline: &Snapshot, current: &Snapshot) -> RecoveryPlan {
    build_recovery_plan(manifest, baseline, current, !baseline.files.is_empty())
}

/// Recovery for a baseline that is known to be valid even when it contains no
/// files (a persisted baseline written by `begin_run`).
pub fn recovery_plan_with_known_baseline(manifest: &Manifest, baseline: &Snapshot, current: &Snapshot) -> RecoveryPlan {
    build_recovery_plan(manifest, baseline, current, true)
}

fn build_recovery_plan(manifest: &Manifest, baseline: &Snapshot, current: &Snapshot, baseline_known: bool) -> RecoveryPlan {
    let current_by_key: BTreeMap<String, &SnapshotEntry> =
        current.files.iter().map(|entry| (entry.path.to_lowercase(), entry)).collect();
    let baseline_by_key: BTreeMap<String, &SnapshotEntry> =
        baseline.files.iter().map(|entry| (entry.path.to_lowercase(), entry)).collect();
    let manifest_by_key: BTreeMap<String, &super::manifest::ManifestEntry> =
        manifest.files.iter().map(|entry| (entry.target.to_lowercase(), entry)).collect();

    let mut actions = Vec::new();

    // 1. S2MM-owned files: restore the original if we have one, otherwise remove
    // only the file we deployed.
    for (key, file) in &manifest_by_key {
        let present = current_by_key.contains_key(key);
        match file.backup.as_deref().filter(|backup| !backup.is_empty()) {
            Some(backup) => actions.push(RecoveryAction::Restore {
                target: file.target.clone(),
                mod_id: file.mod_id.clone(),
                backup: backup.to_string(),
            }),
            None if present => actions.push(RecoveryAction::Remove {
                target: file.target.clone(),
                mod_id: file.mod_id.clone(),
            }),
            None => actions.push(RecoveryAction::LeaveAlone {
                target: file.target.clone(),
                reason: LeaveReason::AlreadyMissing,
            }),
        }
    }

    // 2. Everything else: compare against the baseline. This never removes user
    // files; changed content is preserved in Overwrite.
    for (key, cur) in &current_by_key {
        if manifest_by_key.contains_key(key) {
            continue;
        }
        match baseline_by_key.get(key) {
            Some(base) if base.size == cur.size && base.mtime == cur.mtime => {
                actions.push(RecoveryAction::LeaveAlone { target: cur.path.clone(), reason: LeaveReason::UnchangedGameFile })
            }
            _ if baseline_known => actions.push(RecoveryAction::MoveToOverwrite { target: cur.path.clone() }),
            _ => actions.push(RecoveryAction::LeaveAlone { target: cur.path.clone(), reason: LeaveReason::NoBaseline }),
        }
    }

    // 3. Baseline files that disappeared and are not ours. The game/tool removed
    // them; S2MM has no content to restore here and must not delete anything.
    for (key, base) in &baseline_by_key {
        if current_by_key.contains_key(key) || manifest_by_key.contains_key(key) {
            continue;
        }
        actions.push(RecoveryAction::LeaveAlone { target: base.path.clone(), reason: LeaveReason::DeletedGameFile });
    }

    actions.sort_by(|a, b| a.target().to_lowercase().cmp(&b.target().to_lowercase()));
    RecoveryPlan { game_path: manifest.game_path.clone(), actions }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::staging::manifest::ManifestEntry;

    fn entry(path: &str, size: u64, mtime: u64) -> SnapshotEntry {        SnapshotEntry { path: path.into(), size, mtime }
    }

    fn manifest_entry(target: &str, backup: Option<&str>) -> ManifestEntry {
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

    fn manifest(files: Vec<ManifestEntry>) -> Manifest {
        Manifest { game_path: "/game".into(), files, ..Manifest::default() }
    }

    #[test]
    fn recovery_restores_deployment_and_captures_user_changes() {
        let manifest = manifest(vec![
            manifest_entry("Stalker2/Content/Paks/~mods/fresh.pak", None),
            manifest_entry("Stalker2/Content/Paks/~mods/replaced.pak", Some("/data/backups/replaced.pak")),
            manifest_entry("Stalker2/Content/Paks/~mods/gone.pak", Some("/data/backups/gone.pak")),
        ]);
        let baseline = Snapshot {
            root: "/game".into(),
            taken_at: 1,
            files: vec![
                entry("Stalker2/Content/Paks/~mods/fresh.pak", 10, 100),
                entry("Stalker2/Content/Paks/game.pak", 1, 10),
                entry("Stalker2/Config/user.ini", 2, 20),
                entry("Stalker2/Config/deleted.ini", 3, 30),
            ],
        };
        let current = Snapshot {
            root: "/game".into(),
            taken_at: 2,
            files: vec![
                entry("Stalker2/Content/Paks/~mods/fresh.pak", 10, 100),
                entry("Stalker2/Content/Paks/~mods/replaced.pak", 11, 111),
                entry("Stalker2/Content/Paks/game.pak", 1, 10),
                entry("Stalker2/Config/user.ini", 9, 20),
                entry("Stalker2/Config/new.log", 4, 40),
            ],
        };
        let plan = recovery_plan(&manifest, &baseline, &current);

        let action = |path: &str| plan.actions.iter().find(|action| action.target() == path).unwrap();
        assert!(matches!(action("Stalker2/Content/Paks/~mods/fresh.pak"), RecoveryAction::Remove { .. }));
        assert!(matches!(action("Stalker2/Content/Paks/~mods/replaced.pak"), RecoveryAction::Restore { .. }));
        assert!(matches!(action("Stalker2/Content/Paks/~mods/gone.pak"), RecoveryAction::Restore { .. }));
        assert!(matches!(action("Stalker2/Config/user.ini"), RecoveryAction::MoveToOverwrite { .. }));
        assert!(matches!(action("Stalker2/Config/new.log"), RecoveryAction::MoveToOverwrite { .. }));
        assert!(matches!(
            action("Stalker2/Config/deleted.ini"),
            RecoveryAction::LeaveAlone { reason: LeaveReason::DeletedGameFile, .. }
        ));
        assert!(matches!(
            action("Stalker2/Content/Paks/game.pak"),
            RecoveryAction::LeaveAlone { reason: LeaveReason::UnchangedGameFile, .. }
        ));
    }

    #[test]
    fn user_files_are_never_removed_or_restored() {
        let manifest = manifest(vec![manifest_entry("Stalker2/Content/Paks/~mods/mod.pak", None)]);
        let baseline = Snapshot {
            root: "/game".into(),
            taken_at: 1,
            files: vec![entry("Stalker2/Saved/user.sav", 5, 50), entry("Stalker2/Config/old.ini", 6, 60)],
        };
        let current = Snapshot {
            root: "/game".into(),
            taken_at: 2,
            files: vec![
                entry("Stalker2/Content/Paks/~mods/mod.pak", 10, 100),
                entry("Stalker2/Saved/user.sav", 5, 50),
                entry("Stalker2/Saved/other.sav", 7, 70),
            ],
        };
        let plan = recovery_plan(&manifest, &baseline, &current);
        for action in &plan.actions {
            if action.target().starts_with("Stalker2/Saved/") {
                assert!(
                    matches!(action, RecoveryAction::MoveToOverwrite { .. } | RecoveryAction::LeaveAlone { .. }),
                    "user file got a destructive action: {action:?}"
                );
            }
        }
        assert!(plan.actions.iter().any(|action| matches!(action, RecoveryAction::Remove { .. })));
    }

    #[test]
    fn missing_baseline_does_not_capture_the_whole_game() {
        let current = Snapshot {
            root: "/game".into(),
            taken_at: 1,
            files: vec![entry("Stalker2/Content/Paks/game.pak", 1, 10)],
        };
        let plan = recovery_plan(&Manifest::default(), &Snapshot::default(), &current);
        assert!(matches!(
            &plan.actions[0],
            RecoveryAction::LeaveAlone { reason: LeaveReason::NoBaseline, .. }
        ));
        assert!(plan.actions.iter().all(|action| !matches!(action, RecoveryAction::MoveToOverwrite { .. })));
    }

    #[test]
    fn known_empty_baseline_still_captures_new_files() {
        let current = Snapshot {
            root: "/game".into(),
            taken_at: 1,
            files: vec![entry("Stalker2/Saved/new.sav", 4, 40)],
        };
        let plan = recovery_plan_with_known_baseline(&Manifest::default(), &Snapshot::default(), &current);
        assert!(matches!(&plan.actions[0], RecoveryAction::MoveToOverwrite { .. }));
    }
}
