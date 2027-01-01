//! Durable state snapshots, v1 migration and recovery of library entries.

use crate::library;
use crate::storage_format;
use crate::model::{Db, ModEntry, Settings, Tool};
use crate::profiles::{self, ProfileData, ProfileEntry};
use crate::tr;
use crate::util::{now, write_json};
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub fn save(data: &Path, db: &Db) -> Result<()> {
    for entry in &db.mods {
        let id = &entry.id;
        if !storage_format::is_modlist_name_valid(id)
            || entry.name != *id
            || id.to_ascii_lowercase().starts_with(".s2mm-")
            || storage_format::is_separator_folder(id)
        {
            bail!(tr!(
                "Invalid library mod folder name: {id}",
                "Недопустимое имя папки мода: {id}",
                id = entry.id
            ));
        }
    }
    // This snapshot is independently replaceable even when state.json is locked.
    write_recovery(data, db)?;
    let primary = data.join("state.json");
    if primary.is_file() {
        let bytes = std::fs::read(&primary)?;
        match decode_candidate(&bytes) {
            Ok(LoadedState::V2(previous)) => {
                write_json(&data.join("state.backup.json"), &previous)?;
            }
            Ok(LoadedState::V1(_)) => {
                // Never rotate a v1 primary away before migration archived it.
            }
            Err(_) => {
                // Never destroy the only copy of a damaged state during recovery.
                std::fs::copy(
                    &primary,
                    data.join(format!(
                        "state.damaged-{}.json",
                        uuid::Uuid::new_v4().simple()
                    )),
                )?;
            }
        }
    }
    write_json(&primary, db).with_context(|| {
        tr!(
            "Saving failed; the current state is available in state.recovery.json",
            "Не удалось сохранить; текущее состояние доступно в state.recovery.json"
        )
    })?;
    Ok(())
}

/// Writes the reloadable recovery snapshot without touching the primary state.
pub fn write_recovery(data: &Path, db: &Db) -> Result<()> {
    write_json(&data.join("state.recovery.json"), db)
}

/// Configured library folder, falling back to `<data>/mods`.
pub fn library_dir(data: &Path, db: &Db) -> PathBuf {
    library_dir_for_settings(data, &db.settings)
}

fn library_dir_for_settings(data: &Path, settings: &Settings) -> PathBuf {
    settings
        .library_dir
        .as_ref()
        .filter(|path| !path.trim().is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data.join("mods"))
}

/// Keeps the stored language canonical on load; see
/// [`normalize_language_value`] for the accepted values.
fn normalize_language(settings: &mut Settings) {
    settings.language = normalize_language_value(&settings.language);
}

/// Canonicalizes a language setting to `auto`, `en` or `ru`; anything else
/// becomes `en`. Shared by loading and saving so both ends agree.
pub fn normalize_language_value(value: &str) -> String {
    let lang = value.trim().to_lowercase();
    if lang == "auto" || lang == "en" || lang == "ru" {
        lang
    } else {
        "en".into()
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct LegacyProfileMod {
    id: String,
    enabled: bool,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase")]
struct LegacyProfile {
    id: String,
    name: String,
    mods: Vec<LegacyProfileMod>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(rename_all = "camelCase", default)]
struct LegacyDb {
    version: u32,
    settings: Settings,
    mods: Vec<ModEntry>,
    profiles: Vec<LegacyProfile>,
    active_profile: String,
    tools: Vec<Tool>,
}

impl Default for LegacyDb {
    fn default() -> Self {
        LegacyDb {
            version: 1,
            settings: Settings::default(),
            mods: Vec::new(),
            profiles: Vec::new(),
            active_profile: "default".into(),
            tools: Vec::new(),
        }
    }
}

impl LegacyDb {
    fn normalize(&mut self) {
        self.version = 1;
        if self.profiles.is_empty() {
            self.profiles.push(LegacyProfile {
                id: "default".into(),
                name: "Default".into(),
                mods: Vec::new(),
            });
        }
        if !self.profiles.iter().any(|p| p.id == self.active_profile) {
            self.active_profile = self.profiles[0].id.clone();
        }
        let ids: Vec<String> = self.mods.iter().map(|m| m.id.clone()).collect();
        for profile in &mut self.profiles {
            let mut seen = std::collections::HashSet::new();
            profile
                .mods
                .retain(|entry| ids.contains(&entry.id) && seen.insert(entry.id.clone()));
            for id in &ids {
                if !profile.mods.iter().any(|entry| &entry.id == id) {
                    profile.mods.push(LegacyProfileMod {
                        id: id.clone(),
                        enabled: false,
                    });
                }
            }
        }
        for entry in &mut self.mods {
            let stale = entry.update.as_ref().is_some_and(|update| {
                update.available
                    && match (&update.latest_version, &entry.version) {
                        (Some(latest), Some(current)) => {
                            !crate::util::version_is_newer(latest, current)
                        }
                        _ => false,
                    }
            });
            if stale {
                entry.update = None;
            }
        }
    }
}

enum LoadedState {
    V1(LegacyDb),
    V2(Db),
}

fn decode_candidate(bytes: &[u8]) -> Result<LoadedState> {
    let value: Value = serde_json::from_slice(bytes)?;
    if !value.is_object() || !value["mods"].is_array() {
        bail!(tr!(
            "Invalid state structure (expected an object with mods)",
            "Недопустимая структура состояния (ожидается объект с mods)"
        ));
    }
    let version = value.get("version").and_then(Value::as_u64).unwrap_or(1) as u32;
    if version <= 1 {
        if !value["profiles"].is_array() {
            bail!(tr!(
                "Invalid state structure (expected an object with mods and profiles)",
                "Недопустимая структура состояния (ожидается объект с mods и profiles)"
            ));
        }
        let mut legacy: LegacyDb = serde_json::from_value(value)?;
        normalize_language(&mut legacy.settings);
        Ok(LoadedState::V1(legacy))
    } else {
        let mut db: Db = serde_json::from_value(value)?;
        db.version = 2;
        normalize_language(&mut db.settings);
        Ok(LoadedState::V2(db))
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
struct JournalMod {
    old_id: String,
    new_name: String,
    old_files: String,
    new_folder: String,
    meta_written: bool,
    meta_existed: bool,
    meta_original: Option<Vec<u8>>,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
struct JournalArchive {
    from: String,
    to: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
#[serde(rename_all = "camelCase", default)]
struct MigrationJournal {
    version: u32,
    library: String,
    mods: Vec<JournalMod>,
    created_profiles: Vec<String>,
    archived: Vec<JournalArchive>,
    skipped_containers: Vec<String>,
}

fn journal_path(data: &Path) -> PathBuf {
    data.join("layout-migration.json")
}

fn is_v2_committed(data: &Path) -> bool {
    std::fs::read(data.join("state.json"))
        .ok()
        .and_then(|bytes| decode_candidate(&bytes).ok())
        .is_some_and(|state| matches!(state, LoadedState::V2(_)))
}

fn archive_candidates(data: &Path, pairs: &[JournalArchive]) -> Result<()> {
    for pair in pairs {
        let from = data.join(&pair.from);
        if !from.is_file() {
            continue;
        }
        let to = data.join(&pair.to);
        if to.exists() {
            let _ = std::fs::remove_file(&to);
        }
        std::fs::rename(&from, &to).with_context(|| {
            tr!(
                "Archiving {from} as {to}",
                "Архивация {from} в {to}",
                from = from.display(),
                to = to.display()
            )
        })?;
    }
    Ok(())
}

fn rewrite_downloads_replace(data: &Path, mods: &[JournalMod]) -> Result<()> {
    let path = data.join("downloads.json");
    if !path.is_file() || mods.is_empty() {
        return Ok(());
    }
    let text = std::fs::read_to_string(&path)?;
    let mut value: Value = serde_json::from_str(&text)?;
    let Some(list) = value.as_array_mut() else {
        return Ok(());
    };
    let mut changed = false;
    for item in list {
        let Some(object) = item.as_object_mut() else {
            continue;
        };
        let Some(current) = object
            .get("replace")
            .and_then(Value::as_str)
            .map(str::to_string)
        else {
            continue;
        };
        if let Some(record) = mods.iter().find(|record| record.old_id == current) {
            object.insert("replace".into(), Value::String(record.new_name.clone()));
            changed = true;
        }
    }
    if changed {
        write_json(&path, &value)?;
    }
    Ok(())
}

/// Lexically and physically validates a direct child of the mod library,
/// rejecting the root itself, traversal, separators and symlink escapes.
fn is_safe_library_child(library: &Path, path: &Path) -> bool {
    if path == library {
        return false;
    }
    let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if !storage_format::is_modlist_name_valid(name) || path.parent() != Some(library) {
        return false;
    }
    match std::fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => return false,
        Ok(_) => {}
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return true,
        Err(_) => return false,
    }
    match (library.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(resolved)) => resolved != root && resolved.starts_with(root),
        _ => false,
    }
}

fn finish_migration_cleanup(
    data: &Path,
    journal: &MigrationJournal,
    journal_file: &Path,
    warnings: &mut Vec<String>,
) -> Result<()> {
    archive_candidates(data, &journal.archived)?;
    // Refresh the v2 recovery snapshot from the committed primary.
    let primary = data.join("state.json");
    let bytes = std::fs::read(&primary)?;
    let db = match decode_candidate(&bytes)? {
        LoadedState::V2(db) => db,
        LoadedState::V1(_) => bail!(tr!(
            "Migration journal exists but state.json is still version 1",
            "Журнал миграции существует, но state.json всё ещё версии 1"
        )),
    };
    let library = library_dir(data, &db);
    write_json(&data.join("state.recovery.json"), &db)?;
    // Keep the primary snapshot newer than recovery so the normal loader keeps
    // selecting state.json after an interrupted migration cleanup.
    write_json(&primary, &db)?;
    rewrite_downloads_replace(data, &journal.mods)?;
    for record in &journal.mods {
        let old_dir = PathBuf::from(&record.old_files)
            .parent()
            .map(Path::to_path_buf);
        let new_folder = PathBuf::from(&record.new_folder);
        if let Some(old_dir) = old_dir {
            if is_safe_library_child(&library, &old_dir) && old_dir.exists() && new_folder.exists()
            {
                if let Err(error) = std::fs::remove_dir_all(&old_dir) {
                    warnings.push(tr!(
                        "Could not remove migrated v1 folder {}: {error}",
                        "Не удалось удалить перенесённую папку v1 {}: {error}",
                        old_dir.display()
                    ));
                }
            }
        }
    }
    for folder in &journal.skipped_containers {
        let path = PathBuf::from(folder);
        if !is_safe_library_child(&library, &path) {
            continue;
        }
        if path.exists() {
            if let Err(error) = std::fs::remove_dir_all(&path) {
                bail!(tr!(
                    "Could not remove skipped v1 folder {}: {error}",
                    "Не удалось удалить пропущенную папку v1 {}: {error}",
                    path.display()
                ));
            }
        }
    }
    if journal_file.exists() {
        std::fs::remove_file(journal_file)?;
    }
    Ok(())
}

/// Restores any file missing from `target` out of the complete `copy` left by
/// an interrupted copy+delete move, without overwriting existing target files.
fn repair_from_copy(copy: &Path, target: &Path) -> std::io::Result<()> {
    for entry in walkdir::WalkDir::new(copy) {
        let entry = entry.map_err(|error| std::io::Error::other(error.to_string()))?;
        let relative = entry
            .path()
            .strip_prefix(copy)
            .map_err(|error| std::io::Error::other(error.to_string()))?;
        let destination = target.join(relative);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&destination)?;
        } else if !destination.exists() {
            if let Some(parent) = destination.parent() {
                std::fs::create_dir_all(parent)?;
            }
            std::fs::copy(entry.path(), &destination)?;
        }
    }
    Ok(())
}

fn rollback_migration(data: &Path, journal: &MigrationJournal, journal_file: &Path) -> Result<()> {
    let mut failures = Vec::new();
    for record in journal.mods.iter().rev() {
        let new_folder = PathBuf::from(&record.new_folder);
        let old_files = PathBuf::from(&record.old_files);
        if new_folder.exists() {
            if record.meta_written {
                let meta_path = new_folder.join("meta.ini");
                if record.meta_existed {
                    if let Some(original) = &record.meta_original {
                        if let Err(error) = crate::util::write_bytes(&meta_path, original) {
                            failures.push(format!("{}: {error}", meta_path.display()));
                        }
                    }
                } else if meta_path.exists() {
                    if let Err(error) = std::fs::remove_file(&meta_path) {
                        failures.push(format!("{}: {error}", meta_path.display()));
                    }
                }
            }
            if let Some(old_dir) = old_files.parent() {
                if let Err(error) = std::fs::create_dir_all(old_dir) {
                    failures.push(format!("{}: {error}", old_dir.display()));
                    continue;
                }
            }
            if old_files.exists() {
                match repair_from_copy(&new_folder, &old_files) {
                    Ok(()) => {
                        if let Err(error) = std::fs::remove_dir_all(&new_folder) {
                            failures.push(format!("{}: {error}", new_folder.display()));
                        }
                    }
                    Err(error) => failures.push(format!(
                        "{} -> {}: {error}",
                        new_folder.display(),
                        old_files.display()
                    )),
                }
            } else if let Err(error) = crate::util::move_path(&new_folder, &old_files) {
                failures.push(format!(
                    "{} -> {}: {error}",
                    new_folder.display(),
                    old_files.display()
                ));
            }
        }
    }
    let profiles_root = profiles::profiles_root(data);
    for name in &journal.created_profiles {
        let dir = profiles_root.join(name);
        if dir.exists() {
            if let Err(error) = std::fs::remove_dir_all(&dir) {
                failures.push(format!("{}: {error}", dir.display()));
            }
        }
    }
    for pair in &journal.archived {
        let archived = data.join(&pair.to);
        let fixed = data.join(&pair.from);
        if archived.is_file() && !fixed.exists() {
            if let Err(error) = std::fs::rename(&archived, &fixed) {
                failures.push(format!(
                    "{} -> {}: {error}",
                    archived.display(),
                    fixed.display()
                ));
            }
        }
    }
    if failures.is_empty() {
        if journal_file.exists() {
            std::fs::remove_file(journal_file)?;
        }
        Ok(())
    } else {
        Err(anyhow::anyhow!(failures.join("; ")))
    }
}

pub fn load(data: &Path, _mods: &Path) -> Result<(Db, Vec<String>)> {
    let mut warnings = Vec::new();
    let journal_file = journal_path(data);
    if journal_file.is_file() {
        let journal: MigrationJournal = serde_json::from_slice(&std::fs::read(&journal_file)?)
            .with_context(|| {
                tr!(
                    "Reading the interrupted layout migration journal",
                    "Чтение журнала прерванной миграции раскладки"
                )
            })?;
        if is_v2_committed(data) {
            finish_migration_cleanup(data, &journal, &journal_file, &mut warnings)?;
        } else {
            let rollback = rollback_migration(data, &journal, &journal_file);
            match rollback {
                Ok(()) => bail!(tr!(
                    "The previous layout migration was interrupted. S2MM restored the v1 library and profiles; start S2MM again to retry the migration.",
                    "Предыдущая миграция раскладки была прервана. S2MM восстановил библиотеку и профили v1; запустите S2MM снова, чтобы повторить миграцию."
                )),
                Err(error) => bail!(tr!(
                    "The previous layout migration was interrupted, and S2MM could not restore the v1 library and profiles; review them before starting S2MM again: {error:#}",
                    "Предыдущая миграция раскладки была прервана, и S2MM не удалось восстановить библиотеку и профили v1; проверьте их перед следующим запуском S2MM: {error:#}"
                )),
            }
        }
    }
    let mut candidates = Vec::new();
    let mut errors = Vec::new();
    for (priority, name) in ["state.json", "state.recovery.json", "state.backup.json"]
        .iter()
        .enumerate()
    {
        let path = data.join(name);
        if !path.try_exists()? {
            continue;
        }
        match std::fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| decode_candidate(&bytes))
        {
            Ok(state) => candidates.push((
                std::fs::metadata(&path)?.modified()?,
                std::cmp::Reverse(priority),
                *name,
                state,
            )),
            Err(e) => errors.push(format!("{name}: {e:#}")),
        }
    }
    if candidates.is_empty() {
        if !errors.is_empty() {
            bail!(
                "{}\n{}",
                tr!(
                    "No readable state found. Files have been left unchanged; please check your backup.",
                    "Читаемое состояние не найдено. Файлы не изменены; проверьте резервную копию."
                ),
                errors.join("\n")
            );
        }
        let db = Db::default();
        return finish_v2_load(data, db, warnings);
    }
    if candidates
        .iter()
        .any(|candidate| candidate.2 != "state.backup.json")
    {
        candidates.retain(|candidate| candidate.2 != "state.backup.json");
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let (_, _, name, state) = candidates.remove(0);
    if name != "state.json" || !errors.is_empty() {
        warnings.push(tr!(
            "State restored from {name}. Please review your profiles and mod order.",
            "Состояние восстановлено из {name}. Проверьте профили и порядок модов.",
            name = name
        ));
    }
    match state {
        LoadedState::V2(db) => finish_v2_load(data, db, warnings),
        LoadedState::V1(mut legacy) => {
            legacy.normalize();
            let library = library_dir_for_settings(data, &legacy.settings);
            recover_legacy_orphans(&library, &mut legacy, &mut warnings)?;
            legacy.normalize();
            let db = migrate_v1(data, legacy, &mut warnings)?;
            Ok((db, warnings))
        }
    }
}

/// Read-only loader used by CLI dry-runs: never writes state, metadata or
/// profile files and never creates the data directory.
pub fn load_read_only(data: &Path, _mods: &Path) -> Result<(Db, ProfileData, Vec<String>)> {
    if journal_path(data).is_file() {
        bail!("{}", migration_pending_message());
    }
    let mut candidates = Vec::new();
    let mut errors = Vec::new();
    for (priority, name) in ["state.json", "state.recovery.json", "state.backup.json"]
        .iter()
        .enumerate()
    {
        let path = data.join(name);
        if !path.try_exists()? {
            continue;
        }
        match std::fs::read(&path)
            .map_err(anyhow::Error::from)
            .and_then(|bytes| decode_candidate(&bytes))
        {
            Ok(state) => candidates.push((
                std::fs::metadata(&path)?.modified()?,
                std::cmp::Reverse(priority),
                *name,
                state,
            )),
            Err(e) => errors.push(format!("{name}: {e:#}")),
        }
    }
    if candidates.is_empty() {
        if !errors.is_empty() {
            bail!(
                "{}\n{}",
                tr!(
                    "No readable state found. Files have been left unchanged; please check your backup.",
                    "Читаемое состояние не найдено. Файлы не изменены; проверьте резервную копию."
                ),
                errors.join("\n")
            );
        }
        return Ok((Db::default(), ProfileData::default(), Vec::new()));
    }
    if candidates
        .iter()
        .any(|candidate| candidate.2 != "state.backup.json")
    {
        candidates.retain(|candidate| candidate.2 != "state.backup.json");
    }
    candidates.sort_by(|a, b| b.0.cmp(&a.0).then(b.1.cmp(&a.1)));
    let (_, _, name, state) = candidates.remove(0);
    let mut warnings = Vec::new();
    if name != "state.json" || !errors.is_empty() {
        warnings.push(tr!(
            "State restored from {name}. Please review your profiles and mod order.",
            "Состояние восстановлено из {name}. Проверьте профили и порядок модов.",
            name = name
        ));
    }
    match state {
        LoadedState::V2(mut db) => {
            db.normalize();
            let library = library_dir(data, &db);
            let scan = library::scan_read_only(&library, &db.mods)?;
            let known = library::all_folder_names(&scan);
            warnings.extend(scan.warnings);
            db.mods = scan.mods;
            let root = profiles::profiles_root(data);
            let names = profiles::scan_profiles(&root);
            if !names.is_empty() && !names.iter().any(|n| n == &db.active_profile) {
                db.active_profile = names[0].clone();
            }
            let profile = if names.iter().any(|n| n == &db.active_profile) {
                profiles::load_profile_read_only(&root, &db.active_profile, &known)?
            } else {
                ProfileData::default()
            };
            Ok((db, profile, warnings))
        }
        LoadedState::V1(_) => bail!("{}", migration_pending_message()),
    }
}

fn finish_v2_load(data: &Path, mut db: Db, mut warnings: Vec<String>) -> Result<(Db, Vec<String>)> {
    db.normalize();
    let library = library_dir(data, &db);
    let backup_dir = data.join("meta-ini-backups");
    let scan = library::scan_with_backup(&library, &db.mods, Some(&backup_dir))?;
    let known = library::all_folder_names(&scan);
    warnings.extend(scan.warnings);
    db.mods = scan.mods;
    let root = profiles::profiles_root(data);
    profiles::ensure_default_profile(&root)?;
    let names = profiles::scan_profiles(&root);
    if !names.is_empty() && !names.iter().any(|name| name == &db.active_profile) {
        db.active_profile = names[0].clone();
    }
    for name in &names {
        profiles::load_profile(&root, name, &known)?;
    }
    Ok((db, warnings))
}

fn recover_legacy_orphans(
    library: &Path,
    legacy: &mut LegacyDb,
    warnings: &mut Vec<String>,
) -> Result<()> {
    if !library.is_dir() {
        return Ok(());
    }
    let valid_id = |id: &str| {
        !id.is_empty()
            && id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || c == b'-' || c == b'_')
    };
    let mut dirs = std::fs::read_dir(library)?.collect::<std::io::Result<Vec<_>>>()?;
    dirs.sort_by_key(|d| d.file_name());
    for dir in dirs {
        let id = dir.file_name().to_string_lossy().into_owned();
        if !dir.file_type()?.is_dir() || !valid_id(&id) || legacy.mods.iter().any(|m| m.id == id) {
            continue;
        }
        let files = dir.path().join("files");
        if !files.is_dir() || std::fs::read_dir(&files)?.next().is_none() {
            continue;
        }
        let entry = std::fs::read(dir.path().join("mod.json"))
            .ok()
            .and_then(|bytes| serde_json::from_slice::<ModEntry>(&bytes).ok())
            .filter(|entry| entry.id == id);
        let entry = entry.unwrap_or_else(|| {
            let analysis = crate::layout::analyze(&files);
            ModEntry {
                id: id.clone(),
                name: analysis
                    .name
                    .unwrap_or_else(|| format!("Recovered mod {}", &id[..id.len().min(8)])),
                version: analysis.version,
                author: analysis.author,
                summary: None,
                category: None,
                notes: String::new(),
                installed_at: now(),
                updated_at: now(),
                archive_name: None,
                nexus: None,
                picture_url: None,
                needs_setup: !analysis.layout.groups.is_empty(),
                layout: analysis.layout,
                root_layout: false,
                selection: Default::default(),
                excluded_files: Default::default(),
                dll_targets: Default::default(),
                forced_files: Default::default(),
                forced_dirs: Default::default(),
                generated_from: None,
                fixed_targets: Default::default(),
                update: None,
            }
        });
        warnings.push(tr!(
            "Mod “{}” recovered from the library (disabled).",
            "Мод «{}» восстановлен из библиотеки (отключён).",
            entry.name
        ));
        legacy.mods.push(entry);
    }
    Ok(())
}

fn sanitize_profile_folder_name(name: &str) -> String {
    if name.trim().is_empty() {
        return "mod".into();
    }
    library::safe_mod_folder_name(name)
}

fn rewrite_tool_path(value: &str, library: &Path, mods: &[(String, String)]) -> String {
    let mut libraries = vec![library.to_path_buf()];
    if let Ok(canonical) = library.canonicalize() {
        if canonical != library {
            libraries.push(canonical);
        }
    }
    for lib in libraries {
        for (old_id, new_name) in mods {
            let old_prefix = lib.join(old_id).join("files");
            if let Ok(relative) = Path::new(value).strip_prefix(&old_prefix) {
                let new_prefix = lib.join(new_name);
                let rewritten = if relative.as_os_str().is_empty() {
                    new_prefix
                } else {
                    new_prefix.join(relative)
                };
                return rewritten.to_string_lossy().into_owned();
            }
        }
    }
    value.to_string()
}

fn rollback_failure(error: anyhow::Error, rollback_error: anyhow::Error) -> anyhow::Error {
    let detail = format!("{rollback_error:#}");
    error.context(tr!(
        "Rolling back the failed layout migration failed: {detail}",
        "Откат неудачной миграции раскладки не удался: {detail}",
        detail = detail
    ))
}

fn migration_pending_message() -> String {
    tr!(
        "A layout migration is pending; start S2MM normally once before using dry-run.",
        "Ожидается миграция раскладки; один раз запустите S2MM обычным способом перед пробным запуском."
    )
}

fn migrate_v1(
    data: &Path,
    legacy: LegacyDb,
    warnings: &mut Vec<String>,
) -> Result<Db> {
    let library = library_dir_for_settings(data, &legacy.settings);
    std::fs::create_dir_all(&library)?;
    write_json(&data.join("state.v1.backup.json"), &legacy)?;
    let mut legacy = legacy;
    let mut skipped_containers = Vec::new();
    legacy.mods.retain(|entry| {
        let container = library.join(&entry.id);
        if !is_safe_library_child(&library, &container) {
            warnings.push(tr!(
                "Skipped v1 mod “{}” with an unsafe folder name.",
                "Пропущен мод v1 «{}» с недопустимым именем папки.",
                entry.name
            ));
            return false;
        }
        let has_files = container.join("files").is_dir();
        if !has_files {
            warnings.push(tr!(
                "Skipped v1 mod “{}” without a files folder.",
                "Пропущен мод v1 «{}» без папки files.",
                entry.name
            ));
            if container.is_dir() {
                skipped_containers.push(container.to_string_lossy().into_owned());
            }
        }
        has_files
    });

    let mut taken_folders = library::existing_folder_names(&library);
    let mut mod_map: Vec<(String, String)> = Vec::new();
    for entry in &legacy.mods {
        let base = library::safe_mod_folder_name(&entry.name);
        let new_name = storage_format::unique_folder_name(&base, &taken_folders);
        taken_folders.insert(new_name.clone());
        mod_map.push((entry.id.clone(), new_name));
    }
    let mod_lookup: std::collections::BTreeMap<String, String> = mod_map.iter().cloned().collect();

    let profiles_root = profiles::profiles_root(data);
    std::fs::create_dir_all(&profiles_root)?;
    let mut taken_profiles: BTreeSet<String> = std::fs::read_dir(&profiles_root)
        .map(|entries| {
            entries
                .flatten()
                .filter_map(|entry| entry.file_name().to_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut profile_map: Vec<(String, String)> = Vec::new();
    for profile in &legacy.profiles {
        let base = sanitize_profile_folder_name(&profile.name);
        let new_name = storage_format::unique_folder_name(&base, &taken_profiles);
        taken_profiles.insert(new_name.clone());
        if new_name != profile.name {
            warnings.push(tr!(
                "Profile “{}” was created as “{}” to keep its folder name valid and unique.",
                "Профиль «{}» создан как «{}», чтобы имя папки было допустимым и уникальным.",
                profile.name,
                new_name
            ));
        }
        profile_map.push((profile.id.clone(), new_name));
    }
    let profile_lookup: std::collections::BTreeMap<String, String> =
        profile_map.iter().cloned().collect();

    let mod_records: Vec<JournalMod> = mod_map
        .iter()
        .map(|(old_id, new_name)| {
            let old_dir = library.join(old_id);
            let old_files = old_dir.join("files");
            let new_folder = library.join(new_name);
            let meta_original = std::fs::read(old_files.join("meta.ini")).ok();
            JournalMod {
                old_id: old_id.clone(),
                new_name: new_name.clone(),
                old_files: old_files.to_string_lossy().into_owned(),
                new_folder: new_folder.to_string_lossy().into_owned(),
                meta_written: true,
                meta_existed: meta_original.is_some(),
                meta_original,
            }
        })
        .collect();
    let mut archived = Vec::new();
    for (from, to) in [
        ("state.recovery.json", "state.v1.recovery.json"),
        ("state.backup.json", "state.v1.state-backup.json"),
    ] {
        if data.join(from).is_file() {
            archived.push(JournalArchive {
                from: from.into(),
                to: to.into(),
            });
        }
    }
    let created_profiles: Vec<String> = profile_map.iter().map(|(_, new)| new.clone()).collect();
    let journal = MigrationJournal {
        version: 1,
        library: library.to_string_lossy().into_owned(),
        mods: mod_records,
        created_profiles,
        archived,
        skipped_containers,
    };
    let journal_file = journal_path(data);
    write_json(&journal_file, &journal)?;

    let backup_dir = data.join("meta-ini-backups");
    let built: Result<Db> = (|| {
        for record in &journal.mods {
            let old_files = PathBuf::from(&record.old_files);
            let new_folder = PathBuf::from(&record.new_folder);
            if old_files.is_dir() {
                if new_folder.exists() {
                    bail!(tr!(
                        "Migration target folder already exists: {path}",
                        "Целевая папка миграции уже существует: {path}",
                        path = new_folder.display()
                    ));
                }
                crate::util::move_path(&old_files, &new_folder)?;
            } else if !new_folder.exists() {
                std::fs::create_dir_all(&new_folder)?;
            }
        }
        let mut new_mods = Vec::new();
        for entry in &legacy.mods {
            let new_name = mod_lookup
                .get(&entry.id)
                .cloned()
                .expect("every legacy mod has a folder mapping");
            let mut migrated = entry.clone();
            migrated.id = new_name.clone();
            migrated.name = new_name.clone();
            migrated.generated_from = migrated
                .generated_from
                .as_ref()
                .and_then(|old| mod_lookup.get(old).cloned());
            let meta_path = library.join(&new_name).join("meta.ini");
            match library::write_meta_with_backup(&meta_path, &migrated, Some(&backup_dir))? {
                Some(warning) => warnings.push(warning),
                None => {}
            }
            new_mods.push(migrated);
        }
        let mut tools = legacy.tools.clone();
        for tool in &mut tools {
            tool.path = rewrite_tool_path(&tool.path, &library, &mod_map);
            if let Some(work_dir) = &tool.work_dir {
                tool.work_dir = Some(rewrite_tool_path(work_dir, &library, &mod_map));
            }
        }
        for profile in &legacy.profiles {
            let new_name = profile_lookup
                .get(&profile.id)
                .cloned()
                .expect("every legacy profile has a folder mapping");
            let mut entries: Vec<ProfileEntry> = Vec::new();
            for old_mod in &profile.mods {
                let Some(id) = mod_lookup.get(&old_mod.id) else {
                    continue;
                };
                entries.push(ProfileEntry::Mod {
                    id: id.clone(),
                    enabled: old_mod.enabled,
                });
            }
            profiles::create_profile(&profiles_root, &new_name, entries, None)?;
        }
        let active_profile = profile_lookup
            .get(&legacy.active_profile)
            .cloned()
            .or_else(|| profile_map.first().map(|(_, new)| new.clone()))
            .unwrap_or_else(|| "Default".into());
        let mut db = Db {
            version: 2,
            settings: legacy.settings.clone(),
            mods: new_mods,
            active_profile,
            tools,
        };
        db.normalize();
        Ok(db)
    })();
    let db = match built {
        Ok(db) => db,
        Err(error) => {
            let rollback = rollback_migration(data, &journal, &journal_file);
            return match rollback {
                Ok(()) => Err(error),
                Err(rollback_error) => Err(rollback_failure(error, rollback_error)),
            };
        }
    };
    // Commit point: archive v1 fixed recovery names, then write v2 primary.
    if let Err(error) = archive_candidates(data, &journal.archived)
        .and_then(|_| write_json(&data.join("state.json"), &db))
    {
        let rollback = rollback_migration(data, &journal, &journal_file);
        return match rollback {
            Ok(()) => Err(error),
            Err(rollback_error) => Err(rollback_failure(error, rollback_error)),
        };
    }
    finish_migration_cleanup(data, &journal, &journal_file, warnings)?;
    Ok(db)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::ModEntry;

    fn temp() -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("s2mm-recovery-{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn legacy_entry(id: &str, name: &str) -> ModEntry {
        serde_json::from_value(serde_json::json!({
            "id": id,
            "name": name,
            "version": "1.2",
            "author": null,
            "summary": null,
            "installedAt": 7,
            "updatedAt": 8,
            "archiveName": "Original archive.zip",
            "nexus": { "gameDomain": "stalker2heartofchornobyl", "modId": 42, "fileId": 7 },
            "pictureUrl": null,
            "notes": "Keep my notes",
            "selection": { "g0": ["choice"] },
            "layout": { "root": "", "fomod": false, "base": [], "groups": [] }
        }))
        .unwrap()
    }

    fn legacy_state() -> LegacyDb {
        LegacyDb {
            version: 1,
            settings: Settings::default(),
            mods: vec![legacy_entry("aaa", "Mod A"), legacy_entry("bbb", "Mod B")],
            profiles: vec![
                LegacyProfile {
                    id: "p1".into(),
                    name: "Main".into(),
                    mods: vec![
                        LegacyProfileMod {
                            id: "aaa".into(),
                            enabled: true,
                        },
                        LegacyProfileMod {
                            id: "bbb".into(),
                            enabled: false,
                        },
                    ],
                },
                LegacyProfile {
                    id: "p2".into(),
                    name: "Second".into(),
                    mods: vec![
                        LegacyProfileMod {
                            id: "aaa".into(),
                            enabled: false,
                        },
                        LegacyProfileMod {
                            id: "bbb".into(),
                            enabled: true,
                        },
                    ],
                },
            ],
            active_profile: "p1".into(),
            tools: vec![
                Tool {
                    id: "t1".into(),
                    name: "Tool".into(),
                    path: "/default/mods/aaa/files/ModA_P.pak".into(),
                    args: String::new(),
                    work_dir: Some("/default/mods/bbb/files".into()),
                    hidden: false,
                },
                Tool {
                    id: "t2".into(),
                    name: "Virtual".into(),
                    path: "Stalker2/Tools/x.exe".into(),
                    args: String::new(),
                    work_dir: None,
                    hidden: false,
                },
            ],
        }
    }

    fn write_v1_fixture(data: &Path, state: &LegacyDb, library: &Path) {
        std::fs::create_dir_all(library.join("aaa/files")).unwrap();
        std::fs::write(library.join("aaa/files/ModA_P.pak"), b"a").unwrap();
        std::fs::create_dir_all(library.join("bbb/files")).unwrap();
        std::fs::write(library.join("bbb/files/ModB_P.pak"), b"b").unwrap();
        write_json(&data.join("state.json"), state).unwrap();
    }

    #[test]
    fn fresh_empty_state_creates_v2_and_default_profile_without_migration() {
        let data = temp();
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(db.version, 2);
        assert_eq!(db.active_profile, "Default");
        assert!(db.mods.is_empty());
        assert!(warnings.is_empty(), "{warnings:?}");
        let profiles_root = data.join("profiles");
        assert_eq!(profiles::scan_profiles(&profiles_root), vec!["Default"]);
        assert_eq!(
            std::fs::read_to_string(profiles_root.join("Default/modlist.txt")).unwrap(),
            format!("{}\r\n", storage_format::MODLIST_HEADER)
        );
        assert!(!data.join("state.v1.backup.json").exists());
        assert!(!data.join("layout-migration.json").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v1_migration_moves_content_creates_profiles_and_rewrites_links() {
        let data = temp();
        let library = data.join("mods");
        let state = legacy_state();
        write_v1_fixture(&data, &state, &library);
        let mut b = state.mods[1].clone();
        b.generated_from = Some("aaa".into());
        let mut state = state;
        state.mods[1] = b;
        state.tools[0].path = library
            .join("aaa/files/ModA_P.pak")
            .to_string_lossy()
            .into_owned();
        state.tools[0].work_dir = Some(library.join("bbb/files").to_string_lossy().into_owned());
        write_json(&data.join("state.json"), &state).unwrap();
        write_json(
            &data.join("downloads.json"),
            &serde_json::json!([
                { "id": "d1", "fileName": "x.zip", "modId": 0, "fileId": 0,
                  "modName": null, "version": null, "received": 1, "total": 1,
                  "state": "done", "error": null, "path": "x", "startedAt": 1,
                  "replace": "aaa" }
            ]),
        )
        .unwrap();
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(db.version, 2);
        assert_eq!(db.active_profile, "Main");
        assert_eq!(db.mods.len(), 2);
        assert_eq!(db.mods[0].id, "Mod A");
        assert_eq!(db.mods[0].name, "Mod A");
        assert_eq!(db.mods[1].id, "Mod B");
        assert_eq!(db.mods[1].generated_from.as_deref(), Some("Mod A"));
        assert!(library.join("Mod A/ModA_P.pak").is_file());
        assert!(library.join("Mod B/ModB_P.pak").is_file());
        assert!(!library.join("Mod A/files").exists());
        assert!(!library.join("aaa").exists());
        assert!(!library.join("bbb").exists());
        let meta_a = std::fs::read_to_string(library.join("Mod A/meta.ini")).unwrap();
        assert!(meta_a.contains("modid=42"), "{meta_a}");
        assert!(meta_a.contains("version=1.2"), "{meta_a}");
        assert!(meta_a.contains("notes=Keep my notes"), "{meta_a}");
        assert!(
            meta_a.contains("installationFile=Original archive.zip"),
            "{meta_a}"
        );
        // Tools that pointed into the old library files root follow the move.
        assert_eq!(
            db.tools[0].path,
            library.join("Mod A/ModA_P.pak").to_string_lossy()
        );
        assert_eq!(
            db.tools[0].work_dir.as_deref(),
            Some(library.join("Mod B").to_string_lossy().as_ref())
        );
        assert_eq!(db.tools[1].path, "Stalker2/Tools/x.exe");
        // Profiles are folders in priority order (modlist file order is reversed).
        let profiles_root = data.join("profiles");
        assert_eq!(
            profiles::scan_profiles(&profiles_root),
            vec!["Main", "Second"]
        );
        let main = std::fs::read_to_string(profiles_root.join("Main/modlist.txt")).unwrap();
        assert_eq!(
            main,
            format!("{}\r\n-Mod B\r\n+Mod A\r\n", storage_format::MODLIST_HEADER)
        );
        let main_data = profiles::load_profile(
            &profiles_root,
            "Main",
            &BTreeSet::from(["Mod A".to_string(), "Mod B".to_string()]),
        )
        .unwrap();
        assert_eq!(
            main_data.entries,
            vec![
                ProfileEntry::Mod {
                    id: "Mod A".into(),
                    enabled: true
                },
                ProfileEntry::Mod {
                    id: "Mod B".into(),
                    enabled: false
                },
            ]
        );
        // Backup, archived candidates and committed v2 state.
        let backup: Value =
            serde_json::from_slice(&std::fs::read(data.join("state.v1.backup.json")).unwrap())
                .unwrap();
        assert_eq!(backup["version"], 1);
        assert_eq!(backup["activeProfile"], "p1");
        assert_eq!(backup["profiles"].as_array().unwrap().len(), 2);
        assert_eq!(backup["mods"][0]["id"], "aaa");
        let state_value: Value =
            serde_json::from_slice(&std::fs::read(data.join("state.json")).unwrap()).unwrap();
        assert_eq!(state_value["version"], 2);
        assert!(state_value.get("profiles").is_none());
        assert_eq!(state_value["activeProfile"], "Main");
        assert!(data.join("state.recovery.json").is_file());
        assert!(!data.join("layout-migration.json").exists());
        let downloads: Value =
            serde_json::from_slice(&std::fs::read(data.join("downloads.json")).unwrap()).unwrap();
        assert_eq!(downloads[0]["replace"], "Mod A");
        // Loading again is a clean v2 no-op.
        let (again, again_warnings) = load(&data, &data.join("mods")).unwrap();
        assert!(again_warnings.is_empty());
        assert_eq!(again.mods.len(), 2);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v1_migration_supports_custom_library_and_collision_sanitization() {
        let data = temp();
        let custom = data.join("custom-library");
        std::fs::create_dir_all(custom.join("id1/files")).unwrap();
        std::fs::write(custom.join("id1/files/A_P.pak"), b"a").unwrap();
        std::fs::create_dir_all(custom.join("id2/files")).unwrap();
        std::fs::write(custom.join("id2/files/B_P.pak"), b"b").unwrap();
        let mut state = legacy_state();
        state.settings.library_dir = Some(custom.to_string_lossy().into_owned());
        state.mods[0].id = "id1".into();
        state.mods[0].name = "Bad/Name".into();
        state.mods[1].id = "id2".into();
        state.mods[1].name = "Bad/Name".into();
        state.profiles[0].id = "p1".into();
        state.profiles[0].name = "Pack".into();
        state.profiles[1].id = "p2".into();
        state.profiles[1].name = "pack".into();
        for p in &mut state.profiles {
            for m in &mut p.mods {
                if m.id == "aaa" {
                    m.id = "id1".into();
                }
                if m.id == "bbb" {
                    m.id = "id2".into();
                }
            }
        }
        state.tools[0].path = custom
            .join("id1/files/A_P.pak")
            .to_string_lossy()
            .into_owned();
        state.tools[0].work_dir = Some(custom.join("id2/files").to_string_lossy().into_owned());
        write_json(&data.join("state.json"), &state).unwrap();
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(
            db.settings.library_dir.as_deref(),
            Some(custom.to_string_lossy().as_ref())
        );
        let ids: Vec<&str> = db.mods.iter().map(|m| m.id.as_str()).collect();
        assert_eq!(ids, vec!["BadName", "BadName (2)"]);
        assert!(custom.join("BadName/A_P.pak").is_file());
        assert!(custom.join("BadName (2)/B_P.pak").is_file());
        assert!(db.tools[0]
            .path
            .starts_with(custom.join("BadName").to_string_lossy().as_ref()));
        let profile_names = profiles::scan_profiles(&data.join("profiles"));
        assert_eq!(profile_names, vec!["Pack", "pack (2)"]);
        assert!(warnings.iter().any(|w| w.contains("pack")), "{warnings:?}");
        assert!(!data.join("mods/BadName").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v1_recovery_candidate_migrates_recovered_orphans_and_archives_candidates() {
        let data = temp();
        let library = data.join("mods");
        let mut state = legacy_state();
        state.profiles[0].name = "Recovered".into();
        write_v1_fixture(&data, &state, &library);
        // Orphan folder with mod.json metadata and a v1 library container.
        let orphan = library.join("orphan");
        std::fs::create_dir_all(orphan.join("files")).unwrap();
        std::fs::write(orphan.join("files/Orphan_P.pak"), b"o").unwrap();
        let mut orphan_entry = legacy_entry("orphan", "Orphan Mod");
        orphan_entry.layout = Default::default();
        write_json(&orphan.join("mod.json"), &orphan_entry).unwrap();
        std::fs::write(data.join("state.json"), b"{broken").unwrap();
        // Recovery snapshot plus backup snapshot both hold valid v1 states.
        write_json(&data.join("state.recovery.json"), &state).unwrap();
        write_json(&data.join("state.backup.json"), &state).unwrap();
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert!(
            warnings.iter().any(|w| w.contains("Orphan Mod")),
            "{warnings:?}"
        );
        assert!(
            warnings.iter().any(|w| w.contains("state.recovery.json")),
            "{warnings:?}"
        );
        assert!(db.find_mod("Orphan Mod").is_some());
        assert!(library.join("Orphan Mod/Orphan_P.pak").is_file());
        assert!(data.join("state.v1.recovery.json").is_file());
        assert!(data.join("state.v1.state-backup.json").is_file());
        let backup: Value =
            serde_json::from_slice(&std::fs::read(data.join("state.v1.backup.json")).unwrap())
                .unwrap();
        assert_eq!(
            backup["mods"].as_array().unwrap().len(),
            3,
            "backup includes recovered orphan"
        );
        assert_eq!(backup["profiles"][0]["name"], "Recovered");
        // v2 recovery primary is valid after commit.
        let recovery =
            decode_candidate(&std::fs::read(data.join("state.recovery.json")).unwrap()).unwrap();
        assert!(matches!(recovery, LoadedState::V2(_)));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn interrupted_migration_rolls_back_and_next_load_resumes() {
        let data = temp();
        let library = data.join("mods");
        let state = legacy_state();
        write_v1_fixture(&data, &state, &library);
        write_json(&data.join("state.v1.backup.json"), &state).unwrap();
        // Simulate a crash after moving aaa/files and creating the profile.
        let new_folder = library.join("Mod A");
        std::fs::rename(library.join("aaa/files"), &new_folder).unwrap();
        std::fs::write(new_folder.join("meta.ini"), "[General]\r\nversion=1.2\r\n").unwrap();
        std::fs::create_dir_all(library.join("aaa")).unwrap();
        write_json(&library.join("aaa/mod.json"), &state.mods[0]).unwrap();
        let profiles_root = data.join("profiles");
        profiles::create_profile(
            &profiles_root,
            "Main",
            vec![ProfileEntry::Mod {
                id: "Mod A".into(),
                enabled: true,
            }],
            None,
        )
        .unwrap();
        let journal = MigrationJournal {
            version: 1,
            library: library.to_string_lossy().into_owned(),
            mods: vec![JournalMod {
                old_id: "aaa".into(),
                new_name: "Mod A".into(),
                old_files: library.join("aaa/files").to_string_lossy().into_owned(),
                new_folder: new_folder.to_string_lossy().into_owned(),
                meta_written: true,
                meta_existed: false,
                meta_original: None,
            }],
            created_profiles: vec!["Main".into()],
            archived: Vec::new(),
            skipped_containers: Vec::new(),
        };
        write_json(&data.join("layout-migration.json"), &journal).unwrap();
        let error = load(&data, &data.join("mods")).unwrap_err();
        assert!(format!("{error:#}").contains("restored"), "{error:#}");
        // Rolled back to v1.
        assert!(library.join("aaa/files/ModA_P.pak").is_file());
        assert!(!new_folder.exists());
        assert!(!library.join("aaa/files/meta.ini").exists());
        assert!(!profiles_root.join("Main").exists());
        assert!(data.join("state.v1.backup.json").is_file());
        assert!(!data.join("layout-migration.json").exists());
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(data.join("state.json")).unwrap())
                .unwrap()["version"],
            1
        );
        // Next load retries and succeeds.
        let (db, _) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(db.version, 2);
        assert!(library.join("Mod A/ModA_P.pak").is_file());
        assert!(profiles_root.join("Main/modlist.txt").is_file());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn committed_migration_journal_finishes_cleanup_on_startup() {
        let data = temp();
        let library = data.join("mods");
        let new_folder = library.join("Mod A");
        std::fs::create_dir_all(&new_folder).unwrap();
        std::fs::write(new_folder.join("ModA_P.pak"), b"a").unwrap();
        // Old v1 container still has mod.json.
        let old_dir = library.join("aaa");
        std::fs::create_dir_all(&old_dir).unwrap();
        std::fs::write(old_dir.join("mod.json"), b"{}").unwrap();
        let db = Db {
            version: 2,
            settings: Settings::default(),
            mods: vec![legacy_entry("Mod A", "Mod A")],
            active_profile: "Main".into(),
            tools: Vec::new(),
        };
        write_json(&data.join("state.json"), &db).unwrap();
        write_json(
            &data.join("downloads.json"),
            &serde_json::json!([{ "replace": "aaa" }]),
        )
        .unwrap();
        let journal = MigrationJournal {
            version: 1,
            library: library.to_string_lossy().into_owned(),
            mods: vec![JournalMod {
                old_id: "aaa".into(),
                new_name: "Mod A".into(),
                old_files: library.join("aaa/files").to_string_lossy().into_owned(),
                new_folder: new_folder.to_string_lossy().into_owned(),
                meta_written: true,
                meta_existed: false,
                meta_original: None,
            }],
            created_profiles: vec!["Main".into()],
            archived: Vec::new(),
            skipped_containers: Vec::new(),
        };
        write_json(&data.join("layout-migration.json"), &journal).unwrap();
        let (loaded, _) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(loaded.mods[0].id, "Mod A");
        assert!(!old_dir.exists());
        assert!(!data.join("layout-migration.json").exists());
        assert!(data.join("state.recovery.json").is_file());
        let downloads: Value =
            serde_json::from_slice(&std::fs::read(data.join("downloads.json")).unwrap()).unwrap();
        assert_eq!(downloads[0]["replace"], "Mod A");
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v2_load_scans_library_normalizes_profiles_and_drops_missing_mods() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(library.join("Fresh")).unwrap();
        std::fs::write(library.join("Fresh/Fresh_P.pak"), b"f").unwrap();
        let mut gone = legacy_entry("Gone", "Gone");
        gone.layout = Default::default();
        let db = Db {
            version: 2,
            settings: Settings::default(),
            mods: vec![gone],
            active_profile: "Missing".into(),
            tools: Vec::new(),
        };
        write_json(&data.join("state.json"), &db).unwrap();
        profiles::create_profile(&data.join("profiles"), "Pack", Vec::new(), None).unwrap();
        let (loaded, _) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(loaded.active_profile, "Pack");
        assert_eq!(loaded.mods.len(), 1);
        assert_eq!(loaded.mods[0].id, "Fresh");
        let profile = profiles::load_profile(
            &data.join("profiles"),
            "Pack",
            &BTreeSet::from(["Fresh".to_string()]),
        )
        .unwrap();
        assert_eq!(
            profile.entries,
            vec![ProfileEntry::Mod {
                id: "Fresh".into(),
                enabled: false
            }]
        );
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn save_validates_folder_names_and_never_writes_mod_json() {
        let data = temp();
        let mut db = Db::default();
        db.mods.push(legacy_entry("bad/name", "bad/name"));
        assert!(save(&data, &db).is_err());
        assert!(!data.join("state.json").exists());

        let mut db = Db::default();
        let mut entry = legacy_entry("Good Mod", "Good Mod");
        entry.layout = Default::default();
        db.mods.push(entry);
        save(&data, &db).unwrap();
        assert!(data.join("state.json").is_file());
        assert!(!data.join("mods/Good Mod/mod.json").exists());
        let saved: Value =
            serde_json::from_slice(&std::fs::read(data.join("state.json")).unwrap()).unwrap();
        assert_eq!(saved["version"], 2);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn failed_primary_write_keeps_current_settings_in_recovery() {
        let dir = temp();
        std::fs::create_dir(dir.join("state.json")).unwrap();
        let mut db = Db::default();
        db.settings.launch_args = "-saved-in-recovery".into();
        assert!(save(&dir, &db).is_err());
        let recovered: Db = crate::util::read_json(&dir.join("state.recovery.json")).unwrap();
        assert_eq!(recovered.settings.launch_args, "-saved-in-recovery");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn language_setting_is_canonicalized_on_load() {
        let dir = temp();
        let mut db = Db::default();
        db.settings.language = "de".into();
        save(&dir, &db).unwrap();
        let (restored, _) = load(&dir, &dir.join("mods")).unwrap();
        assert_eq!(restored.settings.language, "en");

        for (stored, expected) in [("auto", "auto"), ("ru", "ru"), (" RU ", "ru"), ("En", "en")] {
            db.settings.language = stored.into();
            save(&dir, &db).unwrap();
            let (restored, _) = load(&dir, &dir.join("mods")).unwrap();
            assert_eq!(restored.settings.language, expected, "stored {stored:?}");
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn corrupt_primary_restores_v2_from_recovery_and_keeps_profiles() {
        let dir = temp();
        let mut db = Db::default();
        db.settings.language = "en".into();
        db.active_profile = "My profile".into();
        crate::util::write_json(&dir.join("state.recovery.json"), &db).unwrap();
        profiles::create_profile(&dir.join("profiles"), "My profile", Vec::new(), None).unwrap();
        std::fs::write(dir.join("state.json"), b"{broken").unwrap();
        let (restored, warnings) = load(&dir, &dir.join("mods")).unwrap();
        assert_eq!(restored.settings.language, "en");
        assert_eq!(restored.active_profile, "My profile");
        assert!(profiles::scan_profiles(&dir.join("profiles")).contains(&"My profile".to_string()));
        assert!(!warnings.is_empty());
        assert_eq!(std::fs::read(dir.join("state.json")).unwrap(), b"{broken");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn invalid_snapshots_never_reset_to_empty_state() {
        let dir = temp();
        std::fs::write(dir.join("state.json"), b"{broken").unwrap();
        std::fs::write(dir.join("state.recovery.json"), b"[]").unwrap();
        assert!(load(&dir, &dir.join("mods")).is_err());
        assert_eq!(std::fs::read(dir.join("state.json")).unwrap(), b"{broken");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn missing_primary_uses_saved_recovery_instead_of_defaults() {
        let dir = temp();
        let mut db = Db::default();
        db.settings.launch_args = "-recover-me".into();
        crate::util::write_json(&dir.join("state.recovery.json"), &db).unwrap();
        let (restored, _) = load(&dir, &dir.join("mods")).unwrap();
        assert_eq!(restored.settings.launch_args, "-recover-me");
        std::fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn v1_migration_backs_up_invalid_root_meta_ini() {
        let data = temp();
        let library = data.join("mods");
        let state = legacy_state();
        write_v1_fixture(&data, &state, &library);
        std::fs::write(library.join("aaa/files/meta.ini"), b"\0bad").unwrap();
        let (_, warnings) = load(&data, &data.join("mods")).unwrap();
        assert!(warnings.iter().any(|w| w.contains("meta.ini")), "{warnings:?}");
        let backups: Vec<_> = std::fs::read_dir(data.join("meta-ini-backups"))
            .unwrap()
            .flatten()
            .collect();
        assert_eq!(backups.len(), 1);
        let meta = std::fs::read_to_string(library.join("Mod A/meta.ini")).unwrap();
        assert!(meta.contains("[General]"), "{meta}");
        assert!(meta.contains("version=1.2"), "{meta}");
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn read_only_v1_refuses_with_migration_pending_without_writing() {
        let data = temp();
        let library = data.join("mods");
        let state = legacy_state();
        write_v1_fixture(&data, &state, &library);
        let before = std::fs::read(data.join("state.json")).unwrap();
        let error = load_read_only(&data, &data.join("mods")).unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("migration") || message.contains("миграц"),
            "{message}"
        );
        assert_eq!(std::fs::read(data.join("state.json")).unwrap(), before);
        assert!(!data.join("state.v1.backup.json").exists());
        assert!(!data.join("layout-migration.json").exists());
        assert!(!data.join("profiles").exists());
        assert!(!library.join("aaa/meta.ini").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn read_only_v2_loads_without_writing_metadata_profiles_or_state() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(library.join("Mod")).unwrap();
        std::fs::write(library.join("Mod/file.txt"), b"content").unwrap();
        std::fs::write(library.join("readme.txt"), b"stray").unwrap();
        let db = Db {
            version: 2,
            settings: Settings::default(),
            mods: vec![legacy_entry("Mod", "Mod")],
            active_profile: "Default".into(),
            tools: Vec::new(),
        };
        write_json(&data.join("state.json"), &db).unwrap();
        let profiles_root = profiles::profiles_root(&data);
        profiles::create_profile(&profiles_root, "Default", Vec::new(), None).unwrap();
        let state_before = std::fs::read(data.join("state.json")).unwrap();
        let modlist_before = std::fs::read(profiles_root.join("Default/modlist.txt")).unwrap();
        let (loaded, profile, _) = load_read_only(&data, &data.join("mods")).unwrap();
        assert_eq!(loaded.mods.len(), 1);
        assert_eq!(loaded.mods[0].id, "Mod");
        assert_eq!(
            profile.entries,
            vec![ProfileEntry::Mod {
                id: "Mod".into(),
                enabled: false
            }]
        );
        assert_eq!(std::fs::read(data.join("state.json")).unwrap(), state_before);
        assert_eq!(
            std::fs::read(profiles_root.join("Default/modlist.txt")).unwrap(),
            modlist_before
        );
        assert!(
            !library.join("Mod/meta.ini").exists(),
            "read-only v2 load must not write meta.ini"
        );
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v1_migration_skips_folderless_state_mods() {
        let data = temp();
        let library = data.join("mods");
        let mut state = legacy_state();
        state.mods.push(legacy_entry("ghost", "Ghost"));
        state.profiles[0].mods.push(LegacyProfileMod {
            id: "ghost".into(),
            enabled: true,
        });
        write_v1_fixture(&data, &state, &library);
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(db.mods.len(), 2);
        assert!(db.mods.iter().all(|entry| entry.name != "Ghost"));
        assert!(!library.join("Ghost").exists());
        assert!(!library.join("ghost").exists());
        assert!(warnings.iter().any(|w| w.contains("Ghost")), "{warnings:?}");
        let backup: Value =
            serde_json::from_slice(&std::fs::read(data.join("state.v1.backup.json")).unwrap())
                .unwrap();
        assert_eq!(backup["mods"].as_array().unwrap().len(), 3);
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v1_migration_cleans_skipped_container_with_mod_json_before_adoption() {
        let data = temp();
        let library = data.join("mods");
        let mut state = legacy_state();
        state.mods.push(legacy_entry("ghost", "Ghost"));
        state.profiles[0].mods.push(LegacyProfileMod {
            id: "ghost".into(),
            enabled: true,
        });
        write_v1_fixture(&data, &state, &library);
        let ghost_dir = library.join("ghost");
        std::fs::create_dir_all(&ghost_dir).unwrap();
        write_json(&ghost_dir.join("mod.json"), &state.mods[2]).unwrap();
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(db.mods.len(), 2);
        assert!(warnings.iter().any(|w| w.contains("Ghost")), "{warnings:?}");
        assert!(
            !ghost_dir.exists(),
            "skipped v1 container must be removed after migration commit"
        );
        let (again, _) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(again.mods.len(), 2);
        assert!(again.mods.iter().all(|entry| entry.id != "ghost"));
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn v1_migration_ignores_unsafe_legacy_ids_and_preserves_outside_paths() {
        let data = temp();
        let library = data.join("mods");
        let outside = data.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("important.txt"), b"keep").unwrap();
        let mut state = legacy_state();
        state.mods.push(legacy_entry("", "Empty"));
        state.mods.push(legacy_entry("../outside", "Traversal"));
        let absolute = outside.to_string_lossy().into_owned();
        state.mods.push(legacy_entry(&absolute, "Absolute"));
        write_v1_fixture(&data, &state, &library);
        let (db, warnings) = load(&data, &data.join("mods")).unwrap();
        assert_eq!(db.mods.len(), 2);
        assert!(library.join("Mod A/ModA_P.pak").is_file());
        assert!(library.join("Mod B/ModB_P.pak").is_file());
        assert!(library.is_dir(), "library root must survive cleanup");
        assert!(
            outside.join("important.txt").is_file(),
            "paths outside the library must survive cleanup"
        );
        assert!(
            warnings.iter().any(|warning| warning.contains("Empty")),
            "{warnings:?}"
        );
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn committed_migration_cleanup_ignores_unsafe_journal_containers() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(&library).unwrap();
        let outside = data.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("important.txt"), b"keep").unwrap();
        let db = Db::default();
        write_json(&data.join("state.json"), &db).unwrap();
        let journal = MigrationJournal {
            version: 1,
            library: library.to_string_lossy().into_owned(),
            mods: Vec::new(),
            created_profiles: Vec::new(),
            archived: Vec::new(),
            skipped_containers: vec![
                library.to_string_lossy().into_owned(),
                library.join("../outside").to_string_lossy().into_owned(),
                outside.to_string_lossy().into_owned(),
            ],
        };
        write_json(&data.join("layout-migration.json"), &journal).unwrap();
        load(&data, &data.join("mods")).unwrap();
        assert!(library.is_dir(), "library root must not be deleted");
        assert!(
            outside.join("important.txt").is_file(),
            "outside paths must not be deleted"
        );
        assert!(!data.join("layout-migration.json").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn interrupted_migration_rollback_repairs_partially_deleted_old_files_from_copy() {
        let data = temp();
        let library = data.join("mods");
        let state = legacy_state();
        write_v1_fixture(&data, &state, &library);
        let old_files = library.join("aaa/files");
        std::fs::write(old_files.join("Second_P.pak"), b"s").unwrap();
        let new_folder = library.join("Mod A");
        std::fs::create_dir_all(&new_folder).unwrap();
        std::fs::write(new_folder.join("ModA_P.pak"), b"a").unwrap();
        std::fs::write(new_folder.join("Second_P.pak"), b"s").unwrap();
        std::fs::write(new_folder.join("meta.ini"), "[General]\r\nversion=1.2\r\n").unwrap();
        // Interruption during the copy+delete move fallback removed one file
        // from the old folder; the new folder holds the complete copy.
        std::fs::remove_file(old_files.join("Second_P.pak")).unwrap();
        let journal = MigrationJournal {
            version: 1,
            library: library.to_string_lossy().into_owned(),
            mods: vec![JournalMod {
                old_id: "aaa".into(),
                new_name: "Mod A".into(),
                old_files: old_files.to_string_lossy().into_owned(),
                new_folder: new_folder.to_string_lossy().into_owned(),
                meta_written: true,
                meta_existed: false,
                meta_original: None,
            }],
            created_profiles: Vec::new(),
            archived: Vec::new(),
            skipped_containers: Vec::new(),
        };
        write_json(&data.join("layout-migration.json"), &journal).unwrap();
        let error = load(&data, &data.join("mods")).unwrap_err();
        assert!(format!("{error:#}").contains("restored"), "{error:#}");
        assert_eq!(std::fs::read(old_files.join("ModA_P.pak")).unwrap(), b"a");
        assert_eq!(std::fs::read(old_files.join("Second_P.pak")).unwrap(), b"s");
        assert!(!old_files.join("meta.ini").exists());
        assert!(!new_folder.exists());
        assert!(!data.join("layout-migration.json").exists());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn interrupted_migration_rollback_failure_reports_distinct_message() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(&library).unwrap();
        let state = legacy_state();
        write_json(&data.join("state.json"), &state).unwrap();
        let new_folder = library.join("Mod A");
        std::fs::create_dir_all(&new_folder).unwrap();
        std::fs::write(new_folder.join("ModA_P.pak"), b"a").unwrap();
        let blocked = library.join("blocked");
        std::fs::write(&blocked, b"not a directory").unwrap();
        let journal = MigrationJournal {
            version: 1,
            library: library.to_string_lossy().into_owned(),
            mods: vec![JournalMod {
                old_id: "aaa".into(),
                new_name: "Mod A".into(),
                old_files: blocked.join("files").to_string_lossy().into_owned(),
                new_folder: new_folder.to_string_lossy().into_owned(),
                meta_written: false,
                meta_existed: false,
                meta_original: None,
            }],
            created_profiles: Vec::new(),
            archived: Vec::new(),
            skipped_containers: Vec::new(),
        };
        write_json(&data.join("layout-migration.json"), &journal).unwrap();
        let error = load(&data, &data.join("mods")).unwrap_err();
        let message = format!("{error:#}");
        assert!(
            message.contains("could not restore the v1 library and profiles"),
            "{message}"
        );
        assert!(!message.contains("S2MM restored"), "{message}");
        assert!(data.join("layout-migration.json").is_file());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn committed_migration_cleanup_keeps_journal_when_skipped_container_removal_fails() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(&library).unwrap();
        let blocked = library.join("blocked-container");
        std::fs::write(&blocked, b"not a directory").unwrap();
        let db = Db::default();
        write_json(&data.join("state.json"), &db).unwrap();
        let journal = MigrationJournal {
            version: 1,
            library: library.to_string_lossy().into_owned(),
            mods: Vec::new(),
            created_profiles: Vec::new(),
            archived: Vec::new(),
            skipped_containers: vec![blocked.to_string_lossy().into_owned()],
        };
        write_json(&data.join("layout-migration.json"), &journal).unwrap();
        let error = load(&data, &data.join("mods")).unwrap_err();
        assert!(
            format!("{error:#}").contains("Could not remove skipped v1 folder"),
            "{error:#}"
        );
        assert!(
            data.join("layout-migration.json").is_file(),
            "journal must remain for cleanup retry"
        );
        assert!(blocked.is_file());
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn legacy_v2_settings_default_separator_toggles_and_roundtrip_last_color() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(&library).unwrap();
        let state = serde_json::json!({
            "version": 2,
            "settings": { "language": "en" },
            "mods": [],
            "activeProfile": "Default",
            "tools": []
        });
        std::fs::write(
            data.join("state.json"),
            serde_json::to_vec_pretty(&state).unwrap(),
        )
        .unwrap();
        let (loaded, _) = load(&data, &library).unwrap();
        assert!(loaded.settings.collapsible_separators);
        assert!(loaded.settings.separator_summary);
        assert!(loaded.settings.separator_scrollbar_colors);
        assert!(loaded.settings.mod_scrollbar_marks);
        assert_eq!(loaded.settings.last_separator_color, None);

        let mut changed = loaded.clone();
        changed.settings.collapsible_separators = false;
        changed.settings.last_separator_color = Some("#aabbcc".into());
        save(&data, &changed).unwrap();
        let json: Value =
            serde_json::from_slice(&std::fs::read(data.join("state.json")).unwrap()).unwrap();
        assert_eq!(json["settings"]["collapsibleSeparators"], false);
        assert_eq!(json["settings"]["lastSeparatorColor"], "#aabbcc");
        for key in [
            "separatorSummary",
            "separatorScrollbarColors",
            "modScrollbarMarks",
        ] {
            assert_eq!(json["settings"][key], true, "{key}");
        }
        assert!(
            json["settings"].get("separatorHighlightGroup").is_none(),
            "removed setting must not be serialized: {}",
            json["settings"]
        );
        let (reloaded, _) = load(&data, &library).unwrap();
        assert_eq!(reloaded.settings.collapsible_separators, false);
        assert_eq!(
            reloaded.settings.last_separator_color.as_deref(),
            Some("#aabbcc")
        );
        std::fs::remove_dir_all(data).unwrap();
    }

    #[test]
    fn old_state_without_steam_settings_loads_defaults() {
        let data = temp();
        let library = data.join("mods");
        std::fs::create_dir_all(&library).unwrap();
        let state = serde_json::json!({
            "version": 2,
            "settings": { "platform": "steam", "language": "en" },
            "mods": [],
            "activeProfile": "Default",
            "tools": []
        });
        std::fs::write(
            data.join("state.json"),
            serde_json::to_vec_pretty(&state).unwrap(),
        )
        .unwrap();
        let (loaded, _) = load(&data, &library).unwrap();
        let saved = serde_json::to_value(&loaded.settings).unwrap();
        assert_eq!(saved.get("steamAutoStartOffline"), Some(&serde_json::json!(false)));
        assert_eq!(saved.get("steamStartMinimized"), Some(&serde_json::json!(false)));
        std::fs::remove_dir_all(data).unwrap();
    }
}
